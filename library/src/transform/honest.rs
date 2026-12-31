//! What came out of an app's own transform, next to what went in. So nothing that got lost on the way looks like the fault of the
//! source, and no number gets younger.
//!
//! Three things belong to the source, and a transform can only pass them on: the times, the names and the words for why there is
//! nothing. Whatever it says about them beyond that is not believed.
//!
//! Whoever got lost, or came back with less than before, leaves a mark: the lines that went in, with the word
//! `transform_left_out`. A mark gives no numbers. The step that sorts the answer looks at it only where a number is missing.
use super::{Broke, Column};
use crate::ask::{Clock, Field, Line, Stamp, value};
use crate::facts::{Reading, State};
use crate::reasons::{Facts, Gap, Kind};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// `given`: all lines that the transform was given. Those with a word of the source go on as they are, whatever it says about them.
pub(super) fn compared(given: Vec<Line>, mut after: Vec<Line>, columns: &[Column], new_names: bool, clock: Clock) -> Result<Vec<Line>, Broke> {
    // A time that did not come from the source is not believed. Then a line is as old as the oldest one, so no number gets younger.
    let (words, before): (Vec<Line>, Vec<Line>) = given.into_iter().partition(|l| l.why.is_some());
    let went_in = by_name(&before, columns.len(), clock);
    let everything = About::all(&before, 0..before.len(), columns.len(), clock);
    let only_a_word: HashSet<&str> = words.iter().map(|l| &*l.thing).filter(|name| !went_in.contains_key(*name)).collect();
    // A line with a word, or with numbers for somebody about whom the source gave only a word, is as if it had not come back.
    after.retain(|l| l.why.is_none() && !only_a_word.contains(&*l.thing));
    if new_names && after.is_empty() {
        // "Nobody was there" would be a lie: somebody was in the answer.
        return Err(Broke::Nothing);
    }
    let mut older = vec![];
    // The lines without a time, for each thing that also had others.
    let mut came_so = HashMap::new();
    for line in &mut after {
        // Whoever gives another number of values than there are places has not said what they are.
        line.values.resize(columns.len(), Field::NotThere);
        match went_in.get(&line.thing) {
            Some(mine) => {
                line.time = if mine.times.contains(&line.time) { line.time } else { mine.worst };
                // Without a time: did it come so, or has the transform dropped it? Only when it still is the line that came so.
                if line.time == Stamp::None && mine.worst != Stamp::None {
                    let came_so = came_so.entry(line.thing.clone()).or_insert_with(|| mine.without_a_time(&before));
                    if !came_so.contains(&mine.known_part(line)) {
                        line.time = mine.worst;
                    }
                }
                older.extend(what_is_older(line, mine, clock));
            }
            // Nobody knows which lines it was made of. So it has a time of its own only when it says which one.
            None if new_names => line.time = if line.time != Stamp::None && everything.times.contains(&line.time) { line.time } else { everything.worst },
            // Nobody has said that this can happen. So it is no name of the source, and nothing gets saved under it.
            None => *line = Line { thing: line.thing.clone(), series: None, time: Stamp::None, why: Some(Kind::TransformNewName), values: vec![Field::NotThere; columns.len()] },
        }
    }
    after.extend(older);
    let (strangers, mut after): (Vec<Line>, Vec<Line>) = after.into_iter().partition(|l| l.why.is_some());
    let came_out = by_name(&after, columns.len(), clock);
    // Did the source itself disagree somewhere? For a new name nobody knows out of which lines it was made.
    let mut disagreed_somewhere = None;
    for (thing, out) in &came_out {
        match went_in.get(thing) {
            Some(mine) => {
                who_took_it(&mut after, out, |n| mine.was_unreadable(&before, n, clock), |_| false);
                spoiled_by_two_lines(&mut after, out, clock, columns.len(), || mine.disagrees(&before, clock));
            }
            None => {
                who_took_it(&mut after, out, |n| everything.unreadable[n], |n| everything.numbers[n]);
                spoiled_by_two_lines(&mut after, out, clock, columns.len(), || {
                    *disagreed_somewhere.get_or_insert_with(|| went_in.values().any(|one| one.disagrees(&before, clock)))
                });
            }
        }
    }
    for (thing, mine) in &went_in {
        let lost = match came_out.get(thing) {
            // With new names nobody can say who was left out: it may stand in one of the new ones.
            None => !new_names,
            Some(out) => mine.has_more_than(out),
        };
        if lost {
            after.extend(mine.places.iter().map(|n| Line { why: Some(Kind::TransformLeftOut), ..before[*n].clone() }));
        }
    }
    after.extend(strangers);
    after.extend(words);
    Ok(after)
}

