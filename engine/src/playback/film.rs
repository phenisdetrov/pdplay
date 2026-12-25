//! The pictures around the position: a piece of the file without gaps. What is missing for the next moments is asked
//! for from a track.

use super::reader::{Order, Reel};
use crate::{
    error::Error,
    picture::Picture,
    track::{Advance, Place, SAME_TIME, Timed},
};
use std::{collections::VecDeque, mem, sync::Arc};

/// So many pictures are decoded ahead, unless they are for later than this.
const AHEAD: usize = 6;
const SECONDS_AHEAD: f64 = 1.0;
/// So many pictures from before the shown one are kept for a step back.
const RECENT: usize = 4;
/// What is kept for steps takes no more bytes than this on each side of the shown picture.
const LARGEST: usize = 256 << 20;
/// Pictures that are later than this are left out.
const LATE: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Forward,
    Backward,
}

#[derive(Default)]
pub struct Film {
    pictures: VecDeque<Arc<Picture>>,
    /// The one of the position. `None` while the first of them is yet to come.
    current: Option<usize>,
    /// What is on the screen. It stays when the film is replaced, until a picture of the new one is due.
    screen: Option<Arc<Picture>>,
    /// There are no other pictures up to here.
    known_until: f64,
    /// Whether nothing comes before the first one and after the last one.
    is_from_start: bool,
    is_to_end: bool,

    /// Where the position has gone, until its picture is there.
    goal: Option<Goal>,
    /// A step that waits for its picture.
    step: Option<Step>,
    /// The last step was back, so more pictures from before are needed.
    goes_back: bool,
    reading: Reading,
    failure: Option<Error>,
    /// The times of the pictures that have come to the position, until somebody takes them.
    shown: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Goal {
    time: f64,
    /// Whether a picture on the way there is better than none.
    with_first: bool,
}

/// What the track is doing.
#[derive(Default)]
enum Reading {
    /// It goes on after the last picture.
    #[default]
    On,
    Elsewhere,
    /// It looks for the picture of a time. `has_shown`: what is on the screen is from the way there.
    To {
        time: f64,
        has_shown: bool,
    },
    /// It looks for the picture of a time that is still to come, because it was too late for the ones before.
    Ahead {
        time: f64,
    },
    /// It gives those before the first one.
    Before(VecDeque<Arc<Picture>>),
}

/// What is missing.
enum Lack {
    Goal(Goal),
    Before,
    More,
    /// More, but there is no time for all of them.
    Ahead {
        time: f64,
    },
}

fn is_too_much<'a>(pictures: impl Iterator<Item = &'a Arc<Picture>>) -> bool {
    pictures.map(|picture| picture.bytes()).sum::<usize>() > LARGEST
}

impl Film {
    /// Of a file from its beginning, which is where a new track starts.
    pub fn new() -> Self {
        Self {
            goal: Some(Goal { time: 0.0, with_first: false }),
            reading: Reading::To { time: 0.0, has_shown: false },
            ..Default::default()
        }
    }

    pub fn screen(&self) -> Option<&Arc<Picture>> {
        self.screen.as_ref()
    }

    /// Whether the picture of the position is still to come.
    pub fn is_waiting(&self) -> bool {
        self.goal.is_some()
    }

    pub fn has_step(&self) -> bool {
        self.step.is_some()
    }

    /// Whether there is enough to go on for a while.
    pub fn is_fed(&self, position: f64) -> bool {
        self.is_to_end || self.ahead() > 0 || self.known_until >= position + SECONDS_AHEAD
    }

    /// Whether the file has no picture of its own for this position, as far as is known.
    pub fn is_bare(&self, position: f64) -> bool {
        let end = self.pictures.back().map_or(f64::NEG_INFINITY, |last| last.end());
        let is_known = self.is_to_end || self.known_until >= position;
        self.goal.is_none() && is_known && self.ahead() == 0 && end <= position
    }

    pub fn is_over(&self, position: f64) -> bool {
        self.is_to_end && self.is_bare(position)
    }

    pub fn failure(&self) -> Option<&Error> {
        self.failure.as_ref()
    }

    fn after(&self) -> usize {
        self.current.map_or(0, |current| current + 1)
    }

    fn ahead(&self) -> usize {
        self.pictures.len() - self.after()
    }

    // ---- moving

    fn show(&mut self, index: usize) {
        self.current = Some(index);
        self.shown.push(self.pictures[index].time);
        self.screen = Some(self.pictures[index].clone());
    }

    /// The times of the pictures that the position has come to since the last call.
    pub fn take_shown(&mut self) -> impl Iterator<Item = f64> {
        self.shown.drain(..)
    }

