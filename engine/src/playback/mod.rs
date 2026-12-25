//! Plays one file. What is seen and what is heard both follow one clock, which in turn follows the sound card.

mod clock;
mod film;
mod line;
mod output;
mod reader;
mod resample;
mod stretch;

pub use film::Step;
pub use output::{Render, SoundOutput, SystemOutput};

use crate::{
    bitrate::{Bitrate, Point},
    error::Error,
    ffmpeg::{GiveCard, TextTrack},
    file::{self, Held, Opened, Stop},
    picture::Picture,
    sound::{Sound, SoundFormat},
    subtitles::Subtitles,
    track::{Advance, Missing, Piece},
};
use clock::Clock;
use film::Film;
use line::Line;
use reader::Reel;
use resample::Resampler;
use std::{
    any::Any,
    mem,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// A sound card that has not asked for sound for this long is gone. It is looked for as often.
const CARD_LOST: f64 = 1.0;
const KEEPER_TICK: Duration = Duration::from_millis(100);

/// Tells the time in seconds; replaceable so that tests do not have to wait.
pub type Time = Arc<dyn Fn() -> f64 + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// 1.0 is the normal speed.
    pub speed: f64,
    /// 1.0 leaves the sound as it is in the file.
    pub volume: f64,
    /// Silences the sound and leaves the volume as it is.
    pub is_muted: bool,
    pub repeats: bool,
}

pub struct Player {
    shared: Arc<Shared>,
    duration: Option<f64>,
    has_pictures: bool,
    has_sound: bool,
    is_still: bool,
    subtitles: Option<TextTrack>,
    stop: Stop,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the readers of the pictures and of the sound.
    wake: [Condvar; 2],
    /// Wakes what looks after the sound card.
    end: Condvar,
    time: Time,
}

/// The picture of a sound file. It has no time, so nothing that plays depends on it.
enum Cover {
    None,
    /// It is being decoded.
    Coming,
    There(Arc<Picture>),
}

impl Cover {
    fn picture(&self) -> Option<&Arc<Picture>> {
        match self {
            Self::There(picture) => Some(picture),
            Self::None | Self::Coming => None,
        }
    }
}

const PICTURES: usize = 0;
const SOUND: usize = 1;

struct State {
    duration: Option<f64>,
    clock: Clock,
    settings: Settings,
    is_playing: bool,
    /// The user chooses the position: until they have, nothing plays.
    is_held: bool,
    has_ended: bool,
    is_stopping: bool,

    film: Film,
    line: Line,
    /// The position has moved, and the sound has yet to follow. In a file with pictures it does not before it is about
    /// to be heard.
    has_moved: bool,

    /// The sound card is being looked for for the first time.
    is_connecting: bool,
    /// When the sound card last asked for sound, or was last connected.
    asked_at: f64,
    /// Nobody hears the sound: the file goes on as if they did.
    is_unheard: bool,

    /// One picture: there is nothing to repeat.
    is_still: bool,
    /// How many of them are played.
    streams: usize,
    cover: Cover,
    bitrate: Bitrate,
    /// Which reader tells how much the file takes. Each of them reads all of it.
    counts: usize,
}

impl State {
    fn runs(&self) -> bool {
        let is_ready = !self.is_connecting && !self.film.is_waiting() && !self.has_moved && !self.line.is_waiting();
        self.is_playing && !self.is_held && !self.has_ended && is_ready
    }

    /// Moves everything that depends on time to `now`.
    fn advance(&mut self, now: f64) {
        if let Some(position) = self.film.take_step() {
            self.move_to(now, position);
        }
        let (position, runs) = (self.clock.position(now), self.runs());
        self.film.advance(position, runs);
        self.film.take_shown().for_each(|time| self.bitrate.show(time));
        let is_wanted = self.is_playing && !self.is_held || self.counts == SOUND;
        if self.has_moved && is_wanted {
            self.has_moved = false;
            self.line.go_to(position);
        }
        // The one that counts has to have got to this position.
        if self.film.is_bare(position) && (self.counts == PICTURES || !self.line.is_waiting()) {
            self.bitrate.show_sound(position);
        }
        self.is_unheard |= now - self.asked_at >= CARD_LOST;
        if self.is_unheard && runs {
            self.line.skip_to(position);
        }
        if runs && self.is_over(position) {
            self.finish(now);
        }
        self.clock.set_running(now, self.runs());
    }

    fn move_to(&mut self, now: f64, position: f64) {
        self.clock.set_position(now, position);
        (self.has_moved, self.has_ended) = (true, false);
    }

