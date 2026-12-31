//! Whole numbers out, as they are read by people: 412 with one decimal is 41.2.
use serde_json::Value;

pub fn minutes(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Exact, also for large ones. A number that other programs would round is given as a text.
pub fn plain_number(number: i128, decimals: u32) -> Value {
    let one = 10i128.pow(decimals);
    let (whole, part) = (number.unsigned_abs() / one.unsigned_abs(), number.unsigned_abs() % one.unsigned_abs());
    let sign = if number < 0 { "-" } else { "" };
    let mut text = format!("{sign}{whole}");
    if part > 0 {
        text = format!("{text}.{part:0width$}", width = decimals as usize).trim_end_matches('0').into();
    }
    let digits = text.trim_start_matches(['-', '0', '.']).chars().filter(char::is_ascii_digit).count();
    let exact = if part > 0 { digits <= 15 } else { i64::try_from(number / one).is_ok() };
    if exact && let Ok(value) = serde_json::from_str(&text) { value } else { Value::String(text) }
}

/// Number times seconds, divided by the seconds. Three decimals, or as many as the number has.
/// Half a step goes away from zero.
pub fn mean(total: i128, seconds: i64, decimals: u32) -> Value {
    if seconds == 0 {
        return Value::Null;
    }
    let places = decimals.max(3);
    let (large, by) = (total * 10i128.pow(places - decimals) * 2, i128::from(seconds));
    plain_number((large + by * large.signum()) / (by * 2), places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_as_people_read_them() {
        assert_eq!(plain_number(412, 1), json!(41.2));
        assert_eq!(plain_number(-5, 2), json!(-0.05));
        assert_eq!(plain_number(410, 1), json!(41));
        assert_eq!(plain_number(0, 3), json!(0));
        assert_eq!(plain_number(i64::MAX.into(), 0), json!(i64::MAX));
        assert_eq!(plain_number(i64::MAX.into(), 2), json!("92233720368547758.07"));
        assert_eq!(plain_number(i128::from(i64::MAX) + 1, 0), json!("9223372036854775808"));
        assert_eq!((minutes(0), minutes(59), minutes(3600)), ("0:00".into(), "0:59".into(), "60:00".into()));
    }

    #[test]
    fn a_mean_is_exact_and_rounds_away_from_zero() {
        assert_eq!(mean(10, 4, 0), json!(2.5));
        assert_eq!(mean(1, 2000, 0), json!(0.001));
        assert_eq!(mean(-1, 2000, 0), json!(-0.001));
        assert_eq!(mean(1, 2001, 0), json!(0));
        assert_eq!(mean(412 * 60, 60, 1), json!(41.2));
        assert_eq!(mean(0, 0, 1), Value::Null);
        assert_eq!(mean(i128::from(i64::MAX) * 4_000_000_000, 4_000_000_000, 0), json!(i64::MAX));
    }
}
