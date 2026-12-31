use super::*;
use crate::scratch::Scratch;

fn open(folder: &Scratch) -> Db {
    let db = Db::open(&folder.path("test.db"), How::Create, Duration::from_millis(50)).unwrap();
    db.run("CREATE TABLE IF NOT EXISTS t (a INTEGER PRIMARY KEY, b TEXT, c INTEGER)", &[]).unwrap();
    db
}
fn count(db: &Db) -> i64 {
    db.one("SELECT count(*) FROM t", &[], |row| row.number(0)).unwrap().unwrap()
}

#[test]
fn what_goes_in_comes_out() {
    let folder = Scratch::new("cells");
    let db = open(&folder);
    let long = "ü".repeat(3000);
    for (a, b, c) in [(1, Some("müller-1"), Some(i64::MAX)), (2, Some(""), Some(i64::MIN)), (3, None, None), (4, Some(long.as_str()), Some(0))] {
        assert_eq!(db.run("INSERT INTO t VALUES (?, ?, ?)", &[a.into(), b.into(), c.into()]), Ok(1));
        let back = db.one("SELECT b, c FROM t WHERE a = ?", &[a.into()], |row| (row.maybe_text(0), row.maybe(1))).unwrap().unwrap();
        assert_eq!((back.0.as_deref(), back.1), (b, c));
    }
}

#[test]
fn a_wrong_count_of_values_and_a_wrong_kind_are_refused() {
    let folder = Scratch::new("wrong");
    let db = open(&folder);
    db.run("INSERT INTO t VALUES (1, 'word', NULL)", &[]).unwrap();
    assert_eq!(db.run("INSERT INTO t VALUES (?, ?, ?)", &[2.into(), "x".into()]), Err(Refused(WRONG_COUNT)));
    assert_eq!(db.one("SELECT b FROM t", &[], |row| row.number(0)), Err(Refused(WRONG_CELL)));
    assert_eq!(db.one("SELECT c FROM t", &[], |row| row.number(0)), Err(Refused(WRONG_CELL)));
    assert_eq!(db.one("SELECT 0.5", &[], |row| row.maybe(0)), Err(Refused(WRONG_CELL)));
}

/// Finding: one refused save blocked all later ones, because nobody ended its transaction.
#[test]
fn a_refused_save_leaves_nothing_behind_and_the_next_one_works() {
    let folder = Scratch::new("refused");
    let db = open(&folder);
    let save = |rows: &[i64]| -> Result<()> {
        let all = db.begin()?;
        for a in rows {
            all.run("INSERT INTO t VALUES (?, NULL, NULL)", &[(*a).into()])?;
        }
        all.commit()
    };
    assert_eq!(save(&[1, 2, 1]), Err(Refused(1555)));
    assert_eq!(count(&db), 0);
    assert_eq!(save(&[1, 2, 3]), Ok(()));
    assert_eq!(count(&db), 3);
}

#[test]
fn a_crash_in_the_middle_ends_the_transaction_too() {
    let folder = Scratch::new("crash");
    let db = open(&folder);
    let broke = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let all = db.begin().unwrap();
        all.run("INSERT INTO t VALUES (1, NULL, NULL)", &[]).unwrap();
        std::panic::resume_unwind(Box::new("planted"));
    }));
    assert!(broke.is_err());
    assert_eq!(count(&db), 0);
    db.begin().unwrap().commit().unwrap();
}

#[test]
fn a_file_that_somebody_holds_is_waited_for_and_then_refused_as_busy() {
    let folder = Scratch::new("busy");
    let (one, two) = (open(&folder), open(&folder));
    let held = one.begin().unwrap();
    let began = std::time::Instant::now();
    let refused = two.begin().err().unwrap();
    assert!(began.elapsed() >= Duration::from_millis(40), "it did not wait");
    assert_eq!((refused.0 & 0xff, refused.is_the_place()), (5, true));
    held.commit().unwrap();
    two.begin().unwrap().commit().unwrap();
}

