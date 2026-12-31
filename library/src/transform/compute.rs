//! The ready transform: a new number out of others of the same line, each times a factor.
use crate::ask::{Field, Line};

/// All formulas read the line as it was before.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Compute(pub Vec<Formula>);
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Formula {
    /// The place of the number that comes out, and with how many decimals.
    pub into: (usize, u32),
    /// The place of each number that goes in, its decimals, and its factor.
    pub from: Vec<(usize, u32, Factor)>,
}
/// `digits` times ten to the power of `power`, so 0.001 is exact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Factor {
    digits: i64,
    power: i32,
}
impl Factor {
    /// `-1`, `0.001` or `1e-9`. Up to 18 digits, and 18 places away from the point.
    pub fn read(text: &str) -> Option<Self> {
        let (front, power) = match text.split_once(['e', 'E']) {
            Some((front, power)) => (front, power.parse::<i32>().ok().filter(|p| p.abs() <= 100)?),
            None => (text, 0),
        };
        let (minus, front) = front.strip_prefix('-').map_or((1, front), |rest| (-1, rest));
        let (before, after) = front.split_once('.').unwrap_or((front, ""));
        let all = format!("{before}{after}");
        if all.is_empty() || !all.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = all.trim_start_matches('0').trim_end_matches('0');
        let power = power - i32::try_from(after.len()).ok()? + i32::try_from(all.len() - all.trim_end_matches('0').len()).ok()?;
        if digits.is_empty() {
            return Some(Self { digits: 0, power: 0 });
        }
        (digits.len() <= 18 && power.abs() <= 18).then_some(Self { digits: minus * digits.parse::<i64>().ok()?, power })
    }
}

