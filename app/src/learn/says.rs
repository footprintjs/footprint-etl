//! What is said in more than one place.
use footprint_etl::database::Patience;

pub const COME_AND_GO: &str = "\"things\": {\"come_and_go\": {}}";
/// So many are named, and of the others only how many there are.
const NAMED: usize = 3;

pub fn some(names: &[String]) -> String {
    let first = names.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
    if names.len() > NAMED { format!("{first} and {} more", names.len() - NAMED) } else { first }
}
pub fn stopped(name: &str, left: &[String], all: usize) -> String {
    format!("{name:?}: {} of its {all} things {} stopped coming ({})", left.len(), if left.len() == 1 { "has" } else { "have" }, some(left))
}
/// As it stands in the settings. Never less than what is needed.
pub fn seconds(ms: i64) -> i64 {
    (ms + 999) / 1000
}
/// Why these lines get more time than the script, and how much. `keep`: so long the copies stay, and nobody can look for longer than that.
pub fn patience(name: &str, needs: Patience, keep: i64) -> String {
    let (oldest, keep) = (seconds(needs.oldest), (needs.oldest > keep).then_some(", and \"keep_s\" in \"pass\" has to be at least as long"));
    let why = if needs.is_guess {
        "it came only once in all the time of which there are copies. So nobody knows how often it comes, and this is a guess"
    } else {
        "its numbers get older than those of a script with this timer, because they come less often, or are old already when they come"
    };
    format!("{name:?}: {why}. They are too old after {}: \"oldest_s\": {oldest}{}", time(needs.oldest), keep.unwrap_or_default())
}
fn time(ms: i64) -> String {
    if ms < 120_000 { format!("{} seconds", seconds(ms)) } else { format!("{} minutes", (ms + 30_000) / 60_000) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_is_cut_and_a_time_can_be_read() {
        let names = |n: usize| (0..n).map(|n| format!("n{n}")).collect::<Vec<_>>();
        assert_eq!([some(&names(1)), some(&names(3)), some(&names(5))], ["n0", "n0, n1, n2", "n0, n1, n2 and 2 more"]);
        assert_eq!(stopped("d", &names(1), 4), "\"d\": 1 of its 4 things has stopped coming (n0)");
        assert_eq!([time(1), time(119_001), time(120_000), time(3_960_000)], ["1 seconds", "120 seconds", "2 minutes", "66 minutes"]);
        let said = |oldest, keep, is_guess| patience("d", Patience { oldest, is_guess }, keep);
        assert!(said(3_960_000, 3_600_000, false).ends_with("too old after 66 minutes: \"oldest_s\": 3960, and \"keep_s\" in \"pass\" has to be at least as long"));
        assert!(said(3_600_000, 3_600_000, true).contains("only once") && said(3_600_000, 3_600_000, true).ends_with("\"oldest_s\": 3600"));
    }
}