/// The lines after one more transform, together with what earlier ones have lost. What an earlier one has marked is not marked again,
/// or one line of the source would count twice. A new mark only adds what the first one does not know: a number that came in between.
pub(super) fn with_earlier(mut lines: Vec<Line>, mut aside: Vec<Line>) -> Vec<Line> {
    let is_mark = |l: &Line| l.why == Some(Kind::TransformLeftOut);
    let mut later: HashMap<Arc<str>, Option<Vec<Field>>> = aside.iter().filter(|l| is_mark(l)).map(|l| (l.thing.clone(), None)).collect();
    // Of several things that got lost in one place, the first one counts.
    let fill = |known: &mut [Field], more: &[Field]| {
        for (known, field) in known.iter_mut().zip(more).filter(|(known, _)| **known == Field::NotThere) {
            *known = *field;
        }
    };
    lines.retain(|line| {
        let Some(lost) = later.get_mut(&line.thing).filter(|_| is_mark(line)) else { return true };
        fill(lost.get_or_insert_with(|| vec![Field::NotThere; line.values.len()]), &line.values);
        false
    });
    for mark in aside.iter_mut().filter(|l| is_mark(l)) {
        if let Some(Some(lost)) = later.get(&mark.thing) {
            fill(&mut mark.values, lost);
        }
    }
    lines.extend(aside);
    lines
}

/// After new names nobody can say who was left out, or that no line was about somebody. Only that there is nothing now.
pub(crate) fn with_new_names(mut reading: Reading) -> Reading {
    for thing in &mut reading.things {
        if let State::Gap(gap) = &mut thing.state
            && matches!(gap.trouble.kind, Kind::NotThere | Kind::TransformLeftOut)
        {
            *gap = Gap::new(Kind::TransformGaveNone, Facts::default());
        }
    }
    reading
}

/// What some lines together say. All of them are about one thing, or they are all lines there are.
struct About {
    places: Vec<usize>,
    times: HashSet<Stamp>,
    best: Stamp,
    worst: Stamp,
    /// For each place of a line: the best time of whoever says something there.
    said: Vec<Option<Stamp>>,
    /// Does a number stand there, or something that is no number?
    numbers: Vec<bool>,
    unreadable: Vec<bool>,
}
impl About {
    fn all(lines: &[Line], places: impl Iterator<Item = usize>, columns: usize, clock: Clock) -> Self {
        let mut all = Self {
            places: vec![], times: HashSet::new(), best: Stamp::Unreadable, worst: Stamp::None, said: vec![None; columns], numbers: vec![false; columns],
            unreadable: vec![false; columns],
        };
        places.for_each(|place| all.add(place, &lines[place], clock));
        all
    }
    fn add(&mut self, place: usize, line: &Line, clock: Clock) {
        self.places.push(place);
        self.times.insert(line.time);
        self.best = clock.better(self.best, line.time);
        self.worst = clock.worse(self.worst, line.time);
        for (n, field) in line.values.iter().enumerate().filter(|(_, field)| **field != Field::NotThere) {
            self.said[n] = Some(self.said[n].map_or(line.time, |known| clock.better(known, line.time)));
            self.numbers[n] |= *field != Field::NoNumber;
            self.unreadable[n] |= *field == Field::NoNumber;
        }
    }
    /// What a line says in the places where the source said something about this name. Whatever a transform adds is left out.
    fn known_part(&self, line: &Line) -> (Option<Box<str>>, Vec<Field>) {
        let known = line.values.iter().zip(&self.said).map(|(field, said)| match field {
            // A program hears only that it is no number, not whose fault that is.
            Field::NotMade => Field::NoNumber,
            field if said.is_some() => *field,
            _ => Field::NotThere,
        });
        (line.series.clone(), known.collect())
    }
    fn without_a_time(&self, lines: &[Line]) -> HashSet<(Option<Box<str>>, Vec<Field>)> {
        self.places.iter().map(|place| &lines[*place]).filter(|l| l.time == Stamp::None).map(|l| self.known_part(l)).collect()
    }
    /// What would be said about this value without the transform.
    fn says(&self, lines: &[Line], n: usize, clock: Clock) -> Result<i64, Kind> {
        value(&self.places.iter().map(|place| clock.dated(&lines[*place])).collect::<Vec<_>>(), n)
    }
    /// Was there no number because of a line that nobody could read? Also when that line did not agree with another one.
    fn was_unreadable(&self, lines: &[Line], n: usize, clock: Clock) -> bool {
        matches!(self.says(lines, n, clock), Err(Kind::NoNumber | Kind::Different)) && self.unreadable[n]
    }
    fn disagrees(&self, lines: &[Line], clock: Clock) -> bool {
        self.places.len() > 1 && (0..self.said.len()).any(|n| self.says(lines, n, clock) == Err(Kind::Different))
    }
    /// Was its best time another one, or that of one of its values, or is a value gone?
    fn has_more_than(&self, after: &Self) -> bool {
        self.best != after.best || self.said.iter().zip(&after.said).any(|(before, after)| before.is_some() && before != after)
    }
}
fn by_name(lines: &[Line], columns: usize, clock: Clock) -> HashMap<Arc<str>, About> {
    let mut all = HashMap::new();
    for (place, line) in lines.iter().enumerate() {
        all.entry(line.thing.clone()).or_insert_with(|| About::all(lines, 0..0, columns, clock)).add(place, line, clock);
    }
    all
}