    /// Moves to another time. The picture on the screen stays until that of the new time is there.
    pub fn go_to(&mut self, time: f64, with_first: bool) {
        (self.step, self.goes_back) = (None, false);
        self.goal = Some(Goal { time, with_first });
        if let Some(index) = self.find(time) {
            self.goal = None;
            self.show(index);
        }
    }

    /// The picture of a time if it is here.
    fn find(&self, time: f64) -> Option<usize> {
        let after = self.pictures.iter().position(|picture| picture.time > time + SAME_TIME);
        match after {
            Some(0) => self.is_from_start.then_some(0),
            Some(after) => Some(after - 1),
            None if self.is_to_end || time < self.known_until => self.pictures.len().checked_sub(1),
            None => None,
        }
    }

    /// Moves on with the position.
    pub fn advance(&mut self, position: f64, runs: bool) {
        if runs {
            (self.step, self.goes_back) = (None, false);
        }
        // In a paused file any of them may be stepped back to.
        self.forget_before(if runs { RECENT } else { usize::MAX });
        let next = |film: &Self| film.pictures.get(film.after()).map(|next| next.time);
        // A step starts at the picture that was seen, wherever the position is.
        while self.goal.is_none() && self.step.is_none() && next(self).is_some_and(|time| time <= position + SAME_TIME)
        {
            self.show(self.after());
        }
    }

    fn forget_before(&mut self, count: usize) {
        while let Some(current) = self
            .current
            .filter(|current| *current > count || *current > 1 && is_too_much(self.pictures.iter().take(*current)))
        {
            self.pictures.pop_front();
            (self.current, self.is_from_start) = (Some(current - 1), false);
        }
    }

    fn forget_after(&mut self) {
        while self.ahead() > 1 && is_too_much(self.pictures.iter().skip(self.after())) {
            self.pictures.pop_back();
            (self.reading, self.is_to_end) = (Reading::Elsewhere, false);
            self.known_until = self.pictures.back().map_or(0.0, |last| last.time);
        }
    }

    /// Asks for the picture before or after the one that is seen, which is not always the last one that became due.
    pub fn step(&mut self, step: Step, seen: Option<&Arc<Picture>>) {
        self.step = Some(step);
        let Some(seen) = seen.filter(|_| self.goal.is_none()) else { return };
        match self.pictures.iter().position(|picture| Arc::ptr_eq(picture, seen)) {
            Some(index) if self.current == Some(index) => {}
            Some(index) => self.show(index),
            None => self.goal = Some(Goal { time: seen.time, with_first: false }),
        }
    }

    /// Does the step that waits, if its picture is there, and tells when the picture starts that is shown then.
    pub fn take_step(&mut self) -> Option<f64> {
        let step = self.step.filter(|_| self.goal.is_none())?;
        self.goes_back = step == Step::Backward;
        match (step, self.current) {
            (Step::Forward, _) if self.ahead() > 0 => self.show(self.after()),
            (Step::Forward, _) if !self.is_to_end => return None,
            (Step::Backward, Some(current @ 1..)) => {
                self.show(current - 1);
                self.forget_after();
            }
            (Step::Backward, Some(0)) if !self.is_from_start => return None,
            _ => {}
        }
        self.step = None;
        self.screen.as_ref().map(|picture| picture.time)
    }

    // ---- reading

    fn lack(&self, position: f64, runs: bool) -> Option<Lack> {
        if let Some(goal) = self.goal {
            return Some(Lack::Goal(goal));
        }
        let before = self.pictures.iter().take(self.current.unwrap_or(0)).map(|picture| picture.bytes());
        if self.goes_back && !self.is_from_start && before.sum::<usize>() < LARGEST / 2 {
            return Some(Lack::Before);
        }
        if self.is_to_end {
            return None;
        }
        if self.step == Some(Step::Forward) {
            return Some(Lack::More);
        }
        let reached = self.pictures.back().map_or(self.known_until, |last| last.end().max(self.known_until));
        let late = position - reached;
        if runs && self.ahead() == 0 && late > LATE {
            return Some(Lack::Ahead { time: position + late });
        }
        (self.ahead() < AHEAD && self.known_until < position + SECONDS_AHEAD).then_some(Lack::More)
    }
}

impl Reel<Picture> for Film {
    fn lacks(&self, position: f64, runs: bool) -> bool {
        self.lack(position, runs).is_some()
    }

