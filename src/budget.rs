use std::collections::HashMap;

use ratatui::widgets::{ScrollbarState, TableState};
use rust_decimal::Decimal;

use crate::models::Transaction;

pub struct CategorySum {
    pub category: String,
    pub income: Decimal,
    pub spending: Decimal,
    pub allowance: Option<Decimal>,
}

impl CategorySum {
    pub fn net(&self) -> Decimal {
        self.income - self.spending
    }

    pub fn remaining(&self) -> Option<Decimal> {
        self.allowance.map(|a| a - self.spending)
    }

    pub fn display_name(&self) -> &str {
        if self.category.is_empty() {
            "Uncategorized"
        } else {
            &self.category
        }
    }
}

pub struct CategoryStats {
    pub avg_all_time: Decimal,
    pub avg_12_months: Decimal,
    pub avg_6_months: Decimal,
    pub avg_3_months: Decimal,
    pub monthly_data: Vec<(String, Decimal, Decimal)>,
}

pub fn calculate_category_stats(
    transactions: &[Transaction],
    category: &str,
    archived: &[String],
) -> CategoryStats {
    use std::collections::BTreeMap;

    let mut monthly: BTreeMap<String, (Decimal, Decimal)> = BTreeMap::new();

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if t.display_category() != category {
            continue;
        }

        let month = extract_month(&t.date);
        if month.is_empty() {
            continue;
        }

        let (income, spending) = monthly.entry(month).or_insert((Decimal::ZERO, Decimal::ZERO));
        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let monthly_data: Vec<(String, Decimal, Decimal)> = monthly
        .iter()
        .map(|(m, (i, s))| (m.clone(), *i, *s))
        .collect();

    let total_months = monthly_data.len();

    let avg_all_time = if total_months > 0 {
        monthly_data.iter().map(|(_, i, s)| *s - *i).sum::<Decimal>() / Decimal::from(total_months)
    } else {
        Decimal::ZERO
    };

    let recent_12: Vec<_> = monthly_data.iter().rev().take(12).collect();
    let avg_12_months = if !recent_12.is_empty() {
        recent_12.iter().map(|(_, i, s)| *s - *i).sum::<Decimal>() / Decimal::from(recent_12.len())
    } else {
        Decimal::ZERO
    };

    let recent_6: Vec<_> = monthly_data.iter().rev().take(6).collect();
    let avg_6_months = if !recent_6.is_empty() {
        recent_6.iter().map(|(_, i, s)| *s - *i).sum::<Decimal>() / Decimal::from(recent_6.len())
    } else {
        Decimal::ZERO
    };

    let recent_3: Vec<_> = monthly_data.iter().rev().take(3).collect();
    let avg_3_months = if !recent_3.is_empty() {
        recent_3.iter().map(|(_, i, s)| *s - *i).sum::<Decimal>() / Decimal::from(recent_3.len())
    } else {
        Decimal::ZERO
    };

    CategoryStats {
        avg_all_time,
        avg_12_months,
        avg_6_months,
        avg_3_months,
        monthly_data,
    }
}

pub enum BudgetItem {
    Header(String),
    Category(CategorySum),
}


const HEADER_PREFIX: &str = "=";

pub fn is_header_entry(s: &str) -> bool {
    s.starts_with(HEADER_PREFIX)
}

pub fn header_name(s: &str) -> &str {
    s.strip_prefix(HEADER_PREFIX).unwrap_or(s)
}

pub fn make_header_entry(name: &str) -> String {
    format!("{}{}", HEADER_PREFIX, name)
}

pub struct BudgetView {
    pub months: Vec<String>,
    pub selected_month_idx: usize,
    pub month_scroll_offset: usize,
    pub category_order: Vec<String>,
    pub hidden_categories: Vec<String>,
    pub items: Vec<BudgetItem>,
    pub table_state: TableState,
    pub scroll_state: ScrollbarState,
    pub allowances: HashMap<String, Decimal>,
}

