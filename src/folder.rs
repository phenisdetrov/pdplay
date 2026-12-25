//! The items of a folder as the player sees them: which ones, in what order, and which one is next to a file.
//!
//! What a file is only its content says, which takes long to look at. So that is done by background tasks, and what was
//! found is remembered for as long as the file stays the same.

use crate::{
    launch::Launch,
    watch::{Changes, Renaming, Watch},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{AppContext, BackgroundExecutor, Context, EventEmitter, Task};
use pdplay_engine::file;
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet, VecDeque},
    ffi::{OsStr, OsString},
    fs, mem,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::SystemTime,
};

/// So many names are looked into at once, then what was found is shown.
const PORTION: usize = 64;

/// Which items a folder has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentFilter {
    All,
    /// Everything but hidden files and folders.
    OnlyVisible,
    /// Also without the files that the player cannot open.
    OnlyCapable,
}

impl ContentFilter {
    /// As the config calls them.
    pub const NAMES: [(&str, Self); 3] =
        [("all", Self::All), ("onlyVisible", Self::OnlyVisible), ("onlyCapable", Self::OnlyCapable)];
}

#[derive(Debug)]
pub struct Item {
    pub name: OsString,
    /// The name as it is shown.
    pub label: String,
    lower: String,
    /// Its place in the alphabet.
    place: String,
    pub is_folder: bool,
}

impl Item {
    pub fn new(name: OsString, is_folder: bool) -> Self {
        let label = name.to_string_lossy().into_owned();
        let lower = label.to_lowercase();
        // The letter ё has no place of its own.
        Self { place: lower.replace('ё', "е"), lower, label, name, is_folder }
    }

    /// Folders come first, then files, both by the alphabet.
    pub fn compare(&self, other: &Self) -> Ordering {
        let folders_first = other.is_folder.cmp(&self.is_folder);
        folders_first
            .then_with(|| (&self.place, &self.lower, &self.name).cmp(&(&other.place, &other.lower, &other.name)))
    }

    /// A filter with a capital letter tells the cases of letters apart.
    pub fn matches(&self, filter: &str) -> bool {
        if filter.contains(char::is_uppercase) { self.label.contains(filter) } else { self.lower.contains(filter) }
    }
}

/// The files that were looked into: whether the player can open them, and what tells that a file is still the same.
#[derive(Clone, Default)]
pub struct Known(Arc<Mutex<HashMap<PathBuf, (Stamp, bool)>>>);

type Stamp = (SystemTime, u64);

/// `None` for what is not a file. Opening a pipe, for example, would wait for its other end.
fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok().filter(|metadata| metadata.is_file())?;
    Some((metadata.modified().ok()?, metadata.len()))
}

impl Known {
    fn change<T>(&self, change: impl FnOnce(&mut HashMap<PathBuf, (Stamp, bool)>) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// `None` when the file has to be looked into.
    fn recall(&self, path: &Path) -> Option<bool> {
        let (before, can_open) = self.change(|known| known.get(path).copied())?;
        (stamp(path) == Some(before)).then_some(can_open)
    }

    /// The player has opened this file.
    pub fn remember(&self, path: &Path) {
        if let Some(stamp) = stamp(path) {
            self.change(|known| known.insert(path.to_owned(), (stamp, true)));
        }
    }

    fn can_open(&self, path: &Path) -> bool {
        self.recall(path).unwrap_or_else(|| {
            let Some(stamp) = stamp(path) else { return false };
            let can_open = file::can_open(path);
            self.change(|known| known.insert(path.to_owned(), (stamp, can_open)));
            can_open
        })
    }
}

/// How the items of a folder are found.
#[derive(Clone)]
struct Search {
    folder: PathBuf,
    filter: ContentFilter,
    known: Known,
}

impl Search {
    fn is_visible(&self, name: &OsStr) -> bool {
        self.filter == ContentFilter::All || !name.as_bytes().starts_with(b".")
    }

