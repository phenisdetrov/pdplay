//! Tells what changes in a folder, as the system reports it.

use async_io::Async;
use gpui::BackgroundExecutor;
use rustix::{
    fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags},
    io::Errno,
};
use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    mem::MaybeUninit,
    os::{fd::OwnedFd, unix::ffi::OsStrExt},
    path::Path,
    time::Duration,
};

/// Changes are gathered for so long, so that many at once are one change.
const GATHER: Duration = Duration::from_millis(100);

pub struct Watch(Async<OwnedFd>);

/// The old name of an item and its new one.
pub type Renaming = (OsString, OsString);

#[derive(Default)]
pub struct Changes {
    /// Whatever may have appeared, disappeared or become another file.
    pub names: HashSet<OsString>,
    /// In order.
    pub renamed: Vec<Renaming>,
    /// There were more changes than the system keeps.
    pub is_incomplete: bool,
}

impl Watch {
    /// `None` when the system does not watch this folder. `sees_writing` tells whether files count that are still being
    /// written.
    pub fn new(folder: &Path, sees_writing: bool) -> Option<Self> {
        let queue = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
        let mut kinds = WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVED_FROM | WatchFlags::MOVED_TO;
        kinds |= WatchFlags::CLOSE_WRITE | WatchFlags::ATTRIB | WatchFlags::ONLYDIR;
        if sees_writing {
            kinds |= WatchFlags::MODIFY;
        }
        inotify::add_watch(&queue, folder, kinds).ok()?;
        Async::new_nonblocking(queue).ok().map(Self)
    }

    /// Waits until something changes. `None` when nothing will be told any more.
    pub async fn next(&mut self, executor: &BackgroundExecutor) -> Option<Changes> {
        loop {
            self.0.readable().await.ok()?;
            executor.timer(GATHER).await;
            let changes = self.told()?;
            if !changes.names.is_empty() || changes.is_incomplete {
                return Some(changes);
            }
        }
    }

    /// Everything that has been told so far.
    pub fn told(&self) -> Option<Changes> {
        let mut changes = Changes::default();
        // Names of items that left, by what connects the two halves of a renaming.
        let mut left = HashMap::new();
        let mut buffer = [MaybeUninit::uninit(); 16384];
        let mut events = Reader::new(self.0.get_ref(), &mut buffer);
        loop {
            let event = match events.next() {
                Ok(event) => event,
                Err(Errno::WOULDBLOCK) => return Some(changes),
                Err(Errno::INTR) => continue,
                Err(_) => return None,
            };
            let kind = event.events();
            changes.is_incomplete |= kind.contains(ReadFlags::QUEUE_OVERFLOW);
            let Some(name) = event.file_name() else { continue };
            let name = OsStr::from_bytes(name.to_bytes()).to_owned();
            if kind.contains(ReadFlags::MOVED_FROM) {
                left.insert(event.cookie(), name.clone());
            } else if kind.contains(ReadFlags::MOVED_TO)
                && let Some(old) = left.remove(&event.cookie())
            {
                changes.renamed.push((old, name.clone()));
            }
            changes.names.insert(name);
        }
    }
}
