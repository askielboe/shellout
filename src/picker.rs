use ratatui::widgets::ListState;

fn fuzzy_match(query: &str, target: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    let mut query_chars = query_lower.chars().peekable();
    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
        }
    }
    query_chars.peek().is_none()
}

fn fuzzy_score(query: &str, target: &str) -> i32 {
    if query.is_empty() {
        return 0;
    }
    let query_lower = query.to_lowercase();
    let target_lower = target.to_lowercase();

    if target_lower.starts_with(&query_lower) {
        return 1000 - target.len() as i32;
    }
    if target_lower.contains(&query_lower) {
        return 500 - target.len() as i32;
    }

    let mut score = 0;
    let mut query_chars = query_lower.chars().peekable();
    let mut prev_matched = false;

    for c in target_lower.chars() {
        if query_chars.peek() == Some(&c) {
            query_chars.next();
            score += if prev_matched { 20 } else { 10 };
            prev_matched = true;
        } else {
            prev_matched = false;
        }
    }

    score - target.len() as i32
}

#[derive(Default)]
pub struct CategoryPicker {
    pub input: String,
    all_categories: Vec<String>,
    pub filtered: Vec<String>,
    pub list_state: ListState,
}

impl CategoryPicker {
    pub fn new(categories: Vec<String>) -> Self {
        let filtered = categories.clone();
        let mut picker = Self {
            input: String::new(),
            all_categories: categories,
            filtered,
            list_state: ListState::default(),
        };
        if !picker.filtered.is_empty() {
            picker.list_state.select(Some(0));
        }
        picker
    }

    pub fn update_filter(&mut self) {
        let mut matches: Vec<_> = self.all_categories
            .iter()
            .filter(|cat| fuzzy_match(&self.input, cat))
            .map(|cat| (cat.clone(), fuzzy_score(&self.input, cat)))
            .collect();

        matches.sort_by(|a, b| b.1.cmp(&a.1));
        self.filtered = matches.into_iter().map(|(cat, _)| cat).collect();

        if self.filtered.is_empty() {
            self.list_state.select(None);
        } else {
            self.list_state.select(Some(0));
        }
    }

    pub fn next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(self.filtered.len() - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn previous(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn selected(&self) -> Option<&str> {
        self.list_state.selected()
            .and_then(|i| self.filtered.get(i))
            .map(|s| s.as_str())
    }

    pub fn input_or_selected(&self) -> &str {
        if !self.input.is_empty() && (self.filtered.is_empty() || self.list_state.selected().is_none()) {
            &self.input
        } else {
            self.selected().unwrap_or(&self.input)
        }
    }
}