    /// Whatever may be shown, in order.
    fn list(&self) -> Vec<Item> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let items = entries.filter(|entry| self.is_visible(&entry.file_name())).map(|entry| {
            let is_folder = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => entry.path().is_dir(),
                kind => kind.is_ok_and(|kind| kind.is_dir()),
            };
            Item::new(entry.file_name(), is_folder)
        });
        let mut items: Vec<Item> = items.collect();
        items.sort_by(Item::compare);
        items
    }

    /// Whether an item is shown, `None` when it has to be looked into for that.
    fn is_shown(&self, item: &Item) -> Option<bool> {
        if item.is_folder || self.filter != ContentFilter::OnlyCapable {
            return Some(true);
        }
        self.known.recall(&self.folder.join(&item.name))
    }

    fn look_into(&self, item: &Item) -> bool {
        self.is_shown(item).unwrap_or_else(|| self.known.can_open(&self.folder.join(&item.name)))
    }

    /// Those of the items that are shown.
    fn look(&self, items: Vec<Item>) -> Vec<Arc<Item>> {
        let (queue, found) = (Mutex::new(items.into_iter()), Mutex::new(Vec::new()));
        let next = || queue.lock().unwrap_or_else(PoisonError::into_inner).next();
        let look = || {
            while let Some(item) = next() {
                if self.look_into(&item) {
                    found.lock().unwrap_or_else(PoisonError::into_inner).push(Arc::new(item));
                }
            }
        };
        // The rest of the processor is for the file that is playing.
        let others = thread::available_parallelism().map_or(1, |count| count.get().div_ceil(2)) - 1;
        thread::scope(|scope| {
            for _ in 0..others.min(queue.lock().unwrap_or_else(PoisonError::into_inner).len()) {
                scope.spawn(look);
            }
            look();
        });
        let mut found = found.into_inner().unwrap_or_else(PoisonError::into_inner);
        found.sort_by(|one, other| one.compare(other));
        found
    }

    /// What has become of these names.
    fn look_again(&self, names: HashSet<OsString>, renamed: Vec<Renaming>) -> Update {
        let items = names.iter().filter(|name| self.is_visible(name)).filter_map(|name| {
            let path = self.folder.join(name);
            // It may be another file by now, even with the same size and time.
            self.known.change(|known| known.remove(&path));
            let kind = fs::symlink_metadata(&path).ok()?.file_type();
            Some(Item::new(name.clone(), kind.is_dir() || kind.is_symlink() && path.is_dir()))
        });
        let items = self.look(items.collect());
        Update { names, renamed, items, ..Update::default() }
    }

    /// Finds the items of the folder and then follows its changes for as long as somebody takes what is found.
    async fn follow(self, updates: mpsc::UnboundedSender<Update>, executor: BackgroundExecutor) {
        // Before the folder is read, so that no change is missed.
        let mut watch = Watch::new(&self.folder, self.filter == ContentFilter::OnlyCapable);
        let mut is_first = true;
        loop {
            let (mut items, mut unknown) = (Vec::new(), VecDeque::new());
            for item in self.list() {
                match self.is_shown(&item) {
                    Some(true) => items.push(Arc::new(item)),
                    Some(false) => {}
                    None => unknown.push_back(item),
                }
            }
            let is_whole = unknown.is_empty();
            let mut update = Update { items, is_anew: !mem::take(&mut is_first), is_whole, ..Update::default() };
            // Changes go before what is still unknown, because they are about what is seen.
            loop {
                if updates.unbounded_send(update).is_err() {
                    return;
                }
                let changes = match &mut watch {
                    Some(watch) if unknown.is_empty() => watch.next(&executor).await,
                    Some(watch) => watch.told(),
                    None if unknown.is_empty() => return,
                    None => Some(Changes::default()),
                };
                let Some(Changes { names, renamed, is_incomplete }) = changes else { return };
                if is_incomplete {
                    break;
                }
                if names.is_empty() {
                    let portion = unknown.drain(..unknown.len().min(PORTION)).collect();
                    update = Update { items: self.look(portion), is_whole: unknown.is_empty(), ..Update::default() };
                } else {
                    unknown.retain(|item| !names.contains(&item.name));
                    update = Update { is_whole: unknown.is_empty(), ..self.look_again(names, renamed) };
                }
            }
        }
    }
}

