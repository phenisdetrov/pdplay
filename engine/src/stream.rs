//! A track that is read from the packets of a file. Decoding can start only at a keyframe, so every place is reached in
//! the same way: from the last keyframe before it on, everything is decoded, and what is not wanted is dropped.

use crate::{
    error::Error,
    track::{Advance, Piece, Place, SAME_TIME, Timed, Track},
};
use std::{
    collections::{HashMap, VecDeque},
    mem,
};

/// Packets that belong to the same time are not further apart in the file than this. When so much of the other streams
/// follows, this one has nothing there.
const SPREAD: f64 = 10.0;
/// Some files do not say which packets are keyframes. Not more than this is looked through for one.
const LONGEST_SEARCH: f64 = 30.0;
/// Without a list of the keyframes: this far ahead decoding on is faster than starting anew.
const NEAR_AHEAD: f64 = 1.0;
/// This close to the wanted place nothing is left out on the way to it: the next one may be a little before.
const NEAR: f64 = 0.1;
/// The halves of an interlaced picture may be separate packets, no further from each other than this.
const HALF: f64 = 0.025;
/// So many things are finished at a time: the graphics card would be idle in between if it was waited for each.
const FINISHED_AT_ONCE: usize = 3;

/// A stream of a file and its decoder.
pub trait Stream: Send {
    type Data: Send;
    /// Something decoded that may be dropped cheaply.
    type Frame: Clone + Send;
    /// The same in the form for playing.
    type Item: Timed + Clone + Send;

    /// The next packet of any stream, `None` at the end of the file.
    fn read(&mut self) -> Result<Option<Packet<Self::Data>>, Error>;
    /// Reads on from a place that is not after this one, if it can.
    fn seek(&mut self, seconds: f64) -> Result<(), Error>;
    /// Whether decoding can start only from the beginning of the file.
    fn has_one_start(&self) -> bool {
        false
    }
    /// What tells the last keyframe before `seconds` from the others, if the file lists them up to there.
    fn keyframe(&self, _seconds: f64) -> Option<usize> {
        None
    }

    /// `None` tells that nothing follows.
    fn send(&mut self, data: Option<&Self::Data>) -> Result<(), Error>;
    fn receive(&mut self) -> Result<Received<Self::Frame>, Error>;
    /// Forgets everything sent so far.
    fn flush(&mut self);
    /// Whether to leave out what nothing else is decoded from.
    fn leave_out(&mut self, _leave_out: bool) {}

    fn finish(&mut self, frame: Self::Frame, time: f64, duration: f64) -> Result<Self::Item, Error>;
    /// Whether it is finished indeed. A patient caller waits for that.
    fn is_finished(&self, _item: &Self::Item, _is_patient: bool) -> Result<bool, Error> {
        Ok(true)
    }
    /// After a failure: whether there is another decoder to go on with, which starts anew then.
    fn fall_back(&mut self) -> Result<bool, Error> {
        Ok(false)
    }
}

pub struct Packet<D> {
    /// `None` when it belongs to another stream.
    pub data: Option<D>,
    /// Whether decoding can start from it.
    pub is_key: bool,
    /// When it is decoded and when it is played, if the file says so.
    pub decoded_at: Option<f64>,
    pub played_at: Option<f64>,
    /// 0 when it is not known.
    pub duration: f64,
    pub stream: u32,
    /// What tells it from others of the stream with the same time.
    pub place: i64,
    pub is_sound: bool,
    pub bytes: u64,
}

impl<D> Packet<D> {
    fn time(&self) -> Option<f64> {
        self.played_at.or(self.decoded_at)
    }
}

pub enum Received<F> {
    /// Without a time it follows the one before.
    Frame {
        frame: F,
        time: Option<f64>,
        duration: f64,
    },
    /// More packets have to be sent.
    Hungry,
    End,
}

/// How much earlier than at the wanted place to start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lead {
    /// For counting what the file takes there.
    pub reading: f64,
    /// For what builds upon what comes before it.
    pub decoding: f64,
}

pub struct Streamed<S: Stream> {
    stream: S,
    lead: Lead,
    phase: Phase,
    place: Place,
    goal: Goal,

    /// Packets of the stream that are read but not decoded.
    packets: VecDeque<Packet<S::Data>>,
    has_read_all: bool,
    /// How far the other streams are read.
    others: f64,
    /// Where the next packet of a stream belongs that does not say it.
    next_times: HashMap<u32, f64>,
    read_from: f64,
    pieces: Vec<Piece>,

