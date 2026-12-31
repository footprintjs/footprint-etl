//! From a text to a whole number, without any detour that rounds.

/// `1.25` with two decimals is 125. What has more decimals is rounded, and half a step goes away
/// from zero. The endings `i` and `u` of InfluxDB are allowed, and yes and no are 1 and 0.
/// Everything else is no number: an empty text, a text in quotes, "not a number", or one that is too large.
pub fn number(text: &str, decimals: u32) -> Option<i64> {
    match text {
        "t" | "T" | "true" | "True" | "TRUE" => return number("1", decimals),
        "f" | "F" | "false" | "False" | "FALSE" => return Some(0),
        _ => (),
    }
    let whole = text.strip_suffix(['i', 'u']);
    let text = whole.unwrap_or(text);
    let (minus, text) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let (front, power) = match text.split_once(['e', 'E']) {
        Some((front, power)) => (front, power.parse::<i32>().ok()?),
        None => (text, 0),
    };
    let (before, after) = front.split_once('.').unwrap_or((front, ""));
    if before.len() + after.len() == 0 || whole.is_some() && text.len() != before.len() {
        return None;
    }
    // All digits in a row. The first `keep` of them are the number.
    let mut digits = Vec::with_capacity(before.len() + after.len());
    for sign in before.bytes().chain(after.bytes()) {
        digits.push(sign.is_ascii_digit().then(|| i128::from(sign - b'0'))?);
    }
    let Some(first) = digits.iter().position(|d| *d != 0) else { return Some(0) };
    let digits = &digits[first..];
    let keep = i64::try_from(before.len()).ok()? - i64::try_from(first).ok()? + i64::from(power) + i64::from(decimals);
    if keep > 19 {
        return None;
    }
    let digit = |n: i64| usize::try_from(n).ok().and_then(|n| digits.get(n)).copied().unwrap_or(0);
    let mut number = (0..keep).fold(0i128, |number, n| number * 10 + digit(n));
    if keep >= 0 && digit(keep) >= 5 {
        number += 1;
    }
    i64::try_from(if minus { -number } else { number }).ok()
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn exact_also_when_it_is_large() {
        assert_eq!(number("9223372036854775807i", 0), Some(i64::MAX));
        assert_eq!(number("-9223372036854775808", 0), Some(i64::MIN));
        assert_eq!(number("9223372036854775808", 0), None);
        assert_eq!(number("9007199254740993", 0), Some(9_007_199_254_740_993));
        assert_eq!(number("90071992547409.93", 2), Some(9_007_199_254_740_993));
        assert_eq!(number("1.5e3", 0), Some(1500));
        assert_eq!(number("1e19", 0), None);
        assert_eq!(number("0e999999999", 0), Some(0));
        assert_eq!(number("1e-999999999", 0), Some(0));
        assert_eq!(number("0.00000000000000000000000000000000000000000000001", 47), Some(1));
    }

    #[test]
    fn half_a_step_goes_away_from_zero() {
        for (text, decimals, right) in [("41.25", 1, 413), ("-41.25", 1, -413), ("0.5", 0, 1), ("0.05", 0, 0), ("0.4999", 0, 0), ("-0.5", 0, -1), ("1.005", 2, 101), ("7", 2, 700), (".5", 1, 5), ("5.", 0, 5), ("+3", 0, 3)] {
            assert_eq!(number(text, decimals), Some(right), "{text}");
        }
    }

    #[test]
    fn yes_and_no_are_numbers_and_an_empty_text_is_none() {
        assert_eq!((number("true", 2), number("F", 0)), (Some(100), Some(0)));
        for text in ["", "-", "i", ".", "e5", "1e", "\"5\"", "NaN", "inf", "-inf", "0x10", "1,5", "1 ", "1.5i", "1e2i", "--1", "1_000", "٣"] {
            assert_eq!(number(text, 0), None, "{text:?}");
        }
    }
}
