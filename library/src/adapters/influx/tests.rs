//! The port's answers for InfluxDB, and the format of a source on top of them.
use super::*;
use crate::ask::{Field, Line, Stamp};
use crate::database::{Format, Says};
use crate::reasons::Kind;
use std::sync::Arc;

fn format(thing_from: &[&str]) -> Format {
    let words = [("timeout", Kind::SaidNoAnswer), ("auth", Kind::SaidRefused), ("busy", Kind::SaidBusy)].map(|(word, kind)| (word.to_owned(), kind)).into();
    Format {
        database: Arc::new(Influx),
        line: "load".into(),
        thing_from: thing_from.iter().map(|l| (*l).to_owned()).collect(),
        fields: vec![("cpu".into(), 1), ("free".into(), 0)],
        says: Some(Says { field: "error".into(), words, after: Some("retry".into()) }),
    }
}
fn read(text: &str) -> Result<Vec<Line>, Failure> {
    format(&["node"]).read(text.as_bytes(), None).map(|a| a.lines)
}
fn line(thing: &str, cpu: Field, free: Field) -> Line {
    Line { thing: thing.into(), series: None, time: Stamp::None, why: None, values: vec![cpu, free] }
}
use Field::{NoNumber, NotThere, Number as N};

#[test]
fn a_line_is_read_as_influx_writes_it() {
    assert_eq!(read("load,node=n1 cpu=41.25,free=7i 1798621200000000000\n"), Ok(vec![Line { time: Stamp::At(1_798_621_200_000), ..line("n1", N(413), N(7)) }]));
    assert_eq!(read("\n# a remark\nother,node=n1 cpu=1\nload,node=n2 cpu=1\r\n"), Ok(vec![line("n2", N(10), NotThere)]));
    // Commas, spaces and equals signs that belong to a name or to a text.
    let tricky = r#"load,node=a\ b\,c\=d cpu="1,free=5 x=\" 7",free=3"#;
    assert_eq!(read(tricky), Ok(vec![line("a b,c=d", NoNumber, N(3))]));
    assert_eq!(read("load,node=Müller free=3 yesterday"), Ok(vec![Line { time: Stamp::Unreadable, ..line("Müller", NotThere, N(3)) }]));
    // Other labels tell two series apart, whatever their order is.
    let series = |text: &str| read(text).unwrap()[0].series.clone();
    assert_eq!(series("load,node=n,disc=1,room=2 cpu=1"), series("load,room=2,disc=1,node=n cpu=1"));
    assert_ne!(series("load,node=n,disc=1 cpu=1"), series("load,node=n,disc=2 cpu=1"));
    // One label whose value looks like two of them.
    assert_ne!(series(r"load,node=n,disc=1\,room\=2 cpu=1"), series("load,node=n,disc=1,room=2 cpu=1"));
}

#[test]
fn the_time_may_be_in_four_units() {
    for text in ["1798621200", "1798621200000", "1798621200000000", "1798621200000000000"] {
        assert_eq!(line::moment(text, None), Some(1_798_621_200_000), "{text}");
    }
    assert_eq!((line::moment("1.5", None), line::moment("", None)), (None, None));
}

#[test]
fn what_cannot_be_read_is_counted_and_not_lost() {
    for text in ["load,node cpu=1", "hello", "hello again", ",node=n cpu=1", "load,node= cpu=1", "load,disc=1 cpu=1", "lo ad,node=n1 cpu=1"] {
        assert_eq!(read(text).map(|lines| lines.iter().map(|l| l.thing.to_string()).collect::<Vec<_>>()), Ok(vec![String::new()]), "{text}");
    }
    assert_eq!(read(""), Ok(vec![]));
    assert_eq!(read("other,node=n1 cpu=1 5 6"), Ok(vec![]), "a whole line of somebody else");
    assert_eq!(format(&["node"]).read(&[0xff, 0xfe], None), Err(Failure::NoText));
}

/// Finding: with "1,5" for one and a half, the system was "not in the answer". Its line was there, and nobody could read it.
#[test]
fn a_broken_line_is_still_about_its_thing_but_none_of_its_numbers_counts() {
    let values = |text: &str| read(text).unwrap().iter().map(|l| (l.thing.to_string(), l.values.clone())).collect::<Vec<_>>();
    let n1 = |cpu: Field, free: Field| vec![("n1".to_owned(), vec![cpu, free])];
    assert_eq!(values("load,node=n1 cpu=41,5,free=7"), n1(NoNumber, NoNumber));
    assert_eq!(values("load,node=n1 cpu=41,5 1798621200"), n1(NoNumber, NotThere));
    for text in ["load,node=n1 cpu=", "load,node=n1 cpu", "load,node=n1 cpu=1,"] {
        assert_eq!(values(text), n1(NoNumber, NotThere), "{text}");
    }
    for text in ["load,node=n1", "load,node=n1 =1", "load,node=n1 7"] {
        assert_eq!(values(text), n1(NotThere, NotThere), "{text}");
    }
    // Two times, or a time with a space in it: then nobody knows how old the number is.
    assert_eq!(read("load,node=n1 cpu=1 2026-12-30 10:00"), Ok(vec![Line { time: Stamp::Unreadable, ..line("n1", N(10), NotThere) }]));
}

