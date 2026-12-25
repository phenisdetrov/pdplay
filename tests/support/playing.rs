//! A player whose time goes only when it is told to, and a sound card that asks for sound only then.

use super::open;
use pdplay_engine::{
    error::Error,
    file::{Opened, Stop},
    picture::Picture,
    playback::{Player, Render, Settings, SoundOutput},
    sound::SoundFormat,
};
use std::{
    any::Any,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub const USUAL: Settings = Settings { speed: 1.0, volume: 1.0, is_muted: false, repeats: false };

/// A sound card that can go away and come back.
#[derive(Clone)]
pub struct Output(Arc<Mutex<Card>>);

struct Card {
    is_present: bool,
    /// The only format that it takes. `None`: it takes any.
    format: Option<SoundFormat>,
    render: Option<(Render, SoundFormat)>,
    /// Counts connections, so that the end of an old one does not touch a new one.
    connection: usize,
}

struct Connection(Output, usize);

impl Drop for Connection {
    fn drop(&mut self) {
        let mut card = self.0.0.lock().unwrap();
        if card.connection == self.1 {
            card.render = None;
        }
    }
}

impl SoundOutput for Output {
    fn start(
        &self,
        wanted: SoundFormat,
        make: &mut dyn FnMut(SoundFormat) -> Render,
    ) -> Result<Box<dyn Any + Send>, Error> {
        let mut card = self.0.lock().unwrap();
        if !card.is_present {
            return Err(Error::new("Output::start", "there is no sound card"));
        }
        let format = card.format.unwrap_or(wanted);
        card.render = Some((make(format), format));
        card.connection += 1;
        Ok(Box::new(Connection(self.clone(), card.connection)))
    }
}

impl Output {
    pub fn new(is_present: bool, format: Option<SoundFormat>) -> Self {
        Self(Arc::new(Mutex::new(Card { is_present, format, render: None, connection: 0 })))
    }

    pub fn disappear(&self) {
        let mut card = self.0.lock().unwrap();
        (card.is_present, card.render) = (false, None);
    }

    pub fn appear(&self, format: SoundFormat) {
        let mut card = self.0.lock().unwrap();
        (card.is_present, card.format) = (true, Some(format));
    }

    /// Asks for this much sound, if anybody has started it.
    pub fn play(&self, seconds: f64) -> Vec<f32> {
        let mut card = self.0.lock().unwrap();
        let Some((render, format)) = &mut card.render else { return Vec::new() };
        let mut sound = vec![1.0; (seconds * f64::from(format.rate)).round() as usize * format.channels as usize];
        render(&mut sound, 0.0);
        sound
    }
}

pub struct Playing {
    pub player: Player,
    pub output: Output,
    pub time: Arc<Mutex<f64>>,
    /// Everything that the sound card has got.
    pub heard: Vec<f32>,
}

impl Playing {
    pub fn new(name: &str) -> Self {
        Self::with(open(name), USUAL)
    }

    pub fn with(opened: Opened, settings: Settings) -> Self {
        Self::on(Output::new(true, None), opened, settings)
    }

    pub fn on(output: Output, opened: Opened, settings: Settings) -> Self {
        let time = Arc::new(Mutex::new(0.0));
        let now = time.clone();
        let now = Arc::new(move || *now.lock().unwrap());
        let player = Player::start(opened, settings, Arc::new(output.clone()), now, &Stop::default()).unwrap();
        let playing = Self { player, output, time, heard: Vec::new() };
        playing.settle();
        playing
    }

    /// Waits until the player has what it needs for now.
    pub fn settle(&self) {
        self.wait_until(|player| player.is_ready());
    }

    #[track_caller]
    pub fn wait_until(&self, is_done: impl Fn(&Player) -> bool) {
        let start = Instant::now();
        while !is_done(&self.player) {
            assert!(start.elapsed() < Duration::from_secs(4), "it takes too long at {}", self.player.position());
            thread::sleep(Duration::from_micros(200));
        }
    }

    /// Lets time go on by a hundredth of a second after the other.
    pub fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0).round() as usize {
            self.settle();
            self.heard.extend(self.output.play(0.01));
            *self.time.lock().unwrap() += 0.01;
        }
        self.settle();
    }

    /// The loudest that is heard in the next seconds.
    pub fn loudness(&mut self, seconds: f64) -> f32 {
        self.heard.clear();
        self.wait(seconds);
        self.heard.iter().fold(0.0, |loudest, sample| loudest.max(sample.abs()))
    }

    pub fn picture(&self) -> Arc<Picture> {
        self.player.picture().unwrap()
    }

    /// When the picture on the screen starts.
    pub fn shown(&self) -> f64 {
        self.picture().time
    }

    pub fn position(&self) -> f64 {
        self.player.position()
    }
}