impl Compute {
    pub(super) fn apply(&self, mut lines: Vec<Line>) -> Vec<Line> {
        for line in &mut lines {
            let made: Vec<Field> = self.0.iter().map(|formula| formula.number(&line.values)).collect();
            for (formula, field) in self.0.iter().zip(made) {
                line.values[formula.into.0] = field;
            }
        }
        lines
    }
}
impl Formula {
    /// The reason of the first number that is not there is the reason for the new one, too.
    fn number(&self, values: &[Field]) -> Field {
        let mut terms = Vec::with_capacity(self.from.len());
        for (place, decimals, factor) in &self.from {
            match values[*place] {
                Field::Number(n) => terms.push((i128::from(n) * i128::from(factor.digits), factor.power + self.into.1 as i32 - *decimals as i32)),
                nothing => return nothing,
            }
        }
        // It came, but there is no place for what comes out.
        sum(&terms).map_or(Field::NotMade, Field::Number)
    }
}
/// Each number times its power of ten, all added up, and only then rounded. Half a step goes away from zero.
fn sum(terms: &[(i128, i32)]) -> Option<i64> {
    // The parts behind the point are added up on their own. Together with the others they would need too many digits.
    let behind = terms.iter().map(|(_, power)| -power).max().unwrap_or(0).max(0);
    let one = ten(behind)?;
    let (mut whole, mut part) = (0i128, 0i128);
    for (n, power) in terms.iter().filter(|(n, _)| *n != 0) {
        if *power >= 0 {
            whole = whole.checked_add(n.checked_mul(ten(*power)?)?)?;
        } else {
            let own = ten(-power)?;
            whole = whole.checked_add(n / own)?;
            part += n % own * ten(behind + power)?;
        }
    }
    (whole, part) = (whole.checked_add(part / one)?, part % one);
    // Both have to have the same sign, or "half a step away from zero" goes the wrong way.
    if whole.signum() * part.signum() < 0 {
        (whole, part) = (whole - whole.signum(), part - part.signum() * one);
    }
    let more = if part.abs() * 2 >= one { part.signum() } else { 0 };
    i64::try_from(whole + more).ok()
}
fn ten(power: i32) -> Option<i128> {
    10i128.checked_pow(u32::try_from(power).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::Stamp;
    use Field::{NoNumber, NotMade, NotThere, Number as N};

    fn formula(into: u32, from: &[(u32, &str)]) -> Formula {
        Formula { into: (from.len(), into), from: from.iter().enumerate().map(|(n, (decimals, factor))| (n, *decimals, Factor::read(factor).unwrap())).collect() }
    }

    #[test]
    fn a_new_number_out_of_others_is_exact() {
        let used = formula(0, &[(0, "1"), (0, "-1")]);
        assert_eq!(used.number(&[N(1000), N(188)]), N(812));
        assert_eq!(used.number(&[N(i64::MAX), N(i64::MAX - 1)]), N(1), "also where a computer number would have rounded");
        assert_eq!(formula(0, &[(1, "1"), (1, "1")]).number(&[N(6), N(6)]), N(1), "0.6 and 0.6 are more than one");
        // Bytes to GB with two decimals. Half a step goes away from zero.
        let gb = formula(2, &[(0, "1e-9")]);
        assert_eq!(gb.number(&[N(56_125_000_000)]), N(5613));
        assert_eq!(gb.number(&[N(-56_125_000_000)]), N(-5613));
        assert_eq!(gb.number(&[N(56_124_999_999)]), N(5612));
        // It is rounded once, at the end: 0.4 and 0.4 are 1 and not 0.
        assert_eq!(formula(0, &[(1, "1"), (1, "1")]).number(&[N(4), N(4)]), N(1));
        assert_eq!(formula(3, &[(0, "2.5")]).number(&[N(3)]), N(7500));
        assert_eq!(formula(0, &[(0, "1"), (0, "-1e-9"), (9, "1e-18")]).number(&[N(i64::MAX), N(1), N(7)]), N(i64::MAX), "very large and very small ones together");
        assert_eq!(formula(0, &[(0, "1"), (1, "-1")]).number(&[N(3), N(4)]), N(3));
        assert_eq!(formula(0, &[(0, "1"), (1, "-1")]).number(&[N(3), N(5)]), N(3));
        assert_eq!(formula(0, &[(0, "1"), (1, "-1")]).number(&[N(3), N(6)]), N(2));
        assert_eq!(formula(0, &[(0, "-1"), (1, "1")]).number(&[N(3), N(5)]), N(-3));
        assert_eq!(formula(0, &[(0, "0"), (9, "1000000")]).number(&[N(i64::MAX), N(5)]), N(0));
    }
    #[test]
    fn without_all_that_it_needs_there_is_no_number_and_the_reason_stays_the_same() {
        let used = formula(0, &[(0, "1"), (0, "-1")]);
        assert_eq!(used.number(&[NotThere, N(1)]), NotThere);
        assert_eq!(used.number(&[N(1), NoNumber]), NoNumber);
        assert_eq!(used.number(&[NoNumber, NotThere]), NoNumber, "the first one that is missing");
        assert_eq!(used.number(&[NotMade, NotThere]), NotMade);
        // Too large for any number of ours.
        assert_eq!(used.number(&[N(i64::MAX), N(-1)]), NotMade);
        assert_eq!(formula(9, &[(0, "1e18")]).number(&[N(i64::MAX)]), NotMade);
    }
    #[test]
    fn all_formulas_read_the_line_as_it_was_before() {
        let one = |n| (n, 0, Factor::read("1").unwrap());
        let swap = Compute(vec![Formula { into: (0, 0), from: vec![one(1)] }, Formula { into: (1, 0), from: vec![one(0)] }]);
        let line = Line { thing: "a".into(), series: None, time: Stamp::At(5), why: None, values: vec![N(1), N(2)] };
        assert_eq!(swap.apply(vec![line.clone()]), vec![Line { values: vec![N(2), N(1)], ..line }]);
    }
    #[test]
    fn a_factor_is_a_plain_number() {
        let read = |text| Factor::read(text).map(|f| (f.digits, f.power));
        assert_eq!([read("1"), read("-1"), read("0.001"), read("1e-9"), read("250"), read("-0.050"), read("0.0"), read("1.5E3")],
            [Some((1, 0)), Some((-1, 0)), Some((1, -3)), Some((1, -9)), Some((25, 1)), Some((-5, -2)), Some((0, 0)), Some((15, 2))]);
        for wrong in ["", "-", ".", "x", "1,5", "+1", "--1", "1e", "1e19", "1e-19", "1234567890123456789", "nan", "1e999999999999"] {
            assert_eq!(read(wrong), None, "{wrong:?}");
        }
    }
}