    fn seek(&mut self, now: f64, position: f64, with_first: bool) {
        self.film.go_to(position, with_first);
        self.bitrate.start_anew();
        self.move_to(now, position);
    }

    /// Whether nothing is left after this position.
    fn is_over(&self, position: f64) -> bool {
        self.film.is_over(position) && self.line.is_over(position)
    }

    fn finish(&mut self, now: f64) {
        if self.settings.repeats && !self.is_still && self.failure().is_none() {
            self.seek(now, 0.0, false);
        } else {
            (self.has_ended, self.is_playing) = (true, false);
        }
    }

    /// One stream that fails does not stop the other.
    fn failure(&self) -> Option<&Error> {
        let failures = [self.film.failure(), self.line.failure()];
        let has_failed = failures.iter().flatten().count() == self.streams;
        failures.into_iter().flatten().next().filter(|_| has_failed)
    }

    fn position(&self, now: f64) -> f64 {
        let position = self.clock.position(now);
        match self.duration {
            Some(duration) if self.has_ended => duration,
            Some(duration) => position.clamp(0.0, duration),
            None => position.max(0.0),
        }
    }

    /// `pieces` were read by one of the readers.
    fn count(&mut self, which: usize, pieces: &mut Vec<Piece>) {
        if which == self.counts {
            pieces.iter().for_each(|piece| self.bitrate.count(*piece));
        }
        pieces.clear();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes the readers of what is missing.
    fn wake(&self, state: &State, now: f64) {
        let (position, runs) = (state.clock.position(now), state.runs());
        if state.film.lacks(position, runs) {
            self.wake[PICTURES].notify_one();
        }
        if state.line.lacks(position, runs) {
            self.wake[SOUND].notify_one();
        }
    }

    /// Fills a buffer of the sound card.
    fn render(&self, output: &mut [f32], format: SoundFormat, latency: f64) {
        output.fill(0.0);
        let now = (self.time)();
        let mut state = self.lock();
        if state.is_stopping {
            return;
        }
        state.asked_at = now;
        state.advance(now);
        state.is_unheard = false;
        if !state.runs() {
            return;
        }
        let (count, position) = state.line.read(output, format);
        if count > 0 {
            state.clock.follow(now, position, now + latency);
        }
        let runs = state.runs();
        state.clock.set_running(now, runs);
        let volume = if state.settings.is_muted { 0.0 } else { state.settings.volume as f32 };
        for sample in &mut output[..count] {
            *sample = (*sample * volume).clamp(-1.0, 1.0);
        }
        self.wake(&state, now);
    }
}

/// Connects to a sound card, again each time that it is gone.
fn keep_sound_card(shared: &Arc<Shared>, output: &dyn SoundOutput, wanted: SoundFormat) {
    let connect = || -> Option<Box<dyn Any + Send>> {
        let connection = output.start(wanted, &mut |format| {
            let shared = shared.clone();
            Box::new(move |output: &mut [f32], latency| shared.render(output, format, latency)) as Render
        });
        let mut state = shared.lock();
        (state.asked_at, state.is_connecting) = ((shared.time)(), false);
        connection.ok()
    };
    let mut connection = connect();
    let mut state = shared.lock();
    while !state.is_stopping {
        if state.is_unheard && (shared.time)() - state.asked_at >= CARD_LOST {
            drop(state);
            // The old one goes before the new one is made.
            drop(connection.take());
            connection = connect();
            state = shared.lock();
        } else {
            state = shared.end.wait_timeout(state, KEEPER_TICK).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl Player {
    /// `stop` also ends the opening.
    pub fn open(
        held: &Arc<Held>,
        settings: Settings,
        output: Arc<dyn SoundOutput>,
        card: GiveCard,
        stop: &Stop,
    ) -> Result<Self, Error> {
        let opened = file::open(held, card, stop)?;
        let start = Instant::now();
        Self::start(opened, settings, output, Arc::new(move || start.elapsed().as_secs_f64()), stop)
    }

    /// `stop` is that of the opened file.
    pub fn start(
        opened: Opened,
        settings: Settings,
        output: Arc<dyn SoundOutput>,
        time: Time,
        stop: &Stop,
    ) -> Result<Self, Error> {
        let Opened { duration, sound_format, is_still, pictures, sound, cover, subtitles } = opened;
        let (has_pictures, has_sound) = (pictures.is_some(), sound.is_some());
        let format = sound_format.unwrap_or(SoundFormat { rate: 48000, channels: 1 });
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                duration,
                clock: Clock::new(settings.speed),
                settings,
                is_playing: true,
                is_held: false,
                has_ended: false,
                is_stopping: false,
                film: Film::new(),
                line: Line::new(format, duration, settings.speed),
                has_moved: false,
                is_connecting: has_sound,
                asked_at: time(),
                is_unheard: false,
                is_still,
                streams: usize::from(has_pictures) + usize::from(has_sound),
                cover: if cover.is_some() { Cover::Coming } else { Cover::None },
                bitrate: Bitrate::default(),
                counts: if has_pictures { PICTURES } else { SOUND },
            }),
            wake: Default::default(),
            end: Condvar::new(),
            time,
        });
        let player =
            Self { shared: shared.clone(), duration, has_pictures, has_sound, is_still, subtitles, stop: stop.clone() };
        let pictures = pictures.unwrap_or(Box::new(Missing));
        reader::start(&shared, PICTURES, pictures, |state| &mut state.film, |advance| advance)?;
        let sound = sound.unwrap_or(Box::new(Missing));
        reader::start(&shared, SOUND, sound, |state| &mut state.line, in_format(format))?;
        if let Some(decode) = cover {
            let shared = shared.clone();
            let decode = move || {
                let picture = decode();
                shared.lock().cover = picture.map_or(Cover::None, |picture| Cover::There(Arc::new(picture)));
            };
            let thread = thread::Builder::new().name("pdplay-cover".to_owned()).spawn(decode);
            thread.map_err(Error::of("thread::Builder::spawn"))?;
        }
        if has_sound {
            let keeper = thread::Builder::new().name("pdplay-output".to_owned());
            let keeper = keeper.spawn(move || keep_sound_card(&shared, &*output, format));
            keeper.map_err(Error::of("thread::Builder::spawn"))?;
        }
        Ok(player)
    }

