use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local};
use color_eyre::Result;
use reqwest::blocking::Client;
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::config::LocalConfig;
use crate::models::{Account, CategoryTarget, ScheduledTransaction, Transaction};

use super::{
    AccountRepository, BudgetRepository, CategoryRepository, Repository, ScheduleRepository,
    SettingsRepository, TransactionRepository,
};

/// HTTP-backed repository that talks to shellout-server's REST API.
pub struct HttpRepository {
    client: Client,
    base_url: String,
    api_key: String,
    config: RefCell<LocalConfig>,
}

impl HttpRepository {
    /// Creates a new HTTP repository.
    pub fn new(base_url: String, api_key: String, config: LocalConfig) -> Self {
        Self {
            client: Client::new(),
            base_url,
            api_key,
            config: RefCell::new(config),
        }
    }

    /// Performs a health check against the server.
    pub fn health_check(&self) -> Result<()> {
        let resp = self
            .client
            .get(format!("{}/health", self.base_url))
            .send()?;
        if !resp.status().is_success() {
            color_eyre::eyre::bail!("Server health check failed: HTTP {}", resp.status());
        }
        Ok(())
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let resp = self
            .client
            .get(format!("{}{}", self.base_url, path))
            .bearer_auth(&self.api_key)
            .send()?;
        check_status(&resp)?;
        Ok(resp.json()?)
    }

    fn post_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<serde_json::Value> {
        let resp = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .bearer_auth(&self.api_key)
            .json(body)
            .send()?;
        check_status(&resp)?;
        Ok(resp.json()?)
    }

    fn put_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<serde_json::Value> {
        let resp = self
            .client
            .put(format!("{}{}", self.base_url, path))
            .bearer_auth(&self.api_key)
            .json(body)
            .send()?;
        check_status(&resp)?;
        Ok(resp.json()?)
    }

    fn patch_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<serde_json::Value> {
        let resp = self
            .client
            .patch(format!("{}{}", self.base_url, path))
            .bearer_auth(&self.api_key)
            .json(body)
            .send()?;
        check_status(&resp)?;
        Ok(resp.json()?)
    }

    fn delete(&self, path: &str) -> Result<serde_json::Value> {
        let resp = self
            .client
            .delete(format!("{}{}", self.base_url, path))
            .bearer_auth(&self.api_key)
            .send()?;
        check_status(&resp)?;
        Ok(resp.json()?)
    }

    /// Posts a raw body (for import).
    pub fn import_transactions_raw(&self, json_body: &str) -> Result<(usize, usize)> {
        let resp = self
            .client
            .post(format!("{}/api/v1/transactions/import", self.base_url))
            .bearer_auth(&self.api_key)
            .header("Content-Type", "text/plain")
            .body(json_body.to_string())
            .send()?;
        check_status(&resp)?;
        let v: serde_json::Value = resp.json()?;
        let imported = v.get("imported").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let skipped = v.get("skipped").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        Ok((imported, skipped))
    }

    fn save_config(&self) -> Result<()> {
        self.config.borrow().save()
    }
}

fn check_status(resp: &reqwest::blocking::Response) -> Result<()> {
    if resp.status().is_success() {
        return Ok(());
    }
    let status = resp.status();
    color_eyre::eyre::bail!("HTTP {} from server", status);
}

// --- Response types for deserialization ---

#[derive(Deserialize)]
struct CategoriesResponse {
    categories: Vec<String>,
    hidden: Vec<String>,
    ignored: Vec<String>,
    inflow: Vec<String>,
}

#[derive(Deserialize)]
struct AccountsResponse {
    accounts: Vec<Account>,
    archived: Vec<String>,
    order: Vec<String>,
}

#[derive(Deserialize)]
struct SettingsResponse {
    budget_start_date: Option<String>,
    folded_headers: Vec<String>,
    buffer_target: Option<String>,
}

// --- TransactionRepository ---

impl TransactionRepository for HttpRepository {
    fn load_transactions(&self) -> Result<Vec<Transaction>> {
        self.get("/api/v1/transactions")
    }

