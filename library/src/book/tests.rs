use super::*;
use crate::door::sqlite::WRONG_CELL;
use crate::facts::{Crowd, Member, State, Thing};
use crate::reasons::{Fact, Facts, Gap, Kind, Reason, Trouble, why};
use crate::scratch::Scratch;
use crate::shape::{Keep, Source, Things, Value};
use crate::time::At;
use footprint_rs::Options;

fn value(name: &str) -> Value {
    Value { name: name.into(), what: "invented".into(), unit: "pieces".into(), decimals: 0 }
}
pub fn shape(names: &[&str]) -> Shape {
    let things = Things::Listed(names.iter().map(|n| (*n).into()).collect());
    Shape { sources: vec![Source { name: "one".into(), things, values: vec![value("v")] }] }
}
fn clocks(at: i64) -> Clocks {
    Clocks { wall: at * 1000, steady: at * 1000, awake: at * 1000, boot: "a".into() }
}
/// So late that all that is told has come.
pub const LATER: Clocks = Clocks { wall: i64::MAX / 4, steady: 0, awake: 0, boot: String::new() };
pub fn open(folder: &Scratch, shape: Shape) -> Book {
    let path = folder.path("facts.db");
    if !path.exists() {
        Book::create(&path).unwrap();
    }
    Book::open(&path, shape, Duration::from_millis(20)).unwrap()
}
/// The reasons from the real subflow.
fn reasons(news: &News) -> Vec<Reason> {
    news.cases
        .iter()
        .map(|c| {
            let run = why().run_with(Options { initial_state: [("item".to_owned(), crate::reasons::question(c.trouble, &c.facts()))].into_iter().collect(), ..Options::default() }).unwrap();
            crate::reasons::answer(&serde_json::Value::Object(run.state)).unwrap()
        })
        .collect()
}
pub fn save(book: &mut Book, at: i64, holes: Vec<Hole>, readings: Vec<Reading>) -> Result<()> {
    let news = book.compare(at, holes, &readings)?;
    finish(book, at, at + 10, news, &readings)
}
pub fn finish(book: &mut Book, at: i64, until: i64, news: News, readings: &[Reading]) -> Result<()> {
    let (reasons, line) = (reasons(&news), Line::new(clocks(at)));
    book.save(&Moment { at, until, line: &line }, news, &reasons, readings)
}
pub fn numbers(list: &[(&str, i64)]) -> Reading {
    let things = list.iter().map(|(name, n)| Thing { name: (*name).into(), state: State::Number(1), values: vec![State::Number(*n)] }).collect();
    Reading { state: State::Number(list.len() as i64), things, crowd: None, not_used: 0 }
}
/// name, at, number or why, above, good, total, same, nth
fn rows(book: &Book) -> Vec<String> {
    let mut rows = vec![];
    book.db
        .each("SELECT s.name, at, ifnull(number, why), said.above, good, total, same, nth FROM said JOIN series s ON s.id = series ORDER BY at, series", &[], |row| {
            let what = if row.maybe(6).is_none() { row.number(2).to_string() } else { row.text(2) };
            let gap = row.maybe(6).map_or(String::new(), |same| format!(" same {same} nth {}", row.number(7)));
            rows.push(format!("{} at {}: {what}, above {} good {} total {}{gap}", row.text(0), row.number(1), row.number(3), row.number(4), row.number(5)));
        })
        .unwrap();
    rows
}

