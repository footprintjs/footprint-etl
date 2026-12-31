//! Who has this name? All names decide that a source ever had, as far as they are kept, and not only those of
//! one moment. Otherwise a name would seem to fit exactly one, only because the other one that it fits was not
//! there just then.
use super::totals;
use super::view::View;
use crate::door::sqlite::Result;
use crate::names::plain;

impl View<'_> {
    /// Everybody in this source whose name is the same, apart from what does not matter in a name.
    pub fn names_like(&self, source: &str, name: &str) -> Result<Vec<String>> {
        let (wanted, mut found) = (plain(name), vec![]);
        let Some(id) = self.find(1, "source", source)? else { return Ok(found) };
        if self.comes_and_goes(source)? {
            self.db().each(&format!("SELECT name FROM {} ORDER BY name", totals::names(id)), &[], |row| {
                let one = row.text(0);
                if plain(&one) == wanted {
                    found.push(one);
                }
            })?;
        } else {
            self.db().each("SELECT name FROM series WHERE above = ? AND kind = 'thing' AND plain = ? ORDER BY name", &[id.into(), wanted.as_str().into()], |row| found.push(row.text(0)))?;
        }
        Ok(found)
    }
}
