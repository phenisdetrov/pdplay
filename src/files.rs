//! Gives files and folders other names and moves them to the trash. Nothing is ever overwritten.
//!
//! The trash is that of the system, as the Trash specification of freedesktop.org says, so that file managers can show
//! and restore what is in it.

use rustix::{
    fs::{CWD, RenameFlags, renameat_with},
    io::Errno,
    process::getuid,
};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, File},
    io::{self, ErrorKind, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Component, Path, PathBuf},
    process,
    time::{SystemTime, UNIX_EPOCH},
};

/// In one step and only when nothing has the new path.
fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

/// Gives an item another name in its folder, one that nothing has. Tells its new path.
pub fn rename(from: &Path, name: &OsStr) -> io::Result<PathBuf> {
    let is_name = |part: Component| matches!(part, Component::Normal(only) if only == name);
    let mut parts = Path::new(name).components();
    if !(parts.next().is_some_and(is_name) && parts.next().is_none()) {
        return Err(io::Error::other(format!("{name:?} cannot be a name")));
    }
    let to = from.with_file_name(name);
    match move_to(from, &to) {
        // Some file systems do not tell the cases of letters apart. There the item itself has the new name, and the
        // system changes nothing unless it has another one in between. When both are names of one file, the second step
        // fails.
        Err(error) if error.kind() == ErrorKind::AlreadyExists && is_same_item(from, &to) => {
            let between = from.with_file_name(format!(".pdplay-{}", process::id()));
            move_to(from, &between)?;
            if let Err(error) = move_to(&between, &to) {
                move_to(&between, from)?;
                return Err(error);
            }
        }
        result => result?,
    }
    Ok(to)
}

/// Whether both paths lead to one item, not to two with the same content.
fn is_same_item(one: &Path, other: &Path) -> bool {
    let [one, other] = [one, other].map(|path| fs::symlink_metadata(path).map(|item| (item.dev(), item.ino())));
    matches!((one, other), (Ok(one), Ok(other)) if one == other)
}

/// The home folder and the trash of the user, `None` when the system does not tell them.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub home: Option<PathBuf>,
    pub trash: Option<PathBuf>,
}

impl Places {
    /// `variable` reads the environment.
    pub fn new(variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let folder = |name| variable(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let home = folder("HOME");
        let data = folder("XDG_DATA_HOME").or_else(|| Some(home.as_ref()?.join(".local/share")));
        Self { trash: data.map(|data| data.join("Trash")), home }
    }

    /// Moves an item to the trash of the user or, from another file system, to the one that this file system has for
    /// the user.
    pub fn throw_away(&self, path: &Path) -> io::Result<()> {
        if let Some(trash) = &self.trash {
            match put_into(trash, path, path) {
                Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
                result => return result,
            }
        }
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(ErrorKind::InvalidInput.into());
        };
        let folder = fs::canonicalize(folder)?;
        let device = fs::metadata(&folder)?.dev();
        let is_same = |folder: &&Path| fs::metadata(folder).is_ok_and(|metadata| metadata.dev() == device);
        let top = folder.ancestors().take_while(is_same).last().unwrap_or(&folder);
        let path = folder.join(name);
        put_into(&trash_of_volume(top)?, &path, path.strip_prefix(top).unwrap_or(&path))
    }
}

/// The trash of this user in the topmost folder of a file system.
fn trash_of_volume(top: &Path) -> io::Result<PathBuf> {
    let user = getuid().as_raw();
    // Others must not be able to put something else in its place.
    let make_own = |folder: PathBuf| {
        make_folder(&folder)?;
        let made = fs::symlink_metadata(&folder)?;
        if made.is_dir() && made.uid() == user { Ok(folder) } else { Err(io::Error::from(Errno::ACCESS)) }
    };
    let shared = top.join(".Trash");
    if fs::symlink_metadata(&shared).is_ok_and(|shared| shared.is_dir() && shared.mode() & 0o1000 != 0)
        && let Ok(own) = make_own(shared.join(user.to_string()))
    {
        return Ok(own);
    }
    make_own(top.join(format!(".Trash-{user}")))
}

/// For this user only.
fn make_folder(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// `original` is what the trash says about where the item was.
fn put_into(trash: &Path, path: &Path, original: &Path) -> io::Result<()> {
    let [files, info] = ["files", "info"].map(|folder| trash.join(folder));
    make_folder(&files)?;
    make_folder(&info)?;
    let text = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encode(original), now());
    let name = path.file_name().unwrap_or_default();
    for number in 1.. {
        let name = numbered(name, number);
        let mut described = name.clone();
        described.push(ENDING);
        let info = info.join(described);
        // Whoever makes it has the name.
        let mut file = match File::create_new(&info) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            file => file?,
        };
        let Err(error) = file.write_all(text.as_bytes()).and_then(|()| move_to(path, &files.join(&name))) else {
            break;
        };
        fs::remove_file(&info)?;
        if error.kind() != ErrorKind::AlreadyExists {
            return Err(error);
        }
    }
    Ok(())
}

/// Of the file that describes an item in the trash.
const ENDING: &str = ".trashinfo";
const LONGEST_NAME: usize = 255;

/// The name in the trash, where others may have the same.
fn numbered(name: &OsStr, number: usize) -> OsString {
    let end = if number == 1 { String::new() } else { format!(".{number}") };
    let room = LONGEST_NAME - ENDING.len() - end.len();
    let mut bytes = name.as_bytes().to_vec();
    if bytes.len() > room {
        let starts_sign = |at: &usize| bytes[*at] & 0xc0 != 0x80;
        bytes.truncate((0..=room).rev().find(starts_sign).unwrap_or(room));
    }
    bytes.extend(end.into_bytes());
    OsString::from_vec(bytes)
}

fn encode(path: &Path) -> String {
    let encode = |byte: &u8| match byte {
        b'/' | b'-' | b'_' | b'.' | b'~' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => char::from(*byte).to_string(),
        byte => format!("%{byte:02X}"),
    };
    path.as_os_str().as_bytes().iter().map(encode).collect()
}

/// The local time as `YYYY-MM-DDThh:mm:ss`.
fn now() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()) as libc::time_t;
    // SAFETY: a `tm` of zeros is a right one, and both pointers are to variables that live here.
    let time = unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut time);
        time
    };
    let (year, month) = (time.tm_year + 1900, time.tm_mon + 1);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}", time.tm_mday, time.tm_hour, time.tm_min, time.tm_sec)
}
