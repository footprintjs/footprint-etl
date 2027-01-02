//! The messages in plain words.
use super::{About, Area, BELOW, Message, Open};
use crate::checksum::checksum;
use crate::reasons::Kind;
use crate::time::Wall;

/// So many names stand in one message.
const NAMES: usize = 20;

fn message(id: String, wall: i64, text: String, who: Vec<About>, more: usize) -> Message {
    Message { id, at: Wall(wall).to_string(), text, who, more: more as i64 }
}
/// The same trouble gives the same name, also when somebody hears of it again after the notebook was lost.
fn id(area: Area, what: &str, all: &[&Open]) -> String {
    let mut about: Vec<_> = all.iter().map(|o| (&o.who, o.wall, o.trouble.kind == Kind::OffTheList)).collect();
    about.sort();
    format!("{}_{what}:{:016x}", area.word(), checksum([&*serde_json::to_vec(&about).unwrap_or_default()]))
}
/// These stand between and behind the names in a message.
const SIGNS: [char; 5] = ['/', ';', '(', ')', '"'];
/// All names of one trouble in one line. A name that has one of our signs in it is put in quotes, so nobody takes it for two.
fn name(who: &str) -> String {
    let one = |name: &str| if name.contains(SIGNS) { serde_json::json!(name).to_string() } else { name.to_owned() };
    who.split(BELOW).map(one).collect::<Vec<_>>().join(" / ")
}
pub(crate) fn about(open: &Open) -> About {
    let mut names = open.who.split(BELOW).map(str::to_owned);
    let (source, system, number) = (names.next().unwrap_or_default(), names.next(), names.next());
    About { who: name(&open.who), source, system, number, since: Wall(open.wall).to_string(), kind: open.trouble.kind }
}
/// The first few, and how many more there are.
fn some(all: &[&Open], text: impl Fn(&About) -> String) -> (String, Vec<About>, usize) {
    let some: Vec<_> = all.iter().take(NAMES).map(|o| about(o)).collect();
    let more = all.len() - some.len();
    let mut words = some.iter().map(text).collect::<Vec<_>>().join("; ");
    if more > 0 {
        words = format!("{words}; and {more} more");
    }
    (words, some, more)
}

/// Everybody whose trouble has become long enough at this look, in one message for each area.
pub fn begins(all: &[&Open], area: Area, wall: i64) -> Option<Message> {
    let first = all.first()?;
    let (words, who, more) = some(all, |a| format!("{} ({}, since {})", a.who, a.kind.says(), a.since));
    let (since, says) = (Wall(first.wall), first.trouble.kind.says());
    let text = match area {
        Area::Numbers => format!("No numbers from {words}."),
        Area::Rows => format!("The rows cannot be kept from {words}. Without them there is no number from there."),
        Area::Database => format!("Nothing can be saved since {since}: {says}. We go on looking."),
        Area::Program => format!("Our own program does not work as it should since {since}: {says}."),
    };
    Some(message(id(area, "begins", all), wall, text, about_somebody(who), more))
}

/// Everybody who has numbers again, and everybody whom nobody asks for any more. `still`: who was told about
/// and is still missing.
pub fn over(all: &[&Open], still: &[&Open], area: Area, wall: i64) -> Option<Message> {
    let since = Wall(all.first()?.wall);
    let [again, gone, not_yet] = match area {
        Area::Numbers => ["Numbers again from", "Nobody asks any more for", "Still without numbers:"],
        Area::Rows => ["The rows are kept again from", "Nobody wants rows any more from", "They are still not kept from"],
        Area::Database => ["Everything is saved again. Nothing could be saved", "", ""],
        Area::Program => ["Our own program works again. It did not", "", ""],
    };
    let calm = "Nobody waits any more for";
    let (_, who, more) = some(all, |_| String::new());
    let text = if gone.is_empty() {
        format!("{again} since {since}.")
    } else {
        let names = |is_one: fn(Kind) -> bool, says: fn(&About) -> String| some(&all.iter().copied().filter(|o| is_one(o.trouble.kind)).collect::<Vec<_>>(), says).0;
        let since = |a: &About| format!("{} (none since {})", a.who, a.since);
        let parts = [
            (again, names(|kind| kind != Kind::OffTheList && !kind.is_calm(), since)),
            (gone, names(|kind| kind == Kind::OffTheList, since)),
            (calm, names(Kind::is_calm, |a| format!("{} ({}, none since {})", a.who, a.kind.says(), a.since))),
            (not_yet, some(still, |a| a.who.clone()).0),
        ];
        parts.into_iter().filter(|(_, names)| !names.is_empty()).map(|(says, names)| format!("{says} {names}.")).collect::<Vec<_>>().join(" ")
    };
    Some(message(id(area, "over", all), wall, text, about_somebody(who), more))
}
/// The database and our own program have no name.
fn about_somebody(who: Vec<About>) -> Vec<About> {
    who.into_iter().filter(|about| !about.who.is_empty()).collect()
}

