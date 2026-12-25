//! An image that is decoded already.

use crate::{
    error::Error,
    picture::Picture,
    track::{Advance, Piece, Place, Track},
};

pub struct Still {
    picture: Picture,
    is_given: bool,
}

impl Still {
    pub fn new(picture: Picture) -> Self {
        Self { picture, is_given: false }
    }
}

impl Track<Picture> for Still {
    fn go(&mut self, _place: Place) {
        self.is_given = false;
    }

    fn advance(&mut self, _pieces: &mut Vec<Piece>) -> Result<Advance<Picture>, Error> {
        let is_given = std::mem::replace(&mut self.is_given, true);
        Ok(if is_given { Advance::End } else { Advance::Item(self.picture.clone()) })
    }

    fn leads_to(&self, _time: f64) -> bool {
        false
    }
}
