# Shellout Refactoring Plan

## Priority Ranking

| Priority | Item | Effort | Impact | Status |
|----------|------|--------|--------|--------|
| 1 | Modal popup frame helper | Low | High - removes 180+ lines | ✅ Done |
| 2 | Test helper consolidation | Low | Medium - cleaner tests | ✅ Done |
| 3 | Transaction row mapper in db.rs | Low | Medium - DRY | ✅ Done |
| 4 | SearchModal generic | Medium | Medium - consolidates 2 modals | ❌ Removed (replaced with inline filtering) |
| 5 | Budget calculations split | Medium | Medium - better testability | ⏳ Pending |
| 6 | App handlers tests | Medium | High - prevent regressions | ⏳ Pending |
| 7 | Transaction list item helper | Low | Low - minor duplication | ⏳ Pending |
| 8 | DB sub-modules | Medium | Low - mostly organization | ⏳ Pending |

---

## 1. Modal Popup Frame Helper

**Location**: All 12 files in `src/modals/`

**Problem**: Every modal duplicates popup frame rendering (~15 lines each):
```rust
let popup_width = X.min(area.width.saturating_sub(4));
let popup_height = Y.min(area.height.saturating_sub(4));
let popup_area = Rect { ... };
frame.render_widget(Clear, popup_area);
let block = Block::default().borders(...).title(...);
let inner = block.inner(popup_area);
frame.render_widget(block, popup_area);
```

**Solution**: Extract `render_popup_frame` helper function.

**Files modified**:
- `src/modals/mod.rs` - Added helper function ✓
- `src/modals/category_picker.rs` ✓
- `src/modals/text_editor.rs` ✓
- `src/modals/schedule_editor.rs` - Skipped (needs popup dimensions for `render_recurrence_picker`)
- `src/modals/transaction_matcher.rs` ✓
- `src/modals/target_editor.rs` ✓
- `src/modals/similar_transactions.rs` ✓
- `src/modals/help.rs` ✓
- `src/modals/confirm.rs` ✓

**Note**: `transaction_search.rs` and `category_search.rs` were later removed (replaced with inline filtering).

---

## 2. Test Helper Consolidation

**Problem**: `make_transaction` helper duplicated in 5+ test modules.

**Solution**: Move to `src/test_utils.rs` as public test helper using builder pattern.

**Files modified**:
- `src/test_utils.rs` - Added `TestTransaction` builder ✓
- `src/utils.rs` ✓
- `src/modals/transaction_matcher.rs` ✓
- `src/modals/similar_transactions.rs` ✓
- `src/recurring.rs` ✓
- `src/components/budget.rs` ✓
- `src/modals/category_picker.rs` ✓

**Note**: `transaction_search.rs` was later removed (replaced with inline filtering).

---

## 3. Transaction Row Mapper in db.rs

**Problem**: Transaction struct mapping duplicated between `load_transactions` and `get_candidate_transactions`.

**Solution**: Extract `row_to_transaction(row: &Row) -> Transaction` helper.

**Files modified**:
- `src/db.rs` - Added `row_to_transaction` helper, updated both functions ✓

---

## 4. SearchModal Generic (REMOVED)

**Status**: This refactoring was completed but later **removed** and replaced with inline filtering.

**What happened**: Search modals (`transaction_search.rs`, `category_search.rs`) were deleted and replaced with
inline filtering using `FilterState` in `src/filter.rs`. The filter box now appears at the top of lists when
pressing `/`, providing a simpler UX than modal-based search.

---

## 5. Budget Calculations Split

**Problem**: `budget.rs` is ~1135 lines mixing state, calculations, and rendering.

**Solution**: Split into:
- `src/components/budget/mod.rs` - BudgetView struct, navigation, rendering
- `src/components/budget/calculations.rs` - Pure calculation functions

**Files to modify**:
- `src/components/budget.rs` → `src/components/budget/mod.rs`
- Create `src/components/budget/calculations.rs`
- `src/components/mod.rs`

---

## 6. App Handlers Tests

**Problem**: `app/keys.rs` and `app/handlers.rs` lack unit tests.

**Solution**: Add tests for key mapping and state transitions.

**Files to modify**:
- `src/app/keys.rs` - Add test module
- `src/app/handlers.rs` - Add test module

---

## 7. Transaction List Item Helper

**Problem**: Transaction row rendering duplicated in multiple modals.

**Solution**: Create `render_transaction_line(t: &Transaction) -> Line` helper.

**Files to modify**:
- `src/utils.rs` - Add helper
- `src/modals/similar_transactions.rs`

**Note**: `transaction_search.rs` was removed (replaced with inline filtering).

---

## 8. DB Sub-modules

**Problem**: `db.rs` is ~700 lines with 50+ functions.

**Solution**: Group into sub-modules:
- `src/db/mod.rs`
- `src/db/transactions.rs`
- `src/db/accounts.rs`
- `src/db/schedules.rs`
- `src/db/settings.rs`

**Files to modify**:
- `src/db.rs` → split into multiple files
- All files importing from `db`
