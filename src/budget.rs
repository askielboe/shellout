use ratatui::widgets::{ScrollbarState, TableState};

use crate::models::Transaction;

pub struct CategorySum {
    pub category: String,
    pub income: f64,
    pub spending: f64,
}

pub struct BudgetView {
    pub months: Vec<String>,
    pub selected_month_idx: usize,
    pub month_scroll_offset: usize,
    pub category_sums: Vec<CategorySum>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
}

impl BudgetView {
    pub fn new(transactions: &[Transaction], archived: &[String]) -> Self {
        let mut months: Vec<String> = transactions
            .iter()
            .filter(|t| !archived.contains(&t.account_name))
            .map(|t| extract_month(&t.date))
            .collect();
        months.sort();
        months.dedup();
        months.reverse();

        let selected_month_idx = 0;
        let selected_month = months.get(0).map(|s| s.as_str()).unwrap_or("");
        let category_sums = calculate_category_sums(transactions, selected_month, archived);

        let mut table_state = TableState::default();
        if !category_sums.is_empty() {
            table_state.select(Some(0));
        }

        let len = category_sums.len();

        Self {
            months,
            selected_month_idx,
            month_scroll_offset: 0,
            category_sums,
            table_state,
            scroll_state: ScrollbarState::new(len),
        }
    }

