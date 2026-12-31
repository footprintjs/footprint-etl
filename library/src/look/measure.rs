//! What does a look cost? With the real flowchart and real files, and an invented clock. These are measurements and no
//! checks, so they run only when somebody asks for them. They once took turns with our first try in
//! JavaScript.
#![cfg(target_os = "macos")]
use crate::transform::{Broke, Column, Compute, Factor, Formula, Step, Transform, Transforms};
use super::tests::{FakeTime, START};
use super::*;
use crate::adapters::RowsFile;
use crate::ask::{Answer, Failure, Field, Here, Line, Stamp};
use crate::book::Book;
use crate::door::system::used;
use crate::scratch::Scratch;
use crate::shape::{Keep, Things, Value};
use crate::tell::Message;
use crate::time::Clocks;
use footprint_rs::Flow;
use std::sync::Mutex;

/// It says what was put there for this look. A failure it says also at the second try.
struct Next(Mutex<Result<Answer, Failure>>);
impl Source for Next {
    fn ask(&self, _: Duration) -> Result<Answer, Failure> {
        match &mut *self.0.lock().unwrap() {
            Ok(answer) => Ok(std::mem::take(answer)),
            Err(failure) => Err(*failure),
        }
    }
}
struct Nobody;
impl Tell for Nobody {
    fn tell(&self, _: &Message) -> bool {
        true
    }
}

struct World {
    /// It goes away with this world.
    folder: Scratch,
    sources: Vec<Arc<Next>>,
    one: Collector,
}
impl World {
    /// All tries of a look have to fit into its ten seconds. With many sources that is only one for each.
    fn new(sources: Vec<shape::Source>, at_once: usize) -> Self {
        Self::with(sources, at_once, vec![])
    }
    fn with(sources: Vec<shape::Source>, at_once: usize, transforms: Vec<Transforms>) -> Self {
        let folder = Scratch::new("measure");
        let (book, rows) = (folder.path("facts.db"), folder.path("rows.db"));
        Book::create(&book).unwrap();
        RowsFile::create(&rows).unwrap();
        let time = Arc::new(FakeTime(Mutex::new(Clocks { wall: START * 1000, steady: 5_000_000, awake: 4_000_000, boot: "one".into() })));
        let next: Vec<_> = sources.iter().map(|_| Arc::new(Next(Mutex::new(Err(Failure::NoText))))).collect();
        let asking = Asking { limit: Duration::from_millis(100), tries: if sources.len() > 3 { 1 } else { 2 }, pause: 100, age: Age { oldest: 60_000, ahead: 5_000 } };
        let settings = Settings {
            pace: 10,
            asking: vec![asking; sources.len()],
            shape: Shape { sources },
            busy: Duration::from_millis(1),
            telling: Duration::ZERO,
            at_once,
            patience: Patience { misses: 3, seconds: 30 },
            clock: 60,
        };
        let ports = Ports {
            sources: next.iter().map(|s| s.clone() as Arc<dyn Source>).collect(),
            calls: Arc::new(Here),
            time,
            tell: Arc::new(Nobody),
            stop: Arc::new(|| false),
            rows: Some(Arc::new(RowsFile::new(rows, Duration::ZERO))),
            transforms,
            observers: vec![],
            record: None,
        };
        let one = Collector::open(settings, ports, &book).unwrap();
        Self { folder, sources: next, one }
    }
    fn says(&self, source: usize, what: Result<Answer, Failure>) {
        *self.sources[source].0.lock().unwrap() = what;
    }
    fn look(&mut self) {
        let moment = self.one.wait().unwrap();
        assert_eq!(self.one.look(moment).refused, None);
    }
    /// How much room both files take, with what still waits beside them.
    fn on_the_disk(&self) -> String {
        let size = |name: &str| ["", "-wal"].map(|end| std::fs::metadata(self.folder.path(&format!("{name}{end}"))).map_or(0, |file| file.len())).iter().sum::<u64>();
        format!("facts {:.1} MB, rows {:.1} MB", size("facts.db") as f64 / 1e6, size("rows.db") as f64 / 1e6)
    }
}
fn value(name: &str) -> Value {
    Value { name: name.into(), what: "a number".into(), unit: "count".into(), decimals: 0 }
}
fn line(thing: Arc<str>, values: &[i64]) -> Line {
    Line { thing, series: None, time: Stamp::None, why: None, values: values.iter().map(|n| Field::Number(*n)).collect() }
}
/// In milliseconds: the one in the middle, where the true middle lies in 95 of 100 such measurements, and the slowest of 100.
fn show(what: &str, mut all: Vec<f64>) {
    all.sort_by(f64::total_cmp);
    let (n, off) = (all.len(), 0.98 * (all.len() as f64).sqrt());
    let low = (n as f64 / 2.0 - off).max(0.0) as usize;
    println!("{what}: {:.3} ms (sure: {:.3} to {:.3}, 99 of 100 below {:.3})", all[n / 2], all[low], all[n - 1 - low], all[(n * 99 / 100).min(n - 1)]);
}

