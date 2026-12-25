//! Opens files. Only the content of a file decides what it is, never its name.

use crate::{
    description::Description,
    error::{Error, catch},
    ffmpeg::{self, GiveCard, TextTrack},
    image,
    picture::Picture,
    sound::{Sound, SoundFormat},
    still::Still,
    track::Track,
};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
};

pub struct Opened {
    /// In seconds.
    pub duration: Option<f64>,
    pub sound_format: Option<SoundFormat>,
    /// One picture and no sound: nothing plays.
    pub is_still: bool,
    pub pictures: Option<Box<dyn Track<Picture>>>,
    pub sound: Option<Box<dyn Track<Sound>>>,
    pub cover: Option<Cover>,
    pub subtitles: Option<TextTrack>,
}

/// Decodes the picture of a sound file, which may take long. `None` when that is not possible.
pub type Cover = Box<dyn FnOnce() -> Option<Picture> + Send>;

impl Opened {
    pub fn image(picture: Picture) -> Self {
        let pictures = Some(Box::new(Still::new(picture)) as Box<_>);
        Self { duration: None, sound_format: None, is_still: true, pictures, sound: None, cover: None, subtitles: None }
    }
}

/// Ends the reading of a file, also while it is being opened: what is read from then on fails.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicI32>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(1, Ordering::Relaxed);
    }

    /// It is not 0 once it has to stop.
    pub fn as_ptr(&self) -> *mut i32 {
        self.0.as_ptr()
    }
}

/// An open file that can be opened again, also when it has got another name or is deleted.
pub struct Held {
    /// Holds the path.
    _file: File,
    path: PathBuf,
}

impl Held {
    pub fn new(path: &Path) -> Result<Self, Error> {
        if fs::metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
            // Opening a pipe waits for the other end of it, and nothing can end that.
            return Err(Error::new("fs::Metadata::is_file", "It is not a regular file"));
        }
        File::open(path).map(Self::of_file).map_err(Error::of("File::open"))
    }

    /// What lies inside another file, as a file of its own that is only in memory.
    pub fn of_data(data: &[u8]) -> Result<Self, Error> {
        let file = memfd_create("pdplay", MemfdFlags::CLOEXEC).map_err(Error::of("memfd_create"))?;
        let mut file = File::from(file);
        file.write_all(data).map_err(Error::of("File::write_all"))?;
        Ok(Self::of_file(file))
    }

    fn of_file(file: File) -> Self {
        let path = format!("/proc/self/fd/{}", file.as_raw_fd()).into();
        Self { _file: file, path }
    }

    /// Leads to the file itself, not to its name.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn describe(&self) -> Result<Description, Error> {
        let mut description = catch("file::describe", || match image::recognize(self.path()) {
            Some(format) => image::describe(self.path(), format),
            None => Ok(Description { exif: image::exif(self.path()), ..ffmpeg::describe(self.path())? }),
        })?;
        description.size = fs::metadata(self.path()).map_err(Error::of("fs::metadata"))?.len();
        Ok(description)
    }
}

/// Decodes a video on the card if there is one and as long as it can.
pub fn open(held: &Arc<Held>, card: GiveCard, stop: &Stop) -> Result<Opened, Error> {
    catch("file::open", || match image::recognize(held.path()) {
        Some(format) => image::open(held, format),
        None => ffmpeg::open(held, card, stop),
    })
}

/// Whether the player has a decoder for this file. Reads only its beginning.
pub fn can_open(path: &Path) -> bool {
    let can_open = catch("file::can_open", || {
        Ok(match image::recognize(path) {
            Some(format) => image::can_open(path, format),
            None => ffmpeg::can_open(path),
        })
    });
    can_open.unwrap_or(false)
}

/// The first bytes of a file, as many as formats put their marks in.
pub fn start_of(path: &Path) -> Vec<u8> {
    let mut start = Vec::new();
    // What cannot be read has no mark.
    let _ = File::open(path).and_then(|file| file.take(64).read_to_end(&mut start));
    start
}