/// What was found out about a folder.
#[derive(Default)]
struct Update {
    /// Whether it replaces everything that was known.
    is_anew: bool,
    /// What was looked at again, in whatever it has become.
    names: HashSet<OsString>,
    renamed: Vec<Renaming>,
    /// In order.
    items: Vec<Arc<Item>>,
    /// Whether nothing is left to be looked into.
    is_whole: bool,
}

/// An open folder. Its items are kept as they are.
pub struct Folder {
    pub path: PathBuf,
    /// In order.
    pub items: Vec<Arc<Item>>,
    /// Whether everything that was there from the start is found.
    pub is_whole: bool,
    search: Search,
    _following: [Task<()>; 2],
}

/// Its items are others now. What was renamed has other names.
pub struct Changed(pub Vec<Renaming>);

impl EventEmitter<Changed> for Folder {}

impl Folder {
    pub fn new(path: PathBuf, filter: ContentFilter, known: Known, cx: &mut Context<Self>) -> Self {
        let search = Search { folder: path.clone(), filter, known };
        let (sender, updates) = mpsc::unbounded();
        let finding = cx.background_spawn(search.clone().follow(sender, cx.background_executor().clone()));
        let taking = cx.spawn(async move |folder, cx| {
            let mut updates = updates.ready_chunks(PORTION);
            while let Some(updates) = updates.next().await {
                let take = |folder: &mut Self, cx: &mut Context<Self>| {
                    let renamed = updates.into_iter().flat_map(|update| folder.take(update)).collect();
                    cx.emit(Changed(renamed));
                };
                if folder.update(cx, take).is_err() {
                    return;
                }
            }
        });
        Self { path, items: Vec::new(), is_whole: false, search, _following: [finding, taking] }
    }

    fn take(&mut self, update: Update) -> Vec<Renaming> {
        self.is_whole = update.is_whole;
        if update.is_anew {
            self.items.clear();
        }
        if !update.names.is_empty() {
            self.items.retain(|item| !update.names.contains(&item.name));
        }
        // All at once: there may be very many of both.
        let mut others = mem::take(&mut self.items).into_iter();
        for item in update.items {
            let before = others.as_slice().partition_point(|other| other.compare(&item).is_lt());
            self.items.extend(others.by_ref().take(before));
            self.items.push(item);
        }
        self.items.extend(others);
        update.renamed
    }

    /// The player itself has given an item another name, or has taken it away.
    pub fn change(&mut self, name: OsString, new: Option<OsString>) -> Vec<Renaming> {
        let old = self.items.iter().find(|item| item.name == name);
        let is_folder = old.is_some_and(|item| item.is_folder);
        let shown = new.iter().filter(|new| self.search.is_visible(new));
        let items = shown.map(|new| Arc::new(Item::new(new.clone(), is_folder))).collect();
        let renamed = new.iter().map(|new| (name.clone(), new.clone())).collect();
        let names = new.into_iter().chain([name]).collect();
        self.take(Update { names, renamed, items, is_whole: self.is_whole, ..Update::default() })
    }
}

/// Where the file of this launch is, whether it is there or not.
pub fn place_of(launch: &Launch) -> Option<PathBuf> {
    launch.path.as_ref().map(|path| straighten(&launch.wd.join(path)))
}

/// The folder and the name of the file of this launch, `None` when there is no such folder.
pub fn locate(launch: &Launch) -> Option<(PathBuf, OsString)> {
    let path = place_of(launch)?;
    let folder = path.parent().filter(|folder| folder.is_dir())?;
    Some((folder.to_owned(), path.file_name()?.to_owned()))
}

/// The same path without `.` and `..`.
pub fn straighten(path: &Path) -> PathBuf {
    let mut straight = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            // What is above a link depends on where it leads.
            straight = fs::canonicalize(&straight).unwrap_or(straight);
            straight.pop();
        } else {
            straight.push(component);
        }
    }
    straight
}

