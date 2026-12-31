//! What is new since the last row of each series? Only that gets a row. And which new troubles
//! need a reason? Equal troubles of one source need it only once.
use super::sums::Said;
use super::tree::{PROGRAM, Tree};
use crate::facts::{Reading, State};
use crate::reasons::{Fact, Facts, Gap, Kind, Trouble};
use crate::shape::Shape;
use serde::{Deserialize, Serialize};

/// All that this look has to write down. It carries the memory of the last rows with it. That
/// comes back only when all of this is saved, so the memory can never know more than the book.
pub struct News {
    pub(super) tree: Tree,
    pub rows: Vec<Row>,
    pub cases: Vec<Case>,
}
pub struct Row {
    pub who: usize,
    pub at: i64,
    pub what: What,
}
pub enum What {
    Number(i64),
    /// Which case it is, and what was seen at this one.
    Gap(usize, Facts),
}
/// A new trouble that needs a reason: all that began at the same moment in the same source with the same
/// word. What was seen at a single one of them stands in its row and not here.
pub struct Case {
    /// The place of the source in the settings. Nothing: our own program.
    pub source: Option<usize>,
    pub at: i64,
    pub trouble: Trouble,
    /// How many share it.
    pub gaps: usize,
}
impl Case {
    /// What all of them have in common.
    pub fn facts(&self) -> Facts {
        if self.gaps > 1 { Facts::default().with(Fact::Together, self.gaps as i64) } else { Facts::default() }
    }
}
/// A time in which nobody looked, or nothing could be saved.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hole {
    pub from: i64,
    pub gap: Gap,
}

impl News {
    /// What our own program has to say. Each of these states goes on until the next one.
    fn program(&mut self, states: impl Iterator<Item = (i64, State)>) {
        let mut before = self.tree.all[PROGRAM].last.as_ref().map(|l| l.state);
        for (from, state) in states {
            let now = Some(Said::from(&state));
            if before != now {
                before = now;
                self.row(None, PROGRAM, from, state);
            }
        }
    }
    /// Write down what is new, and nothing else.
    fn say(&mut self, source: Option<usize>, who: usize, at: i64, state: &State) {
        if self.tree.all[who].last.as_ref().map(|l| l.state) != Some(state.into()) {
            self.row(source, who, at, state.clone());
        }
    }
    fn row(&mut self, source: Option<usize>, who: usize, at: i64, state: State) {
        let what = match state {
            State::Number(n) => What::Number(n),
            State::Gap(Gap { trouble, facts }) => {
                // The newest ones first: a look mostly tells its own gaps, and those come last.
                let case = self.cases.iter().rposition(|c| c.source == source && c.at == at && c.trouble == trouble).unwrap_or_else(|| {
                    self.cases.push(Case { source, at, trouble, gaps: 0 });
                    self.cases.len() - 1
                });
                self.cases[case].gaps += 1;
                What::Gap(case, facts)
            }
        };
        self.rows.push(Row { who, at, what });
    }
}

fn states(holes: Vec<Hole>) -> impl Iterator<Item = (i64, State)> {
    holes.into_iter().map(|hole| (hole.from, State::Gap(hole.gap)))
}
/// Only the time in which nobody looked, or nothing was saved.
pub fn compare_the_end(tree: Tree, holes: Vec<Hole>) -> News {
    let mut news = News { tree, rows: vec![], cases: vec![] };
    news.program(states(holes));
    news
}
/// `holes` go from the end of what is told to this look, without a break.
pub fn compare(tree: Tree, shape: &Shape, at: i64, holes: Vec<Hole>, readings: &[Reading]) -> News {
    let mut news = News { tree, rows: vec![], cases: vec![] };
    news.program(states(holes).chain([(at, State::Number(1))]));
    for (source, reading) in readings.iter().enumerate() {
        let place = &news.tree.sources[source];
        let (who, left_out, not_used) = (place.at, place.left_out, place.not_used);
        let answered = matches!(reading.state, State::Number(_));
        news.say(Some(source), who, at, &reading.state);
        // What hangs under a gap is hidden by it. Its old rows wait until it is back.
        if !answered {
            continue;
        }
        if let (Some(crowd), Some(left_out)) = (&reading.crowd, left_out) {
            news.say(Some(source), left_out, at, &State::Number(crowd.left_out()));
        }
        news.say(Some(source), not_used, at, &State::Number(reading.not_used));
        for thing in &reading.things {
            let known = news.tree.sources[source].things.get(&thing.name).copied();
            let who = known.unwrap_or_else(|| news.tree.learn(source, &thing.name, shape.sources[source].values.iter().map(|v| v.name.as_str())));
            news.say(Some(source), who, at, &thing.state);
            for (n, value) in thing.values.iter().enumerate() {
                news.say(Some(source), who + 1 + n, at, value);
            }
        }
    }
    // Only now it is clear who came back, and which of its old numbers nobody wants any more.
    for who in std::mem::take(&mut news.tree.gone) {
        news.say(None, who, at, &Kind::OffTheList.into());
    }
    news
}
