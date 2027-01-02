//! In which unit the times of the lines are. The address says it, and the database goes by that. So do we: a script that sends
//! seconds and calls them billionths puts its numbers into 1970, and that has to be seen.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Billionths,
    Millionths,
    Thousandths,
    Seconds,
    Minutes,
    Hours,
}
/// The words for it are a part of the names of our copies.
const WORDS: [(Unit, &str); 6] = [(Unit::Billionths, "ns"), (Unit::Millionths, "us"), (Unit::Thousandths, "ms"), (Unit::Seconds, "s"), (Unit::Minutes, "m"), (Unit::Hours, "h")];
impl Unit {
    pub fn word(self) -> &'static str {
        WORDS.iter().find(|(unit, _)| *unit == self).map_or("", |(_, word)| word)
    }
    pub fn from_word(word: &str) -> Option<Self> {
        WORDS.iter().find(|(_, known)| *known == word).map(|(unit, _)| *unit)
    }
    /// `target`: the address in a request. Without a word about it, it is billionths. Nothing: a word that we do not know, or the third
    /// way of InfluxDB, which goes by the length of the number. So do we then.
    pub fn of(target: &str) -> Option<Self> {
        let (path, asks) = target.split_once('?').unwrap_or((target, ""));
        match asks.split('&').find_map(|pair| pair.strip_prefix("precision=")) {
            None if path.ends_with("/write_lp") => None,
            None | Some("" | "n" | "nanosecond") => Some(Self::Billionths),
            Some("u" | "\u{b5}" | "%C2%B5" | "%c2%b5" | "microsecond") => Some(Self::Millionths),
            Some("millisecond") => Some(Self::Thousandths),
            Some("second") => Some(Self::Seconds),
            Some(word) => Self::from_word(word),
        }
    }
    /// The same moment in thousandths of a second.
    pub fn thousandths(self, time: i64) -> Option<i64> {
        match self {
            Self::Billionths => Some(time.div_euclid(1_000_000)),
            Self::Millionths => Some(time.div_euclid(1000)),
            Self::Thousandths => Some(time),
            Self::Seconds => time.checked_mul(1000),
            Self::Minutes => time.checked_mul(60_000),
            Self::Hours => time.checked_mul(3_600_000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_the_database_reads_it() {
        let moment = |target: &str, time| Unit::of(target).and_then(|unit| unit.thousandths(time));
        assert_eq!(moment("/write?db=x&precision=s", 1_798_621_200), Some(1_798_621_200_000));
        assert_eq!(moment("/write?precision=ms&db=x", 1_798_621_200_123), Some(1_798_621_200_123));
        assert_eq!([moment("/write?precision=u", 5_999), moment("/api/v2/write?precision=us", 5_999)], [Some(5); 2]);
        assert_eq!([moment("/write?precision=m", 2), moment("/write?precision=h", 2)], [Some(120_000), Some(7_200_000)]);
        // Nobody said it, so the database takes billionths. Seconds are in 1970 then.
        assert_eq!([moment("/api/v2/write?org=o", 1_798_621_200), moment("/write", 1_798_621_200), moment("/write?precision=n", 1_798_621_200)], [Some(1798); 3]);
        assert_eq!([moment("/write?precision=parsec", 1), moment("/write?precision=h", i64::MAX)], [None; 2]);
        assert_eq!(moment("/write?precision=ns", -1), Some(-1));
        let third = |word: &str| Unit::of(&format!("/api/v3/write_lp?db=x{word}"));
        assert_eq!(["&precision=second", "&precision=millisecond", "&precision=microsecond", "&precision=nanosecond"].map(third), [Some(Unit::Seconds), Some(Unit::Thousandths), Some(Unit::Millionths), Some(Unit::Billionths)]);
        assert_eq!([third(""), third("&precision=auto")], [None; 2]);
    }
}
