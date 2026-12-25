//! A file whose time starts over in the middle, such as two recordings joined into one, plays as one. Most files have a
//! single part. Those that lack what a track gives are not among its parts.

use crate::{
    error::Error,
    ffmpeg::Part,
    track::{Advance, Piece, Place, Track},
};

type Open<T> = Box<dyn Fn(&Part) -> Result<Box<dyn Track<T>>, Error> + Send>;

pub struct Parts<T> {
    parts: Vec<Part>,
    open: Open<T>,
    /// The one that is read, and its track once it is needed.
    current: usize,
    track: Option<Box<dyn Track<T>>>,
    /// Where it goes, `None` for all of it.
    place: Option<Place>,
    has_given: bool,
}

impl<T> Parts<T> {
    /// `first` is the track of the first part if it is open already.
    pub fn new(
        parts: Vec<Part>,
        first: Option<Box<dyn Track<T>>>,
        open: impl Fn(&Part) -> Result<Box<dyn Track<T>>, Error> + Send + 'static,
    ) -> Self {
        Self { parts, open: Box::new(open), current: 0, track: first, place: None, has_given: false }
    }

    fn enter(&mut self, part: usize, place: Option<Place>) {
        if part != self.current {
            (self.current, self.track) = (part, None);
        }
        self.place = place;
    }
}

impl<T> Track<T> for Parts<T> {
    fn go(&mut self, place: Place) {
        let (Place::At { time, .. } | Place::After(time) | Place::Before(time)) = place;
        let is_before = |part: &Part| part.start < time || (part.start == time && !matches!(place, Place::Before(_)));
        self.has_given = false;
        self.enter(self.parts.partition_point(is_before).saturating_sub(1), Some(place));
        if let Some(track) = &mut self.track {
            track.go(place);
        }
    }

    fn advance(&mut self, pieces: &mut Vec<Piece>) -> Result<Advance<T>, Error> {
        let track = match &mut self.track {
            Some(track) => track,
            None => {
                let mut track = (self.open)(&self.parts[self.current])?;
                if let Some(place) = self.place {
                    track.go(place);
                }
                self.track.insert(track)
            }
        };
        let advance = track.advance(pieces)?;
        match advance {
            Advance::Item(_) => self.has_given = true,
            Advance::First(_) | Advance::Nothing(_) => {}
            Advance::End => match self.place {
                Some(Place::Before(_)) if self.has_given || self.current == 0 => {}
                Some(Place::Before(_)) => {
                    self.enter(self.current - 1, self.place);
                    return Ok(Advance::Nothing(f64::NEG_INFINITY));
                }
                _ if self.current + 1 < self.parts.len() => {
                    self.enter(self.current + 1, None);
                    return Ok(Advance::Nothing(f64::NEG_INFINITY));
                }
                _ => {}
            },
        }
        Ok(advance)
    }

    fn leads_to(&self, time: f64) -> bool {
        let is_inside = self.parts.get(self.current + 1).is_none_or(|next| time < next.start);
        is_inside && self.track.as_ref().is_some_and(|track| track.leads_to(time))
    }
}