    pub fn next_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx + 1 < self.months.len() {
            self.selected_month_idx += 1;
            self.update_data(transactions, archived);
        }
    }

    pub fn previous_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx > 0 {
            self.selected_month_idx -= 1;
            self.update_data(transactions, archived);
        }
    }

    pub fn selected_month(&self) -> &str {
        self.months.get(self.selected_month_idx).map(|s| s.as_str()).unwrap_or("")
    }

    pub fn ensure_month_visible(&mut self, visible_count: usize) {
        if visible_count == 0 {
            return;
        }
        if self.selected_month_idx < self.month_scroll_offset {
            self.month_scroll_offset = self.selected_month_idx;
        } else if self.selected_month_idx >= self.month_scroll_offset + visible_count {
            self.month_scroll_offset = self.selected_month_idx - visible_count + 1;
        }
    }

    fn update_data(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month();
        self.category_sums = calculate_category_sums(transactions, month, archived);
        self.scroll_state = ScrollbarState::new(self.category_sums.len());
        if !self.category_sums.is_empty() {
            self.table_state.select(Some(0));
        } else {
            self.table_state.select(None);
        }
    }

    pub fn next(&mut self) {
        if self.category_sums.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(self.category_sums.len() - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn previous(&mut self) {
        if self.category_sums.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }
}

fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

fn calculate_category_sums(
    transactions: &[Transaction],
    month: &str,
    archived: &[String]
) -> Vec<CategorySum> {
    use std::collections::{HashMap, HashSet};

    let mut all_categories: HashSet<String> = HashSet::new();
    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        all_categories.insert(t.display_category().to_string());
    }

    let mut category_map: HashMap<String, (f64, f64)> = HashMap::new();
    for category in &all_categories {
        category_map.insert(category.clone(), (0.0, 0.0));
    }

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if extract_month(&t.date) != month {
            continue;
        }

        let category = t.display_category().to_string();
        let (income, spending) = category_map.entry(category).or_insert((0.0, 0.0));

        if t.amount >= 0.0 {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut sums: Vec<CategorySum> = category_map
        .into_iter()
        .map(|(category, (income, spending))| CategorySum {
            category,
            income,
            spending,
        })
        .collect();

    sums.sort_by(|a, b| {
        let a_total = a.spending - a.income;
        let b_total = b.spending - b.income;
        b_total.partial_cmp(&a_total).unwrap_or(std::cmp::Ordering::Equal)
    });

    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_transaction(account: &str, date: &str, category: &str, amount: f64) -> Transaction {
        crate::models::Transaction {
            id: "test".to_string(),
            account_name: account.to_string(),
            date: date.to_string(),
            description: "test".to_string(),
            category_name: category.to_string(),
            user_category: None,
            amount,
            balance: 0.0,
            currency: "DKK".to_string(),
        }
    }

    #[test]
    fn test_extract_month() {
        assert_eq!(extract_month("2025-01-15"), "2025-01");
        assert_eq!(extract_month("2024-12-31T23:59:59"), "2024-12");
        assert_eq!(extract_month("2025"), "");
        assert_eq!(extract_month(""), "");
    }

    #[test]
    fn test_calculate_category_sums_income_and_spending() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-01-16", "Food", -30.0),
            create_test_transaction("Checking", "2025-01-17", "Salary", 1000.0),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[]);

        assert_eq!(sums.len(), 2);

        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.income, 0.0);
        assert_eq!(food.spending, 80.0);

        let salary = sums.iter().find(|s| s.category == "Salary").unwrap();
        assert_eq!(salary.income, 1000.0);
        assert_eq!(salary.spending, 0.0);
    }

    #[test]
    fn test_calculate_category_sums_excludes_archived() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Archived", "2025-01-16", "Food", -30.0),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &vec!["Archived".to_string()]);

        assert_eq!(sums.len(), 1);
        let food = &sums[0];
        assert_eq!(food.spending, 50.0);
    }

    #[test]
    fn test_calculate_category_sums_filters_by_month() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-02-15", "Food", -30.0),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[]);

        assert_eq!(sums.len(), 1);
        assert_eq!(sums[0].spending, 50.0);
    }

    #[test]
    fn test_calculate_category_sums_sorting() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -100.0),
            create_test_transaction("Checking", "2025-01-16", "Transport", -50.0),
            create_test_transaction("Checking", "2025-01-17", "Entertainment", -200.0),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[]);

        assert_eq!(sums[0].category, "Entertainment");
        assert_eq!(sums[1].category, "Food");
        assert_eq!(sums[2].category, "Transport");
    }

    #[test]
    fn test_budget_view_initialization() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-02-15", "Food", -30.0),
        ];

        let budget = BudgetView::new(&transactions, &[]);

        assert_eq!(budget.months, vec!["2025-02", "2025-01"]);
        assert_eq!(budget.selected_month_idx, 0);
        assert_eq!(budget.selected_month(), "2025-02");
        assert_eq!(budget.category_sums.len(), 1);
    }

    #[test]
    fn test_budget_view_month_navigation() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-02-15", "Food", -30.0),
            create_test_transaction("Checking", "2025-03-15", "Food", -20.0),
        ];

        let mut budget = BudgetView::new(&transactions, &[]);

        assert_eq!(budget.selected_month(), "2025-03");

        budget.next_month(&transactions, &[]);
        assert_eq!(budget.selected_month(), "2025-02");

        budget.next_month(&transactions, &[]);
        assert_eq!(budget.selected_month(), "2025-01");

        budget.next_month(&transactions, &[]);
        assert_eq!(budget.selected_month(), "2025-01");

        budget.previous_month(&transactions, &[]);
        assert_eq!(budget.selected_month(), "2025-02");
    }

    #[test]
    fn test_budget_view_category_navigation() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-01-16", "Transport", -30.0),
            create_test_transaction("Checking", "2025-01-17", "Entertainment", -20.0),
        ];

        let mut budget = BudgetView::new(&transactions, &[]);

        assert_eq!(budget.table_state.selected(), Some(0));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(1));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(2));

        budget.next();
        assert_eq!(budget.table_state.selected(), Some(2));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(1));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(0));

        budget.previous();
        assert_eq!(budget.table_state.selected(), Some(0));
    }

    #[test]
    fn test_budget_view_empty_transactions() {
        let budget = BudgetView::new(&[], &[]);

        assert_eq!(budget.months.len(), 0);
        assert_eq!(budget.selected_month(), "");
        assert_eq!(budget.category_sums.len(), 0);
        assert_eq!(budget.table_state.selected(), None);
    }

    #[test]
    fn test_calculate_category_sums_shows_all_categories() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", -50.0),
            create_test_transaction("Checking", "2025-02-15", "Transport", -30.0),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[]);

        assert_eq!(sums.len(), 2);
        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.spending, 50.0);
        let transport = sums.iter().find(|s| s.category == "Transport").unwrap();
        assert_eq!(transport.spending, 0.0);
        assert_eq!(transport.income, 0.0);
    }
}
