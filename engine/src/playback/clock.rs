//! The position in the file as a function of time. All values are seconds.

/// Errors up to this are smoothed out instead of jumping.
const JUMP: f64 = 0.05;

pub struct Clock {
    position: f64,
    /// When it was there.
    at: f64,
    speed: f64,
    runs: bool,
}

impl Clock {
    pub fn new(speed: f64) -> Self {
        Self { position: 0.0, at: 0.0, speed, runs: false }
    }

    pub fn position(&self, now: f64) -> f64 {
        if self.runs { self.position + (now - self.at) * self.speed } else { self.position }
    }

    pub fn set_position(&mut self, now: f64, position: f64) {
        (self.position, self.at) = (position, now);
    }

    pub fn set_running(&mut self, now: f64, runs: bool) {
        self.set_position(now, self.position(now));
        self.runs = runs;
    }

    pub fn set_speed(&mut self, now: f64, speed: f64) {
        self.set_position(now, self.position(now));
        self.speed = speed;
    }

    /// Follows the sound: `position` is what is heard at `heard_at`.
    pub fn follow(&mut self, now: f64, position: f64, heard_at: f64) {
        let error = position - self.position(heard_at);
        let correction = if error.abs() > JUMP { error } else { error * 0.1 };
        self.set_position(now, self.position(now) + correction);
    }
}