/// Finding: a book that somebody had just put back from a copy, and still held, could not even be opened. So a whole look was lost,
/// although the book was free again when it was time to save.
#[test]
fn a_held_file_can_be_used_at_once_and_is_made_ready_when_it_is_free() {
    let folder = Scratch::new("ready");
    let how_it_saves = |db: &Db| (db.one("PRAGMA journal_mode", &[], |row| row.text(0)).unwrap().unwrap(), db.one("PRAGMA synchronous", &[], |row| row.number(0)).unwrap().unwrap());
    let somebody = open(&folder);
    let patient = Db::open(&folder.path("test.db"), How::Write, Duration::from_secs(20)).unwrap();
    assert_eq!(count(&patient), 0);
    // So nobody else can even read it.
    somebody.run("BEGIN EXCLUSIVE", &[]).unwrap();
    let began = std::time::Instant::now();
    patient.get_ready().unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "nobody waits for that");
    somebody.run("ROLLBACK", &[]).unwrap();
    let held = somebody.begin().unwrap();
    patient.get_ready().unwrap();
    assert_eq!((count(&patient), how_it_saves(&patient)), (0, ("delete".into(), 2)), "each save waits for the disk");
    held.commit().unwrap();
    patient.get_ready().unwrap();
    assert_eq!(how_it_saves(&patient), ("wal".into(), 1));
    // For a save it waits as long as before.
    let two = open(&folder);
    two.get_ready().unwrap();
    let _held = somebody.begin().unwrap();
    let began = std::time::Instant::now();
    assert!(two.begin().is_err());
    assert!(began.elapsed() >= Duration::from_millis(40), "it did not wait");
}

#[test]
fn only_trouble_with_the_place_may_be_waited_out() {
    for code in [5, 6, 8, 10, 13, 14, 261, 778, 1038] {
        assert!(Refused(code).is_the_place(), "{code}");
    }
    for code in [1, 2, 7, 9, 11, 19, 21, 26, 1555, 2067, WRONG_CELL, WRONG_COUNT] {
        assert!(!Refused(code).is_the_place(), "{code}");
    }
}

#[test]
fn a_misspelled_path_leaves_no_empty_file() {
    let folder = Scratch::new("path");
    for how in [How::Write, How::Read] {
        assert!(Db::open(&folder.path("mispelled.db"), how, Duration::ZERO).err().unwrap().is_the_place());
    }
    assert!(!folder.path("mispelled.db").exists());
}

#[test]
fn who_only_reads_cannot_change_anything() {
    let folder = Scratch::new("read");
    drop(open(&folder));
    let reader = Db::open(&folder.path("test.db"), How::Read, Duration::ZERO).unwrap();
    assert_eq!(count(&reader), 0);
    assert_eq!(reader.run("INSERT INTO t VALUES (1, NULL, NULL)", &[]).err().unwrap().0 & 0xff, 8);
}

#[test]
fn the_same_words_inside_themselves() {
    let folder = Scratch::new("nested");
    let db = open(&folder);
    for a in 1..=3 {
        db.run("INSERT INTO t VALUES (?, NULL, NULL)", &[a.into()]).unwrap();
    }
    let mut pairs = 0;
    db.each("SELECT a FROM t WHERE a > ?", &[0.into()], |_| {
        db.each("SELECT a FROM t WHERE a > ?", &[1.into()], |_| pairs += 1).unwrap();
    })
    .unwrap();
    assert_eq!(pairs, 6);
    assert!(db.steps() > 0);
}

/// Finding: over 100,000 looks the memory grew by 12 megabytes, because this Mac allows each file eight.
#[test]
fn it_keeps_two_megabytes_of_a_file_in_memory_and_not_more() {
    let folder = Scratch::new("cache");
    assert_eq!(open(&folder).one("PRAGMA cache_size", &[], |row| row.number(0)).unwrap(), Some(-2000));
}
