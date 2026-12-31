//! Has it been long enough? A small flowchart for each different case, so its record shows which rule fitted.
use super::Area;
use crate::steps::{nothing, step};
use footprint_rs::{Flow, Key, Operator, Predicate, Rule, Stage};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Somebody hears of it after so many looks in a row without a number, and not before so many seconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Patience {
    pub misses: i64,
    pub seconds: i64,
}
impl Default for Patience {
    fn default() -> Self {
        Self { misses: 3, seconds: 600 }
    }
}

/// One of the different cases of a look.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Case {
    pub area: Area,
    pub misses: i64,
    pub seconds: i64,
}
const ITEM: Key<Case> = Key::new("item");
const AREA: Key<Area> = Key::new("area");
const MISSES: Key<i64> = Key::new("misses");
const SECONDS: Key<i64> = Key::new("seconds");
/// Written only when somebody has to hear of it.
pub const TELL: Key<bool> = Key::new("tell");

/// Reads `item`, a [`Case`]. Writes `tell`, or nothing.
pub fn patience(numbers: Patience) -> Flow {
    let at_least = |name: &str, n: i64| Predicate::new(name, Operator::Gte, json!(n));
    let rules = vec![
        Rule::new("tell", vec![Predicate::new("area", Operator::In, json!([Area::Rows, Area::Database, Area::Program]))]).label("the trouble is our own, so somebody hears of it at once"),
        Rule::new("tell", vec![at_least("misses", numbers.misses), at_least("seconds", numbers.seconds)]).label("it was missed often enough and long enough"),
    ];
    Flow::new()
        .then(step("how-long", |s| {
            let case = s.value(ITEM)?;
            s.put(AREA, case.area)?;
            s.put(MISSES, case.misses)?;
            s.put(SECONDS, case.seconds)
        }))
        .decide_rules("has-it-been-long-enough", rules, "wait", vec![Stage::new("tell", |s| s.put(TELL, true)), nothing("wait")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use footprint_rs::Options;

    #[test]
    fn three_misses_and_ten_minutes_but_the_database_at_once() {
        let chart = patience(Patience::default());
        let tell = |area: &str, misses: i64, seconds: i64| {
            let initial_state = [("item".to_owned(), json!({"area": area, "misses": misses, "seconds": seconds}))].into_iter().collect();
            chart.run_with(Options { initial_state, ..Options::default() }).unwrap().state.contains_key("tell")
        };
        assert_eq!([tell("numbers", 2, 9000), tell("numbers", 90, 599), tell("numbers", 3, 600)], [false, false, true]);
        assert_eq!([tell("database", 1, 0), tell("rows", 1, 0), tell("program", 1, 0)], [true, true, true]);
    }
}
