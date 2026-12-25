//! What the player is launched with, and how a player that has just been launched gives that to one that is already
//! open.
//!
//! Every open player listens on a socket of its own in one folder; the newest one is asked first.

use std::{
    env,
    ffi::OsStr,
    fs, io,
    io::{Read, Write},
    os::unix::{
        ffi::OsStrExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process, thread,
};

/// What to open and where the player was launched from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub wd: PathBuf,
    /// As it was given.
    pub path: Option<PathBuf>,
    /// The files with subtitles that are given for it.
    pub subtitles: Vec<PathBuf>,
}

/// What launching with another file does while the player is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondLaunch {
    Replace,
    Instance,
}

/// The folder of the sockets, `None` when the system has no place for them.
pub fn sockets() -> Option<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR").map(|folder| PathBuf::from(folder).join("pdplay"))
}

impl Launch {
    /// Gives a file to an open player. Tells whether there was one.
    pub fn hand_over(&self, sockets: &Path) -> bool {
        let Some(path) = &self.path else { return false };
        let Ok(entries) = fs::read_dir(sockets) else { return false };
        let made = |entry: fs::DirEntry| Some((entry.metadata().ok()?.modified().ok()?, entry.path()));
        let mut sockets: Vec<_> = entries.flatten().filter_map(made).collect();
        sockets.sort();
        // A path has no zero bytes, so one can stand between them.
        let paths = [&self.wd, path].into_iter().chain(&self.subtitles);
        let message = paths.map(|path| path.as_os_str().as_bytes()).collect::<Vec<_>>().join(&0);
        sockets.iter().rev().any(|(_, socket)| match UnixStream::connect(socket) {
            Ok(mut stream) => stream.write_all(&message).is_ok(),
            Err(error) => {
                if error.kind() == io::ErrorKind::ConnectionRefused {
                    // Left by a player that did not close properly.
                    let _ = fs::remove_file(socket);
                }
                false
            }
        })
    }

    fn of_message(message: &[u8]) -> Option<Self> {
        let mut paths = message.split(|byte| *byte == 0).map(|path| PathBuf::from(OsStr::from_bytes(path)));
        Some(Self { wd: paths.next()?, path: Some(paths.next()?), subtitles: paths.collect() })
    }
}

/// Takes files from later launches until dropped.
pub struct Listener(PathBuf);

impl Listener {
    pub fn start(sockets: &Path, take: impl Fn(Launch) + Send + 'static) -> io::Result<Self> {
        fs::create_dir_all(sockets)?;
        let path = sockets.join(format!("{}.sock", process::id()));
        // Only a dead player can have had the same number.
        let _ = fs::remove_file(&path);
        let socket = UnixListener::bind(&path)?;
        thread::Builder::new().name("pdplay-launches".to_owned()).spawn(move || {
            for mut stream in socket.incoming().flatten() {
                let mut message = Vec::new();
                if stream.read_to_end(&mut message).is_ok() {
                    Launch::of_message(&message).into_iter().for_each(&take);
                }
            }
        })?;
        Ok(Self(path))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
