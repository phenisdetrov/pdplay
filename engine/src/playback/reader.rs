//! Reads a track in a thread of its own, as far as the player needs it.

use super::{Shared, State};
use crate::{
    error::{Error, catch},
    track::{Advance, Piece, Place, Track},
};
use std::{
    sync::{Arc, PoisonError},
    thread,
    time::Duration,
};

/// While the file plays, time alone makes something missing.
const TICK: Duration = Duration::from_millis(20);

pub enum Order {
    Go(Place),
    GoOn,
}

/// What a track is read into.
pub trait Reel<T> {
    /// Whether anything is missing.
    fn lacks(&self, position: f64, runs: bool) -> bool;
    /// What the track has to do next. `leads_to` tells whether it only has to go on to get to a time.
    fn order(&mut self, position: f64, runs: bool, leads_to: &dyn Fn(f64) -> bool) -> Option<Order>;
    /// Gets what came of the last order.
    fn receive(&mut self, result: Result<Advance<T>, Error>);
}

/// `reel` finds what is read into; `change` works on what comes from the track before it goes there.
pub fn start<T: 'static>(
    shared: &Arc<Shared>,
    which: usize,
    mut track: Box<dyn Track<T>>,
    reel: fn(&mut State) -> &mut dyn Reel<T>,
    mut change: impl FnMut(Advance<T>) -> Advance<T> + Send + 'static,
) -> Result<(), Error> {
    let shared = shared.clone();
    let run = move || {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut state = shared.lock();
        while !state.is_stopping {
            let now = (shared.time)();
            state.advance(now);
            let (position, runs) = (state.clock.position(now), state.runs());
            let Some(order) = reel(&mut state).order(position, runs, &|time| track.leads_to(time)) else {
                let wake = &shared.wake[which];
                state = if runs {
                    wake.wait_timeout(state, TICK).unwrap_or_else(PoisonError::into_inner).0
                } else {
                    wake.wait(state).unwrap_or_else(PoisonError::into_inner)
                };
                continue;
            };
            drop(state);
            let result = catch("Track::advance", || {
                if let Order::Go(place) = order {
                    track.go(place);
                }
                track.advance(&mut pieces).map(&mut change)
            });
            state = shared.lock();
            state.count(which, &mut pieces);
            reel(&mut state).receive(result);
        }
    };
    let name = ["pdplay-pictures", "pdplay-sound"][which];
    let thread = thread::Builder::new().name(name.to_owned()).spawn(run);
    thread.map(drop).map_err(Error::of("thread::Builder::spawn"))
}