    /// The times of what the decoder has got but not given.
    inside: Vec<f64>,
    sent_until: f64,
    /// Where decoding started, or the last keyframe after that.
    keyframe: f64,
    /// Everything that was left out starts before this.
    left_out: f64,
    is_leaving_out: bool,
    /// The decoder was told that nothing follows.
    is_drained: bool,
    /// The end of the last thing out of the decoder, or the start of the first one to come.
    decoded_until: f64,
    /// What is there at the wanted time if nothing else is.
    candidate: Option<Candidate<S>>,
    /// What is finished, or nearly.
    line: VecDeque<Finished<S::Item>>,
    /// The last item that was given since `go`, except on the way.
    given: Option<S::Item>,
    /// The time of the last item of all that were given since decoding started.
    given_until: f64,
    is_over: bool,

    has_decoded: bool,
    /// Damaged pieces are passed over, but they are a failure when the file has no others.
    damage: Option<Error>,
    /// What has ended the reading before the end of the file.
    failure: Option<Error>,
}

#[derive(Clone, Copy)]
enum Phase {
    /// Has to go this much back from the goal. `takes_any`: a start that is not a keyframe is better than none.
    Seek {
        back: f64,
        takes_any: bool,
    },
    /// Reads up to the goal to find the last keyframe before it.
    Search {
        back: f64,
        has_start: bool,
    },
    Run,
}

/// What is wanted of all that is decoded.
#[derive(Clone, Copy)]
struct Goal {
    at: Option<f64>,
    after: f64,
    before: f64,
    with_first: bool,
    /// Decoding starts from the last keyframe up to here.
    start: f64,
}

impl Goal {
    fn of(place: Place) -> Self {
        let all = Self { at: None, after: f64::NEG_INFINITY, before: f64::INFINITY, with_first: false, start: 0.0 };
        match place {
            Place::At { time, with_first } => Self { at: Some(time), with_first, start: time, ..all },
            Place::After(time) => Self { after: time, start: time, ..all },
            Place::Before(time) => Self { before: time, start: time - 2.0 * SAME_TIME, ..all },
        }
    }
}

#[derive(Clone)]
struct Decoded<F> {
    frame: F,
    time: f64,
    duration: f64,
}

enum Candidate<S: Stream> {
    Decoded(Decoded<S::Frame>),
    /// Finished for another place.
    Finished(S::Item),
}

impl<S: Stream> Candidate<S> {
    fn time(&self) -> f64 {
        match self {
            Self::Decoded(decoded) => decoded.time,
            Self::Finished(item) => item.time(),
        }
    }
}

struct Finished<T> {
    item: T,
    /// Whether it is only on the way to the wanted time.
    is_first: bool,
}

impl<S: Stream> Streamed<S> {
    /// Gives everything from the beginning, unless it is told to go elsewhere.
    pub fn new(stream: S, lead: Lead) -> Self {
        let place = Place::After(f64::NEG_INFINITY);
        Self {
            stream,
            lead,
            phase: Phase::Run,
            place,
            goal: Goal::of(place),
            packets: VecDeque::new(),
            has_read_all: false,
            others: f64::NEG_INFINITY,
            next_times: HashMap::new(),
            read_from: 0.0,
            pieces: Vec::new(),
            inside: Vec::new(),
            sent_until: f64::NEG_INFINITY,
            keyframe: 0.0,
            left_out: f64::NEG_INFINITY,
            is_leaving_out: false,
            is_drained: false,
            decoded_until: f64::NEG_INFINITY,
            candidate: None,
            line: VecDeque::new(),
            given: None,
            given_until: f64::NEG_INFINITY,
            is_over: false,
            has_decoded: false,
            damage: None,
            failure: None,
        }
    }

    /// Whether the stream has a single packet. Only for a track that has not been read yet.
    pub fn is_single(&mut self) -> Result<bool, Error> {
        while self.packets.len() < 2 && !self.has_read_all {
            self.read();
        }
        match self.failure.take() {
            Some(error) => Err(error),
            None => Ok(self.packets.len() < 2),
        }
    }

    // ---- reading

