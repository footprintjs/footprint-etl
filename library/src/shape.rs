//! What is collected: the names of the sources, of their things and of their values. All of it
//! comes from the settings of the app.

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shape {
    pub sources: Vec<Source>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Source {
    pub name: String,
    pub things: Things,
    pub values: Vec<Value>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Things {
    /// A fixed list. Whoever is on it and does not come is a gap.
    Listed(Vec<String>),
    /// Whoever came once is expected from then on, until the settings say that it is gone.
    Learned { gone: Vec<String> },
    /// Not being there is normal.
    ComeAndGo(Keep),
}
/// Who gets a row where things come and go.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Keep {
    /// The first so many of each ranking. Nothing: everybody.
    pub most: Option<usize>,
    /// The rankings. Each one adds up some values, given by their places in the list of values.
    pub by: Vec<Vec<usize>>,
    /// What to add up for everybody, before somebody is left out: places in the list of values.
    pub add_up: Vec<usize>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Value {
    pub name: String,
    /// What the number means, in plain words.
    pub what: String,
    pub unit: String,
    /// 1.25 with two decimals is saved as 125.
    pub decimals: u32,
}
impl Source {
    pub fn crowd(&self) -> Option<&Keep> {
        match &self.things {
            Things::ComeAndGo(keep) => Some(keep),
            _ => None,
        }
    }
}