/// Finding: some programs begin a text with a mark that nobody sees. The first system was "not in the answer" because of it. When
/// somebody puts two such texts together, it stands in the middle, too.
#[test]
fn a_mark_at_the_beginning_of_a_text_belongs_to_no_name() {
    assert_eq!(read("\u{feff}load,node=n1 free=1\n\u{feff}load,node=n2 free=2"), Ok(vec![line("n1", NotThere, N(1)), line("n2", NotThere, N(2))]));
}

/// Finding: one name with a letter as old programs write it took the numbers of all systems away.
#[test]
fn a_line_that_is_no_text_takes_nothing_from_the_others() {
    let names = |text: &[u8]| format(&["node"]).read(text, None).map(|answer| answer.lines.iter().map(|l| l.thing.to_string()).collect::<Vec<_>>());
    assert_eq!(names(b"load,node=n1 cpu=1\nload,node=M\xfcller cpu=2\r\nload,node=n3 cpu=3"), Ok(["n1", "", "n3"].map(Into::into).to_vec()));
    assert_eq!(names(b"load,node=n1 cpu=1\nload,node=n2\0 cpu=2"), Ok(["n1", ""].map(Into::into).to_vec()));
    assert_eq!(names(b"# only a comment\n\xff"), Ok(vec![String::new()]));
    // Two bytes for each sign. Not one of its lines is text.
    let wide: Vec<u8> = "\u{feff}load,node=n1 cpu=1\nload,node=n2 cpu=2\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(names(&wide), Err(Failure::NoText));
    assert_eq!(format(&["node"]).said(b"\xff\nload error=\"timeout\""), Some(Failure::SaidNoAnswer));
}

#[test]
fn a_name_can_have_several_parts_but_never_be_two_names() {
    let thing = |text: &str| format(&["user", "node"]).read(text.as_bytes(), None).unwrap().lines[0].thing.to_string();
    assert_eq!(thing("load,node=n,user=u cpu=1"), "u / n");
    assert_eq!(thing(r"load,node=n\ /\ m,user=u cpu=1"), "");
    assert_eq!(thing("load,node=n cpu=1"), "");
}

#[test]
fn the_script_can_say_why() {
    assert_eq!(read(r#"load,node=n1 error="auth""#), Ok(vec![Line { why: Some(Kind::SaidRefused), ..line("n1", NotThere, NotThere) }]));
    assert_eq!(read("load,node=n1,error=timeout cpu=1").unwrap()[0].why, Some(Kind::SaidNoAnswer));
    // A word that we do not know says nothing.
    assert_eq!(read(r#"load,node=n1 error="no",cpu=1"#), Ok(vec![line("n1", N(10), NotThere)]));
    // About all of the answer.
    assert_eq!(read(r#"load error="auth""#), Err(Failure::SaidRefused));
    assert_eq!(read(r#"load error="busy",retry=60i"#), Err(Failure::SaidBusy { after: Some(60) }));
    assert_eq!(read("load error=\"busy\"\nload,node=n1 cpu=1").unwrap().len(), 2);
    assert_eq!(format(&["node"]).said(b"load,node=n1 cpu=1\nload error=\"timeout\""), Some(Failure::SaidNoAnswer));
}

/// A whole number ends with its kind, and yes and no are 1 and 0. Nothing in quotes is a number.
#[test]
fn only_what_influx_means_as_a_number_is_one() {
    for (text, right) in [("true", N(10)), ("T", N(10)), ("FALSE", N(0)), ("f", N(0)), ("5i", N(50)), ("-7i", N(-70)), ("3u", N(30)), ("1e2", N(1000)), ("1.5i", NoNumber), ("1e2i", NoNumber), ("i", NoNumber), ("yes", NoNumber), ("\"5\"", NoNumber), ("\"true\"", NoNumber)] {
        assert_eq!(read(&format!("load,node=n1 cpu={text}")), Ok(vec![line("n1", right, NotThere)]), "{text}");
    }
}

#[test]
fn only_a_post_to_a_way_for_saving_saves() {
    for (method, target, times) in [("POST", "/write?db=x", Some("ns")), ("POST", "/api/v2/write?precision=s", Some("s")), ("POST", "/api/v3/write_lp?db=x", Some("unknown")), ("GET", "/write?db=x", None), ("OPTIONS", "/api/v2/write", None), ("POST", "/api/v2/query?a=/write", None), ("POST", "/query", None)] {
        assert_eq!(Influx.saves(method, target), times, "{method} {target}");
    }
}
