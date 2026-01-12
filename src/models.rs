use serde::{Deserialize, Deserializer};

fn deserialize_nullable_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<f64>::deserialize(deserializer).map(|opt| opt.unwrap_or(0.0))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct JsonTransaction {
    pub id: Option<String>,
    pub account_name: Option<String>,
    pub date: String,
    pub description: Option<String>,
    pub category_name: Option<String>,
    #[serde(deserialize_with = "deserialize_nullable_f64")]
    pub amount: f64,
    #[serde(deserialize_with = "deserialize_nullable_f64")]
    pub balance: f64,
    pub currency: Option<String>,
}

pub struct Transaction {
    pub id: String,
    pub account_name: String,
    pub date: String,
    pub description: String,
    pub category_name: String,
    pub user_category: Option<String>,
    pub amount: f64,
    pub balance: f64,
    pub currency: String,
}

pub struct Account {
    pub name: String,
    pub balance: f64,
    pub currency: String,
}

impl Transaction {
    pub fn display_category(&self) -> &str {
        self.user_category.as_deref().unwrap_or(&self.category_name)
    }
}

impl JsonTransaction {
    pub fn into_transaction(self) -> Transaction {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let id = self.id.unwrap_or_else(|| {
            let mut hasher = DefaultHasher::new();
            self.date.hash(&mut hasher);
            self.amount.to_bits().hash(&mut hasher);
            self.description.as_deref().unwrap_or("").hash(&mut hasher);
            self.account_name.as_deref().unwrap_or("").hash(&mut hasher);
            format!("gen_{:016x}", hasher.finish())
        });

        Transaction {
            id,
            account_name: self.account_name.unwrap_or_default(),
            date: self.date,
            description: self.description.unwrap_or_default(),
            category_name: self.category_name.unwrap_or_default(),
            user_category: None,
            amount: self.amount,
            balance: self.balance,
            currency: self.currency.unwrap_or_else(|| "DKK".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_display_category_prefers_user_category() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-01-01".into(),
            description: "test".into(),
            category_name: "original".into(),
            user_category: Some("custom".into()),
            amount: 100.0,
            balance: 100.0,
            currency: "DKK".into(),
        };
        assert_eq!(transaction.display_category(), "custom");
    }

    #[test]
    fn test_display_category_falls_back_to_category_name() {
        let transaction = Transaction {
            id: "1".into(),
            account_name: "test".into(),
            date: "2025-01-01".into(),
            description: "test".into(),
            category_name: "original".into(),
            user_category: None,
            amount: 100.0,
            balance: 100.0,
            currency: "DKK".into(),
        };
        assert_eq!(transaction.display_category(), "original");
    }

    #[test]
    fn test_json_transaction_conversion_with_id() {
        let json_tx = JsonTransaction {
            id: Some("custom_id".into()),
            account_name: Some("Checking".into()),
            date: "2025-01-01T00:00:00".into(),
            description: Some("Coffee".into()),
            category_name: Some("Food".into()),
            amount: -5.0,
            balance: 100.0,
            currency: Some("USD".into()),
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.id, "custom_id");
        assert_eq!(tx.account_name, "Checking");
        assert_eq!(tx.description, "Coffee");
        assert_eq!(tx.currency, "USD");
    }

    #[test]
    fn test_json_transaction_generates_id_when_missing() {
        let json_tx = JsonTransaction {
            id: None,
            account_name: Some("Checking".into()),
            date: "2025-01-01".into(),
            description: Some("Coffee".into()),
            category_name: Some("Food".into()),
            amount: -5.0,
            balance: 100.0,
            currency: Some("USD".into()),
        };

        let tx = json_tx.into_transaction();
        assert!(tx.id.starts_with("gen_"));
        assert_eq!(tx.id.len(), 20);
    }

    #[test]
    fn test_json_transaction_defaults_currency_to_dkk() {
        let json_tx = JsonTransaction {
            id: Some("1".into()),
            account_name: Some("test".into()),
            date: "2025-01-01".into(),
            description: Some("test".into()),
            category_name: Some("test".into()),
            amount: 0.0,
            balance: 0.0,
            currency: None,
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.currency, "DKK");
    }

    #[test]
    fn test_json_transaction_handles_missing_fields() {
        let json_tx = JsonTransaction {
            id: None,
            account_name: None,
            date: "2025-01-01".into(),
            description: None,
            category_name: None,
            amount: 0.0,
            balance: 0.0,
            currency: None,
        };

        let tx = json_tx.into_transaction();
        assert_eq!(tx.account_name, "");
        assert_eq!(tx.description, "");
        assert_eq!(tx.category_name, "");
        assert_eq!(tx.currency, "DKK");
    }
}