impl BudgetView {
    pub fn new(transactions: &[Transaction], archived: &[String], category_order: Vec<String>, allowances: HashMap<String, Decimal>, hidden_categories: Vec<String>) -> Self {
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
        let items = build_budget_items(transactions, selected_month, archived, &category_order, &allowances, &hidden_categories);

        let mut table_state = TableState::default();
        if !items.is_empty() {
            table_state.select(Some(0));
        }

        let len = items.len();

        Self {
            months,
            selected_month_idx,
            month_scroll_offset: 0,
            category_order,
            hidden_categories,
            items,
            table_state,
            scroll_state: ScrollbarState::new(len),
            allowances,
        }
    }

    pub fn next_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx + 1 < self.months.len() {
            self.selected_month_idx += 1;
            self.update_items(transactions, archived);
        }
    }

    pub fn previous_month(&mut self, transactions: &[Transaction], archived: &[String]) {
        if self.selected_month_idx > 0 {
            self.selected_month_idx -= 1;
            self.update_items(transactions, archived);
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

    fn update_items(&mut self, transactions: &[Transaction], archived: &[String]) {
        let month = self.selected_month();
        self.items = build_budget_items(transactions, month, archived, &self.category_order, &self.allowances, &self.hidden_categories);
        self.scroll_state = ScrollbarState::new(self.items.len());
        let selected = self.table_state.selected().unwrap_or(0);
        if !self.items.is_empty() {
            self.table_state.select(Some(selected.min(self.items.len() - 1)));
        } else {
            self.table_state.select(None);
        }
    }

    pub fn next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(self.items.len() - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    pub fn previous(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.scroll_state = self.scroll_state.position(i);
    }

    fn order_key_for_item(&self, item: &BudgetItem) -> String {
        match item {
            BudgetItem::Header(name) => make_header_entry(name),
            BudgetItem::Category(sum) => sum.category.clone(),
        }
    }

    pub fn move_down(&mut self, transactions: &[Transaction], archived: &[String]) {
        let Some(selected) = self.table_state.selected() else { return };
        if selected + 1 >= self.items.len() {
            return;
        }

        self.ensure_order_complete();
        let key = self.order_key_for_item(&self.items[selected]);
        let next_key = self.order_key_for_item(&self.items[selected + 1]);

        if let (Some(pos), Some(next_pos)) = (
            self.category_order.iter().position(|c| c == &key),
            self.category_order.iter().position(|c| c == &next_key),
        ) {
            self.category_order.swap(pos, next_pos);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected + 1));
            self.scroll_state = self.scroll_state.position(selected + 1);
        }
    }

    pub fn move_up(&mut self, transactions: &[Transaction], archived: &[String]) {
        let Some(selected) = self.table_state.selected() else { return };
        if selected == 0 {
            return;
        }

        self.ensure_order_complete();
        let key = self.order_key_for_item(&self.items[selected]);
        let prev_key = self.order_key_for_item(&self.items[selected - 1]);

        if let (Some(pos), Some(prev_pos)) = (
            self.category_order.iter().position(|c| c == &key),
            self.category_order.iter().position(|c| c == &prev_key),
        ) {
            self.category_order.swap(pos, prev_pos);
            self.update_items(transactions, archived);
            self.table_state.select(Some(selected - 1));
            self.scroll_state = self.scroll_state.position(selected - 1);
        }
    }

    fn ensure_order_complete(&mut self) {
        for item in &self.items {
            let key = match item {
                BudgetItem::Header(name) => make_header_entry(name),
                BudgetItem::Category(sum) => sum.category.clone(),
            };
            if !self.category_order.contains(&key) {
                self.category_order.push(key);
            }
        }
    }

    pub fn add_header(&mut self, name: String, transactions: &[Transaction], archived: &[String]) {
        let header_key = make_header_entry(&name);
        if self.category_order.contains(&header_key) {
            return;
        }

        self.ensure_order_complete();
        let insert_pos = self.table_state.selected().unwrap_or(0);

        if let Some(item) = self.items.get(insert_pos) {
            let item_key = self.order_key_for_item(item);
            if let Some(order_pos) = self.category_order.iter().position(|c| c == &item_key) {
                self.category_order.insert(order_pos, header_key);
            } else {
                self.category_order.push(header_key);
            }
        } else {
            self.category_order.push(header_key);
        }

        self.update_items(transactions, archived);
    }

    pub fn delete_header(&mut self, transactions: &[Transaction], archived: &[String]) -> bool {
        let Some(selected) = self.table_state.selected() else { return false };
        let Some(item) = self.items.get(selected) else { return false };

        if let BudgetItem::Header(name) = item {
            let key = make_header_entry(name);
            if let Some(pos) = self.category_order.iter().position(|c| c == &key) {
                self.category_order.remove(pos);
                self.update_items(transactions, archived);
                return true;
            }
        }
        false
    }

    pub fn selected_category(&self) -> Option<&str> {
        self.table_state.selected()
            .and_then(|i| self.items.get(i))
            .and_then(|item| match item {
                BudgetItem::Category(cs) => Some(cs.category.as_str()),
                BudgetItem::Header(_) => None,
            })
    }

    pub fn set_allowance(&mut self, category: &str, amount: Decimal) {
        self.allowances.insert(category.to_string(), amount);
        for item in &mut self.items {
            if let BudgetItem::Category(cs) = item {
                if cs.category == category {
                    cs.allowance = Some(amount);
                    break;
                }
            }
        }
    }

    pub fn update_allowances(&mut self, allowances: HashMap<String, Decimal>, transactions: &[Transaction], archived: &[String]) {
        self.allowances = allowances;
        self.update_items(transactions, archived);
    }

    pub fn toggle_hidden(&mut self, category: &str, transactions: &[Transaction], archived: &[String]) -> bool {
        let category = category.to_string();
        if let Some(pos) = self.hidden_categories.iter().position(|c| c == &category) {
            self.hidden_categories.remove(pos);
            self.update_items(transactions, archived);
            false
        } else {
            self.hidden_categories.push(category);
            self.update_items(transactions, archived);
            true
        }
    }
}