    fn read(&mut self) {
        match self.stream.read() {
            Ok(Some(packet)) => {
                self.count(&packet);
                if packet.data.is_some() {
                    self.packets.push_back(packet);
                } else if let Some(time) = packet.decoded_at.or(packet.played_at) {
                    self.others = self.others.max(time);
                }
            }
            Ok(None) => self.has_read_all = true,
            Err(error) => (self.has_read_all, self.failure) = (true, Some(error)),
        }
    }

    fn count(&mut self, packet: &Packet<S::Data>) {
        let next = self.next_times.entry(packet.stream).or_insert(self.read_from);
        let time = packet.time().unwrap_or(*next);
        *next = time + packet.duration;
        let Packet { stream, place, is_sound, bytes, .. } = *packet;
        self.pieces.push(Piece { stream, place, is_sound, time, bytes });
    }

    /// Starts anew for the goal.
    fn restart(&mut self) {
        self.phase = Phase::Seek { back: self.lead.reading.max(self.lead.decoding), takes_any: false };
        (self.candidate, self.given, self.is_over) = (None, None, false);
        self.given_until = f64::NEG_INFINITY;
        self.line.clear();
    }

    fn seek(&mut self, back: f64, takes_any: bool) {
        self.read_from = (self.goal.start - back).max(0.0);
        // If it cannot, what comes before the goal is dropped all the same.
        let _ = self.stream.seek(self.read_from);
        self.stream.flush();
        self.packets.clear();
        self.next_times.clear();
        self.inside.clear();
        (self.has_read_all, self.is_drained, self.is_leaving_out, self.failure) = (false, false, false, None);
        (self.others, self.sent_until, self.left_out) = (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        self.phase = Phase::Search { back, has_start: takes_any };
        if self.stream.has_one_start() {
            // There is nothing to look for, and the packets up to the goal need not be kept.
            (self.phase, self.read_from, self.keyframe) = (Phase::Run, 0.0, 0.0);
            self.decoded_until = f64::NEG_INFINITY;
        }
    }

    fn search(&mut self, back: f64, mut has_start: bool) {
        let goal = (self.goal.start - self.lead.decoding).max(0.0);
        let count = self.packets.len();
        self.read();
        let mut is_past = self.has_read_all || self.others > goal + NEAR_AHEAD;
        if let Some(packet) = self.packets.get(count) {
            let is_start = packet.is_key && packet.time().is_none_or(|time| time <= goal + SAME_TIME);
            has_start |= is_start;
            is_past |= packet.decoded_at.or(packet.played_at).map_or(has_start, |time| time > goal);
            if is_start {
                self.packets.drain(..count);
            }
        }
        self.phase = if !is_past {
            Phase::Search { back, has_start }
        } else if has_start || self.read_from == 0.0 {
            self.decoded_until = self.packets.front().and_then(Packet::time).unwrap_or(f64::NEG_INFINITY);
            self.keyframe = self.read_from;
            Phase::Run
        } else if back > LONGEST_SEARCH && !self.packets.is_empty() {
            Phase::Seek { back: self.lead.reading.max(self.lead.decoding), takes_any: true }
        } else {
            Phase::Seek { back: (back * 2.0).max(1.0), takes_any: false }
        };
    }

    // ---- decoding

    fn run(&mut self) -> Result<(), Error> {
        self.give_first()?;
        match self.stream.receive() {
            Ok(Received::Frame { frame, time, duration }) => {
                self.has_decoded = true;
                let time =
                    time.unwrap_or(if self.decoded_until.is_finite() { self.decoded_until } else { self.read_from });
                self.sort(Decoded { frame, time, duration })
            }
            Ok(Received::Hungry | Received::End) => self.feed(),
            Err(error) => {
                self.recover(error)?;
                if matches!(self.phase, Phase::Run) { self.feed() } else { Ok(()) }
            }
        }
    }

    fn feed(&mut self) -> Result<(), Error> {
        if let Some(packet) = self.packets.pop_front() {
            return self.send(packet);
        }
        if !self.has_read_all {
            self.read();
            // The decoder keeps the last pictures until it knows that nothing follows them.
            if self.packets.is_empty() && !self.is_drained && self.others - SPREAD > self.sent_until {
                return self.drain();
            }
            if self.goal.at.is_some_and(|time| self.nothing_until() > time) {
                return self.take_candidate();
            }
            return Ok(());
        }
        if !self.is_drained {
            return self.drain();
        }
        self.is_over = true;
        self.take_candidate()
    }

    fn drain(&mut self) -> Result<(), Error> {
        self.is_drained = true;
        self.stream.send(None).or_else(|error| self.recover(error))
    }

    fn send(&mut self, packet: Packet<S::Data>) -> Result<(), Error> {
        if mem::take(&mut self.is_drained) {
            // It goes on after a long gap.
            self.stream.flush();
            self.inside.clear();
        }
        // The second half of an interlaced picture may have no time, and goes the way of the first one.
        if let Some(time) = packet.played_at {
            let goal = self.goal.at.unwrap_or(self.goal.after);
            // A later one comes before the goal too.
            let is_needless = self.inside.iter().any(|other| *other > time && *other <= goal);
            self.is_leaving_out = time < goal - NEAR && is_needless;
            if self.is_leaving_out {
                self.left_out = self.left_out.max(time + HALF);
            }
            self.inside.push(time);
        }
        self.sent_until = packet.time().unwrap_or(self.sent_until).max(self.sent_until);
        if packet.is_key {
            self.keyframe = self.sent_until;
        }
        self.stream.leave_out(self.is_leaving_out);
        self.stream.send(packet.data.as_ref()).or_else(|error| self.recover(error))
    }

    fn recover(&mut self, error: Error) -> Result<(), Error> {
        if !self.stream.fall_back()? {
            self.damage = Some(error);
            return Ok(());
        }
        if let Some(given) = &self.given {
            let place = Place::After(given.time());
            self.goal = Goal { before: self.goal.before, ..Goal::of(place) };
        } else {
            self.goal = Goal::of(self.place);
        }
        self.restart();
        Ok(())
    }

    /// Decides what to do with something decoded.
    fn sort(&mut self, decoded: Decoded<S::Frame>) -> Result<(), Error> {
        let (time, end) = (decoded.time, decoded.time + decoded.duration);
        let start = mem::replace(&mut self.decoded_until, end);
        self.inside.retain(|inside| *inside > time);
        if time <= self.goal.after + SAME_TIME {
            return Ok(());
        }
        let is_past = time >= self.goal.before - SAME_TIME;
        let has_passed = is_past || self.goal.at.is_some_and(|at| time > at + SAME_TIME);
        let has_found = self.candidate.is_some() || self.given.is_some() || !self.line.is_empty();
        if has_passed && !has_found && start.is_finite() && start <= self.goal.start + SAME_TIME {
            // The keyframe could not be decoded, or is not where the file says.
            self.goal.start = start - 2.0 * SAME_TIME;
            self.restart();
            return Ok(());
        }
        if is_past {
            self.is_over = true;
            return Ok(());
        }
        let Some(at) = self.goal.at else { return self.finish(decoded, false) };
        if time > at + SAME_TIME {
            self.take_candidate()?;
            self.finish(decoded, false)
        } else if end > at + SAME_TIME && !self.is_followed(time, at) {
            (self.goal.at, self.candidate) = (None, None);
            self.finish(decoded, false)
        } else {
            self.candidate = Some(Candidate::Decoded(decoded));
            Ok(())
        }
    }

    /// Whether something else comes after `time`, up to `until`. Files tell the times better than the durations.
    fn is_followed(&mut self, time: f64, until: f64) -> bool {
        while self.packets.is_empty() && !self.has_read_all && self.others - SPREAD < time {
            self.read();
        }
        let next = self.packets.front().and_then(|packet| packet.played_at);
        let mut times = self.inside.iter().chain(&next);
        times.any(|other| (time + SAME_TIME..until + SAME_TIME).contains(other))
    }

    /// Nothing comes between it and the goal.
    fn take_candidate(&mut self) -> Result<(), Error> {
        self.goal.at = None;
        match self.candidate.take() {
            Some(Candidate::Decoded(decoded)) => self.finish(decoded, false),
            Some(Candidate::Finished(item)) => {
                self.line.push_back(Finished { item, is_first: false });
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// The nearest thing on the way there that is at hand, if that is wanted.
    fn give_first(&mut self) -> Result<(), Error> {
        let Some(candidate) = self.candidate.as_ref().filter(|_| self.goal.with_first && self.line.is_empty()) else {
            return Ok(());
        };
        self.goal.with_first = false;
        match candidate {
            candidate if candidate.time() <= self.given_until + SAME_TIME => {}
            Candidate::Decoded(decoded) => return self.finish(decoded.clone(), true),
            Candidate::Finished(item) => self.line.push_back(Finished { item: item.clone(), is_first: true }),
        }
        Ok(())
    }

    fn finish(&mut self, Decoded { frame, time, duration }: Decoded<S::Frame>, is_first: bool) -> Result<(), Error> {
        match self.stream.finish(frame, time, duration) {
            Ok(item) => {
                self.line.push_back(Finished { item, is_first });
                Ok(())
            }
            Err(error) => self.recover(error),
        }
    }

    /// The first finished item. It is waited for only when nothing else can be done meanwhile.
    fn take_finished(&mut self) -> Result<Option<Finished<S::Item>>, Error> {
        let Some(first) = self.line.front() else { return Ok(None) };
        let is_patient = self.is_over || self.line.len() >= FINISHED_AT_ONCE;
        match self.stream.is_finished(&first.item, is_patient) {
            Ok(true) => Ok(self.line.pop_front()),
            Ok(false) => Ok(None),
            Err(error) => self.recover(error).map(|()| None),
        }
    }

    fn nothing_until(&self) -> f64 {
        if self.is_drained && self.packets.is_empty() { self.others - SPREAD } else { f64::NEG_INFINITY }
    }

    fn step(&mut self) -> Result<Advance<S::Item>, Error> {
        if let Some(Finished { item, is_first }) = self.take_finished()? {
            self.given_until = item.time();
            if is_first {
                return Ok(Advance::First(item));
            }
            self.given = Some(item.clone());
            return Ok(Advance::Item(item));
        }
        if self.is_over && self.line.is_empty() {
            let failure = self.failure.take().or(self.damage.take().filter(|_| !self.has_decoded));
            return failure.map_or(Ok(Advance::End), Err);
        }
        match self.phase {
            Phase::Seek { back, takes_any } => self.seek(back, takes_any),
            Phase::Search { back, has_start } => self.search(back, has_start),
            Phase::Run => self.run()?,
        }
        let is_empty = self.line.is_empty() && self.candidate.is_none();
        Ok(Advance::Nothing(if is_empty { self.nothing_until() } else { f64::NEG_INFINITY }))
    }
}

impl<S: Stream> Track<S::Item> for Streamed<S> {
    fn go(&mut self, place: Place) {
        let goes_on = matches!(place, Place::At { time, .. } if self.leads_to(time));
        (self.place, self.goal) = (place, Goal::of(place));
        let Place::At { time, .. } = place else { return self.restart() };
        if !goes_on {
            return self.restart();
        }
        // Of what is there already, only what the place needs. What was on the way to the last one is on the way to
        // this too.
        let first = self.line.pop_front_if(|finished| finished.is_first).filter(|_| self.goal.with_first);
        if let Some(item) = self.given.take() {
            self.line.push_front(Finished { item, is_first: false });
        }
        while self.line.get(1).is_some_and(|next| next.item.time() <= time + SAME_TIME) {
            self.line.pop_front();
        }
        if self.line.len() == 1 {
            let (start, end) = (self.line[0].item.time(), self.line[0].item.end());
            if end <= time + SAME_TIME || self.is_followed(start, time) {
                self.candidate = self.line.pop_front().map(|finished| Candidate::Finished(finished.item));
            }
        }
        if !self.line.is_empty() {
            self.goal.at = None;
        }
        first.into_iter().for_each(|first| self.line.push_front(first));
    }

    fn advance(&mut self, pieces: &mut Vec<Piece>) -> Result<Advance<S::Item>, Error> {
        let result = self.step();
        pieces.append(&mut self.pieces);
        result
    }

    fn leads_to(&self, time: f64) -> bool {
        if !matches!(self.phase, Phase::Run) || self.is_over || self.goal.before.is_finite() {
            return false;
        }
        let finished = self.line.iter().find(|finished| !finished.is_first).map(|finished| &finished.item);
        let finished = self.given.as_ref().or(finished).map(Timed::time);
        let candidate = self.candidate.as_ref().map(Candidate::time);
        let next = finished.or(candidate).unwrap_or(self.decoded_until);
        let is_there = self.left_out < next || self.inside.iter().any(|inside| (self.left_out..=time).contains(inside));
        if !next.is_finite() || time < next - SAME_TIME || !is_there {
            return false;
        }
        match (self.stream.keyframe(next), self.stream.keyframe(time)) {
            (Some(this), Some(other)) => this == other,
            // The next keyframe is hardly nearer than the last one.
            _ => time - next < NEAR_AHEAD.max(next - self.keyframe),
        }
    }
}
