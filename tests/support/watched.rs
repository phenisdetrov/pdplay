//! A track that takes its time, fails when told to, and counts what is read.

use pdplay_engine::{
    error::Error,
    file::Opened,
    track::{Advance, Piece, Place, Track},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Default)]
pub struct Watched {
    /// What each step takes.
    pub delay: Duration,
    pub fails: bool,
    /// How many pieces are read.
    pub read: Arc<AtomicUsize>,
}

struct WatchedTrack<T>(Box<dyn Track<T>>, Watched);

impl Watched {
    pub fn pictures(&self, opened: Opened) -> Opened {
        let pictures = opened.pictures.map(|track| Box::new(WatchedTrack(track, self.clone())) as _);
        Opened { pictures, ..opened }
    }

    pub fn sound(&self, opened: Opened) -> Opened {
        let sound = opened.sound.map(|track| Box::new(WatchedTrack(track, self.clone())) as _);
        Opened { sound, ..opened }
    }
}

impl<T> Track<T> for WatchedTrack<T> {
    fn go(&mut self, place: Place) {
        self.0.go(place);
    }

    fn advance(&mut self, pieces: &mut Vec<Piece>) -> Result<Advance<T>, Error> {
        if self.1.fails {
            return Err(Error::new("Disk::read", "it is gone"));
        }
        thread::sleep(self.1.delay);
        let result = self.0.advance(pieces);
        self.1.read.fetch_add(pieces.len(), Ordering::Relaxed);
        result
    }

    fn leads_to(&self, time: f64) -> bool {
        self.0.leads_to(time)
    }
}