/// A function of an app that changes nothing.
struct Same;
impl Transform for Same {
    fn apply(&self, lines: Vec<Line>, _: &[Column]) -> Result<Vec<Line>, Broke> {
        Ok(lines)
    }
}

/// Three sources with four systems each, and nothing is new. Blocks of 20 looks, and the ways take turns.
#[test]
#[ignore = "a measurement"]
fn quiet() {
    const BLOCK: usize = 20;
    let names: Vec<Arc<str>> = (0..12).map(|n| format!("srv-{}", n + 1).into()).collect();
    let source = |n: usize| shape::Source { name: format!("source-{}", n + 1), things: Things::Listed(names[n * 4..n * 4 + 4].iter().map(|s| s.to_string()).collect()), values: vec![value("n")] };
    let world = |at_once| World::new((0..3).map(source).collect(), at_once);
    let answers = |world: &World| (0..3).for_each(|n| world.says(n, Ok(Answer { lines: (n * 4..n * 4 + 4).map(|k| line(names[k].clone(), &[k as i64])).collect() })));
    // The same steps, once with the recorder that listens to the calls and once without it.
    let without = |world: &mut World, chart: &Flow, recorder: bool| {
        let (moment, desk) = (world.one.wait().unwrap(), world.one.desk.clone());
        desk.clear(moment);
        let mut options = super::collector::options(&desk);
        if !recorder {
            options.observers.clear();
        }
        chart.run_with(options).unwrap();
    };
    let one = || Factor::read("1").unwrap();
    let columns = || vec![Column { name: "n".into(), decimals: 0, made: false }];
    let changes = |step: Step| vec![Transforms { columns: columns(), steps: vec![step] }; 3];
    let ready = changes(Step::compute(Compute(vec![Formula { into: (0, 0), from: vec![(0, 0, one())] }])));
    let own = changes(Step::own(Arc::new(Same)));
    let changed = |transforms| World::with((0..3).map(source).collect(), 1, transforms);
    let mut worlds = [world(1), world(3), world(1), world(1), changed(ready), changed(own)];
    let charts: Vec<_> = worlds.iter().map(|w| super::look(&w.one.desk)).collect();
    let mut all = [const { Vec::<f64>::new() }; 6];
    for block in 0..210 {
        for turn in 0..6 {
            let way = (block + turn) % 6;
            let world = &mut worlds[way];
            let begun = used().0;
            for _ in 0..BLOCK {
                answers(world);
                match way {
                    0 | 1 | 4 | 5 => world.look(),
                    _ => without(world, &charts[way], way == 2),
                }
            }
            if block >= 10 {
                all[way].push((used().0 - begun) as f64 / 1000.0 / BLOCK as f64);
            }
        }
    }
    let [one, three, with, none, ready, own] = all;
    let adds = with.iter().zip(&none).map(|(a, b)| a - b).collect();
    show("quiet look, one source after the other", one);
    show("quiet look, all three at the same time", three);
    show("the recorder adds", adds);
    show("quiet look, each source with a ready transform", ready);
    show("quiet look, each source with a function of an app", own);
}

/// The same dice each time, so it is always the same hour.
struct Dice(u32);
impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let a = self.0;
        let t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        let t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.roll() * n as f64) as usize
    }
}
/// How often each value of a client is new in its next row.
const RATES: [f64; 8] = [0.6, 0.3, 0.2, 0.6, 0.3, 0.2, 0.0, 0.0];
struct Client {
    name: Arc<str>,
    values: [i64; 8],
    left: usize,
}
/// The clients of one system: who is there now, and who was there before.
struct System {
    place: usize,
    active: usize,
    born: usize,
    now: Vec<Client>,
    before: Vec<Client>,
}
impl System {
    fn come(&mut self, dice: &mut Dice) {
        let old = (!self.before.is_empty() && dice.roll() < 0.4).then(|| self.before.remove(dice.below(self.before.len())));
        let size = (dice.roll() * 9.0).exp();
        let mut one = old.unwrap_or_else(|| {
            self.born += 1;
            let values = std::array::from_fn(|n| if RATES[n] > 0.0 { (size * (1.0 + dice.roll() * 100.0)).round() as i64 } else { (self.place * 1000 + n) as i64 });
            Client { name: format!("system-{}/client-{}", self.place + 1, self.born).into(), values, left: 0 }
        });
        one.left = 1 + (-(1.0 - dice.roll()).ln() * 5.0) as usize;
        self.now.push(one);
    }
    fn look(&mut self, dice: &mut Dice) -> Answer {
        for client in &mut self.now {
            for (n, value) in client.values.iter_mut().enumerate() {
                if dice.roll() < RATES[n] {
                    let step = 1 + (dice.roll() * *value as f64 / 10.0) as i64;
                    *value += if *value > 50 && dice.roll() < 0.5 { -step } else { step };
                }
            }
        }
        let answer = Answer { lines: self.now.iter().map(|c| line(c.name.clone(), &c.values)).collect() };
        for client in std::mem::take(&mut self.now) {
            if client.left <= 1 { self.before.push(client) } else { self.now.push(Client { left: client.left - 1, ..client }) }
        }
        let missing = self.active as i64 - self.now.len() as i64 + (dice.roll() * 6.0 - 3.0).round() as i64;
        (0..missing).for_each(|_| self.come(dice));
        answer
    }
}