/// Whoever puts several lines into one may put an older number beside a newer one. It leaves this line then, and gets one with its own
/// time.
fn what_is_older(line: &mut Line, mine: &About, clock: Clock) -> Vec<Line> {
    let mut older: Vec<Line> = vec![];
    for (n, said) in mine.said.iter().enumerate() {
        let Some(time) = said.filter(|time| line.values[n] != Field::NotThere && clock.better(*time, line.time) != *time) else { continue };
        let place = older.iter().position(|l| l.time == time).unwrap_or_else(|| {
            older.push(Line { time, values: vec![Field::NotThere; line.values.len()], ..line.clone() });
            older.len() - 1
        });
        older[place].values[n] = std::mem::replace(&mut line.values[n], Field::NotThere);
    }
    older
}

/// Who took each number that is not there? `NotMade` stands for our transform.
fn who_took_it(after: &mut [Line], out: &About, was_unreadable: impl Fn(usize) -> bool, was_a_number: impl Fn(usize) -> bool) {
    for n in 0..out.said.len() {
        // When another line about it says something, nothing got lost here.
        let is_silent = out.said[n].is_none();
        // Asked for once at the most: a thing can have many lines.
        let was_unreadable = out.unreadable[n] && was_unreadable(n);
        for place in &out.places {
            let field = &mut after[*place].values[n];
            *field = match *field {
                Field::NoNumber if !was_unreadable => Field::NotMade,
                Field::NotThere if is_silent && was_a_number(n) => Field::NotMade,
                other => other,
            };
        }
    }
}
/// A value that a transform should have made, and that no line has for this name, is missing because of us.
pub(super) fn nobody_made(lines: &mut [Line], columns: &[Column]) {
    let counts = |l: &Line| l.why.is_none() && !l.thing.is_empty();
    for (n, _) in columns.iter().enumerate().filter(|(_, column)| column.made) {
        let is_made: HashSet<Arc<str>> = lines.iter().filter(|l| counts(l) && l.values[n] != Field::NotThere).map(|l| l.thing.clone()).collect();
        for line in lines.iter_mut().filter(|l| counts(l) && !is_made.contains(&l.thing)) {
            line.values[n] = Field::NotMade;
        }
    }
}
/// Two lines that do not agree now, although those of the source did.
fn spoiled_by_two_lines(after: &mut [Line], out: &About, clock: Clock, columns: usize, mut before: impl FnMut() -> bool) {
    if out.places.len() < 2 {
        return;
    }
    let ours: Vec<usize> = (0..columns).filter(|n| out.says(after, *n, clock) == Err(Kind::Different)).collect();
    if ours.is_empty() || before() {
        return;
    }
    for (place, n) in out.places.iter().flat_map(|place| ours.iter().map(move |n| (*place, *n))) {
        let field = &mut after[place].values[n];
        if *field != Field::NotThere {
            *field = Field::NotMade;
        }
    }
}
