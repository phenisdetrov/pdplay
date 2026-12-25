//! The settings the player starts with, and where it finds them. The player only reads them.

use crate::{
    actions::{Binding, Bindings, find_action},
    folder::{ContentFilter, straighten},
    fonts,
    keys::ResolveBy,
    launch::SecondLaunch,
    panel::Mode,
    picture::Background,
    subtitles::parse_ground,
    terminal::Message,
    theme::{Colors, Theme, parse_color},
    units::BitrateUnit,
};
use serde::{
    Deserialize,
    de::{Deserializer, Error, IgnoredAny, MapAccess, Visitor},
};
use serde_json::Value;
use std::{
    env,
    ffi::OsString,
    fmt, fs,
    path::{Path, PathBuf},
    slice,
    time::Duration,
};

/// Every setting and binding with its default, as the player prints and writes it.
pub const DEFAULT: &str = include_str!("../assets/config.json");

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Never empty, like all the lists here. The first one is the one at start.
    pub panel_mode_cycle: Vec<Mode>,
    pub panel_active_on_startup: bool,
    /// 1 is the usual one.
    pub volume: f64,
    /// 1 is the usual one.
    pub speed: f64,
    pub second_launch: SecondLaunch,
    /// In seconds.
    pub seek_step: f64,
    /// In seconds.
    pub seek_second_step: f64,
    pub tree_content_filter: Vec<ContentFilter>,
    pub tree_in_open: bool,
    pub background: Vec<Background>,
    pub bitrate_unit: BitrateUnit,
    /// 1 is the usual speed.
    pub speed_step: f64,
    /// 1 is the usual volume.
    pub volume_step: f64,
    /// Times a second.
    pub repeat_rate: u32,
    pub message_timeout: Duration,
    pub osd_timeout: Duration,
    pub has_subtitles: bool,
    /// 1 is the usual size.
    pub subtitle_scale: Vec<f32>,
    /// `RRGGBBAA`.
    pub subtitle_ground: Vec<u32>,
    pub font_mono: String,
    pub font_sans: String,
    pub goto_path: Vec<PathBuf>,
    pub theme: Vec<Theme>,
    pub resolve_by: ResolveBy,
    pub bindings: Bindings,
}