#[test]
fn only_what_is_new_gets_a_row_and_the_sums_go_on() {
    let folder = Scratch::new("rows");
    let mut book = open(&folder, shape(&["a", "b"]));
    save(&mut book, 1000, vec![], vec![numbers(&[("a", 5), ("b", 7)])]).unwrap();
    save(&mut book, 1010, vec![], vec![numbers(&[("a", 5), ("b", 7)])]).unwrap();
    // The source does not answer for two looks. One row, although two things hang under it.
    for at in [1020, 1030] {
        save(&mut book, at, vec![], vec![Gap::new(Kind::Limit, Facts::default().with(Fact::Tries, 2)).into()]).unwrap();
    }
    // It is back. "b" is new, "a" is as before, so "a" needs no row.
    save(&mut book, 1040, vec![], vec![numbers(&[("a", 5), ("b", 9)])]).unwrap();
    // Nobody looks for 30 seconds, then the program is back and "a" is new.
    save(&mut book, 1080, vec![Hole { from: 1050, gap: Kind::Silent.into() }], vec![numbers(&[("a", 6), ("b", 9)])]).unwrap();
    assert_eq!(rows(&book), [
        "our program at 1000: 1, above 1000 good 0 total 0",
        "one at 1000: 2, above 0 good 0 total 0",
        "not used at 1000: 0, above 0 good 0 total 0",
        "a at 1000: 1, above 0 good 0 total 0",
        "v at 1000: 5, above 0 good 0 total 0",
        "b at 1000: 1, above 0 good 0 total 0",
        "v at 1000: 7, above 0 good 0 total 0",
        "one at 1020: no_answer, above 20 good 20 total 40 same 0 nth 1",
        "one at 1040: 2, above 40 good 20 total 40",
        "v at 1040: 9, above 20 good 20 total 140",
        "our program at 1050: no_sign_of_life, above 1050 good 50 total 50 same 0 nth 1",
        "our program at 1080: 1, above 1080 good 50 total 50",
        "v at 1080: 6, above 30 good 30 total 150",
    ]);
    assert_eq!(book.db.one("SELECT seen FROM said WHERE why = 'no_answer'", &[], |row| row.text(0)).unwrap().unwrap(), r#"{"kind":"limit","tries":2}"#);
}

#[test]
fn a_new_start_goes_on_where_the_last_one_ended() {
    let folder = Scratch::new("again");
    save(&mut open(&folder, shape(&["a", "b"])), 1000, vec![], vec![numbers(&[("a", 5), ("b", 7)])]).unwrap();
    // "b" left the list, "c" is new on it.
    let mut book = open(&folder, shape(&["a", "c"]));
    assert_eq!((book.covered(), book.expected(0).unwrap().names.len()), (Ok(Some(1010)), 2));
    save(&mut book, 1010, vec![], vec![numbers(&[("a", 5), ("c", 1)])]).unwrap();
    save(&mut book, 1020, vec![], vec![numbers(&[("a", 5), ("c", 1)])]).unwrap();
    let new = rows(&book).split_off(7);
    assert_eq!(new, ["b at 1010: nobody_asked, above 10 good 10 total 10 same 0 nth 1", "c at 1010: 1, above 10 good 0 total 0", "v at 1010: 1, above 0 good 0 total 0"]);
    // It says so once, also after the next start.
    drop(book);
    save(&mut open(&folder, shape(&["a", "c"])), 1030, vec![], vec![numbers(&[("a", 5), ("c", 1)])]).unwrap();
    assert_eq!(rows(&open(&folder, shape(&["a", "c"]))).len(), 10);
}

/// Finding: somebody had taken a system off the list. When the source was to learn by itself who is there, it came back as missing.
#[test]
fn whoever_was_taken_off_is_expected_again_only_when_it_came_again() {
    let folder = Scratch::new("off");
    let mut listed = shape(&["a", "b"]);
    listed.sources[0].values.push(value("w"));
    let two = |name: &str, n: i64| Thing { name: name.into(), state: State::Number(1), values: vec![State::Number(n), State::Number(7)] };
    save(&mut open(&folder, listed), 1000, vec![], vec![Reading { things: vec![two("a", 5), two("b", 6)], ..numbers(&[("a", 5), ("b", 6)]) }]).unwrap();
    save(&mut open(&folder, shape(&["a"])), 1010, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let mut learns = shape(&[]);
    learns.sources[0].things = Things::Learned { gone: vec![] };
    let mut book = open(&folder, learns.clone());
    let who = |book: &mut Book| book.expected(0).unwrap().names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    assert_eq!(who(&mut book), ["a"]);
    // It is back, and its old rows are still its rows. But nobody asks for its other number any more, so that one must not hold again.
    save(&mut book, 1020, vec![], vec![numbers(&[("a", 5), ("b", 6)])]).unwrap();
    let new: Vec<_> = rows(&book).into_iter().filter(|row| row.contains("at 1020")).collect();
    assert_eq!(new, ["one at 1020: 2, above 20 good 20 total 30", "b at 1020: 1, above 20 good 10 total 10", "w at 1020: nobody_asked, above 10 good 10 total 70 same 0 nth 1"]);
    assert_eq!((who(&mut book), book.db.one("SELECT count(*) FROM series WHERE kind = 'thing'", &[], |row| row.number(0))), (vec!["a".into(), "b".into()], Ok(Some(2))));
    // The same after a new start.
    assert_eq!(who(&mut open(&folder, learns)), ["a", "b"]);
}

/// Where things are learned, their numbers are, too: what one of them never had is not missing there.
#[test]
fn the_book_knows_who_has_ever_had_which_number() {
    let folder = Scratch::new("ever");
    let learns = |gone: &[&str]| {
        let mut shape = shape(&[]);
        shape.sources[0].things = Things::Learned { gone: gone.iter().map(|name| (*name).into()).collect() };
        shape.sources[0].values.extend([value("w"), value("x")]);
        shape
    };
    let thing = |name: &str, numbers: [Option<i64>; 3]| Thing { name: name.into(), state: State::Number(1), values: numbers.map(|n| n.map_or(State::Gap(Kind::NoValue.into()), State::Number)).into() };
    let came = |things: Vec<Thing>| vec![Reading { state: State::Number(things.len() as i64), things, crowd: None, not_used: 0 }];
    let expected = |names: &[&str], never: &[((usize, usize), Kind)], anybody: [bool; 3], before: &[(&str, usize)]| {
        Expected::learned(names.iter().map(|name| (*name).into()).collect(), never.iter().map(|(at, said)| (*at, Some(*said))).collect(), anybody.into(), before.iter().map(|(name, n)| ((*name).into(), *n)).collect())
    };
    let mut book = open(&folder, learns(&[]));
    assert_eq!(book.expected(0).unwrap(), expected(&[], &[], [false; 3], &[]));
    save(&mut book, 1000, vec![], came(vec![thing("a", [Some(1), Some(1), None]), thing("b", [Some(1), None, None])])).unwrap();
    let first = expected(&["a", "b"], &[((0, 2), Kind::NoValue), ((1, 1), Kind::NoValue), ((1, 2), Kind::NoValue)], [true, true, false], &[]);
    assert_eq!(book.expected(0).unwrap(), first);
    // "a" loses one. It had it, so it is missing, and somebody else still has never had it.
    save(&mut book, 1010, vec![], came(vec![thing("a", [Some(1), None, None]), thing("b", [None, None, None])])).unwrap();
    assert_eq!(book.expected(0).unwrap(), first);
    assert_eq!(open(&folder, learns(&[])).expected(0).unwrap(), first);
    // A look with nothing missing on our side has shown it, and that stays known.
    let never = |name: &str| Thing { values: vec![State::Number(1), State::Gap(Kind::NeverHad.into()), State::Gap(Kind::NotKept.into())], ..thing(name, [None; 3]) };
    save(&mut book, 1015, vec![], came(vec![thing("a", [Some(1), None, None]), never("b")])).unwrap();
    let shown = expected(&["a", "b"], &[((0, 2), Kind::NoValue), ((1, 1), Kind::NeverHad), ((1, 2), Kind::NotKept)], [true, true, false], &[]);
    assert_eq!((book.expected(0).unwrap(), open(&folder, learns(&[])).expected(0).unwrap()), (shown.clone(), shown));
    // Nobody asks for "a" any more. What it had is still known: for itself, in case it comes again, and for all the others.
    let mut book = open(&folder, learns(&["a"]));
    save(&mut book, 1020, vec![], came(vec![thing("b", [Some(1), None, Some(1)])])).unwrap();
    let after = expected(&["b"], &[((0, 1), Kind::NoValue)], [true; 3], &[("a", 0), ("a", 1)]);
    assert_eq!((book.expected(0).unwrap(), open(&folder, learns(&["a"])).expected(0).unwrap()), (after.clone(), after));
    // For a while nobody asked for the second number. What was said about it before that says nothing about now.
    let mut without = learns(&["a"]);
    without.sources[0].values.remove(1);
    let only = |name: &str| Thing { values: vec![State::Number(1), State::Number(1)], ..thing(name, [None; 3]) };
    save(&mut open(&folder, without), 1025, vec![], came(vec![only("b")])).unwrap();
    let again = open(&folder, learns(&["a"])).expected(0).unwrap();
    assert_eq!(again, Expected::learned(vec!["b".into()], [((0, 1), None)].into(), vec![true; 3], [("a".into(), 0), ("a".into(), 1)].into()));
    // Whoever is on a list has to have all of them.
    let mut listed = learns(&[]);
    listed.sources[0].things = Things::Listed(vec!["b".into()]);
    assert_eq!(open(&folder, listed).expected(0).unwrap(), Expected::from(&["b"][..]));
}

/// Two gaps of the same kind can be told by the same look. What was seen at the one says nothing about the other.
#[test]
fn each_gap_has_only_its_own_evidence() {
    let folder = Scratch::new("evidence");
    let mut book = open(&folder, shape(&["a"]));
    save(&mut book, 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let silent = |facts: Facts| Gap::new(Kind::Silent, facts);
    let holes = vec![
        Hole { from: 1010, gap: silent(Facts::default().with(Fact::ComputerRestarted, 0).with(Fact::SleptS, 7)) },
        Hole { from: 1020, gap: Kind::Stopped.into() },
        Hole { from: 1030, gap: silent(Facts::default().with(Fact::ComputerRestarted, 1)) },
    ];
    save(&mut book, 1040, holes, vec![numbers(&[("a", 5)])]).unwrap();
    let mut seen = vec![];
    book.db.each("SELECT seen FROM said WHERE why IS NOT NULL ORDER BY at", &[], |row| seen.push(row.text(0))).unwrap();
    assert_eq!(seen, [r#"{"computer_restarted":0,"kind":"silent","slept_s":7}"#, r#"{"kind":"stopped"}"#, r#"{"computer_restarted":1,"kind":"silent"}"#]);
}

/// The first looks could not be saved. Then the book begins with this gap, and so does its clock.
#[test]
fn a_book_that_begins_with_a_gap_knows_which_hour_that_was() {
    let folder = Scratch::new("first");
    let mut book = open(&folder, shape(&["a"]));
    save(&mut book, 1030, vec![Hole { from: 1000, gap: Gap::new(Trouble::with_code(Kind::Disk, 5), Facts::default()) }], vec![numbers(&[("a", 5)])]).unwrap();
    let reader = Reader::open(&folder.path("facts.db"), Duration::ZERO).unwrap();
    let period = reader.view(&LATER).unwrap().unwrap().eras.period(crate::time::Wall(990), crate::time::Wall(1040));
    assert_eq!((period.before, period.pieces, period.not_yet), (10, vec![(At(1000), At(1040))], 0));
}

/// Findings: a refused save was silent, blocked all later ones, and the loop believed its own memory.
#[test]
fn after_a_refused_save_the_memory_is_what_the_book_says() {
    let folder = Scratch::new("refused");
    let mut book = open(&folder, shape(&["a"]));
    save(&mut book, 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let other = Db::open(&folder.path("facts.db"), How::Write, Duration::ZERO).unwrap();
    let held = other.begin().unwrap();
    assert!(save(&mut book, 1010, vec![], vec![numbers(&[("a", 6)])]).err().unwrap().is_the_place());
    drop(held);
    save(&mut book, 1020, vec![Hole { from: 1010, gap: Gap::new(Trouble::with_code(Kind::Disk, 5), Facts::default()) }], vec![numbers(&[("a", 6)])]).unwrap();
    let new = rows(&book).split_off(5);
    assert_eq!(new, ["our program at 1010: not_saved, above 1010 good 10 total 10 same 0 nth 1", "our program at 1020: 1, above 1020 good 10 total 10", "v at 1020: 6, above 10 good 10 total 50"]);
}

#[test]
fn a_look_that_was_never_saved_leaves_no_trace_in_the_memory() {
    let folder = Scratch::new("dropped");
    let mut book = open(&folder, shape(&["a"]));
    drop(book.compare(1000, vec![], &[numbers(&[("a", 5)])]).unwrap());
    save(&mut book, 1010, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    assert_eq!(rows(&book).len(), 5);
}

#[test]
fn nobody_else_may_write() {
    let folder = Scratch::new("two");
    let (mut one, mut two) = (open(&folder, shape(&["a"])), open(&folder, shape(&["a"])));
    save(&mut one, 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    save(&mut two, 1010, vec![], vec![numbers(&[("a", 6)])]).unwrap();
    assert_eq!(save(&mut one, 1010, vec![], vec![numbers(&[("a", 7)])]), Err(Refused(SOMEBODY_ELSE)));
    assert_eq!(one.covered(), Ok(Some(1020)));
}

#[test]
fn numbers_of_another_unit_need_another_name() {
    let folder = Scratch::new("meaning");
    save(&mut open(&folder, shape(&["a"])), 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let mut other = shape(&["a"]);
    other.sources[0].values[0].decimals = 1;
    let found = Book::open(&folder.path("facts.db"), other, Duration::ZERO).err().unwrap();
    assert_eq!(found, Useless::Meaning { source: "one".into(), value: "v".into() });
}

/// Its unit has to stay, but it can be told in better words at any time. The next look writes them, also when it has nothing else to say.
#[test]
fn a_better_description_is_written_with_the_next_look() {
    let folder = Scratch::new("words");
    let look = |what: &str, at: i64| {
        let mut shape = shape(&["a"]);
        shape.sources[0].values[0].what = what.into();
        let mut book = open(&folder, shape);
        save(&mut book, at, vec![], vec![numbers(&[("a", 5)])]).unwrap();
        book.db.one("SELECT what FROM meaning", &[], |row| row.text(0)).unwrap().unwrap()
    };
    assert_eq!([look("free places", 1000), look("places that nobody uses", 1010)], ["free places", "places that nobody uses"]);
}

#[test]
fn a_file_of_somebody_else_is_left_alone() {
    let folder = Scratch::new("other");
    Db::open(&folder.path("facts.db"), How::Create, Duration::ZERO).unwrap().run("CREATE TABLE theirs (a)", &[]).unwrap();
    let path = folder.path("facts.db");
    assert_eq!(Book::open(&path, shape(&[]), Duration::ZERO).err(), Some(Useless::Version(0)));
    assert_eq!(Book::create(&path).err(), Some(Useless::Version(0)));
}

/// Finding: one client that came twice in a look blocked every save after it. Here it cannot even
/// be handed over twice, and everybody gets a total, also who is left out.
#[test]
fn where_things_come_and_go_everybody_gets_a_total() {
    let folder = Scratch::new("crowd");
    let keep = Keep { most: Some(1), by: vec![vec![0]], add_up: vec![0] };
    let mut book = open(&folder, Shape { sources: vec![Source { name: "one".into(), things: Things::ComeAndGo(keep), values: vec![value("v")] }] });
    let look = |list: &[(&str, std::result::Result<i64, Kind>, bool)]| {
        let members = list.iter().map(|(name, v, kept)| Member { name: (*name).into(), values: vec![*v], kept: *kept }).collect::<Vec<_>>();
        vec![Reading { state: State::Number(members.len() as i64), things: vec![], crowd: Some(Crowd { members }), not_used: 0 }]
    };
    let large = i64::MAX;
    save(&mut book, 7190, vec![], look(&[("x", Ok(-5), false), ("y", Ok(large), true)])).unwrap();
    save(&mut book, 7200, vec![], look(&[("x", Ok(9), true), ("y", Ok(large), false)])).unwrap();
    save(&mut book, 7210, vec![], look(&[("x", Err(Kind::NoNumber), true), ("y", Ok(large), false)])).unwrap();
    save(&mut book, 7220, vec![], look(&[])).unwrap();
    let mut totals = vec![];
    book.db.each("SELECT hour, name, there, kept, total0, over0, good0 FROM totals_2 ORDER BY hour, name", &[], |row| {
        totals.push((row.number(0), row.text(1), row.number(2), row.number(3), join(row.number(4), row.number(5)), row.number(6)));
    }).unwrap();
    let large = i128::from(large);
    assert_eq!(totals, [(7190, "x".into(), 10, 0, -50, 10), (7190, "y".into(), 10, 10, large * 10, 10), (7200, "x".into(), 20, 20, 90, 10), (7200, "y".into(), 20, 0, large * 20, 20)]);
    let counts: Vec<_> = rows(&book).into_iter().filter(|r| r.starts_with("left out")).collect();
    assert_eq!(counts, ["left out at 7190: 1, above 0 good 0 total 0", "left out at 7220: 0, above 30 good 30 total 30"]);
}

/// A slow look lies in several hours. And when somebody sets the clock, a new hour begins there.
#[test]
fn each_second_counts_for_the_hour_that_it_lies_in() {
    let folder = Scratch::new("hours");
    let keep = Keep { most: None, by: vec![], add_up: vec![0] };
    let mut book = open(&folder, Shape { sources: vec![Source { name: "one".into(), things: Things::ComeAndGo(keep), values: vec![value("v")] }] });
    let look = |v: std::result::Result<i64, Kind>| vec![Reading { state: State::Number(1), things: vec![], crowd: Some(Crowd { members: vec![Member { name: "x".into(), values: vec![v], kept: true }] }), not_used: 0 }];
    let mut save = |at: i64, until: i64, shift: i64, readings: Vec<Reading>| {
        let news = book.compare(at, vec![], &readings).unwrap();
        let (reasons, line) = (reasons(&news), Line { shift, ..Line::new(clocks(at)) });
        book.save(&Moment { at, until, line: &line }, news, &reasons, &readings).unwrap();
    };
    save(7190, 11_000, 0, look(Ok(2)));
    save(11_000, 11_100, 0, look(Err(Kind::NoNumber)));
    // From here on the wall shows 100 seconds less. Its next full hour is at 14,500 on our line.
    save(11_100, 15_000, 100, look(Ok(3)));
    let mut totals = vec![];
    book.db.each("SELECT hour, there, total0, good0, none0 FROM totals_2 ORDER BY hour", &[], |row| totals.push([0, 1, 2, 3, 4].map(|n| row.number(n)))).unwrap();
    assert_eq!(totals, [[7190, 10, 20, 10, 0], [7200, 3600, 7200, 3600, 0], [10_800, 300, 400, 200, 100], [11_100, 3400, 10_200, 3400, 0], [14_500, 500, 1500, 500, 0]]);
}

/// Things on a list that are missing are gaps, and where they come and go they are not. One source cannot be both.
#[test]
fn a_source_whose_things_come_and_go_from_now_on_needs_another_name() {
    let folder = Scratch::new("kind");
    save(&mut open(&folder, shape(&["a"])), 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let mut other = shape(&["a"]);
    other.sources[0].things = Things::ComeAndGo(Keep::default());
    let found = Book::open(&folder.path("facts.db"), other, Duration::ZERO).err().unwrap();
    assert_eq!(found, Useless::AnotherKind { source: "one".into() });
}

/// Finding: with a misspelled path the loop began a new, empty store, and nobody noticed.
#[test]
fn a_misspelled_path_begins_no_new_book() {
    let folder = Scratch::new("path");
    let path = folder.path("fatcs.db");
    assert_eq!(Book::open(&path, shape(&[]), Duration::ZERO).err(), Some(Useless::Refused(Refused(14))));
    assert!(!path.exists());
    Book::create(&path).unwrap();
    assert_eq!(Book::create(&path).err(), Some(Useless::ThereAlready));
}

/// Finding of the judge: the hours of a source that adds nothing up were never deleted.
#[test]
fn old_hours_go_also_where_nothing_is_added_up() {
    let folder = Scratch::new("old-hours");
    let source = |name: &str, add_up: Vec<usize>| Source { name: name.into(), things: Things::ComeAndGo(Keep { most: None, by: vec![], add_up }), values: vec![value("v")] };
    let mut book = open(&folder, Shape { sources: vec![source("adds", vec![0]), source("only names", vec![])] });
    let there = || {
        let members = vec![Member { name: "x".into(), values: vec![Ok(5)], kept: true }];
        Reading { state: State::Number(1), things: vec![], crowd: Some(Crowd { members }), not_used: 0 }
    };
    for hour in 1..=4 {
        let holes = if hour == 1 { vec![] } else { vec![Hole { from: hour * 3600 - 3590, gap: Kind::Stopped.into() }] };
        save(&mut book, hour * 3600, holes, vec![there(), there()]).unwrap();
    }
    book.forget(3 * 3600 + 10).unwrap();
    for source in ["adds", "only names"] {
        let id = book.db.one("SELECT id FROM series WHERE kind = 'source' AND name = ?", &[source.into()], |row| row.number(0)).unwrap().unwrap();
        let mut hours = vec![];
        book.db.each(&format!("SELECT hour FROM {} ORDER BY hour", totals::table(id)), &[], |row| hours.push(row.number(0) / 3600)).unwrap();
        assert_eq!(hours, [3, 4], "{source}");
    }
}

/// Whoever comes and goes can have several numbers, and the settings may add them up in any order.
#[test]
fn of_a_look_that_still_speaks_each_number_counts_only_what_has_come() {
    let folder = Scratch::new("still-speaks");
    let things = Things::ComeAndGo(Keep { most: None, by: vec![], add_up: vec![2, 0] });
    let mut book = open(&folder, Shape { sources: vec![Source { name: "s".into(), things, values: ["v", "not added", "w"].map(value).into() }] });
    let members = vec![Member { name: "x".into(), values: vec![Ok(5), Ok(1), Ok(7)], kept: true }, Member { name: "y".into(), values: vec![Ok(5), Ok(1), Err(Kind::NoNumber)], kept: false }];
    save(&mut book, 3600, vec![], vec![Reading { state: State::Number(2), things: vec![], crowd: Some(Crowd { members }), not_used: 0 }]).unwrap();
    let reader = Reader::open(&folder.path("facts.db"), Duration::ZERO).unwrap();
    // Four of its ten seconds have come.
    let view = reader.view(&clocks(3603)).unwrap().unwrap();
    let total = |name: &str, value: &str| {
        let t = view.total("s", name, Some(value), &[view.hour(At(3600))]).unwrap();
        [t.there, t.kept, t.good, t.none, t.total as i64]
    };
    assert_eq!([total("x", "v"), total("x", "w"), total("x", "not added")], [[4, 4, 4, 0, 20], [4, 4, 4, 0, 28], [4, 4, 0, 0, 0]]);
    assert_eq!([total("y", "v"), total("y", "w")], [[4, 0, 4, 0, 20], [4, 0, 0, 4, 0]]);
    // What nobody can read is an error and never an answer.
    drop(view);
    book.db.run("UPDATE newest SET came = '?'", &[]).unwrap();
    let view = reader.view(&clocks(3603)).unwrap().unwrap();
    assert_eq!(view.total("s", "x", Some("v"), &[view.hour(At(3600))]), Err(Refused(WRONG_CELL)));
}

/// Whoever is in the newest answer stands in a row of its own. When its source is silent for a long time, this row gets old, too.
#[test]
fn a_silent_source_keeps_nobody_from_a_time_that_is_deleted() {
    let folder = Scratch::new("silent");
    let source = Source { name: "s".into(), things: Things::ComeAndGo(Keep { most: None, by: vec![], add_up: vec![0] }), values: vec![value("v")] };
    let mut book = open(&folder, Shape { sources: vec![source] });
    let there = || Reading { state: State::Number(1), things: vec![], crowd: Some(Crowd { members: vec![Member { name: "x".into(), values: vec![Ok(5)], kept: true }] }), not_used: 0 };
    let silent = || Reading { state: State::Gap(Kind::Limit.into()), things: vec![], crowd: None, not_used: 0 };
    let until = |book: &Book| book.db.one("SELECT until FROM newest", &[], |row| row.number(0)).unwrap();
    save(&mut book, 7191, vec![], vec![there()]).unwrap();
    save(&mut book, 7201, vec![], vec![silent()]).unwrap();
    save(&mut book, 20_000, vec![Hole { from: 7211, gap: Kind::Stopped.into() }], vec![silent()]).unwrap();
    // One second of this answer lies in the hour that stays.
    assert_eq!((book.forget(7200).unwrap().unwrap().0, until(&book)), (At(7200), Some(7201)));
    assert_eq!((book.forget(10_800).unwrap().unwrap().0, until(&book)), (At(10_800), None));
}

impl Book {
    /// As if its disk had room for so many pages more.
    pub(crate) fn room_for(&self, pages: i64) {
        let number = |sql: &str| self.db.one(sql, &[], |row| row.number(0)).unwrap().unwrap();
        let now = number("PRAGMA page_count");
        assert_eq!(number(&format!("PRAGMA max_page_count = {}", now + pages)), now + pages);
    }
}

/// Somebody reads all the time while looks are saved. "a" and "b" always add up to nothing, and both are as new as
/// the look itself.
#[test]
fn nobody_ever_sees_half_a_look() {
    let folder = Scratch::new("half");
    let mut book = open(&folder, shape(&["a", "b"]));
    save(&mut book, 1000, vec![], vec![numbers(&[("a", 0), ("b", 0)])]).unwrap();
    let ready = std::sync::atomic::AtomicBool::new(false);
    let (seen, wrong) = std::thread::scope(|all| {
        let reader = all.spawn(|| {
            let reader = Reader::open(&folder.path("facts.db"), Duration::from_secs(1)).unwrap();
            let (mut seen, mut wrong) = (0, 0);
            while !ready.load(std::sync::atomic::Ordering::Acquire) {
                let view = reader.view(&LATER).unwrap().unwrap();
                let newest = view.db().one(
                    "SELECT sum(number), min(at), max(at) FROM said WHERE (series, at) IN (SELECT series, max(at) FROM said JOIN series s ON s.id = series WHERE s.name = 'v' GROUP BY series)",
                    &[],
                    |row| [0, 1, 2].map(|n| row.number(n)),
                );
                seen += 1;
                wrong += i64::from(newest.unwrap().unwrap() != [0, view.alive.covered.0 - 10, view.alive.covered.0 - 10]);
            }
            (seen, wrong)
        });
        for n in 1..=1500 {
            save(&mut book, 1000 + n * 10, vec![], vec![numbers(&[("a", n), ("b", -n)])]).unwrap();
        }
        ready.store(true, std::sync::atomic::Ordering::Release);
        reader.join().unwrap()
    });
    assert!(seen > 50, "it read only {seen} times");
    assert_eq!(wrong, 0, "of {seen}");
}

#[test]
fn many_equal_troubles_need_only_one_reason() {
    let folder = Scratch::new("many");
    let names: Vec<_> = (0..400).map(|n| format!("n{n:03}")).collect();
    let mut book = open(&folder, shape(&names.iter().map(String::as_str).collect::<Vec<_>>()));
    let state = |name: &str| if name == "n007" { State::Gap(Kind::NoTime.into()) } else { State::Gap(Kind::NoNumber.into()) };
    let look = || vec![Reading { state: State::Number(400), things: names.iter().map(|name| Thing { name: name.as_str().into(), state: State::Number(1), values: vec![state(name)] }).collect(), crowd: None, not_used: 0 }];
    let news = book.compare(1000, vec![], &look()).unwrap();
    assert_eq!(news.cases.iter().map(|case| (case.trouble, case.gaps)).collect::<Vec<_>>(), [(Kind::NoNumber.into(), 399), (Kind::NoTime.into(), 1)]);
    finish(&mut book, 1000, 1010, news, &look()).unwrap();
    let news = book.compare(1010, vec![], &look()).unwrap();
    assert_eq!((news.cases.len(), news.rows.len()), (0, 0));
    // How many they were is evidence: one alone is mostly its own trouble, and 399 are not.
    let mut seen = vec![];
    book.db.each("SELECT DISTINCT seen FROM said WHERE why IS NOT NULL ORDER BY seen", &[], |row| seen.push(row.text(0))).unwrap();
    assert_eq!(seen, [r#"{"kind":"no_number","together":399}"#, r#"{"kind":"no_time"}"#]);
}

/// "It is there" is always 1. A lowest and a highest number of it would only take place.
#[test]
fn only_what_can_change_has_a_lowest_and_a_highest_number() {
    let folder = Scratch::new("edges");
    let mut book = open(&folder, shape(&["a"]));
    save(&mut book, 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let mut kinds = vec![];
    book.db.each("SELECT DISTINCT kind FROM series JOIN pieces ON series = id ORDER BY kind", &[], |row| kinds.push(row.text(0))).unwrap();
    assert_eq!(kinds, ["count", "source", "value"]);
}

/// Another version may mean something else by the same columns.
#[test]
fn a_book_of_another_version_is_not_read() {
    let folder = Scratch::new("version");
    save(&mut open(&folder, shape(&["a"])), 1000, vec![], vec![numbers(&[("a", 5)])]).unwrap();
    let path = folder.path("facts.db");
    assert!(Reader::open(&path, Duration::ZERO).is_ok());
    let other = VERSION + 1;
    Db::open(&path, How::Write, Duration::ZERO).unwrap().run(&format!("PRAGMA user_version = {other}"), &[]).unwrap();
    assert_eq!(Reader::open(&path, Duration::ZERO).err(), Some(Useless::Version(other)));
    assert_eq!(Book::open(&path, shape(&["a"]), Duration::ZERO).err(), Some(Useless::Version(other)));
}