/// A crowded hour, all invented: 10 systems, about 2,000 clients at each look, 8 values each.
#[test]
#[ignore = "a measurement"]
fn crowd() {
    let mut dice = Dice(5001);
    let active: Vec<usize> = [vec![100; 8], vec![600; 2]].concat();
    let mut systems: Vec<_> = active.iter().enumerate().map(|(place, active)| System { place, active: *active, born: 0, now: vec![], before: vec![] }).collect();
    for system in &mut systems {
        (0..system.active).for_each(|_| system.come(&mut dice));
    }
    let keep = || Keep { most: Some(100), by: vec![vec![3], vec![0, 1], vec![2]], add_up: vec![0, 1] };
    let values: Vec<_> = (0..8).map(|n| value(&format!("v{n}"))).collect();
    let sources = systems.iter().map(|s| shape::Source { name: format!("system-{}", s.place + 1), things: Things::ComeAndGo(keep()), values: values.clone() }).collect();
    let mut world = World::new(sources, 1);
    // Each system fails four times in this hour, each time for one to eight looks.
    let fails = [Failure::Limit, Failure::SaidNoConnection, Failure::SaidRefused, Failure::SaidBusy { after: None }, Failure::SaidError];
    let mut off = vec![[None; 360]; 10];
    for system in &mut off {
        for _ in 0..4 {
            let (from, long, why) = (dice.below(360), 1 + dice.below(8), fails[dice.below(5)]);
            system[from..(from + long).min(360)].fill(Some(why));
        }
    }
    let (mut times, mut clients) = (vec![], 0);
    for look in 0..360 {
        for (n, system) in systems.iter_mut().enumerate() {
            let answer = system.look(&mut dice);
            clients += answer.lines.len();
            world.says(n, off[n][look].map_or(Ok(answer), Err));
        }
        let begun = used().0;
        world.look();
        if look >= 10 {
            times.push((used().0 - begun) as f64 / 1000.0);
        }
    }
    show("a crowded look", times);
    let rows = crate::door::sqlite::Db::open(&world.folder.path("rows.db"), crate::door::sqlite::How::Read, Duration::ZERO).unwrap();
    let kept = rows.one("SELECT count(*) FROM came", &[], |row| row.number(0)).unwrap().unwrap();
    println!("{} clients at each look, {} of them get a row", clients / 360, kept / 360);
    println!("memory: at most {:.0} MB", used().1 as f64 / 1e6);
    println!("on the disk after this hour: {}", world.on_the_disk());
}

/// 100,000 looks, that is eleven and a half days: numbers change, a source fails, clients come and go. Does anything grow?
#[test]
#[ignore = "a measurement"]
fn long() {
    let listed = shape::Source { name: "listed".into(), things: Things::Listed(vec!["a".into(), "b".into()]), values: vec![value("n")] };
    let learned = shape::Source { name: "learned".into(), things: Things::Learned { gone: vec![] }, values: vec![value("n")] };
    let crowd = shape::Source { name: "crowd".into(), things: Things::ComeAndGo(Keep { most: Some(2), by: vec![vec![0]], add_up: vec![0] }), values: vec![value("n")] };
    let mut world = World::new(vec![listed, learned, crowd], 1);
    let names: Vec<Arc<str>> = ["a", "b"].map(Arc::from).into();
    let clients: Vec<Arc<str>> = (0..200).map(|n| format!("client-{n}").into()).collect();
    let mut dice = Dice(1);
    let mut begun = (std::time::Instant::now(), used().0);
    for look in 1..=100_000_i64 {
        let two = |n: i64| Answer { lines: names.iter().map(|name| line(name.clone(), &[n])).collect() };
        world.says(0, Ok(two(look / 10)));
        world.says(1, if look % 1000 < 5 { Err(Failure::SaidError) } else { Ok(two(7)) });
        world.says(2, Ok(Answer { lines: (0..5).map(|k| line(clients[k * 40 + dice.below(40)].clone(), &[look % 100])).collect() }));
        world.look();
        if [1000, 10_000, 30_000, 50_000, 99_000, 100_000].contains(&look) {
            println!("after {look} looks: memory at most {:.1} MB", used().1 as f64 / 1e6);
        }
        if [1000, 99_000].contains(&look) {
            begun = (std::time::Instant::now(), used().0);
        }
        if [2000, 100_000].contains(&look) {
            println!("looks {} to {look}: {:.3} ms of work each, {:.3} ms on the clock", look - 999, (used().0 - begun.1) as f64 / 1e6, begun.0.elapsed().as_secs_f64());
        }
    }
    println!("on the disk after all of them: {}", world.on_the_disk());
}