/// The files a config is looked for in, the first one goes first. `variable` reads the environment.
pub fn places(variable: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    // An empty variable means the same as a missing one.
    let folder = |name| variable(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let list = variable("XDG_CONFIG_DIRS").unwrap_or_default();
    let listed = env::split_paths(&list).filter(|path| !path.as_os_str().is_empty()).map(|path| path.join("pdplay"));
    let mut folders = Vec::from_iter(folder("PDPLAY_HOME_DIR"));
    folders.push("/etc/conf/pdplay".into());
    folders.extend(folder("XDG_CONFIG_HOME").map(|folder| folder.join("pdplay")));
    folders.extend(folder("HOME").map(|folder| folder.join(".config/pdplay")));
    folders.extend(listed);
    folders.extend(["/etc/xdg/pdplay".into(), "/etc/pdplay".into()]);
    folders.into_iter().map(|folder| folder.join("config.json")).collect()
}

impl Config {
    /// Reads the given file or else the first of the places that exists. `variable` reads the environment.
    pub fn load(
        given: Option<&Path>,
        places: &[PathBuf],
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Self, Message> {
        let Some(path) = given.or_else(|| places.iter().map(PathBuf::as_path).find(|path| path.exists())) else {
            return Self::parse("{}", variable).map_err(|text| Message::error("CONFIG", "default config", text));
        };
        let wrong = |text| Message::error("CONFIG", path.to_string_lossy(), text);
        let text = fs::read_to_string(path).map_err(|error| wrong(format!("The file cannot be read: {error}")))?;
        Self::parse(&text, variable).map_err(wrong)
    }

    /// What the text leaves out has its default. `variable` reads the environment.
    pub fn parse(text: &str, variable: impl Fn(&str) -> Option<OsString>) -> Result<Self, String> {
        let (given, default) = (File::parse(text)?, File::parse(DEFAULT)?);
        let settings = Settings::new(given.behaviour, default.behaviour)?;
        let (given_bind, default_bind) = (given.bind.unwrap_or_default(), default.bind.unwrap_or_default());
        let resolve_by = given_bind.resolve_by.clone().or_else(|| default_bind.resolve_by.clone()).unwrap_or_default();
        let read_time = |name: &str| {
            settings.read(name, "a whole number from 0 to 3600000", |value| {
                value.as_u64().filter(|value| *value <= 3_600_000).map(Duration::from_millis)
            })
        };
        let read_font = |name: &str| {
            settings.read(name, "the name of a font that is there", |value| {
                value.as_str().filter(|font| fonts::is_there(font)).map(str::to_owned)
            })
        };
        Ok(Self {
            panel_mode_cycle: settings.choose_some("panelModeCycle", &Mode::NAMES)?,
            panel_active_on_startup: settings.read("panelActiveOnStartup", "true or false", Value::as_bool)?,
            volume: settings.read("defaultVolume", "from 0 to 250", |value| {
                value.as_f64().filter(|volume| (0.0..=250.0).contains(volume)).map(|volume| volume / 100.0)
            })?,
            speed: settings.read("defaultSpeed", "from 25 to 300 in steps of 25", |value| {
                let is_right = |speed: &f64| (25.0..=300.0).contains(speed) && speed % 25.0 == 0.0;
                value.as_f64().filter(is_right).map(|speed| speed / 100.0)
            })?,
            second_launch: settings
                .choose("secondLaunch", &[("replace", SecondLaunch::Replace), ("instance", SecondLaunch::Instance)])?,
            seek_step: read_time("seekStep")?.as_secs_f64(),
            seek_second_step: read_time("seekSecondStep")?.as_secs_f64(),
            tree_content_filter: settings.choose_some("treeContentFilter", &ContentFilter::NAMES)?,
            tree_in_open: settings.read("treeInOpen", "true or false", Value::as_bool)?,
            background: settings.read(
                "background",
                "a list of \"chessDark\", \"chessLight\" and colors like \"FF8000\"",
                |value| read_list(value, |value| Background::parse(value.as_str()?)),
            )?,
            bitrate_unit: settings.choose("bitrateUnit", &[("bit", BitrateUnit::Bit), ("byte", BitrateUnit::Byte)])?,
            speed_step: settings.read("speedStep", "25, 50, 75 or 100", |value| {
                value.as_u64().filter(|step| [25, 50, 75, 100].contains(step)).map(|step| step as f64 / 100.0)
            })?,
            volume_step: settings.read("volumeStep", "a whole number from 1 to 100", |value| {
                value.as_u64().filter(|step| (1..=100).contains(step)).map(|step| step as f64 / 100.0)
            })?,
            repeat_rate: settings.read("repeatRate", "a whole number from 1 to 100", |value| {
                value.as_u64().filter(|rate| (1..=100).contains(rate)).map(|rate| rate as u32)
            })?,
            message_timeout: read_time("messageTimeout")?,
            osd_timeout: read_time("osdTimeout")?,
            has_subtitles: settings.read("defaultSubtitle", "true or false", Value::as_bool)?,
            subtitle_scale: settings.read("subtitleScale", "a list of whole numbers from 10 to 1000", |value| {
                read_list(value, |scale| {
                    scale.as_u64().filter(|scale| (10..=1000).contains(scale)).map(|scale| scale as f32 / 100.0)
                })
            })?,
            subtitle_ground: settings.read(
                "subtitleBackgroundColor",
                "a list of colors like \"FF8000FF\"",
                |value| read_list(value, |value| parse_ground(value.as_str()?)),
            )?,
            font_mono: read_font("fontMono")?,
            font_sans: read_font("fontSans")?,
            goto_path: read_folders("gotoPath", settings.value("gotoPath"), variable)?,
            theme: read_themes(given.theme.or(default.theme).unwrap_or_default())?,
            resolve_by: choose(
                "resolveBy",
                &resolve_by,
                &[("scancode", ResolveBy::Scancode), ("xkb", ResolveBy::Xkb)],
            )?,
            bindings: read_bindings(given_bind, default_bind)?,
        })
    }
}

/// Every setting with its value.
struct Settings(Vec<Entry>);

impl Settings {
    fn new(given: Option<Vec<Entry>>, default: Option<Vec<Entry>>) -> Result<Self, String> {
        let mut settings = default.unwrap_or_default();
        let mut seen = Vec::new();
        for Entry(name, value) in given.unwrap_or_default() {
            let Some(setting) = settings.iter_mut().find(|setting| setting.0 == name) else {
                return Err(format!("There is no setting {name:?}"));
            };
            if seen.contains(&name) {
                return Err(format!("The setting {name:?} is repeated"));
            }
            setting.1 = value;
            seen.push(name);
        }
        Ok(Self(settings))
    }

    fn value(&self, name: &str) -> &Value {
        let Entry(_, value) = self.0.iter().find(|setting| setting.0 == name).expect("every setting has a default");
        value
    }

    fn read<T>(&self, name: &str, expected: &str, read: impl Fn(&Value) -> Option<T>) -> Result<T, String> {
        let value = self.value(name);
        read(value).ok_or_else(|| wrong(name, expected, value))
    }

    fn choose<T: Copy>(&self, name: &str, choices: &[(&str, T)]) -> Result<T, String> {
        choose(name, self.value(name), choices)
    }

    /// A list of the choices.
    fn choose_some<T: Copy>(&self, name: &str, choices: &[(&str, T)]) -> Result<Vec<T>, String> {
        let expected = format!("a list of {}", names_of(choices, "and"));
        self.read(name, &expected, |value| read_list(value, |value| find_choice(value, choices)))
    }
}

fn choose<T: Copy>(name: &str, value: &Value, choices: &[(&str, T)]) -> Result<T, String> {
    find_choice(value, choices).ok_or_else(|| wrong(name, &names_of(choices, "or"), value))
}

fn find_choice<T: Copy>(value: &Value, choices: &[(&str, T)]) -> Option<T> {
    choices.iter().find(|(choice, _)| value.as_str() == Some(choice)).map(|(_, choice)| *choice)
}

pub fn name_of<T: PartialEq>(value: &T, choices: &[(&'static str, T)]) -> &'static str {
    choices.iter().find(|(_, choice)| choice == value).map_or("", |(name, _)| name)
}

/// `"a", "b" or "c"`.
fn names_of<T>(choices: &[(&str, T)], word: &str) -> String {
    let names: Vec<String> = choices.iter().map(|(choice, _)| format!("{choice:?}")).collect();
    let (last, others) = names.split_last().expect("there is something to choose from");
    format!("{} {word} {last}", others.join(", "))
}

/// `None` when the list is empty or something in it is wrong.
fn read_list<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    value.as_array().filter(|list| !list.is_empty())?.iter().map(read).collect()
}

/// Full paths of folders that exist, with `$NAME` for a variable of the environment.
fn read_folders(
    name: &str,
    value: &Value,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<Vec<PathBuf>, String> {
    let texts = read_list(value, |path| path.as_str().map(str::to_owned));
    let texts = texts.ok_or_else(|| wrong(name, "a list of paths like \"$HOME\"", value))?;
    let read = |text: &String| {
        let path = put_in_variables(text, &variable)?;
        if !path.is_absolute() {
            return Err(format!("{path:?} is not a full path"));
        }
        if path.is_dir() { Ok(straighten(&path)) } else { Err(format!("there is no folder {path:?}")) }
    };
    let read = |text| read(text).map_err(|problem| format!("{name:?} has {text:?}, but {problem}"));
    texts.iter().map(read).collect()
}

fn put_in_variables(text: &str, variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    let mut parts = text.split('$');
    let mut path = OsString::from(parts.next().unwrap_or_default());
    for part in parts {
        let is_of_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
        let (name, rest) = part.split_at(part.find(|sign| !is_of_name(sign)).unwrap_or(part.len()));
        path.push(variable(name).ok_or_else(|| format!("there is no variable {name:?}"))?);
        path.push(rest);
    }
    Ok(path.into())
}

fn wrong(name: &str, expected: &str, value: &Value) -> String {
    format!("{name:?} must be {expected}, not {value}")
}

fn read_themes(list: Vec<Entry>) -> Result<Vec<Theme>, String> {
    let mut themes: Vec<Theme> = Vec::new();
    for Entry(name, value) in list {
        let expected = || wrong(&name, &format!("a theme with the colors {}", Colors::NAMES.join(", ")), &value);
        let given = value.as_object().ok_or_else(expected)?;
        if let Some(color) = given.keys().find(|color| !Colors::NAMES.contains(&color.as_str())) {
            return Err(format!("There is no color {color:?}, but the theme {name:?} has it"));
        }
        let mut colors = [0; Colors::NAMES.len()];
        for (color, called) in colors.iter_mut().zip(Colors::NAMES) {
            let value = given.get(called).ok_or_else(|| format!("The theme {name:?} has no color {called:?}"))?;
            *color = value
                .as_str()
                .and_then(parse_color)
                .ok_or_else(|| format!("In the theme {name:?} {}", wrong(called, "a color like \"FF8000\"", value)))?;
        }
        if themes.iter().any(|theme| theme.name == name) {
            return Err(format!("The theme {name:?} is repeated"));
        }
        themes.push(Theme { name, colors: Colors::new(colors) });
    }
    if themes.is_empty() { Err("There is no theme in \"theme\"".to_owned()) } else { Ok(themes) }
}

/// The given bindings and the default ones that they leave.
fn read_bindings(given: Bind, mut default: Bind) -> Result<Bindings, String> {
    let mut bindings = read_keys(&given.list)?;
    if !given.clear {
        default.list.retain(|Entry(action, _)| !given.list.iter().any(|Entry(given, _)| given == action));
        let mut default = read_keys(&default.list)?;
        default.retain(|default| !bindings.iter().any(|given| given.is_same_key(default)));
        bindings.append(&mut default);
    }
    Ok(Bindings(bindings))
}

fn read_keys(list: &[Entry]) -> Result<Vec<Binding>, String> {
    let mut bindings: Vec<Binding> = Vec::new();
    for (index, Entry(action, keys)) in list.iter().enumerate() {
        let (place, found) = find_action(action)?;
        if list[..index].iter().any(|Entry(other, _)| other == action) {
            return Err(format!("The action {action:?} is repeated"));
        }
        let combinations = match keys {
            Value::Null => &[],
            Value::Array(combinations) => combinations.as_slice(),
            combination => slice::from_ref(combination),
        };
        for combination in combinations {
            let text = combination.as_str();
            let text = text.ok_or_else(|| wrong(action, "a combination of keys, an array of them or null", keys))?;
            let binding = Binding { keys: text.parse()?, place, action: found };
            if bindings.iter().any(|other| other.is_same_key(&binding)) {
                return Err(format!("{text:?} is bound twice in one place, the second time to {action:?}"));
            }
            bindings.push(binding);
        }
    }
    Ok(bindings)
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    bind: Option<Bind>,
    behaviour: Option<Vec<Entry>>,
    theme: Option<Vec<Entry>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Bind {
    clear: bool,
    #[serde(deserialize_with = "read_any")]
    resolve_by: Option<Value>,
    #[serde(rename = "description")]
    _description: IgnoredAny,
    list: Vec<Entry>,
}

impl File {
    fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("The file is wrong: {error}"))
    }
}

/// Whatever is there, also `null`, which would else be the same as nothing.
fn read_any<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// One item of a list: a name and its value. The description is for people only and is not even looked at.
struct Entry(String, Value);

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(EntryVisitor)
    }
}

struct EntryVisitor;

impl<'de> Visitor<'de> for EntryVisitor {
    type Value = Entry;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("one setting or binding in braces")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Entry, A::Error> {
        let mut entry: Option<Entry> = None;
        while let Some((name, value)) = fields.next_entry::<String, Value>()? {
            if name == "description" {
                continue;
            }
            if let Some(Entry(first, _)) = &entry {
                let problem = format!("each item describes one thing, but there are {first:?} and {name:?}");
                return Err(A::Error::custom(problem));
            }
            entry = Some(Entry(name, value));
        }
        entry.ok_or_else(|| A::Error::custom("there is an item with nothing but a description"))
    }
}
