//! From a time as people write it to a moment.
use super::Wall;
use crate::door::system;

/// `2026-12-30T16:15`, with seconds or without, and with a zone (`Z`, `+01:00`) or without. Without a zone it
/// is meant as the clock on this wall shows it.
pub fn read(text: &str) -> Result<Wall, String> {
    let wrong = || format!("{text:?} is no time. It should look like 2026-12-30T16:15 or 2026-12-30T16:15:00+01:00");
    let (time, zone) = match text.char_indices().skip(11).find(|(_, sign)| matches!(sign, 'Z' | '+' | '-')) {
        Some((at, _)) => (&text[..at], Some(&text[at..])),
        None => (text, None),
    };
    let parts: Vec<&str> = time.split(['-', 'T', ' ', ':']).collect();
    let right = matches!(parts.iter().map(|p| p.len()).collect::<Vec<_>>().as_slice(), [4, 2, 2, 2, 2] | [4, 2, 2, 2, 2, 2]);
    let mut numbers = [0i32; 6];
    for (number, part) in numbers.iter_mut().zip(&parts) {
        *number = Some(part).filter(|p| right && p.bytes().all(|b| b.is_ascii_digit())).and_then(|p| p.parse().ok()).ok_or_else(wrong)?;
    }
    let [year, month, day, hour, minute, second] = numbers;
    if !(1..=12).contains(&month) || !(1..=days(year, month)).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return Err(wrong());
    }
    let Some(zone) = zone else {
        return match system::moments(numbers).as_slice() {
            [one] => Ok(Wall(*one)),
            [] => Err(format!("on this day the clock never showed {text:?}")),
            _ => Err(format!("on this day the clock showed {text:?} twice. So it needs its zone, as in {:?}", format!("{text}+01:00"))),
        };
    };
    let off = if zone == "Z" { 0 } else {
        let (sign, rest) = zone.split_at(1);
        let (hours, minutes) = rest.split_once(':').filter(|(h, m)| h.len() == 2 && m.len() == 2).ok_or_else(wrong)?;
        let (hours, minutes): (i64, i64) = (hours.parse().map_err(|_| wrong())?, minutes.parse().map_err(|_| wrong())?);
        (hours * 3600 + minutes * 60) * if sign == "-" { -1 } else { 1 }
    };
    let seconds = i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    Ok(Wall(days_since_1970(year, month, day) * 86_400 + seconds - off))
}
fn days(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn days_since_1970(year: i32, month: i32, day: i32) -> i64 {
    // A year that begins in March has its extra day at the end.
    let year = i64::from(year) - i64::from(month <= 2);
    let in_year = (153 * ((i64::from(month) + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + in_year - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_with_a_zone_is_exact() {
        for (text, seconds) in [("1970-01-01T00:00Z", 0), ("2026-12-30T09:00:00Z", 1_798_621_200), ("2026-12-30T10:00:00+01:00", 1_798_621_200), ("2026-12-30 01:00:00-08:00", 1_798_621_200), ("2000-02-29T23:59:59Z", 951_868_799), ("1969-12-31T23:59:59Z", -1)] {
            assert_eq!(read(text), Ok(Wall(seconds)), "{text}");
        }
    }

    #[test]
    fn what_we_write_can_be_read_again() {
        for seconds in (0..400).map(|n| 1_798_621_200 + n * 86_461) {
            let text = Wall(seconds).to_string();
            assert_eq!(read(&text), Ok(Wall(seconds)), "{text}");
            // Without its zone it is the same, or this hour was there twice.
            let short = read(&text[..19]);
            assert!(short == Ok(Wall(seconds)) || short.is_err_and(|e| e.contains("twice")), "{text}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for text in ["", "yesterday", "2026-12-30", "2026-13-01T00:00", "2026-02-29T00:00", "2026-12-30T24:00", "2026-12-30T1:00", "2026-12-30T10:00+1", "2026-12-30T10:00:00+0100", "2026-12-30T10:00:0x", "२०२६-12-30T10:00"] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