    // ---- what the file is

    /// In seconds, `None` when the file does not tell it.
    pub fn duration(&self) -> Option<f64> {
        self.duration
    }

    /// Whether it has something to show, which may be a cover.
    pub fn has_pictures(&self) -> bool {
        self.has_pictures || !matches!(self.shared.lock().cover, Cover::None)
    }

    pub fn has_sound(&self) -> bool {
        self.has_sound
    }

    /// Whether the file is one picture without sound.
    pub fn is_still(&self) -> bool {
        self.is_still
    }

    pub fn has_subtitles(&self) -> bool {
        self.subtitles.is_some()
    }

    /// Those of the file itself. They are read from the first call on.
    pub fn subtitles(&self) -> Option<&Arc<Subtitles>> {
        self.subtitles.as_ref().map(|track| track.read(&self.stop))
    }

    // ---- what is there now

    fn look<T>(&self, look: impl FnOnce(&State, f64) -> T) -> T {
        let now = (self.shared.time)();
        let mut state = self.shared.lock();
        state.advance(now);
        self.shared.wake(&state, now);
        look(&state, now)
    }

    /// The picture for this moment. Stays the same `Arc` until it changes.
    pub fn picture(&self) -> Option<Arc<Picture>> {
        self.look(|state, _| state.film.screen().or(state.cover.picture()).cloned())
    }

    /// Seconds from the beginning of the file.
    pub fn position(&self) -> f64 {
        self.look(State::position)
    }

    /// The position, and how much data the file takes in the seconds before it where it was played: a point for each
    /// picture, or for each piece of the sound where there are no pictures.
    pub fn bitrate(&self) -> (f64, Vec<Point>) {
        self.look(|state, now| {
            let position = state.position(now);
            (position, state.bitrate.points(position, state.runs()))
        })
    }

    pub fn is_playing(&self) -> bool {
        self.look(|state, _| state.is_playing)
    }

    pub fn has_ended(&self) -> bool {
        self.look(|state, _| state.has_ended)
    }

    /// Whether the picture or the position will change without any call.
    pub fn is_changing(&self) -> bool {
        self.look(|state, _| {
            let is_coming = state.film.is_waiting() || state.film.has_step() || matches!(state.cover, Cover::Coming);
            state.is_playing && !state.is_held || is_coming
        })
    }

    /// Whether a step waits for its picture.
    pub fn is_stepping(&self) -> bool {
        self.look(|state, _| state.film.has_step())
    }

