//! Files, tracks and players for the tests. Time is simulated, sound goes into a buffer.
// Each of the test programs uses a part of it.
#![allow(dead_code, unused_imports)]

mod colors;
mod made;
mod playing;
mod watched;

pub use colors::*;
pub use made::{Counts, Made, number};
pub use playing::{Output, Playing, USUAL};
pub use watched::Watched;

use pdplay_engine::{
    error::Error,
    file::{self, Held, Opened, Stop},
    picture::Picture,
    track::{Advance, Place, Track},
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

pub fn media(name: &str) -> PathBuf {
    // Of the package that is tested, which may be a folder of the project.
    let folders = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().map(|folder| folder.join("tests/media"));
    folders.into_iter().find(|folder| folder.exists()).unwrap().join(name)
}

pub fn open(name: &str) -> Opened {
    open_path(&media(name)).unwrap()
}

pub fn open_path(path: &Path) -> Result<Opened, Error> {
    file::open(&Arc::new(Held::new(path)?), &|| None, &Stop::default())
}

/// The next item of a track, `None` at its end.
pub fn next<T>(track: &mut dyn Track<T>) -> Option<T> {
    loop {
        match track.advance(&mut Vec::new()).unwrap() {
            Advance::Item(item) => return Some(item),
            Advance::First(_) | Advance::Nothing(_) => {}
            Advance::End => return None,
        }
    }
}

pub fn all<T>(track: &mut dyn Track<T>) -> Vec<T> {
    std::iter::from_fn(|| next(track)).collect()
}

pub fn at(time: f64) -> Place {
    Place::At { time, with_first: false }
}

/// The bytes of a plane that belong to the picture.
pub fn rows(picture: &Picture, plane: usize) -> Vec<u8> {
    let pixels = picture.pixels().unwrap();
    let plane = &pixels.planes[plane];
    let row = plane.width as usize * if pixels.samples.are_two_bytes { 2 } else { 1 };
    let bytes = (*plane.data).as_ref().chunks(plane.bytes_per_row as usize);
    bytes.flat_map(|bytes| &bytes[..row.min(bytes.len())]).copied().collect()
}

/// The time of a picture in microseconds and what tells it from the others.
pub fn mark(picture: &Picture) -> (i64, u64) {
    let bytes = (0..3).flat_map(|plane| rows(picture, plane));
    let sum = bytes.fold(0u64, |sum, byte| sum.wrapping_mul(1_000_003).wrapping_add(u64::from(byte) + 1));
    ((picture.time * 1e6).round() as i64, sum)
}

/// The number that a picture of the files `numbered_frames` carries: a column for each of its digits, white for 1.
pub fn carried(picture: &Picture) -> usize {
    let light = rows(picture, 0);
    let (width, height) = (picture.width as usize, picture.height as usize);
    let digit = |place: usize| usize::from(light[height / 2 * width + (2 * place + 1) * width / 20] > 128) << place;
    (0..10).map(digit).sum()
}

/// An MP3 of a second with these covers: what each of them is by its number in ID3, 3 for the front, and its image.
pub fn sound_with_covers(covers: &[(u8, &[u8])]) -> Vec<u8> {
    let mut frames = Vec::new();
    for (index, (kind, image)) in covers.iter().enumerate() {
        // Its text says that it is a PNG whatever it is. No two of them may have the same description.
        let start = [b"\0image/png\0", &[*kind, b'a' + index as u8, 0][..]].concat();
        frames.extend(
            [b"APIC", &((start.len() + image.len()) as u32).to_be_bytes()[..], &[0, 0], &start, image].concat(),
        );
    }
    let size = [21, 14, 7, 0].map(|shift| (frames.len() >> shift & 0x7f) as u8);
    [b"ID3\x03\0\0", &size[..], &frames, &std::fs::read(media("formats/mp3.mp3")).unwrap()].concat()
}

/// A folder of its own for each test, deleted afterwards.
pub struct Folder(PathBuf);

impl Folder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("pdplay-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// With empty files, and folders where a name ends with `/`.
    pub fn with(names: &[&str]) -> Self {
        let folder = Self::new();
        for name in names {
            let path = folder.path(name);
            std::fs::create_dir_all(if name.ends_with('/') { &path } else { path.parent().unwrap() }).unwrap();
            if !name.ends_with('/') {
                folder.write(name, "");
            }
        }
        folder
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Puts a file from tests/media there under this name.
    pub fn copy(&self, from: &str, name: &str) {
        std::fs::copy(media(from), self.path(name)).unwrap();
    }

    pub fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        std::fs::write(self.path(name), bytes).unwrap();
        self.path(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Whether this ends in time. What does not end goes on in its thread until the test program ends.
pub fn ends_within(seconds: u64, what: impl FnOnce() + Send + 'static) -> bool {
    let (sender, done) = mpsc::channel();
    let thread = thread::spawn(move || {
        what();
        let _ = sender.send(());
    });
    match done.recv_timeout(Duration::from_secs(seconds)) {
        Err(mpsc::RecvTimeoutError::Timeout) => false,
        // It has failed in its own way.
        Err(mpsc::RecvTimeoutError::Disconnected) => std::panic::resume_unwind(thread.join().unwrap_err()),
        Ok(()) => true,
    }
}

/// Runs a test anew in a program of its own, where this variable is set, and gives what it has written.
pub fn run_alone(test: &str, variable: &str, value: &str, before: &[&str]) -> Result<String, String> {
    let program = std::env::current_exe().unwrap();
    let mut words: Vec<&OsStr> = before.iter().map(OsStr::new).collect();
    words.push(program.as_os_str());
    let mut run = Command::new(words[0]);
    run.args(&words[1..]).args([test, "--test-threads", "1", "--nocapture"]).env(variable, value);
    let run = run.output().unwrap();
    let written = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
    if run.status.success() { Ok(written.into()) } else { Err(written.into()) }
}

/// The same numbers every time.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % end
    }
}

#[track_caller]
pub fn assert_near(value: f64, expected: f64, error: f64) {
    assert!((value - expected).abs() <= error, "{value} is not {expected} ± {error}");
}

/// An uncompressed TIFF of three channels, or of four with alpha, that says to turn it like this number of EXIF.
pub fn tiff<const CHANNELS: usize>(
    (width, height): (u32, u32),
    turn: u32,
    color: impl Fn(u32, u32) -> [u8; CHANNELS],
) -> Vec<u8> {
    let channels = CHANNELS as u32;
    let mut fields = vec![
        (256, 4, 1, width),
        (257, 4, 1, height),
        // Each channel has 8 bits; the two numbers lie after the fields.
        (258, 3, channels, 0),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 1, 0),
        (274, 3, 1, turn),
        (277, 3, 1, channels),
        (278, 4, 1, height),
        (279, 4, 1, width * height * channels),
    ];
    if CHANNELS == 4 {
        // The fourth one is alpha that the colors are not multiplied by.
        fields.push((338, 3, 1, 2));
    }
    let bits = 8 + 2 + fields.len() as u32 * 12 + 4;
    let start = bits + channels * 2;
    (fields[2].3, fields[5].3) = (bits, start);
    let mut file = b"II\x2a\0\x08\0\0\0".to_vec();
    file.extend((fields.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in fields {
        file.extend([u16::to_le_bytes(tag), u16::to_le_bytes(kind)].concat());
        file.extend([u32::to_le_bytes(count), u32::to_le_bytes(value)].concat());
    }
    file.extend([0; 4]);
    file.extend([8, 0].repeat(CHANNELS));
    file.extend((0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| color(x, y)));
    file
}