    fn update_user_category(&self, id: &str, category: &str) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/transactions/{}/category", urlenc(id)),
            &serde_json::json!({ "category": category }),
        )?;
        Ok(())
    }

    fn update_user_category_bulk(&self, ids: &[&str], category: &str) -> Result<()> {
        self.post_json(
            "/api/v1/transactions/bulk/category",
            &serde_json::json!({ "ids": ids, "category": category }),
        )?;
        Ok(())
    }

    fn set_cleared(&self, id: &str, cleared: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/transactions/{}/cleared", urlenc(id)),
            &serde_json::json!({ "cleared": cleared }),
        )?;
        Ok(())
    }

    fn set_cleared_bulk(&self, ids: &[&str], cleared: bool) -> Result<()> {
        self.post_json(
            "/api/v1/transactions/bulk/cleared",
            &serde_json::json!({ "ids": ids, "cleared": cleared }),
        )?;
        Ok(())
    }

    fn set_next_month(&self, id: &str, next_month: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/transactions/{}/next-month", urlenc(id)),
            &serde_json::json!({ "next_month": next_month }),
        )?;
        Ok(())
    }

    fn set_next_month_bulk(&self, ids: &[&str], next_month: bool) -> Result<()> {
        self.post_json(
            "/api/v1/transactions/bulk/next-month",
            &serde_json::json!({ "ids": ids, "next_month": next_month }),
        )?;
        Ok(())
    }

    fn rename_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let resp: serde_json::Value = self.post_json(
            "/api/v1/transactions/rename-payee",
            &serde_json::json!({ "old_payee": old, "new_payee": new }),
        )?;
        Ok(extract_affected_ids(&resp))
    }

    fn get_candidate_transactions(
        &self,
        _schedule: &ScheduledTransaction,
    ) -> Result<Vec<Transaction>> {
        // Candidate filtering is done client-side on cached transactions.
        // This is a no-op; the caller filters from all_transactions in memory.
        Ok(vec![])
    }
}

// --- CategoryRepository ---

impl CategoryRepository for HttpRepository {
    fn load_categories(&self) -> Result<Vec<String>> {
        let resp: CategoriesResponse = self.get("/api/v1/categories")?;
        Ok(resp.categories)
    }

    fn load_payees(&self) -> Result<Vec<String>> {
        self.get("/api/v1/payees")
    }

    fn unassign_category(&self, category: &str) -> Result<Vec<String>> {
        let resp: serde_json::Value =
            self.delete(&format!("/api/v1/categories/{}", urlenc(category)))?;
        Ok(extract_affected_ids(&resp))
    }

    fn reassign_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let resp: serde_json::Value = self.post_json(
            "/api/v1/categories/reassign",
            &serde_json::json!({ "old_category": old, "new_category": new }),
        )?;
        Ok(extract_affected_ids(&resp))
    }

    fn rename_category(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let resp: serde_json::Value = self.post_json(
            "/api/v1/categories/rename",
            &serde_json::json!({ "old_name": old, "new_name": new }),
        )?;
        Ok(extract_affected_ids(&resp))
    }

    fn load_category_order(&self) -> Result<Vec<String>> {
        self.get("/api/v1/categories/order")
    }

    fn save_category_order(&self, categories: &[String]) -> Result<()> {
        self.put_json(
            "/api/v1/categories/order",
            &serde_json::json!({ "order": categories }),
        )?;
        Ok(())
    }

    fn load_hidden_categories(&self) -> Result<Vec<String>> {
        let resp: CategoriesResponse = self.get("/api/v1/categories")?;
        Ok(resp.hidden)
    }

    fn set_hidden(&self, category: &str, hidden: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/categories/{}/hidden", urlenc(category)),
            &serde_json::json!({ "enabled": hidden }),
        )?;
        Ok(())
    }

    fn load_ignored_categories(&self) -> Result<Vec<String>> {
        let resp: CategoriesResponse = self.get("/api/v1/categories")?;
        Ok(resp.ignored)
    }

    fn set_ignored(&self, category: &str, ignored: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/categories/{}/ignored", urlenc(category)),
            &serde_json::json!({ "enabled": ignored }),
        )?;
        Ok(())
    }

    fn load_inflow_categories(&self) -> Result<Vec<String>> {
        let resp: CategoriesResponse = self.get("/api/v1/categories")?;
        Ok(resp.inflow)
    }

    fn set_inflow(&self, category: &str, is_inflow: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/categories/{}/inflow", urlenc(category)),
            &serde_json::json!({ "enabled": is_inflow }),
        )?;
        Ok(())
    }
}

