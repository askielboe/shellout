//! Background category-suggestion worker.
//!
//! Scoring a transaction against the full history is O(history) and must never
//! run on the UI thread (it froze the app when done per-row in `render`). A
//! dedicated worker thread owns a snapshot of the transactions and computes the
//! top-3 suggestions for the visible uncategorized rows on request. Results are
//! drained into the view's cache each main-loop iteration — mirroring the Synci
//! sync worker — so the inline ghost hints fill in gracefully a moment after the
//! rows scroll into view, without ever blocking input. The work is bounded to the
//! current viewport so the cost stays O(visible rows), not O(all uncategorized).

use std::sync::Arc;
use std::sync::mpsc;

use crate::models::Transaction;
use crate::suggestion::CategorySuggester;

use super::{App, ViewMode};

/// How many top-ranked category suggestions the worker caches per transaction.
/// This is the single source of truth for the "top-N" contract: the inline
/// ghost reads rank 0, the footer hint lists ranks `0..N`, and the `1`/`2`/`3`
/// approve keys map to ranks `0..N` (see `keys.rs`). Raising it past the number
/// of bound digit keys leaves later ranks reachable only via the footer/picker.
pub(crate) const MAX_SUGGESTIONS: usize = 3;

/// A message to the suggestion worker thread.
pub(crate) enum SuggestionRequest {
    /// Replace the history the worker scores against.
    Snapshot(Arc<Vec<Transaction>>),
    /// Compute the top-3 suggestions for this (uncategorized) transaction.
    /// Boxed to keep the enum's variants similarly sized.
    Compute { id: String, tx: Box<Transaction> },
}

impl App {
    /// Lazily spawns the worker thread and its channels on first use. The thread
    /// exits on its own when the request `Sender` is dropped (i.e. on quit).
    fn ensure_suggestion_worker(&mut self) {
        if self.suggestion_req_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = mpsc::channel::<SuggestionRequest>();
        let (res_tx, res_rx) = mpsc::channel::<(String, Vec<String>)>();
        std::thread::spawn(move || {
            let mut snapshot: Arc<Vec<Transaction>> = Arc::new(Vec::new());
            while let Ok(req) = req_rx.recv() {
                match req {
                    SuggestionRequest::Snapshot(s) => snapshot = s,
                    SuggestionRequest::Compute { id, tx } => {
                        let cats = CategorySuggester::new(&tx, snapshot.as_slice())
                            .sorted_categories()
                            .into_iter()
                            .take(MAX_SUGGESTIONS)
                            .collect::<Vec<_>>();
                        if res_tx.send((id, cats)).is_err() {
                            break; // UI gone — stop working.
                        }
                    }
                }
            }
        });
        self.suggestion_req_tx = Some(req_tx);
        self.suggestion_res_rx = Some(res_rx);
    }

    /// Marks the worker's snapshot stale so the next request reships the current
    /// transactions. Call after the transaction set is reloaded.
    pub(crate) fn invalidate_suggestion_snapshot(&mut self) {
        self.suggestion_snapshot_dirty = true;
        self.suggestion_pending.clear();
    }

    /// Requests background suggestions for every uncategorized row in the current
    /// viewport that isn't already cached or in flight, selected row first (so the
    /// footer hint fills fastest). Bounding to the visible window keeps the cost
    /// O(visible rows); the cache/pending dedup coalesces repeats as you scroll, so
    /// no debounce is needed.
    pub(crate) fn request_visible_suggestions(&mut self) {
        // Suggestions are only shown in the main transactions list.
        if self.view_mode != ViewMode::Transactions {
            return;
        }

        // Display rows to consider: the selected row, then the visible window.
        let offset = self.transactions_view.scroll_offset();
        let vh = self.transactions_view.viewport_height();
        let mut rows: Vec<usize> = Vec::with_capacity(vh + 1);
        if let Some(sel) = self.transactions_view.selected_index() {
            rows.push(sel);
        }
        rows.extend(offset..offset.saturating_add(vh));

        // Resolve each display row to an uncategorized, uncached, not-pending
        // transaction (same mapping as `selected_transaction`). Owned clones so
        // we hold no borrow of `self` across the sends below.
        let mut to_compute: Vec<(String, Transaction)> = Vec::new();
        for d in rows {
            let Some(fpos) = self.transactions_view.sorted_index(d) else {
                continue;
            };
            let Some(&aidx) = self.filtered_indices.get(fpos) else {
                continue;
            };
            let Some(t) = self.all_transactions.get(aidx) else {
                continue;
            };
            if !t.display_category().is_empty()
                || self.transactions_view.has_suggestion(&t.id)
                || self.suggestion_pending.contains(&t.id)
                || to_compute.iter().any(|(id, _)| id == &t.id)
            {
                continue;
            }
            to_compute.push((t.id.clone(), t.clone()));
        }

        if to_compute.is_empty() {
            return;
        }

        self.ensure_suggestion_worker();
        // Clone the sender so we hold no borrow of `self` across the sends.
        let Some(req_tx) = self.suggestion_req_tx.clone() else {
            return;
        };

        if self.suggestion_snapshot_dirty {
            let snapshot = Arc::new(self.all_transactions.clone());
            if req_tx.send(SuggestionRequest::Snapshot(snapshot)).is_err() {
                return;
            }
            self.suggestion_snapshot_dirty = false;
        }

        for (id, tx) in to_compute {
            if req_tx
                .send(SuggestionRequest::Compute {
                    id: id.clone(),
                    tx: Box::new(tx),
                })
                .is_ok()
            {
                self.suggestion_pending.insert(id);
            }
        }
    }

    /// Drains completed suggestions into the view's cache. Called each main-loop
    /// iteration, like [`Self::poll_sync`].
    pub(crate) fn poll_suggestions(&mut self) {
        let Some(rx) = self.suggestion_res_rx.as_ref() else {
            return;
        };
        let mut results = Vec::new();
        loop {
            match rx.try_recv() {
                Ok(item) => results.push(item),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.suggestion_res_rx = None;
                    break;
                }
            }
        }
        for (id, cats) in results {
            self.suggestion_pending.remove(&id);
            self.transactions_view.insert_suggestion(id, cats);
        }
    }
}
