//! The pictures or the sound of a file, to be read from any place on.

use crate::{error::Error, picture::Picture, sound::Sound};

/// Times that differ by less are the same.
pub const SAME_TIME: f64 = 1e-4;

/// Where to read. All times are seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// What is seen or heard at a time, and everything after it. `with_first` also gives the first thing that is
    /// decoded on the way there.
    At { time: f64, with_first: bool },
    /// Everything that starts after a time.
    After(f64),
    /// What comes right before a time and ends there, as far back as decoding has to start.
    Before(f64),
}

pub enum Advance<T> {
    Item(T),
    /// Something on the way to the wanted time.
    First(T),
    /// Nothing yet, and nothing at all before this time.
    Nothing(f64),
    /// Nothing follows.
    End,
}

/// How much something takes in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Its stream and its place in the file, which tell it from others of the same time.
    pub stream: u32,
    pub place: i64,
    /// Whether it is of the sound that is played.
    pub is_sound: bool,
    /// When it is played.
    pub time: f64,
    pub bytes: u64,
}

pub trait Track<T>: Send {
    /// What `advance` gives from now on.
    fn go(&mut self, place: Place);
    /// Does a small piece of work. `pieces` gets what was read.
    fn advance(&mut self, pieces: &mut Vec<Piece>) -> Result<Advance<T>, Error>;
    /// Whether going to what is there at `time` is only a matter of going on.
    fn leads_to(&self, time: f64) -> bool;
}

/// The track of what a file does not have.
pub struct Missing;

impl<T> Track<T> for Missing {
    fn go(&mut self, _place: Place) {}

    fn advance(&mut self, _pieces: &mut Vec<Piece>) -> Result<Advance<T>, Error> {
        Ok(Advance::End)
    }

    fn leads_to(&self, _time: f64) -> bool {
        true
    }
}

/// Something that is played at its time.
pub trait Timed {
    fn time(&self) -> f64;
    fn end(&self) -> f64;
}

impl Timed for Picture {
    fn time(&self) -> f64 {
        self.time
    }

    fn end(&self) -> f64 {
        self.time + self.duration
    }
}

impl Timed for Sound {
    fn time(&self) -> f64 {
        self.time
    }

    fn end(&self) -> f64 {
        self.time + self.duration()
    }
}
