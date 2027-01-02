//! The port for a database that somebody has already, and into which their scripts save. Here it is in our own words. What one
//! database really says stands in its adapter, and nothing of it gets past this port.
//!
//! Our own facts do not go there. They have their own file, the book.
mod format;
mod habits;
#[cfg(test)]
mod outside;
mod propose;
pub use format::{Format, Says};
pub use habits::{Because, Habit, Lacks, Patience, Seldom, Wanted, habits};
pub use propose::{Changing, Number, Proposal, Text, propose};

use crate::ask::{Failure, Stamp};
use std::borrow::Cow;
use std::fmt::Debug;

/// One kind of database that scripts reach with web requests.
pub trait Database: Debug + Send + Sync {
    /// Its word in the settings: `influxdb`.
    fn word(&self) -> &'static str;
    /// Its name for people.
    fn title(&self) -> &'static str;
    /// Does this request want to save something? Then the answer says how its times are meant, in a word that only [`Self::read`]
    /// has to understand. It becomes a part of a file name, so see [`is_word`]. `target`: the path and what comes after it, without
    /// the name of the script.
    fn saves(&self, method: &str, target: &str) -> Option<&'static str>;
    /// So many lines want to be saved with it. It is only a count, and it has to be quick.
    fn count(&self, body: &[u8]) -> usize;
    /// What the text says, line by line. `None`: a line that nobody can use, so it is counted. `times`: the word of [`Self::saves`].
    /// Without one a script has printed this. The error is only for a text of which nothing can be read.
    fn read<'a>(&self, text: &'a [u8], times: Option<&str>, each: &mut dyn FnMut(Option<Row<'a>>)) -> Result<(), Failure>;
    /// Why this cannot be the address of such a database. Without a login in the answer, and it never repeats the address.
    fn check(&self, address: &str) -> Result<(), String>;
}

/// What a script sent in one of its rounds, in as many pieces as you like.
pub struct Sent<'a> {
    /// When it came, in thousandths of a second since 1970.
    pub came: i64,
    /// Each with the word of [`Database::saves`] for its times.
    pub texts: Vec<(&'a [u8], &'a str)>,
}

/// One line that somebody saves. Everything in it is plain: nothing is protected by signs of that database any more.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row<'a> {
    pub name: Cow<'a, str>,
    pub labels: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    pub fields: Vec<(Cow<'a, str>, Value<'a>)>,
    pub time: Stamp,
    /// Nothing in it was left unread. Otherwise nobody knows where a number ends, so none of them counts.
    pub is_whole: bool,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Value<'a> {
    /// As a word, without quotes.
    pub text: Cow<'a, str>,
    /// When it is a number, or yes or no: in digits, as [`number`](crate::ask::number) reads them, and not rounded.
    pub number: Option<Cow<'a, str>>,
}
impl Row<'_> {
    fn label(&self, name: &str) -> Option<&str> {
        self.labels.iter().find(|(label, _)| label == name).map(|(_, value)| &**value)
    }
    fn field(&self, name: &str) -> Option<&Value<'_>> {
        self.fields.iter().find(|(field, _)| field == name).map(|(_, value)| value)
    }
}

/// For a copy that nobody can read.
pub(crate) const PACKED: &str = "packed";
/// A word for the times that can stand in the name of a file. `packed` is taken.
pub fn is_word(word: &str) -> bool {
    (1..=32).contains(&word.len()) && word != PACKED && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