// --- BudgetRepository ---

impl BudgetRepository for HttpRepository {
    fn load_all_budgets(&self) -> Result<HashMap<String, HashMap<String, Decimal>>> {
        self.get("/api/v1/budgets")
    }

    fn save_budget(&self, category: &str, month: &str, amount: Decimal) -> Result<()> {
        self.put_json(
            &format!("/api/v1/budgets/{}/{}", urlenc(category), month),
            &serde_json::json!({ "amount": amount.to_string() }),
        )?;
        Ok(())
    }

    fn delete_budget(&self, category: &str, month: &str) -> Result<()> {
        self.delete(&format!("/api/v1/budgets/{}/{}", urlenc(category), month))?;
        Ok(())
    }

    fn load_targets(&self) -> Result<Vec<CategoryTarget>> {
        self.get("/api/v1/targets")
    }

    fn save_target(&self, target: &CategoryTarget) -> Result<()> {
        if target.id.is_empty() {
            self.post_json("/api/v1/targets", target)?;
        } else {
            self.put_json(&format!("/api/v1/targets/{}", urlenc(&target.id)), target)?;
        }
        Ok(())
    }

    fn delete_target(&self, id: &str) -> Result<()> {
        self.delete(&format!("/api/v1/targets/{}", urlenc(id)))?;
        Ok(())
    }

    fn load_folded_headers(&self) -> Result<Vec<String>> {
        let resp: SettingsResponse = self.get("/api/v1/settings")?;
        Ok(resp.folded_headers)
    }

    fn set_folded(&self, header: &str, folded: bool) -> Result<()> {
        let key = if folded {
            "folded_headers"
        } else {
            "unfolded_headers"
        };
        self.put_json(
            &format!("/api/v1/settings/{}", key),
            &serde_json::json!({ "value": header }),
        )?;
        Ok(())
    }
}

// --- ScheduleRepository ---

impl ScheduleRepository for HttpRepository {
    fn load_schedules(&self) -> Result<Vec<ScheduledTransaction>> {
        self.get("/api/v1/schedules")
    }

    fn save_schedule(&self, schedule: &ScheduledTransaction) -> Result<()> {
        // The server's create and update both do INSERT OR REPLACE.
        // Use PUT with the schedule ID (the server validates id matches).
        self.put_json(
            &format!("/api/v1/schedules/{}", urlenc(&schedule.id)),
            schedule,
        )?;
        Ok(())
    }

    fn delete_schedule(&self, id: &str) -> Result<()> {
        self.delete(&format!("/api/v1/schedules/{}", urlenc(id)))?;
        Ok(())
    }

    fn rename_schedule_payee(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let resp: serde_json::Value = self.post_json(
            "/api/v1/schedules/rename-payee",
            &serde_json::json!({ "old_payee": old, "new_payee": new }),
        )?;
        Ok(extract_affected_ids(&resp))
    }

    fn update_next_date(&self, id: &str, next_date: &str) -> Result<()> {
        // Load schedule, update next_date, send full PUT
        let schedules: Vec<ScheduledTransaction> = self.get("/api/v1/schedules")?;
        if let Some(mut schedule) = schedules.into_iter().find(|s| s.id == id) {
            schedule.next_date = next_date.to_string();
            self.put_json(&format!("/api/v1/schedules/{}", urlenc(id)), &schedule)?;
        }
        Ok(())
    }

    fn save_match(&self, schedule_id: &str, transaction_id: &str) -> Result<()> {
        self.post_json(
            &format!(
                "/api/v1/schedules/{}/match/{}",
                urlenc(schedule_id),
                urlenc(transaction_id)
            ),
            &(),
        )?;
        Ok(())
    }

    fn load_matched_transaction_ids(&self) -> Result<HashSet<String>> {
        self.get("/api/v1/schedules/matched")
    }

