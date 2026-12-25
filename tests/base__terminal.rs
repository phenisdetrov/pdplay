use crate::support::*;
use pdplay::{
    config::DEFAULT,
    launch::{Launch, Listener},
};
use std::{
    fs,
    process::{Command, Output, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// The real player without a display, so that it cannot open its window. In the folder is all that it may know of: the
/// config, the sockets of other players and the home folder.
fn pdplay(folder: &Folder) -> Command {
    in_environment(Command::new(env!("CARGO_BIN_EXE_pdplay")), folder)
}

fn in_environment(mut command: Command, folder: &Folder) -> Command {
    command.env_clear().stdin(Stdio::null()).current_dir(folder.path(""));
    ["HOME", "PDPLAY_HOME_DIR", "XDG_RUNTIME_DIR"].iter().for_each(|name| _ = command.env(name, folder.path("")));
    command
}

/// What it writes, and whether it succeeds.
pub fn run(folder: &Folder, arguments: &[&str]) -> (String, bool) {
    finish(pdplay(folder), arguments)
}

/// The same with another variable HOME or without it.
pub fn run_at(folder: &Folder, home: Option<&str>, arguments: &[&str]) -> (String, bool) {
    let mut command = pdplay(folder);
    match home {
        Some(home) => command.env("HOME", home),
        None => command.env_remove("HOME"),
    };
    finish(command, arguments)
}

fn finish(mut command: Command, arguments: &[&str]) -> (String, bool) {
    let Output { status, stdout, stderr } = command.args(arguments).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&stderr), "", "{arguments:?}");
    assert!(matches!(status.code(), Some(0 | 1)), "{arguments:?}: {status}");
    (String::from_utf8(stdout).unwrap(), status.success())
}

/// The same in a terminal.
fn run_in_terminal(folder: &Folder, arguments: &[&str]) -> String {
    let list = folder.write("arguments", arguments.join("\0"));
    let script = format!("exec xargs -0 -a '{}' '{}'", list.display(), env!("CARGO_BIN_EXE_pdplay"));
    let mut command = in_environment(Command::new("/usr/bin/script"), folder);
    let output = command.env("PATH", "/usr/bin").args(["-qec", &script, "/dev/null"]).output().unwrap();
    // A terminal ends its lines so.
    String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n")
}

/// What the player says when it has understood everything.
const NO_DISPLAY: &str = "WINDOW: pdplay: The window cannot be opened: There is no display\n";

// Given: a folder of sockets on which another player listens; the player launched with a file, also with subtitles, with a path that has a
// space and a line feed, also with a config; launched without a file, with and without a config.
// Expected: the open player gets the paths as they were given and the directory it was launched from. Without a file it
// goes on to its own window, and so it does with a config that says so.
#[test]
fn i__play_launches_with_file() {
    let folder = Folder::new();
    folder.write("replace.json", r#"{ "behaviour": [{ "secondLaunch": "replace" }] }"#);
    folder.write("instance.json", r#"{ "behaviour": [{ "secondLaunch": "instance" }] }"#);
    fs::create_dir(folder.path("b")).unwrap();
    ["a.srt", "b/ё.srt"].iter().for_each(|name| _ = folder.write(name, "1\n0:0:1,0 --> 0:0:2,0\na"));
    let (sender, launches) = mpsc::channel();
    let _listener = Listener::start(&folder.path("pdplay"), move |launch| sender.send(launch).unwrap()).unwrap();
    for (arguments, given) in [
        (&["play", "a.mp4"][..], Some("a.mp4")),
        (&["play", "/no/a b\n.mp4"], Some("/no/a b\n.mp4")),
        (&["play", "-c"], Some("-c")),
        (&["play", "a.mp4", "subtitle", "a.srt"], Some("a.mp4")),
        (&["play", "subtitle", "subtitle", "b/ё.srt", "a.srt", "a.srt"], Some("subtitle")),
        (&["-c", "instance.json", "play", "a.mp4", "subtitle", "a.srt"], None),
        (&["-c", "replace.json", "play", "../ё.mp4"], Some("../ё.mp4")),
        (&["-c", "instance.json", "play", "a.mp4"], None),
        (&["-c", "replace.json"], None),
        (&[], None),
    ] {
        let expected = if given.is_some() { ("".to_owned(), true) } else { (NO_DISPLAY.to_owned(), false) };
        assert_eq!(run(&folder, arguments), expected, "{arguments:?}");
        let wd = folder.path("").components().collect();
        let subtitles = arguments.iter().skip_while(|word| **word != "play").skip(3).map(|path| path.into()).collect();
        let launch = given.map(|path| Launch { wd, path: Some(path.into()), subtitles });
        assert_eq!(launches.recv_timeout(Duration::from_millis(if given.is_some() { 5000 } else { 0 })).ok(), launch);
    }
}

// Given: the real program, which waits for a config that nobody writes.
// Expected: the system has noted that it is the first to end when there is no memory left.
#[test]
fn i__player_is_ended_first_without_memory() {
    let folder = Folder::with(&[]);
    assert!(Command::new("mkfifo").arg(folder.path("config.json")).status().unwrap().success());
    let mut player = pdplay(&folder).args(["-c", "config.json"]).spawn().unwrap();
    let noted = || fs::read_to_string(format!("/proc/{}/oom_score_adj", player.id())).unwrap_or_default();
    let start = Instant::now();
    while noted().trim() != "1000" && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(1));
    }
    let noted = noted();
    player.kill().unwrap();
    player.wait().unwrap();
    assert_eq!(noted.trim(), "1000");
}

