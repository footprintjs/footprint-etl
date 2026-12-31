//! A source as the book knows it. A question about the past needs no settings: what somebody took out of them since then
//! is still in the book.
use super::view::View;
use crate::door::sqlite::Result;
use crate::shape::{Keep, Source, Things, Value};

impl View<'_> {
    /// `today`: the same source in the settings, if it is there. They may know names and numbers that never came.
    /// Nothing: neither the settings nor the book ever heard of it.
    pub fn source(&self, name: &str, today: Option<&Source>) -> Result<Option<Source>> {
        if self.find(1, "source", name)?.is_none() {
            return Ok(today.cloned());
        }
        let mut values = vec![];
        self.db().each("SELECT name, what, unit, decimals FROM meaning WHERE source = ? ORDER BY name", &[name.into()], |row| {
            values.push(Value { name: row.text(0), what: row.text(1), unit: row.text(2), decimals: row.number(3) as u32 });
        })?;
        for new in today.iter().flat_map(|source| &source.values) {
            if !values.iter().any(|old| old.name == new.name) {
                values.push(new.clone());
            }
        }
        let things = match today.map(|source| &source.things) {
            _ if self.comes_and_goes(name)? => Things::ComeAndGo(Keep::default()),
            Some(Things::Listed(names)) => Things::Listed(names.clone()),
            _ => Things::Learned { gone: vec![] },
        };
        Ok(Some(Source { name: name.into(), things, values }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Reader;
    use crate::book::tests::{LATER, numbers, open, save, shape};
    use crate::facts::{Crowd, Reading, State};
    use crate::scratch::Scratch;
    use std::time::Duration;

    /// Finding: once a source or a number was taken out of the settings, nobody could ask for what was saved of it.
    #[test]
    fn what_somebody_took_out_of_the_settings_can_still_be_asked_for() {
        let folder = Scratch::new("known");
        let mut both = shape(&["a"]);
        both.sources.push(Source { name: "guests".into(), things: Things::ComeAndGo(Keep::default()), values: vec![] });
        let nobody = Reading { crowd: Some(Crowd::default()), state: State::Number(0), things: vec![], not_used: 0 };
        save(&mut open(&folder, both), 1000, vec![], vec![numbers(&[("a", 5)]), nobody]).unwrap();
        let reader = Reader::open(&folder.path("facts.db"), Duration::ZERO).unwrap();
        let view = reader.view(&LATER).unwrap().unwrap();
        let old = shape(&["a"]).sources.remove(0);
        assert_eq!(view.source("one", None), Ok(Some(Source { things: Things::Learned { gone: vec![] }, ..old.clone() })));
        assert_eq!(view.source("guests", None).unwrap().unwrap().things, Things::ComeAndGo(Keep::default()));
        // The settings can know a name and a number that never came. But what the book has means what it always meant.
        let new = Value { name: "new".into(), ..old.values[0].clone() };
        let mut today = shape(&["a", "b"]).sources.remove(0);
        today.values = vec![new.clone(), Value { decimals: 3, ..old.values[0].clone() }];
        assert_eq!(view.source("one", Some(&today)), Ok(Some(Source { values: vec![old.values[0].clone(), new], ..today.clone() })));
        assert_eq!(view.source("guests", Some(&today)).unwrap().unwrap().things, Things::ComeAndGo(Keep::default()));
        // Only the settings know it, or nobody.
        assert_eq!((view.source("two", Some(&today)), view.source("two", None)), (Ok(Some(today)), Ok(None)));
    }
}