/// Nobody could tell this while it lasted, because the program itself was gone.
pub fn silent(from: i64, wall_from: i64, wall: i64) -> Message {
    let (since, until) = (Wall(wall_from), Wall(wall));
    message(format!("program_was_silent:{from}"), wall, format!("Our program gave no sign of life from {since} until {until}. It is back."), vec![], 0)
}
/// `restarted`: the computer was started again meanwhile. Then a clock that shows an earlier time can have gone back by any time more.
pub fn clock_was_set(by: i64, restarted: bool, at: i64, wall: i64) -> Message {
    let how = match (by < 0, restarted) {
        (true, true) => "back by at least",
        (true, false) => "back by about",
        (false, _) => "forward by about",
    };
    message(format!("clock_was_set:{at}"), wall, format!("Somebody set the clock of this computer {how} {} seconds.", by.abs()), vec![], 0)
}
pub fn dropped(many: i64, at: i64, wall: i64) -> Message {
    message(format!("dropped:{at}"), wall, format!("{many} older messages had no place left and are lost."), vec![], 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(who: &str, kind: Kind) -> Open {
        Open { area: Area::Numbers, who: who.into(), trouble: kind.into(), since: 0, wall: 0, from: 0, told: false, hidden: false }
    }

    #[test]
    fn many_troubles_are_one_message() {
        let all: Vec<_> = (0..50).map(|n| open(&format!("s\u{1f}n{n}"), Kind::NotThere)).collect();
        let message = begins(&all.iter().collect::<Vec<_>>(), Area::Numbers, 0).unwrap();
        assert_eq!((message.who.len(), message.more), (20, 30));
        assert!(message.text.starts_with("No numbers from s / n0 (no line was about it, since "), "{}", message.text);
        assert!(message.text.ends_with("; and 30 more."), "{}", message.text);
        assert_eq!(begins(&[], Area::Numbers, 0), None);
    }

    /// Finding: the name of a message came from the moment in which it was written. So nobody could see that two of them were the same.
    #[test]
    fn the_same_trouble_gives_the_same_name() {
        let (one, two) = (open("s", Kind::Limit), open("t", Kind::Limit));
        let name = |all: &[&Open], wall: i64| begins(all, Area::Numbers, wall).unwrap().id;
        let first = name(&[&one, &two], 0);
        // Later, in another order, and the reason has changed meanwhile.
        assert_eq!(first, name(&[&two, &open("s", Kind::NoLines)], 500));
        // Another beginning, somebody else, somebody more, another area, the end of it: each of them is something else.
        let later = Open { wall: 1, since: 1, ..one.clone() };
        let rows = begins(&[&one], Area::Rows, 0).unwrap().id;
        let over = |kind| over(&[&open("s", kind)], &[], Area::Numbers, 0).unwrap().id;
        let all = [first, name(&[&one], 0), name(&[&later], 0), name(&[&two], 0), rows, over(Kind::Limit), over(Kind::OffTheList)];
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len(), "{all:?}");
    }

    /// Finding: "s / a / b" could be the system "a / b", or the number "b" of the system "a".
    #[test]
    fn nobody_takes_one_name_for_two() {
        let (system, number, plain) = (open("s\u{1f}a / b", Kind::Limit), open("s\u{1f}a\u{1f}b", Kind::Limit), open("s\u{1f}say \"hi\"; (x)", Kind::Limit));
        let message = begins(&[&system, &number, &plain], Area::Numbers, 0).unwrap();
        let parts: Vec<_> = message.who.iter().map(|a| (a.who.as_str(), a.source.as_str(), a.system.as_deref(), a.number.as_deref())).collect();
        assert_eq!(parts, [
            (r#"s / "a / b""#, "s", Some("a / b"), None),
            ("s / a / b", "s", Some("a"), Some("b")),
            (r#"s / "say \"hi\"; (x)""#, "s", Some("say \"hi\"; (x)"), None),
        ]);
        let since = Wall(0);
        let says = Kind::Limit.says();
        assert_eq!(message.text, format!(r#"No numbers from s / "a / b" ({says}, since {since}); s / a / b ({says}, since {since}); s / "say \"hi\"; (x)" ({says}, since {since})."#));
    }

    #[test]
    fn whoever_is_still_missing_is_named_when_the_others_are_back() {
        let (back, gone, still) = (open("s", Kind::Limit), open("t\u{1f}a", Kind::OffTheList), open("s\u{1f}b", Kind::NotThere));
        let message = over(&[&back, &gone], &[&still], Area::Numbers, 0).unwrap();
        let since = Wall(0);
        assert_eq!(message.text, format!("Numbers again from s (none since {since}). Nobody asks any more for t / a (none since {since}). Still without numbers: s / b."));
        // It turned out that this one never had it, so it is no trouble any more.
        let message = over(&[&back, &open("s\u{1f}c\u{1f}w", Kind::NeverHad)], &[], Area::Numbers, 0).unwrap();
        let says = Kind::NeverHad.says();
        assert_eq!(message.text, format!("Numbers again from s (none since {since}). Nobody waits any more for s / c / w ({says}, none since {since})."));
        // Nothing good to tell.
        let message = over(&[&gone], &[], Area::Numbers, 0).unwrap();
        assert_eq!(message.text, format!("Nobody asks any more for t / a (none since {since})."));
    }
}
