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