/// The files next to the open one that the player can open, as far as going from one to another needs them.
struct Row {
    search: Search,
    files: Vec<Item>,
    /// So many files are before the open one, and after so many others come those behind it. The open one itself may be
    /// gone.
    before: usize,
    after: usize,
}

impl Row {
    fn read(launch: &Launch, known: Known) -> Option<Self> {
        let (folder, name) = locate(launch)?;
        let search = Search { folder, filter: ContentFilter::OnlyCapable, known };
        let own = Item::new(name, false);
        let mut files = search.list();
        files.retain(|item| !item.is_folder);
        let before = files.partition_point(|item| item.compare(&own).is_lt());
        let after = files.partition_point(|item| item.compare(&own).is_le());
        Some(Self { search, files, before, after })
    }

    /// The file so many places further, below zero for those before, or the furthest one when there are fewer.
    fn find(&self, places: isize) -> Option<PathBuf> {
        let is_shown = |item: &&Item| self.search.look_into(item);
        let count = places.unsigned_abs();
        let found = if places > 0 {
            self.files[self.after..].iter().filter(is_shown).take(count).last()
        } else {
            self.files[..self.before].iter().rev().filter(is_shown).take(count).last()
        };
        Some(self.search.folder.join(&found?.name))
    }
}

/// The files before and after the open one in its folder.
pub struct Neighbours {
    launch: Launch,
    known: Known,
    /// Whether there is one before it and one after it.
    pub are_there: [bool; 2],
    /// Keeps the above right.
    looking: Option<Task<()>>,
    /// How many places further the one is that is being looked for, below zero for those before.
    going: Option<(isize, Task<()>)>,
}

/// The neighbour that was asked for.
pub struct Found(pub PathBuf);

impl EventEmitter<Found> for Neighbours {}

impl Neighbours {
    /// `launch` is that of the open file.
    pub fn new(launch: Launch, known: Known) -> Self {
        Self { launch, known, are_there: [false; 2], looking: None, going: None }
    }

    /// Reads the folder in the background.
    fn read<T: Send + 'static>(
        &self,
        find: impl FnOnce(Row) -> T + Send + 'static,
        cx: &Context<Self>,
    ) -> Task<Option<T>> {
        let (launch, known) = (self.launch.clone(), self.known.clone());
        cx.background_spawn(async move { Row::read(&launch, known).map(find) })
    }

    /// Finds out whether there are any, again after each change in the folder.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let launch = self.launch.clone();
        let watch = cx.background_spawn(async move { Watch::new(&locate(&launch)?.0, false) });
        self.looking = Some(cx.spawn(async move |neighbours, cx| {
            let mut watch = watch.await;
            let executor = cx.background_executor().clone();
            loop {
                let find = |row: Row| [-1, 1].map(|place| row.find(place).is_some());
                let Ok(found) = neighbours.update(cx, |neighbours, cx| neighbours.read(find, cx)) else { return };
                let found = found.await.unwrap_or_default();
                let taken = neighbours.update(cx, |neighbours, cx| {
                    neighbours.are_there = found;
                    cx.notify();
                });
                let Some(watch) = watch.as_mut().filter(|_| taken.is_ok()) else { return };
                if watch.next(&executor).await.is_none() {
                    return;
                }
            }
        }));
    }

    /// Looks for the one so many places further. More may be asked for before it is found.
    pub fn go(&mut self, places: isize, cx: &mut Context<Self>) {
        let places = self.going.take().map_or(0, |(before, _)| before) + places;
        if places == 0 {
            return;
        }
        let found = self.read(move |row| row.find(places), cx);
        let task = cx.spawn(async move |neighbours, cx| {
            let found = found.await.flatten();
            let _ = neighbours.update(cx, |neighbours, cx| {
                neighbours.going = None;
                if let Some(path) = found {
                    cx.emit(Found(path));
                }
            });
        });
        self.going = Some((places, task));
    }
}
