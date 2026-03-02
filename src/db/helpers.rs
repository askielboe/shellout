use rust_decimal::Decimal;
use rust_decimal::prelude::*;

pub(super) fn decimal_to_db(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_decimal_to_db_positive() {
        assert!((decimal_to_db(dec!(123.45)) - 123.45).abs() < 0.001);
    }

    #[test]
    fn test_decimal_to_db_negative() {
        assert!((decimal_to_db(dec!(-99.99)) - (-99.99)).abs() < 0.001);
    }

    #[test]
    fn test_decimal_to_db_zero() {
        assert_eq!(decimal_to_db(Decimal::ZERO), 0.0);
    }
}