// Given: no display, or one that is not there; a launch with an image, with a file that does not open and without a
// file.
// Expected: the player ends at once and writes why.
#[test]
fn i__without_display_player_does_not_start() {
    let folder = Folder::with(&["broken.mp4"]);
    folder.copy("image.png", "a.png");
    for arguments in [&["play", "a.png"][..], &["play", "broken.mp4"], &[]] {
        assert_eq!(run(&folder, arguments), (NO_DISPLAY.to_owned(), false));
        for display in [("WAYLAND_DISPLAY", "wayland-77"), ("DISPLAY", ":7777")] {
            let output = pdplay(&folder).args(arguments).env(display.0, display.1).output().unwrap();
            let written = String::from_utf8(output.stdout).unwrap();
            assert!(output.status.code() == Some(1) && written.contains(display.1), "{written:?}");
            assert_eq!(written.lines().count(), 1, "{written:?}");
        }
    }
}

// Given: an open player; launches with subtitles that are missing, are a folder or no SRT, alone and after right ones.
// Expected: the player does not start and writes which file is wrong and why; the open one is not given anything.
#[test]
fn i__wrong_subtitles_stop_start() {
    let folder = Folder::with(&["folder/", "text.srt"]);
    folder.write("a.srt", "1\n0:0:1,0 --> 0:0:2,0\na");
    let (sender, launches) = mpsc::channel();
    let _listener = Listener::start(&folder.path("pdplay"), move |launch| sender.send(launch).unwrap()).unwrap();
    for (name, reason) in
        [("none.srt", "No such file"), ("folder", "It is not a regular file"), ("text.srt", "It is not an SRT")]
    {
        for paths in [&[name][..], &["a.srt", name, "a.srt"]] {
            let (written, succeeds) = run(&folder, &[&["play", "a.mp4", "subtitle"], paths].concat());
            assert!(written.starts_with(&format!("SUBTITLES: {name}: They cannot be read: {reason}")), "{written}");
            assert!(!succeeds && written.lines().count() == 1);
        }
    }
    assert!(launches.recv_timeout(Duration::from_millis(200)).is_err());
}

// Given: `config write PATH` where there is no file, and where there is a longer one; then a folder that does not
// exist.
// Expected: both times the file is the default config, exactly. The other one is told as an error.
#[test]
fn i__config_write_replaces_file() {
    let folder = Folder::new();
    for old in [None, Some("x".repeat(100_000))] {
        old.map(|old| folder.write("written.json", old));
        let (written, succeeds) = run(&folder, &["config", "write", "written.json"]);
        assert_eq!((written.as_str(), succeeds), ("CONFIG: written.json: The default config is written\n", true));
        assert_eq!(fs::read_to_string(folder.path("written.json")).unwrap(), DEFAULT);
    }
    let (written, succeeds) = run(&folder, &["config", "write", "none/a.json"]);
    assert!(written.starts_with("CONFIG: none/a.json: The file cannot be written: ") && !succeeds, "{written}");
}

