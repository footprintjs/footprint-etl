//! What is said in more than one place.
use footprint_etl::database::{Because, Changing, Lacks, Patience, Text};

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
/// Somebody would have heard of these in the time of which there are copies. `enough`: so long a wait, and nobody would have.
pub fn got_older(name: &str, who: &[String], all: usize, oldest: i64, enough: i64) -> String {
    let (many, last) = (who.len(), seconds(enough));
    format!("{name:?}: the numbers of {many} of its {all} things got older than {}, and then new ones came ({}). Somebody hears of that each time. If it is usual, write \"oldest_s\": {last}", time(oldest), some(who))
}
/// The same for single numbers.
pub fn not_each_time(name: &str, lacks: &[Lacks]) -> String {
    let those: Vec<String> = lacks.iter().map(|one| format!("{} of {} {} of {} times", one.number, one.who, one.came, one.of)).collect();
    format!("{name:?}: whoever has had a number is missed when it is not there, or much older than the rest. That was so for {}. If it is usual, give the number a source of its own, with {COME_AND_GO}", some(&those))
}
/// What is left out, for everybody to see.
pub fn texts(name: &str, texts: &[&Text]) -> String {
    let what = |text: &&Text| if text.numbers == 0 { text.name.clone() } else { format!("{} (a number {} of {} times)", text.name, text.numbers, text.of) };
    format!("{name:?}: no numbers that can be saved, so they are left out: {}", texts.iter().map(what).collect::<Vec<_>>().join(", "))
}
pub fn strange(name: &str, who: &[String]) -> String {
    let short: Vec<String> = who.iter().map(|one| if one.chars().count() > 40 { format!("{}…", one.chars().take(40).collect::<String>()) } else { one.clone() }).collect();
    format!("{name:?}: {} of its things {} a name that cannot be used ({}), so nobody looks at them. A name has at most 200 letters, no signs that nobody can see, and \" / \" stands only between two labels", who.len(), if who.len() == 1 { "has" } else { "have" }, some(&short))
}
pub fn version(name: &str, one: &Changing) -> String {
    let labels = one.labels.join(" and ");
    format!("{name:?}: {labels} is taken for the number of a version, because a new one came, and the old one did not come back. So it is no part of the name. That makes {} things, and with it there would be {}. If it does say whom a line is about, add it to \"thing_from\"", one.without, one.with)
}
/// Nobody but the reader can know this. Where nobody is expected, nobody hears of it either.
pub fn perhaps(name: &str, one: &Changing, is_expected: bool) -> String {
    let so = if is_expected { ", so somebody hears of it when one of them stays away" } else { "" };
    let (labels, instead) = (one.labels.join(" and "), one.thing_from.iter().map(|label| format!("{label:?}")).collect::<Vec<_>>().join(", "));
    format!("{name:?}: lines that differ only in {labels} never came together. They are taken for different things{so}. If {labels} does not say whom a line is about, but how it is, write \"thing_from\": [{instead}]. That makes {} things, and now there are {}", one.without, one.with)
}
pub fn only_some(name: &str, labels: &[String]) -> String {
    format!("{name:?}: only some of its lines have {}, so that is no part of the name. Lines that differ only in that are one thing, and it can be that nobody hears of it when one of them stays away", some(labels))
}
/// Why these lines get more time than the script, and how much. `keep`: so long the copies stay, and nobody can look for longer than that.
pub fn patience(name: &str, needs: Patience, keep: i64) -> String {
    let (oldest, keep) = (seconds(needs.oldest), (needs.keep > keep).then(|| format!(", and \"keep_s\" in \"pass\" has to be at least {}", seconds(needs.keep))));
    let why = match needs.because {
        Because::Seen => "its numbers get older than those of a script with this timer, because they come less often, or are old already when they come",
        Because::CameOnce => "it came only once in all the time of which there are copies. So nobody knows how often it comes, and this is a guess",
        Because::StoodStill => "the time in its lines has not changed so far. So nobody knows how old it gets before there is a new one, and this is a guess. Write how long that takes, and a little more",
        Because::LongAgo => {
            return format!("{name:?}: the time in its lines is {} old. Such a number does not count, and somebody hears of that. If it has to count, write a longer \"oldest_s\"", time(needs.oldest));
        }
    };
    format!("{name:?}: {why}. They are too old after {}: \"oldest_s\": {oldest}{}", time(needs.oldest), keep.unwrap_or_default())
}
fn time(ms: i64) -> String {
    match ms {
        ..120_000 => format!("{} seconds", seconds(ms)),
        ..7_200_000 => format!("{} minutes", (ms + 30_000) / 60_000),
        ..172_800_000 => format!("{} hours", (ms + 1_800_000) / 3_600_000),
        _ => format!("{} days", (ms + 43_200_000) / 86_400_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_out_is_shown() {
        let text = |name: &str, numbers| Text { name: name.into(), numbers, of: 9 };
        assert!(texts("d", &[&text("a", 0), &text("b", 4)]).ends_with(": a, b (a number 4 of 9 times)"));
        let all = strange("d", &["x".repeat(41), "y".repeat(40)]);
        assert!(all.contains("2 of its things have") && all.contains(&format!("({}…, {})", "x".repeat(40), "y".repeat(40))), "{all}");
        assert!(strange("d", &["a".into()]).contains("1 of its things has"));
    }
    #[test]
    fn a_long_list_is_cut_and_a_time_can_be_read() {
        let names = |n: usize| (0..n).map(|n| format!("n{n}")).collect::<Vec<_>>();
        assert_eq!([some(&names(1)), some(&names(3)), some(&names(5))], ["n0", "n0, n1, n2", "n0, n1, n2 and 2 more"]);
        assert_eq!(stopped("d", &names(1), 4), "\"d\": 1 of its 4 things has stopped coming (n0)");
        assert_eq!([time(1), time(119_001), time(120_000), time(3_960_000)], ["1 seconds", "120 seconds", "2 minutes", "66 minutes"]);
        assert_eq!([time(7_200_000), time(172_799_999), time(172_800_000)], ["2 hours", "48 hours", "2 days"]);
        let said = |oldest, keep, because| patience("d", Patience { oldest, keep, because }, 3_600_000);
        assert!(said(3_960_000, 3_960_000, Because::Seen).ends_with("too old after 66 minutes: \"oldest_s\": 3960, and \"keep_s\" in \"pass\" has to be at least 3960"));
        assert!(said(3_600_000, 3_600_000, Because::CameOnce).contains("only once") && said(3_600_000, 3_600_000, Because::CameOnce).ends_with("\"oldest_s\": 3600"));
        // It comes every five minutes with the same old time. For that no copy has to stay longer.
        assert!(said(20_000_000, 660_000, Because::StoodStill).contains("has not changed so far") && said(20_000_000, 660_000, Because::StoodStill).ends_with("\"oldest_s\": 20000"));
        assert!(said(864_000_000_000, 660_000, Because::LongAgo).contains("10000 days old") && !said(864_000_000_000, 660_000, Because::LongAgo).contains("\"oldest_s\":"));
    }
}
