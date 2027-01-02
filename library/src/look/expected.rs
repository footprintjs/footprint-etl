//! Who has to come, and with which numbers? For things on a list the settings know it. For things that we learned the book knows
//! it. The book can be away, and then two others know it: we ourselves, from the last time when it was
//! there, and the notebook, which knows who is missing. Without them a trouble would be over that is not.
use super::Settings;
use crate::ask::Expected;
use crate::book::Book;
use crate::door::sqlite;
use crate::reasons::Kind;
use crate::shape::{Shape, Things};
use crate::tell::{Area, BELOW, Open};
use std::collections::BTreeSet;
use std::sync::Arc;

/// One for each source.
pub(super) type Names = Vec<Expected>;

/// The book knows it. This is asked again after each look that it took, because then it may have learned somebody.
pub(super) fn from_the_book(settings: &Settings, book: &mut Book) -> sqlite::Result<Names> {
    (0..settings.shape.sources.len()).map(|n| book.expected(n)).collect()
}

/// The book is away. `last`: what it knew when it was there, or nothing.
pub(super) fn without_the_book(shape: &Shape, last: &Names, open: &[Open]) -> Names {
    shape.sources.iter().enumerate().map(|(n, source)| match &source.things {
        Things::Listed(names) => names.iter().map(|name| Arc::from(name.as_str())).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().into(),
        Things::ComeAndGo(_) => Expected::default(),
        Things::Learned { gone } => {
            let (mut missing, mut never) = (vec![], BTreeSet::new());
            for one in open.iter().filter(|o| o.area == Area::Numbers) {
                let mut names = one.who.split(BELOW);
                if names.next() != Some(source.name.as_str()) {
                    continue;
                }
                let Some(name) = names.next().map(Arc::<str>::from) else { continue };
                let value = names.next().and_then(|value| source.values.iter().position(|v| v.name == value));
                never.extend(value.filter(|_| one.trouble.kind == Kind::NeverHad).map(|value| (name.clone(), value)));
                missing.push(name);
            }
            last.get(n).cloned().unwrap_or_default().and(missing, |name| gone.iter().any(|g| g == name), &never)
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Source, Value};

    /// The notebook says who is missing, and also who has never had a number. Neither may be lost while the book is away.
    #[test]
    fn while_the_book_is_away_the_notebook_knows_who_never_had_a_number() {
        let value = |name: &str| Value { name: name.into(), what: "invented".into(), unit: String::new(), decimals: 0 };
        let source = |name: &str| Source { name: name.into(), things: Things::Learned { gone: vec!["gone".into()] }, values: vec![value("v"), value("w")] };
        let shape = Shape { sources: vec![source("s"), source("t")] };
        let open = |who: &str, kind: Kind| Open { area: Area::Numbers, who: who.replace('/', &BELOW.to_string()), trouble: kind.into(), since: 0, wall: 0, from: 0, told: false, hidden: false };
        let noted = [open("s/a/w", Kind::NeverHad), open("s/b/w", Kind::NoValue), open("s/gone/w", Kind::NeverHad), open("s", Kind::Limit), open("t/c", Kind::NotThere)];
        let expected = |names: &[&str], never: &[(&str, usize)]| {
            Expected::default().and(names.iter().map(|name| (*name).into()), |_| false, &never.iter().map(|(name, n)| ((*name).into(), *n)).collect())
        };
        assert_eq!(without_the_book(&shape, &vec![], &noted), [expected(&["a", "b"], &[("a", 1)]), expected(&["c"], &[])]);
    }
}
