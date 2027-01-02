//! A script comes again and again, each time with all it has: that is a round. It can be one pass or several. What belongs to one
//! round stands only here, and everybody goes by it.
use super::journal::{Copy, Done};
use super::took::Took;
use std::collections::VecDeque;
use std::ops::Range;

/// How often a script comes, and when it is late, in thousandths of a second. Somebody who knows its timer says it in the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rhythm {
    pub every: i64,
    late_after: i64,
}
impl Rhythm {
    /// Without another word it is late after two rounds and a little patience.
    pub const fn every(every: i64) -> Self {
        Self { every, late_after: every.saturating_mul(2).saturating_add(if every < 60_000 { every } else { 60_000 }) }
    }
    /// For one that is to be missed earlier or later than that. Nothing: that is too soon. Until the next round is over the last one has to
    /// speak for it, so with less than this every healthy script would be late for a moment in each round.
    pub fn late_after(self, late_after: i64) -> Option<Self> {
        (late_after > self.every.saturating_add(self.together())).then_some(Self { late_after, ..self })
    }
    /// So far apart two passes of one round can be.
    pub fn together(self) -> i64 {
        (self.every / 2).clamp(1, 60_000)
    }
    /// Does somebody who comes `from` then `until` then belong to the round that goes from `begun` to `ended`? However close they are: a
    /// script comes only once in its rhythm, so what begins about one rhythm later is its next round.
    pub fn belongs(self, (begun, ended): (i64, i64), (from, until): (i64, i64)) -> bool {
        from - ended <= self.together() && begun - until <= self.together() && (from - begun).abs() < self.every - self.every / 10
    }
    /// When nothing has come for so long, it is late.
    pub fn oldest(self) -> i64 {
        self.late_after
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Round {
    pub passes: VecDeque<Done>,
    /// When the first one came, and when the last one was done.
    pub from: i64,
    pub until: i64,
    /// All of them. Only the last ones are kept one by one.
    pub count: usize,
    /// What the database took. Nothing: something was packed, so nobody can count it, or `is_unread`.
    pub lines: Option<usize>,
    /// Our adapter broke at a part of it.
    pub is_unread: bool,
    pub not_taken: usize,
    pub slowest: i64,
    /// The last one that the database did not take.
    pub trouble: Option<Took>,
}
/// So many passes of a round are kept one by one.
const MOST_PASSES: usize = 50;

/// The last rounds of one script, the newest at the end.
///
/// The notes come when a pass is done, so a pass that waited for long comes after those that came later. That is why the rounds stand in
/// the order in which they came. Only when somebody has set the clock back, what is newest cannot be seen from its time: then it is what
/// was noted last, and everything before stays where it is.
pub struct Rounds {
    rhythm: Rhythm,
    most: usize,
    pub all: VecDeque<Round>,
    /// When the newest one was done, and the first round since the clock goes as it goes now.
    done: i64,
    first: usize,
}
/// So much can the clock go back before it counts as set.
const BACK: i64 = 60_000;
impl Rounds {
    pub fn new(rhythm: Rhythm, most: usize) -> Self {
        Self { rhythm, most: most.max(1), all: VecDeque::new(), done: i64::MIN, first: 0 }
    }
    pub fn add(&mut self, done: Done) {
        let (from, until) = (done.begun.at, done.begun.at + done.ms);
        // Nobody knows when those ended that were cut off, so they say nothing about the clock.
        if done.took != Took::CutOff {
            if until < self.done.saturating_sub(BACK) {
                (self.first, self.done) = (self.all.len(), until);
            }
            self.done = self.done.max(until);
        }
        // Passes can overlap, so the one that begins first can be done last.
        let fits = |round: &Round| self.rhythm.belongs((round.from, round.until), (from, until));
        let now = (self.first..self.all.len()).rev();
        let n = match now.clone().find(|n| fits(&self.all[*n])) {
            Some(n) => n,
            None => {
                let mut n = now.clone().find(|n| self.all[*n].from <= from).map_or(self.first, |before| before + 1);
                if self.all.len() >= self.most {
                    if n == 0 {
                        // It is older than all that we keep.
                        return;
                    }
                    self.all.pop_front();
                    (n, self.first) = (n - 1, self.first.saturating_sub(1));
                }
                self.all.insert(n, Round { passes: VecDeque::new(), from, until, count: 0, lines: Some(0), is_unread: false, not_taken: 0, slowest: 0, trouble: None });
                n
            }
        };
        let round = &mut self.all[n];
        (round.from, round.until) = (round.from.min(from), round.until.max(until));
        round.count += 1;
        round.is_unread |= done.begun.is_unread;
        round.slowest = round.slowest.max(done.ms);
        if done.took == Took::Yes {
            round.lines = round.lines.zip(done.begun.lines).map(|(all, more)| all + more);
        } else {
            (round.not_taken, round.trouble) = (round.not_taken + 1, Some(done.took));
        }
        if round.passes.len() >= MOST_PASSES {
            round.passes.pop_front();
        }
        round.passes.push_back(done);
    }
    /// The last round that is over. `waits`: when those came that still wait for an answer.
    pub fn last_over(&self, now: i64, waits: &[i64]) -> Option<&Round> {
        let goes_on = |round: &Round| {
            let around = (round.from, round.until);
            self.rhythm.belongs(around, (now, now)) || waits.iter().any(|at| self.rhythm.belongs(around, (*at, *at)))
        };
        let last = self.all.len().checked_sub(1)?;
        self.all.iter().enumerate().rev().find(|(n, round)| *n < last || !goes_on(round)).map(|(_, round)| round)
    }
}

/// Which copies belong to one round, and when it began and was done.
pub type Its = (Range<usize>, (i64, i64));
pub fn in_rounds(copies: &[Copy], rhythm: Rhythm, until: impl Fn(&Copy) -> i64) -> Vec<Its> {
    let mut all: Vec<Its> = vec![];
    for (n, copy) in copies.iter().enumerate() {
        let one = (copy.came, until(copy));
        match all.last_mut().filter(|(_, round)| rhythm.belongs(*round, one)) {
            Some((its, round)) => (its.end, round.1) = (n + 1, round.1.max(one.1)),
            None => all.push((n..n + 1, one)),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::Begun;

    fn done(at: i64, lines: Option<usize>, took: Took) -> Done {
        Done { begun: Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines, bytes: 1, is_unread: false }, took, code: None, ms: 10, copy: true }
    }

    #[test]
    fn what_comes_shortly_after_one_another_is_one_round() {
        let mut rounds = Rounds::new(Rhythm::every(300_000), 2);
        rounds.add(done(1000, Some(5), Took::Yes));
        rounds.add(done(50_000, Some(7), Took::NotUnderstood));
        rounds.add(done(109_000, Some(3), Took::Yes));
        let round = &rounds.all[0];
        assert_eq!((rounds.all.len(), round.from, round.until, round.count, round.lines, round.not_taken, round.trouble), (1, 1000, 109_010, 3, Some(8), 1, Some(Took::NotUnderstood)));
        rounds.add(done(300_000, None, Took::Yes));
        rounds.add(done(600_000, Some(1), Took::NoAnswer));
        // Only the last two are kept. What was packed cannot be counted.
        assert_eq!(rounds.all.iter().map(|r| (r.from, r.lines)).collect::<Vec<_>>(), [(300_000, None), (600_000, Some(0))]);
        for n in 0..100 {
            rounds.add(done(600_000 + n, Some(1), Took::Yes));
        }
        assert_eq!((rounds.all[1].passes.len(), rounds.all[1].count, rounds.all[1].lines), (MOST_PASSES, 101, Some(100)));
    }

    /// The first part is done long after the second one, and then the third one comes.
    #[test]
    fn a_round_of_copies_goes_on_until_its_last_part_is_done() {
        let folder = crate::scratch::Scratch::new("rounds");
        for came in [0, 10_000, 150_000, 300_000] {
            std::fs::write(folder.path(&format!("{came}-1.ns.lines")), "").unwrap();
        }
        let all = crate::pass::copies(&folder.path("")).unwrap();
        let until = |copy: &Copy| copy.came + if copy.came == 0 { 100_000 } else { 10 };
        assert_eq!(in_rounds(&all, Rhythm::every(300_000), until), [(0..3, (0, 150_010)), (3..4, (300_000, 300_010))]);
    }
    /// The first one waited so long that two others were done before it. Nothing was missing in between.
    #[test]
    fn who_waited_for_long_stands_where_he_came() {
        let mut rounds = Rounds::new(Rhythm::every(5000), 3);
        let begins = |rounds: &Rounds| rounds.all.iter().map(|round| round.from).collect::<Vec<_>>();
        for at in [0, 35_000, 41_000] {
            rounds.add(done(at, Some(1), Took::Yes));
        }
        rounds.add(Done { ms: 40_000, ..done(5000, Some(1), Took::Yes) });
        assert_eq!(begins(&rounds), [5000, 35_000, 41_000]);
        // There is no room for one that is older than all of them.
        rounds.add(Done { ms: 50_000, ..done(1, Some(1), Took::Yes) });
        assert_eq!(begins(&rounds), [5000, 35_000, 41_000]);
        // It was cut off, and nobody knew that until the door was open again.
        rounds.add(Done { ms: 0, ..done(-100_000, Some(1), Took::CutOff) });
        rounds.add(done(46_000, Some(1), Took::Yes));
        assert_eq!(begins(&rounds), [35_000, 41_000, 46_000]);
    }

    /// The clock was two hours ahead, and somebody has set it right. What comes now is the newest, whatever its time says.
    #[test]
    fn after_the_clock_was_set_back_the_newest_is_what_came_last() {
        let (mut rounds, wrong) = (Rounds::new(Rhythm::every(5000), 4), 7_200_000);
        for at in [wrong, wrong + 5000, 0, 5000, 10_000] {
            rounds.add(done(at, Some(1), Took::Yes));
        }
        rounds.add(Done { ms: 9000, ..done(2600, Some(1), Took::Yes) });
        assert_eq!(rounds.all.iter().map(|round| round.from).collect::<Vec<_>>(), [wrong + 5000, 0, 2600, 10_000]);
        assert_eq!(rounds.all[2].count, 2);
        // The oldest one goes, and what came since then still fits into its own round.
        rounds.add(done(15_000, Some(1), Took::Yes));
        rounds.add(Done { ms: 13_000, ..done(2700, Some(1), Took::Yes) });
        assert_eq!(rounds.all.iter().map(|round| (round.from, round.count)).collect::<Vec<_>>(), [(0, 1), (2600, 3), (10_000, 1), (15_000, 1)]);
        // Half an hour, or two minutes, is enough. A little is not: the clock of a computer is set right by parts of a second all the time.
        for (back, newest) in [(1_800_000, 0), (120_000, 0), (30_000, 0)] {
            let mut rounds = Rounds::new(Rhythm::every(5000), 4);
            rounds.add(done(back, Some(1), Took::Yes));
            rounds.add(done(newest, Some(1), Took::Yes));
            assert_eq!(rounds.all.back().unwrap().from == newest, back > BACK, "{back}");
        }
    }

    #[test]
    fn a_round_counts_when_it_is_over() {
        let mut rounds = Rounds::new(Rhythm::every(300_000), 3);
        let from = |rounds: &Rounds, now, waits: &[i64]| rounds.last_over(now, waits).map(|round| round.from);
        assert_eq!(from(&rounds, 0, &[]), None);
        rounds.add(done(1000, Some(5), Took::Yes));
        assert_eq!([from(&rounds, 61_010, &[]), from(&rounds, 61_011, &[])], [None, Some(1000)]);
        // Another part of it still waits for its answer, however long that takes.
        assert_eq!(from(&rounds, 200_000, &[30_000]), None);
        rounds.add(done(301_000, Some(6), Took::Yes));
        assert_eq!([from(&rounds, 301_010, &[]), from(&rounds, 361_011, &[])], [Some(1000), Some(301_000)]);
        assert_eq!(from(&rounds, 400_000, &[330_000]), Some(1000), "the one before is over, whoever waits now");
    }

    /// Three batches, 4 seconds apart, every 12 seconds: there is never a longer pause, and still they are rounds.
    #[test]
    fn a_script_that_hardly_pauses_has_rounds_too() {
        let mut rounds = Rounds::new(Rhythm::every(12_000), 9);
        for n in 0..9 {
            // Its timer is not exact.
            rounds.add(done(n * 4000 - (n / 3) * 7, Some(5000), Took::Yes));
        }
        assert_eq!(rounds.all.iter().map(|round| round.lines).collect::<Vec<_>>(), [Some(15_000); 3]);
    }

    #[test]
    fn a_script_is_late_after_two_rounds_and_a_little_patience() {
        assert_eq!([5_000, 300_000, 14_400_000].map(|every| (Rhythm::every(every).together(), Rhythm::every(every).oldest())), [(2500, 15_000), (60_000, 660_000), (60_000, 28_860_000)]);
        // Or when somebody says so. What belongs together stays the same.
        let seldom = Rhythm::every(14_400_000).late_after(15_000_000).unwrap();
        assert_eq!((seldom.together(), seldom.oldest()), (60_000, 15_000_000));
        assert_eq!([(300_000, 360_000), (300_000, 360_001), (10_000, 15_000), (10_000, 15_001)].map(|(every, late)| Rhythm::every(every).late_after(late).is_some()), [false, true, false, true]);
    }
}