    fn order(&mut self, position: f64, runs: bool, leads_to: &dyn Fn(f64) -> bool) -> Option<Order> {
        let (reading, place) = match (self.lack(position, runs)?, &self.reading) {
            (Lack::Goal(goal), Reading::To { time, .. }) if *time == goal.time => return Some(Order::GoOn),
            (Lack::Goal(Goal { time, with_first }), reading) => {
                let has_shown = leads_to(time);
                // If each place gave way to the next one at once, nothing would change during a quick drag.
                if matches!(reading, Reading::To { has_shown: false, .. }) && !has_shown {
                    return Some(Order::GoOn);
                }
                (Reading::To { time, has_shown }, Place::At { time, with_first })
            }
            (Lack::Before, Reading::Before(_)) => return Some(Order::GoOn),
            (Lack::Before, _) => {
                let first = self.pictures.front().map_or(0.0, |first| first.time);
                (Reading::Before(VecDeque::new()), Place::Before(first))
            }
            (Lack::More, Reading::On) | (_, Reading::Ahead { .. }) => return Some(Order::GoOn),
            (Lack::More, _) => {
                let last = self.pictures.back().map_or(self.known_until, |last| last.time);
                (Reading::On, Place::After(last))
            }
            (Lack::Ahead { time }, _) => (Reading::Ahead { time }, Place::At { time, with_first: false }),
        };
        self.reading = reading;
        Some(Order::Go(place))
    }

    fn receive(&mut self, result: Result<Advance<Picture>, Error>) {
        let advance = result.unwrap_or_else(|error| {
            self.failure = Some(error);
            Advance::End
        });
        match mem::replace(&mut self.reading, Reading::Elsewhere) {
            Reading::On => {
                self.reading = Reading::On;
                match advance {
                    Advance::Item(picture) => self.append(picture),
                    Advance::Nothing(until) => self.known_until = self.known_until.max(until),
                    Advance::End => self.is_to_end = true,
                    Advance::First(_) => {}
                }
            }
            Reading::To { time, mut has_shown } => {
                match advance {
                    Advance::First(picture) => has_shown |= self.show_first(picture),
                    Advance::Nothing(until) if until <= time => {}
                    // The position has moved to a picture that was here.
                    _ if self.goal.is_none() => return,
                    advance => {
                        self.goal = self.goal.filter(|goal| goal.time != time);
                        self.replace(advance, time);
                        if !self.pictures.is_empty() {
                            self.show(0);
                        }
                        return;
                    }
                }
                self.reading = Reading::To { time, has_shown };
            }
            Reading::Ahead { time } => match advance {
                _ if self.goal.is_some() => {}
                Advance::First(_) => self.reading = Reading::Ahead { time },
                Advance::Nothing(until) if until <= time => self.reading = Reading::Ahead { time },
                advance => self.replace(advance, time),
            },
            Reading::Before(mut found) => match advance {
                Advance::Item(picture) => {
                    found.push_back(Arc::new(picture));
                    while found.len() > 1 && is_too_much(found.iter()) {
                        found.pop_front();
                    }
                    self.reading = Reading::Before(found);
                }
                Advance::End => {
                    self.is_from_start = found.is_empty();
                    self.current = self.current.map(|current| current + found.len());
                    found.append(&mut self.pictures);
                    self.pictures = found;
                }
                _ => self.reading = Reading::Before(found),
            },
            Reading::Elsewhere => {}
        }
    }
}

impl Film {
    fn append(&mut self, picture: Picture) {
        if self.pictures.back().is_none_or(|last| picture.time > last.time + SAME_TIME) {
            self.known_until = self.known_until.max(picture.time);
            self.pictures.push_back(Arc::new(picture));
        }
    }

    /// Starts a new film with what is there at another time.
    fn replace(&mut self, found: Advance<Picture>, time: f64) {
        self.pictures.clear();
        (self.current, self.known_until, self.reading) = (None, time, Reading::On);
        (self.is_from_start, self.is_to_end) = (time <= 0.0, false);
        match found {
            Advance::Item(picture) | Advance::First(picture) => self.append(picture),
            Advance::Nothing(until) => self.known_until = until,
            Advance::End => self.is_to_end = true,
        }
    }

    /// Shows a picture from the way to the goal, unless what is on the screen is nearer to it.
    fn show_first(&mut self, picture: Picture) -> bool {
        let Some(goal) = self.goal else { return false };
        let nearer = picture.time - SAME_TIME..goal.time + SAME_TIME;
        let is_nearer = self.screen.as_ref().is_none_or(|screen| !nearer.contains(&screen.time));
        if is_nearer {
            self.screen = Some(Arc::new(picture));
        }
        is_nearer
    }
}