fn extract_month(date: &str) -> String {
    date.get(0..7).unwrap_or("").to_string()
}

fn build_budget_items(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
    allowances: &HashMap<String, Decimal>,
    hidden_categories: &[String],
) -> Vec<BudgetItem> {
    use std::collections::HashSet;

    let mut all_categories: HashSet<String> = HashSet::new();
    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        all_categories.insert(t.display_category().to_string());
    }

    let mut category_map: HashMap<String, (Decimal, Decimal)> = HashMap::new();
    for category in &all_categories {
        category_map.insert(category.clone(), (Decimal::ZERO, Decimal::ZERO));
    }

    for t in transactions {
        if archived.contains(&t.account_name) {
            continue;
        }
        if extract_month(&t.date) != month {
            continue;
        }

        let category = t.display_category().to_string();
        let (income, spending) = category_map.entry(category).or_insert((Decimal::ZERO, Decimal::ZERO));

        if t.amount >= Decimal::ZERO {
            *income += t.amount;
        } else {
            *spending += t.amount.abs();
        }
    }

    let mut sums: Vec<CategorySum> = category_map
        .into_iter()
        .map(|(category, (income, spending))| CategorySum {
            allowance: allowances.get(&category).copied(),
            category,
            income,
            spending,
        })
        .collect();

    sums.sort_by(|a, b| {
        let a_pos = category_order.iter().position(|c| c == &a.category);
        let b_pos = category_order.iter().position(|c| c == &b.category);
        match (a_pos, b_pos) {
            (Some(a_i), Some(b_i)) => a_i.cmp(&b_i),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => {
                let a_total = a.spending - a.income;
                let b_total = b.spending - b.income;
                b_total.cmp(&a_total)
            }
        }
    });

    let mut items: Vec<BudgetItem> = Vec::new();
    let mut hidden_items: Vec<BudgetItem> = Vec::new();
    let mut used_categories: HashSet<String> = HashSet::new();

    for entry in category_order {
        if is_header_entry(entry) {
            items.push(BudgetItem::Header(header_name(entry).to_string()));
        } else if let Some(sum) = sums.iter().find(|s| &s.category == entry) {
            let item = BudgetItem::Category(CategorySum {
                category: sum.category.clone(),
                income: sum.income,
                spending: sum.spending,
                allowance: sum.allowance,
            });
            if hidden_categories.contains(&sum.category) {
                hidden_items.push(item);
            } else {
                items.push(item);
            }
            used_categories.insert(sum.category.clone());
        }
    }

    for sum in sums {
        if !used_categories.contains(&sum.category) {
            if hidden_categories.contains(&sum.category) {
                hidden_items.push(BudgetItem::Category(sum));
            } else {
                items.push(BudgetItem::Category(sum));
            }
        }
    }

    if !hidden_items.is_empty() {
        items.push(BudgetItem::Header("Hidden".to_string()));
        items.extend(hidden_items);
    }

    items
}

