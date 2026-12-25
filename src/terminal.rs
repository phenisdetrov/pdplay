//! The commands the player is launched with, and what it writes to the terminal.

use pdplay_engine::error;
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Write},
    panic,
    path::PathBuf,
    process, thread,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// `subtitles` are the files that are given for this one.
    Play {
        config: Option<PathBuf>,
        path: Option<PathBuf>,
        subtitles: Vec<PathBuf>,
    },
    WriteConfig(PathBuf),
    PrintConfig,
    Help,
}

const SYNTAX: [&str; 6] = [
    r#"pdplay = [ config ] , [ play ] | config-write | config-print | help ;"#,
    r#"config = "-c" , path ;"#,
    r#"play = ( "-p" | "--play" ) , path , { ( "-s" | "--subtitle" ) , path } ;"#,
    r#"config-write = ( "-cw" | "--config-write" ) , path ;"#,
    r#"config-print = "-cp" | "--config-print" ;"#,
    r#"help = "-h" | "--help" ;"#,
];

impl Command {
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, Message> {
        let arguments = Vec::from_iter(arguments);
        if arguments.iter().any(|word| word == "-h" || word == "--help") {
            return Ok(Self::Help);
        }
        let mut arguments = arguments.into_iter();
        let mut next = || arguments.next();
        let wrong = |who: &OsString, text: &str| Err(Message::error("ARGUMENTS", who.to_string_lossy(), text));

        let (mut config, mut word) = (None, next());
        if let Some(option) = word.as_ref().filter(|word| *word == "-c") {
            let Some(path) = next() else { return wrong(option, "A path to a config must follow") };
            (config, word) = (Some(PathBuf::from(path)), next());
        }
        let Some(word) = word else { return Ok(Self::Play { config, path: None, subtitles: Vec::new() }) };
        let command = match word.to_str() {
            Some("-p" | "--play") => {
                let Some(path) = next() else { return wrong(&word, "A path to a file must follow") };
                let mut subtitles = Vec::new();
                while let Some(word) = next() {
                    if word != "-s" && word != "--subtitle" {
                        return wrong(&word, "This argument is one too many, only \"-s path\" may follow");
                    }
                    let Some(path) = next() else {
                        return wrong(&word, "A path to a file with subtitles must follow");
                    };
                    subtitles.push(path.into());
                }
                Self::Play { config, path: Some(path.into()), subtitles }
            }
            Some("-cw" | "--config-write" | "-cp" | "--config-print") if config.is_some() => {
                return wrong(&word, "This option does not go with -c");
            }
            Some("-cw" | "--config-write") => {
                let Some(path) = next() else { return wrong(&word, "A path to write to must follow") };
                Self::WriteConfig(path.into())
            }
            Some("-cp" | "--config-print") => Self::PrintConfig,
            Some("-s" | "--subtitle") => return wrong(&word, "This option must follow \"-p path\""),
            Some("-c") => return wrong(&word, "This option is repeated"),
            _ => return wrong(&word, "There is no such option, \"pdplay --help\" prints all of them"),
        };
        next().map_or(Ok(command), |extra| wrong(&extra, "This argument is one too many"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Info,
    Success,
    Error,
}

/// `REALM: WHO: MSG`: the stage of the work, the object, a complete statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    state: State,
    realm: &'static str,
    who: String,
    text: String,
}

impl Message {
    pub fn error(realm: &'static str, who: impl Into<String>, text: impl Into<String>) -> Self {
        Self { state: State::Error, realm, who: who.into(), text: text.into() }
    }

    pub fn success(realm: &'static str, who: impl Into<String>, text: impl Into<String>) -> Self {
        Self { state: State::Success, ..Self::error(realm, who, text) }
    }

    /// The result only tells whether stdout still leads anywhere.
    pub fn write(&self) -> io::Result<()> {
        let mut out = io::stdout();
        let Self { state, realm, who, text } = self;
        // A line feed in a name would end the line, and an escape sequence would do what it says.
        let [who, text] = [who, text].map(|part| part.replace(char::is_control, " "));
        if !out.is_terminal() {
            return writeln!(out, "{realm}: {who}: {text}");
        }
        let color = match state {
            State::Info => "1;97",
            State::Success => "1;92",
            State::Error => "1;91",
        };
        writeln!(out, "\x1b[1;97m{realm}: {who}:\x1b[0m \x1b[{color}m{text}\x1b[0m")
    }
}

/// The syntax of the arguments in EBNF.
pub fn write_help() -> io::Result<()> {
    Message { state: State::Info, ..Message::error("HELP", "pdplay", "The syntax of the arguments follows") }
        .write()?;
    let mut out = io::stdout();
    let [start, end] = if out.is_terminal() { ["\x1b[1;97m", "\x1b[0m"] } else { [""; 2] };
    SYNTAX.iter().try_for_each(|line| writeln!(out, "{start}{line}{end}"))
}

/// A crash is an error like any other: one message, and the exit code 1 if it ends the player. One that only fails a
/// file is shown in the window.
pub fn report_crashes() {
    panic::set_hook(Box::new(|info| {
        if error::is_caught() {
            return;
        }
        let reason = info.payload_as_str().unwrap_or("The reason is unknown");
        let place = info.location().map(|place| format!(", {place}")).unwrap_or_default();
        let _ = Message::error("PLAYER", "pdplay", format!("The player has crashed: {reason}{place}")).write();
        if thread::current().name() == Some("main") {
            process::exit(1);
        }
    }));
}
