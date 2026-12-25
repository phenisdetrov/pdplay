//! How much data the file takes while it plays, all its streams together. All times are seconds.

use crate::track::{Piece, SAME_TIME};
use std::collections::BTreeMap;

/// How much of the file before the position a graph shows.
pub const LENGTH: f64 = 60.0;
/// A point stands for so much of the file before it.
const SECOND: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Where it is in the file.
    pub at: f64,
    pub bytes_per_second: f64,
    /// Whether the file was played from the point before to this one.
    pub is_joined: bool,
}

#[derive(Default)]
pub struct Bitrate {
    /// What was read around the position, by microseconds of the file, stream and place, so that nothing counts twice:
    /// how many bytes, and whether they are sound.
    pieces: BTreeMap<(i64, u32, i64), (u64, bool)>,
    /// Everything that was shown, by microseconds of the file: the bitrate, and whether it was played from the one
    /// before to it.
    points: BTreeMap<i64, (f64, bool)>,
    /// The time of the current one, `None` after the position has jumped.
    last: Option<f64>,
}

fn microseconds(time: f64) -> i64 {
    (time * 1e6).round() as i64
}

/// Before every piece of this time.
fn start_of(time: f64) -> (i64, u32, i64) {
    (microseconds(time), 0, i64::MIN)
}

impl Bitrate {
    pub fn count(&mut self, piece: Piece) {
        let Piece { stream, place, is_sound, time, bytes } = piece;
        if self.pieces.insert((microseconds(time), stream, place), (bytes, is_sound)).is_some() {
            return;
        }
        // In some files the sound comes long after its picture, which has been shown by then.
        let shown = self.points.range(microseconds(time - SAME_TIME)..=microseconds(time + SECOND));
        for at in shown.map(|(at, _)| *at).collect::<Vec<_>>() {
            self.measure(at as f64 / 1e6);
        }
    }

    /// Counts what is known of the second before a point. More may have been known earlier, but never too much.
    fn measure(&mut self, time: f64) -> &mut (f64, bool) {
        let second = start_of(time - SECOND + SAME_TIME)..start_of(time + SAME_TIME);
        let bytes: u64 = self.pieces.range(second).map(|(_, (bytes, _))| bytes).sum();
        let point = self.points.entry(microseconds(time)).or_default();
        point.0 = point.0.max(bytes as f64);
        point
    }

    /// The position jumps.
    pub fn start_anew(&mut self) {
        self.last = None;
    }

    /// The position has come to the picture that starts at `time`.
    pub fn show(&mut self, time: f64) {
        let is_joined = self.last.is_some_and(|last| last < time);
        self.measure(time).1 |= is_joined;
        self.last = Some(time);
        while self.pieces.first_key_value().is_some_and(|(first, _)| *first < start_of(time - LENGTH)) {
            self.pieces.pop_first();
        }
        while self.pieces.last_key_value().is_some_and(|(last, _)| *last > start_of(time + LENGTH)) {
            self.pieces.pop_last();
        }
    }

    /// There are no pictures at this position, only sound.
    pub fn show_sound(&mut self, position: f64) {
        let sounds = self.pieces.range(..start_of(position + SAME_TIME)).rev().filter(|(_, (_, is_sound))| *is_sound);
        let mut times = sounds.map(|((time, ..), _)| *time);
        let new: Vec<i64> = match self.last.map(microseconds) {
            Some(last) => times.take_while(|time| *time > last).collect(),
            None => times.next().into_iter().collect(),
        };
        new.into_iter().rev().for_each(|time| self.show(time as f64 / 1e6));
    }

    /// What was played of the last seconds before `position`. When it is known how much the file takes there, the last
    /// point is at `position` itself.
    pub fn points(&self, position: f64, runs: bool) -> Vec<Point> {
        let end = microseconds(position);
        let shown = self.points.range(microseconds(position - LENGTH)..=end);
        let point = |(at, (bytes, is_joined)): (&i64, &(f64, bool))| Point {
            at: *at as f64 / 1e6,
            bytes_per_second: *bytes,
            is_joined: *is_joined,
        };
        let mut points: Vec<Point> = shown.map(point).collect();
        let last = points.last().copied().map(|point| (point, microseconds(point.at)));
        if let Some((point, at)) = last.filter(|(_, at)| *at == end || Some(*at) == self.last.map(microseconds)) {
            // A picture lasts until the next one.
            let has_passed = at < end;
            points.truncate(points.len() - usize::from(!has_passed));
            points.push(Point { at: position, is_joined: point.is_joined || has_passed && runs, ..point });
        }
        // One that is joined to nothing would not be seen.
        let is_seen = |index: &usize| match points.get(index + 1) {
            Some(next) => points[*index].is_joined || next.is_joined,
            None => points[*index].is_joined || points[*index].at == position,
        };
        (0..points.len()).filter(is_seen).map(|index| points[index]).collect()
    }
}