    fn load_ignored_suggestions(&self) -> Result<HashSet<String>> {
        self.get("/api/v1/schedules/ignored")
    }

    fn ignore_suggestion(&self, suggestion_id: &str) -> Result<()> {
        self.post_json(
            &format!(
                "/api/v1/schedules/suggestions/{}/ignore",
                urlenc(suggestion_id)
            ),
            &(),
        )?;
        Ok(())
    }
}

// --- AccountRepository ---

impl AccountRepository for HttpRepository {
    fn load_accounts(&self) -> Result<Vec<Account>> {
        let resp: AccountsResponse = self.get("/api/v1/accounts")?;
        Ok(resp.accounts)
    }

    fn load_archived(&self) -> Result<Vec<String>> {
        let resp: AccountsResponse = self.get("/api/v1/accounts")?;
        Ok(resp.archived)
    }

    fn set_archived(&self, account: &str, archived: bool) -> Result<()> {
        self.patch_json(
            &format!("/api/v1/accounts/{}/archived", urlenc(account)),
            &serde_json::json!({ "archived": archived }),
        )?;
        Ok(())
    }

    fn load_order(&self) -> Result<Vec<String>> {
        let resp: AccountsResponse = self.get("/api/v1/accounts")?;
        Ok(resp.order)
    }

    fn save_order(&self, accounts: &[String]) -> Result<()> {
        self.put_json(
            "/api/v1/accounts/order",
            &serde_json::json!({ "order": accounts }),
        )?;
        Ok(())
    }
}

// --- SettingsRepository ---
// Synced settings go via HTTP; TUI-only settings use the local config file.

impl SettingsRepository for HttpRepository {
    fn load_panel_sizes(&self) -> Result<(u16, u16)> {
        Ok(self.config.borrow().panel_sizes())
    }

    fn save_panel_sizes(&self, left: u16, right: u16) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.left_panel_width = Some(left);
            cfg.right_panel_width = Some(right);
        }
        self.save_config()
    }

    fn load_budget_start_date(&self) -> Result<Option<String>> {
        let resp: SettingsResponse = self.get("/api/v1/settings")?;
        Ok(resp.budget_start_date)
    }

    fn save_budget_start_date(&self, date: Option<&str>) -> Result<()> {
        self.put_json(
            "/api/v1/settings/budget_start_date",
            &serde_json::json!({ "value": date }),
        )?;
        Ok(())
    }

    fn load_buffer_target(&self) -> Result<Option<String>> {
        let resp: SettingsResponse = self.get("/api/v1/settings")?;
        Ok(resp.buffer_target)
    }

    fn save_buffer_target(&self, value: Option<&str>) -> Result<()> {
        self.put_json(
            "/api/v1/settings/buffer_target",
            &serde_json::json!({ "value": value }),
        )?;
        Ok(())
    }

    fn load_server_config(&self) -> Result<Option<(String, String)>> {
        let cfg = self.config.borrow();
        Ok(cfg
            .server_config()
            .map(|(u, k)| (u.to_string(), k.to_string())))
    }

    fn save_server_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            match key {
                "url" => cfg.server_url = value.map(|v| v.to_string()),
                "api_key" => cfg.server_api_key = value.map(|v| v.to_string()),
                "spiir_username" => cfg.spiir_username = value.map(|v| v.to_string()),
                "spiir_password" => cfg.spiir_password = value.map(|v| v.to_string()),
                _ => {}
            }
        }
        self.save_config()
    }

    fn save_last_sync(&self, ts: DateTime<Local>) -> Result<()> {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.set_last_sync(ts);
        }
        self.save_config()
    }
}

impl Repository for HttpRepository {}

// --- Helpers ---

/// URL-encode a path segment.
fn urlenc(s: &str) -> String {
    // Encode characters that are problematic in URL path segments.
    s.replace('%', "%25")
        .replace('/', "%2F")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace(' ', "%20")
}

/// Extracts `affected_ids` from a JSON response.
fn extract_affected_ids(v: &serde_json::Value) -> Vec<String> {
    v.get("affected_ids")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}
