//! The settings the player starts with, and where it finds them. The player only reads them.

use crate::{
    actions::{Binding, Bindings, find_action},
    folder::Show,
    keys::BindBy,
    launch::SecondLaunch,
    panel::Mode,
    picture::Background,
    terminal::Message,
    theme::{Colors, Theme, parse_color},
    units::BitrateUnit,
};
use serde::{
    Deserialize,
    de::{Deserializer, Error, MapAccess, Visitor},
};
use serde_json::Value;
use std::{
    env,
    ffi::OsString,
    fmt, fs,
    path::{Path, PathBuf},
    slice,
};

/// Every setting and binding with its default, as the player prints and writes it.
pub const DEFAULT: &str = include_str!("../assets/config.json");

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub panel: Mode,
    /// 1 is the usual one.
    pub volume: f64,
    /// 1 is the usual one.
    pub speed: f64,
    pub second_launch: SecondLaunch,
    /// In seconds.
    pub seek_step: f64,
    /// In seconds.
    pub seek_second_step: f64,
    pub tree_show: Show,
    pub tree_in_opens_file: bool,
    /// Never empty.
    pub backgrounds: Vec<Background>,
    /// Never empty.
    pub themes: Vec<Theme>,
    /// The number of the theme at start.
    pub theme: usize,
    pub bitrate_unit: BitrateUnit,
    pub bind_by: BindBy,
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
    /// Reads the given file or else the first of the places that exists.
    pub fn load(given: Option<&Path>, places: &[PathBuf]) -> Result<Self, Message> {
        let Some(path) = given.or_else(|| places.iter().map(PathBuf::as_path).find(|path| path.exists())) else {
            return Ok(Self::default());
        };
        let wrong = |text| Message::error("CONFIG", path.to_string_lossy(), text);
        let text = fs::read_to_string(path).map_err(|error| wrong(format!("The file cannot be read: {error}")))?;
        Self::parse(&text).map_err(wrong)
    }

    /// What the text leaves out has its default.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (given, default) = (File::parse(text)?, File::parse(DEFAULT)?);
        let settings = Settings::new(given.behaviour, default.behaviour)?;
        let themes = read_themes(given.themes.or(default.themes).unwrap_or_default())?;
        let milliseconds = |value: &Value| value.as_u64().filter(|value| *value > 0).map(|value| value as f64 / 1e3);
        let color = |value: &Value| Background::parse(value.as_str()?);
        let colors = |value: &Value| value.as_array()?.iter().map(color).collect::<Option<Vec<_>>>();
        Ok(Self {
            panel: settings.choose("activatePanel", &[("hover", Mode::Hover), ("always", Mode::Always)])?,
            volume: settings.read("defaultVolume", "from 0 to 250", |value| {
                value.as_f64().filter(|volume| (0.0..=250.0).contains(volume)).map(|volume| volume / 100.0)
            })?,
            speed: settings.read("defaultSpeed", "from 25 to 250 in steps of 25", |value| {
                let is_right = |speed: &f64| (25.0..=250.0).contains(speed) && speed % 25.0 == 0.0;
                value.as_f64().filter(is_right).map(|speed| speed / 100.0)
            })?,
            second_launch: settings
                .choose("secondLaunch", &[("replace", SecondLaunch::Replace), ("instance", SecondLaunch::Instance)])?,
            seek_step: settings.read("seekStep", "a whole number above 0", milliseconds)?,
            seek_second_step: settings.read("seekSecondStep", "a whole number above 0", milliseconds)?,
            tree_show: settings.choose(
                "treeShow",
                &[("all", Show::All), ("onlyVisible", Show::OnlyVisible), ("onlyCapable", Show::OnlyCapable)],
            )?,
            tree_in_opens_file: settings.read("treeInOpensFile", "true or false", Value::as_bool)?,
            backgrounds: settings.read(
                "backgrounds",
                "a list of colors like \"FF8000\", \"chess-dark\" and \"chess-light\"",
                |value| colors(value).filter(|colors| !colors.is_empty()),
            )?,
            theme: settings.read("defaultTheme", "the name of a theme from \"themes\"", |value| {
                themes.iter().position(|theme| Some(theme.name.as_str()) == value.as_str())
            })?,
            themes,
            bitrate_unit: settings.choose("bitrateUnit", &[("bit", BitrateUnit::Bit), ("byte", BitrateUnit::Byte)])?,
            bind_by: settings.choose("bindBy", &[("xkb", BindBy::Xkb), ("scancode", BindBy::Scancode)])?,
            bindings: read_bindings(given.bind.unwrap_or_default(), default.bind.unwrap_or_default())?,
        })
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::parse("{}").expect("the default config is right")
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

    fn read<T>(&self, name: &str, expected: &str, read: impl Fn(&Value) -> Option<T>) -> Result<T, String> {
        let Entry(_, value) = self.0.iter().find(|setting| setting.0 == name).expect("every setting has a default");
        read(value).ok_or_else(|| wrong(name, expected, value))
    }

    fn choose<T: Copy>(&self, name: &str, choices: &[(&str, T)]) -> Result<T, String> {
        let names: Vec<String> = choices.iter().map(|(choice, _)| format!("{choice:?}")).collect();
        let (last, others) = names.split_last().expect("there is something to choose from");
        self.read(name, &format!("{} or {last}", others.join(", ")), |value| {
            choices.iter().find(|(choice, _)| value.as_str() == Some(choice)).map(|(_, choice)| *choice)
        })
    }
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
    if themes.is_empty() { Err("There is no theme in \"themes\"".to_owned()) } else { Ok(themes) }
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
    themes: Option<Vec<Entry>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Bind {
    clear: bool,
    list: Vec<Entry>,
}

impl File {
    fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("The file is wrong: {error}"))
    }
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