    /// Whether enough is decoded to go on without a break.
    pub fn is_ready(&self) -> bool {
        self.look(|state, now| {
            let is_heard = state.is_playing && !state.is_held;
            let has_pictures = !state.film.is_waiting() && state.film.is_fed(state.clock.position(now));
            has_pictures && !state.film.has_step() && (!is_heard || state.line.is_fed()) && !state.is_connecting
        })
    }

    /// What has stopped the file before its end, once everything before that is played.
    pub fn failure(&self) -> Option<Error> {
        self.look(|state, _| state.failure().filter(|_| state.has_ended).cloned())
    }

    pub fn settings(&self) -> Settings {
        self.shared.lock().settings
    }

    // ---- changing it

    fn change(&self, change: impl FnOnce(&mut State, f64)) {
        let now = (self.shared.time)();
        let mut state = self.shared.lock();
        state.advance(now);
        change(&mut state, now);
        state.advance(now);
        self.shared.wake(&state, now);
    }

    /// Playing a file that is at its end starts it over.
    pub fn set_playing(&self, plays: bool) {
        self.change(|state, now| {
            let position = state.clock.position(now);
            let is_over = state.is_over(position) || state.duration.is_some_and(|duration| position >= duration);
            if plays && !state.is_playing && is_over && state.failure().is_none() {
                state.seek(now, 0.0, false);
            }
            state.is_playing = plays;
        });
    }

    /// A file with an unknown duration does not seek.
    pub fn seek(&self, seconds: f64) {
        if let Some(duration) = self.duration {
            self.change(|state, now| state.seek(now, seconds.clamp(0.0, duration), false));
        }
    }

    /// Follows the hand: until the picture of the place is there, one from the way to it is shown.
    pub fn drag(&self, seconds: f64) {
        if let Some(duration) = self.duration {
            self.change(|state, now| state.seek(now, seconds.clamp(0.0, duration), true));
        }
    }

    /// Nothing plays while the position is held; `seek` and `drag` move it meanwhile.
    pub fn set_held(&self, is_held: bool) {
        self.change(|state, _| state.is_held = is_held);
    }

    /// Whether the file has pictures to step through that way.
    pub fn can_step(&self, step: Step) -> bool {
        self.has_pictures && !self.is_still && (self.duration.is_some() || step == Step::Forward)
    }

    /// Pauses and shows the picture before or after the one that is `seen`: others may have become due since. Without
    /// a picture there it only pauses. A step is left out while the one before it waits for its picture.
    pub fn step(&self, step: Step, seen: Option<&Arc<Picture>>) {
        let is_possible = self.can_step(step);
        self.change(|state, now| {
            if !is_possible || state.film.has_step() || state.has_ended && step == Step::Forward {
                return;
            }
            (state.is_playing, state.has_ended) = (false, false);
            state.clock.set_running(now, false);
            state.film.step(step, seen);
        });
    }

    /// Plays on without the cover, if what is shown is one.
    pub fn leave_out_cover(&self) -> bool {
        let cover = mem::replace(&mut self.shared.lock().cover, Cover::None);
        cover.picture().is_some()
    }

    pub fn set_repeats(&self, repeats: bool) {
        self.change(|state, _| state.settings.repeats = repeats);
    }

    pub fn set_muted(&self, is_muted: bool) {
        self.change(|state, _| state.settings.is_muted = is_muted);
    }

    pub fn set_volume(&self, volume: f64) {
        self.change(|state, _| state.settings.volume = volume);
    }

    pub fn set_speed(&self, speed: f64) {
        self.change(|state, now| {
            state.settings.speed = speed;
            state.clock.set_speed(now, speed);
            state.line.set_speed(speed);
        });
    }
}

impl Drop for Player {
    /// The threads end by themselves: what they do now may take long.
    fn drop(&mut self) {
        self.stop.stop();
        self.shared.lock().is_stopping = true;
        self.shared.wake.iter().for_each(Condvar::notify_one);
        self.shared.end.notify_one();
    }
}

/// Sound may change its format in the middle of a file. The player has one for all of it.
fn in_format(to: SoundFormat) -> impl FnMut(Advance<Sound>) -> Advance<Sound> {
    let mut resampler = Resampler::new(to, to);
    move |advance| match advance {
        Advance::Item(sound) if sound.format != to => {
            if !resampler.is_for(sound.format, to) {
                resampler = Resampler::new(sound.format, to);
            }
            let samples = resampler.resample(&sound.samples).into_owned();
            Advance::Item(Sound { samples, format: to, ..sound })
        }
        advance => advance,
    }
}
