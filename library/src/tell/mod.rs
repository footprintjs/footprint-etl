//! Who hears what, and when. One message when somebody has no numbers for long enough, one when
//! the numbers are back, and nothing in between.
//!
//! Four kinds of trouble are kept apart: a source or something in its answer has no number, the place for
//! the rows of a source does not take them, our database does not take a look, or a step of our own broke.
//! The last three are our own, and only we can repair them. So somebody hears of them at once.
mod chart;
mod open;
mod words;
pub use chart::{Case, Patience, TELL, patience};
pub use open::{Missing, Moment, Open, Shown, compare, from_before};
pub(crate) use words::about;
pub use words::{begins, clock_was_set, dropped, over, silent};

use crate::explained::explained;
use crate::reasons::{Kind, Trouble};

/// Where messages go. `false`: it did not go out. Then it waits, and all later ones with it.
pub trait Tell: Send + Sync {
    fn tell(&self, message: &Message) -> bool;
}

explained! {
    #[derive(Eq, serde::Deserialize)]
    Message {
        id: String = "the name of this message. It is made of whom it is about and since when, so when the same name comes twice, it is the same message";
        at: String = "when it was written, as the clock of this computer showed it";
        text: String = "all of it in plain words, for people";
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        who: Vec<About> = "for programs: whom it is about, 20 of them at the most";
        #[serde(default, skip_serializing_if = "is_zero")]
        more: i64 = "so many more it is about";
    }
}
explained! {
    /// One trouble. Our own ones have no name.
    #[derive(Eq, serde::Deserialize)]
    About {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        who: String = "all its names in one line";
        #[serde(default, skip_serializing_if = "String::is_empty")]
        source: String = "the source";
        #[serde(default, skip_serializing_if = "Option::is_none")]
        system: Option<String> = "the system in its answers, if it is about one";
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<String> = "which number of this system, if it is about one";
        since: String = "since when it is so, as the clock showed it at that time";
        kind: Kind = "what was noticed last";
    }
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}

crate::reasons::list! {
    /// What a trouble is about.
    Area {
        Numbers = "numbers", "a source, or something in its answer, has no number";
        Rows = "rows", "where things come and go: the place for the rows of a source does not take them";
        Database = "database", "the book does not take what was found";
        Program = "program", "a step of our own broke";
    }
}
impl Area {
    /// Whose trouble is it, when a whole look could not be saved?
    pub fn of(trouble: Trouble) -> Self {
        if trouble.kind == Kind::Disk { Self::Database } else { Self::Program }
    }
}
/// Stands between the names of a source, of a thing and of a value. It cannot be in a name.
pub const BELOW: char = '\u{1f}';
