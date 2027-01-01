//! A script comes again and again, each time with all it has: that is a round. It can be one pass or several.
use super::journal::Done;
use super::took::Took;
use std::collections::VecDeque;

/// How often a script comes, in thousandths of a second. Somebody who knows its timer says it in the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rhythm(pub i64);
impl Rhythm {
    /// So far apart two passes of one round can be.
    pub fn together(self) -> i64 {
        (self.0 / 2).clamp(1, 60_000)
    }
    /// When nothing has come for so long, it is late: two rounds, and a little patience.
    pub fn oldest(self) -> i64 {
        self.0.saturating_mul(2).saturating_add(self.0.min(60_000))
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
    /// What the database took. Nothing: something was packed, so nobody can count it.
    pub lines: Option<usize>,
    pub not_taken: usize,
    pub slowest: i64,
    /// The last one that the database did not take.
    pub trouble: Option<Took>,
}
/// So many passes of a round are kept one by one.
const MOST_PASSES: usize = 50;

/// The last rounds of one script, the newest at the end.
pub struct Rounds {
    rhythm: Rhythm,
    most: usize,
    pub all: VecDeque<Round>,
}
impl Rounds {
    pub fn new(rhythm: Rhythm, most: usize) -> Self {
        Self { rhythm, most: most.max(1), all: VecDeque::new() }
    }
    pub fn add(&mut self, done: Done) {
        let (from, until) = (done.begun.at, done.begun.at + done.ms);
        // Passes can overlap, so the one that begins first can be done last.
        let fits = |round: &&mut Round| from - round.until <= self.rhythm.together() && round.from - until <= self.rhythm.together();
        let round = match self.all.back_mut().filter(|round| fits(round)) {
            Some(round) => round,
            None => {
                if self.all.len() >= self.most {
                    self.all.pop_front();
                }
                self.all.push_back(Round { passes: VecDeque::new(), from, until, count: 0, lines: Some(0), not_taken: 0, slowest: 0, trouble: None });
                let last = self.all.len() - 1;
                &mut self.all[last]
            }
        };
        (round.from, round.until) = (round.from.min(from), round.until.max(until));
        round.count += 1;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::Begun;

    fn done(at: i64, lines: Option<usize>, took: Took) -> Done {
        Done { begun: Begun { id: format!("{at}-0"), from: Some("disks".into()), at, lines, bytes: 1 }, took, code: None, ms: 10, copy: true }
    }

    #[test]
    fn what_comes_shortly_after_one_another_is_one_round() {
        let mut rounds = Rounds::new(Rhythm(300_000), 2);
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

    #[test]
    fn a_script_is_late_after_two_rounds_and_a_little_patience() {
        assert_eq!([5_000, 300_000, 14_400_000].map(|every| (Rhythm(every).together(), Rhythm(every).oldest())), [(2500, 15_000), (60_000, 660_000), (60_000, 28_860_000)]);
    }
}
