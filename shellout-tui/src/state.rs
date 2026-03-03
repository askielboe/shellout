use crate::models::Transaction;

pub struct AppState {
    pub all_transactions: Vec<Transaction>,
    pub filtered_indices: Vec<usize>,
}

impl AppState {
    pub fn new(transactions: Vec<Transaction>) -> Self {
        let len = transactions.len();
        Self {
            all_transactions: transactions,
            filtered_indices: (0..len).collect(),
        }
    }

    pub fn visible_transactions(&self) -> impl Iterator<Item = &Transaction> {
        self.filtered_indices
            .iter()
            .map(|&i| &self.all_transactions[i])
    }
}
