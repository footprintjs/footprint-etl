//! Who has to come? For things on a list the settings know it. For things that we learned the book knows
//! it. The book can be away, and then two others know it: we ourselves, from the last time when it was
//! there, and the notebook, which knows who is missing. Without them a trouble would be over that is not.
use super::Settings;
use crate::book::Book;
use crate::door::sqlite;
use crate::shape::Things;
use crate::tell::{Area, BELOW, Open};
use std::collections::BTreeSet;
use std::sync::Arc;

/// One list for each source, in the order of the names.
pub(super) type Names = Vec<Arc<[Arc<str>]>>;

/// The book knows it. This is asked again after each look that it took, because then it may have learned somebody.
pub(super) fn from_the_book(settings: &Settings, book: &mut Book) -> sqlite::Result<Names> {
    (0..settings.shape.sources.len()).map(|n| book.expected(n).map(Arc::from)).collect()
}

/// The book is away. `last`: what it knew when it was there, or nothing.
pub(super) fn without_the_book(settings: &Settings, last: &Names, open: &[Open]) -> Names {
    let known = |n: usize| last.get(n).cloned().unwrap_or_default();
    settings.shape.sources.iter().enumerate().map(|(n, source)| match &source.things {
        Things::Listed(names) => names.iter().map(|name| Arc::from(name.as_str())).collect::<BTreeSet<_>>().into_iter().collect(),
        Things::ComeAndGo(_) => Arc::default(),
        Things::Learned { gone } => {
            let missing = open.iter().filter(|o| o.area == Area::Numbers).filter_map(|o| {
                let mut names = o.who.split(BELOW);
                (names.next() == Some(source.name.as_str())).then(|| names.next().map(Arc::<str>::from)).flatten()
            });
            let all: BTreeSet<_> = known(n).iter().cloned().chain(missing).filter(|name| !gone.iter().any(|g| **g == **name)).collect();
            all.into_iter().collect()
        }
    }).collect()
}