#[cfg(test)]
fn calculate_category_sums(
    transactions: &[Transaction],
    month: &str,
    archived: &[String],
    category_order: &[String],
) -> Vec<CategorySum> {
    build_budget_items(transactions, month, archived, category_order, &HashMap::new(), &[])
        .into_iter()
        .filter_map(|item| match item {
            BudgetItem::Category(sum) => Some(sum),
            BudgetItem::Header(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn create_test_transaction(account: &str, date: &str, category: &str, amount: Decimal) -> Transaction {
        crate::models::Transaction {
            id: "test".to_string(),
            account_name: account.to_string(),
            date: date.to_string(),
            description: "test".to_string(),
            category_name: category.to_string(),
            user_category: None,
            amount,
            balance: Decimal::ZERO,
            currency: "DKK".to_string(),
            cleared: false,
            reconciled: false,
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
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-01-16", "Food", dec!(-30)),
            create_test_transaction("Checking", "2025-01-17", "Salary", dec!(1000)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 2);

        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.income, Decimal::ZERO);
        assert_eq!(food.spending, dec!(80));

        let salary = sums.iter().find(|s| s.category == "Salary").unwrap();
        assert_eq!(salary.income, dec!(1000));
        assert_eq!(salary.spending, Decimal::ZERO);
    }

    #[test]
    fn test_calculate_category_sums_excludes_archived() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Archived", "2025-01-16", "Food", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &vec!["Archived".to_string()], &[]);

        assert_eq!(sums.len(), 1);
        let food = &sums[0];
        assert_eq!(food.spending, dec!(50));
    }

    #[test]
    fn test_calculate_category_sums_filters_by_month() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-02-15", "Food", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 1);
        assert_eq!(sums[0].spending, dec!(50));
    }

    #[test]
    fn test_calculate_category_sums_sorting() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-100)),
            create_test_transaction("Checking", "2025-01-16", "Transport", dec!(-50)),
            create_test_transaction("Checking", "2025-01-17", "Entertainment", dec!(-200)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums[0].category, "Entertainment");
        assert_eq!(sums[1].category, "Food");
        assert_eq!(sums[2].category, "Transport");
    }

    #[test]
    fn test_budget_view_initialization() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-02-15", "Food", dec!(-30)),
        ];

        let budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![]);

        assert_eq!(budget.months, vec!["2025-02", "2025-01"]);
        assert_eq!(budget.selected_month_idx, 0);
        assert_eq!(budget.selected_month(), "2025-02");
        assert_eq!(budget.items.len(), 1);
    }

    #[test]
    fn test_budget_view_month_navigation() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-02-15", "Food", dec!(-30)),
            create_test_transaction("Checking", "2025-03-15", "Food", dec!(-20)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![]);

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
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-01-16", "Transport", dec!(-30)),
            create_test_transaction("Checking", "2025-01-17", "Entertainment", dec!(-20)),
        ];

        let mut budget = BudgetView::new(&transactions, &[], vec![], HashMap::new(), vec![]);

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
        let budget = BudgetView::new(&[], &[], vec![], HashMap::new(), vec![]);

        assert_eq!(budget.months.len(), 0);
        assert_eq!(budget.selected_month(), "");
        assert_eq!(budget.items.len(), 0);
        assert_eq!(budget.table_state.selected(), None);
    }

    #[test]
    fn test_calculate_category_sums_shows_all_categories() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-50)),
            create_test_transaction("Checking", "2025-02-15", "Transport", dec!(-30)),
        ];

        let sums = calculate_category_sums(&transactions, "2025-01", &[], &[]);

        assert_eq!(sums.len(), 2);
        let food = sums.iter().find(|s| s.category == "Food").unwrap();
        assert_eq!(food.spending, dec!(50));
        let transport = sums.iter().find(|s| s.category == "Transport").unwrap();
        assert_eq!(transport.spending, Decimal::ZERO);
        assert_eq!(transport.income, Decimal::ZERO);
    }

    #[test]
    fn test_calculate_category_sums_respects_custom_order() {
        let transactions = vec![
            create_test_transaction("Checking", "2025-01-15", "Food", dec!(-100)),
            create_test_transaction("Checking", "2025-01-16", "Transport", dec!(-50)),
            create_test_transaction("Checking", "2025-01-17", "Entertainment", dec!(-200)),
        ];

        let order = vec!["Transport".to_string(), "Food".to_string()];
        let sums = calculate_category_sums(&transactions, "2025-01", &[], &order);

        assert_eq!(sums[0].category, "Transport");
        assert_eq!(sums[1].category, "Food");
        assert_eq!(sums[2].category, "Entertainment");
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_category_net_calculation() {
        let sum = CategorySum {
            category: "Food".into(),
            income: Decimal::ZERO,
            spending: dec!(150),
            allowance: Some(dec!(200)),
        };

        assert_eq!(sum.net(), dec!(-150));
    }

    #[test]
    fn test_category_net_with_income() {
        let sum = CategorySum {
            category: "Salary".into(),
            income: dec!(1000),
            spending: Decimal::ZERO,
            allowance: None,
        };

        assert_eq!(sum.net(), dec!(1000));
    }

    #[test]
    fn test_category_remaining_budget() {
        let sum = CategorySum {
            category: "Food".into(),
            income: Decimal::ZERO,
            spending: dec!(150),
            allowance: Some(dec!(200)),
        };

        assert_eq!(sum.remaining(), Some(dec!(50)));
    }

    #[test]
    fn test_category_remaining_over_budget() {
        let sum = CategorySum {
            category: "Food".into(),
            income: Decimal::ZERO,
            spending: dec!(250),
            allowance: Some(dec!(200)),
        };

        assert_eq!(sum.remaining(), Some(dec!(-50)));
    }

    #[test]
    fn test_category_remaining_no_allowance() {
        let sum = CategorySum {
            category: "Food".into(),
            income: Decimal::ZERO,
            spending: dec!(100),
            allowance: None,
        };

        assert_eq!(sum.remaining(), None);
    }

    #[test]
    fn test_empty_category_displays_uncategorized() {
        let sum = CategorySum {
            category: "".into(),
            income: Decimal::ZERO,
            spending: dec!(100),
            allowance: None,
        };

        assert_eq!(sum.display_name(), "Uncategorized");
    }

    #[test]
    fn test_named_category_displays_name() {
        let sum = CategorySum {
            category: "Food".into(),
            income: Decimal::ZERO,
            spending: dec!(100),
            allowance: None,
        };

        assert_eq!(sum.display_name(), "Food");
    }

    #[test]
    fn test_category_zero_activity() {
        let sum = CategorySum {
            category: "Unused".into(),
            income: Decimal::ZERO,
            spending: Decimal::ZERO,
            allowance: Some(dec!(100)),
        };

        assert_eq!(sum.net(), Decimal::ZERO);
        assert_eq!(sum.remaining(), Some(dec!(100)));
    }
}