// Given: `config print` in a terminal and not, with a config that is wrong.
// Expected: the default config and nothing else, no colors either.
#[test]
fn i__config_print_prints_only_default_config() {
    let folder = Folder::new();
    folder.write("config.json", "wrong");
    assert_eq!(run(&folder, &["config", "print"]), (DEFAULT.to_owned(), true));
    assert_eq!(run_in_terminal(&folder, &["config", "print"]), DEFAULT);
}

// Given: arguments that do not fit the commands.
// Expected: the player does not start and writes which argument is wrong.
#[test]
fn i__wrong_arguments_stop_start() {
    let folder = Folder::new();
    folder.write("c.json", "{}");
    for (arguments, told) in [
        (&["a.mp4"][..], "a.mp4"),
        (&["play"], "play"),
        (&["play", "a.mp4", "b.mp4"], "b.mp4"),
        (&["play", "a.mp4", "-c", "c.json"], "-c"),
        (&["play", "a.mp4", "subtitle"], "subtitle"),
        (&["play", "a.mp4", "subtitles", "a.srt"], "subtitles"),
        (&["subtitle", "a.srt"], "subtitle"),
        (&["-c"], "-c"),
        (&["-c", "c.json", "-c", "c.json"], "-c"),
        (&["-c", "c.json", "config", "print"], "config"),
        (&["config"], "config"),
        (&["config", "read"], "read"),
        (&["config", "write"], "write"),
        (&["config", "write", "a", "b"], "b"),
        (&["config", "print", "a"], "a"),
        (&["--loud"], "--loud"),
        (&[""], ""),
    ] {
        let (written, succeeds) = run(&folder, arguments);
        assert!(written.starts_with(&format!("ARGUMENTS: {told}: ")) && !succeeds, "{arguments:?}: {written:?}");
    }
    assert!(!folder.path("a").exists());
}

// Given: every kind of message; names of files and commands with a line feed, an escape sequence for red, a tab and
// other control characters.
// Expected: one line `REALM: WHO: MSG` without control characters, where MSG is a whole sentence. In a terminal `REALM:
// WHO:` is bold bright white and MSG green for success and red for an error, elsewhere there is no color.
#[test]
fn i__messages_have_realm_who_and_msg() {
    const WHITE: &str = "\x1b[1;97m";
    const GREEN: &str = "\x1b[1;92m";
    const RED: &str = "\x1b[1;91m";
    let folder = Folder::new();
    folder.write("bad.json", r#"{ "behaviour": [{ "defaultVolume": 300 }] }"#);
    folder.write("cut.json", "{");
    folder.write("bad name\n.json", "{ \"\x1b[31m\": \"\n\" }");
    for (arguments, realm, who, color) in [
        (&["loud"][..], "ARGUMENTS", "loud", RED),
        (&["-c", "none.json"], "CONFIG", "none.json", RED),
        (&["-c", "bad.json"], "CONFIG", "bad.json", RED),
        (&["-c", "cut.json"], "CONFIG", "cut.json", RED),
        (&["config", "write", "none/a.json"], "CONFIG", "none/a.json", RED),
        (&["config", "write", "a.json"], "CONFIG", "a.json", GREEN),
        (&[], "WINDOW", "pdplay", RED),
        (&["-c", "no\nfile\x1b[31m"], "CONFIG", "no file [31m", RED),
        (&["-c", "bad name\n.json"], "CONFIG", "bad name .json", RED),
        (&["no\r\n\tcommand\u{9b}31m"], "ARGUMENTS", "no   command 31m", RED),
        (&["play", "a", "b\n\x07c"], "ARGUMENTS", "b  c", RED),
        (&["config", "write", "a\nb\x1b[31m"], "CONFIG", "a b [31m", GREEN),
    ] {
        let (written, succeeds) = run(&folder, arguments);
        assert_eq!(succeeds, color == GREEN, "{arguments:?}");
        let line = written.strip_suffix('\n').expect("the message is not a line");
        assert!(!line.contains(char::is_control), "{line:?}");
        let text = line.strip_prefix(&format!("{realm}: {who}: ")).unwrap_or_else(|| panic!("{line:?}"));
        assert!(text.contains(' ') && !text.starts_with(char::is_lowercase) && !text.ends_with(':'), "{line:?}");
        if !arguments.is_empty() {
            let colored = format!("{WHITE}{realm}: {who}:\x1b[0m {color}{text}\x1b[0m\n");
            assert_eq!(run_in_terminal(&folder, arguments), colored);
        }
    }
}
