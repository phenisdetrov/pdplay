//! How a combination of keys is written in the config, and which one is pressed.

use gpui_platform_linux::RawKey;
use std::{cell::LazyCell, env, ffi::OsString, fmt, str::FromStr, time::Duration};
use xkbcommon::xkb::{self, Keycode, Keymap, Keysym, compose};

/// How a pressed key is recognized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolveBy {
    /// By the keyboard settings of the system.
    Xkb,
    /// By its place on the keyboard.
    Scancode,
}

/// A key: its name, the kernel's code of its place in the US layout, and the xkb keysyms that it can have without
/// shift.
type Key = (&'static str, u32, &'static [u32]);

const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "super"];

/// The left and the right key of each of them.
const SIDES: [[Key; 2]; 4] = [
    [("lctrl", 29, &[0xffe3]), ("rctrl", 97, &[0xffe4])],
    // The right Alt is AltGr in many layouts.
    [("lalt", 56, &[0xffe9]), ("ralt", 100, &[0xffea, 0xfe03])],
    [("lshift", 42, &[0xffe1]), ("rshift", 54, &[0xffe2])],
    [("lsuper", 125, &[0xffeb]), ("rsuper", 126, &[0xffec])],
];

/// The other keys. Those of the keypad have other keysyms with Num Lock.
#[rustfmt::skip]
const KEYS: [Key; 96] = [
    ("a", 30, &[0x61]), ("b", 48, &[0x62]), ("c", 46, &[0x63]), ("d", 32, &[0x64]), ("e", 18, &[0x65]),
    ("f", 33, &[0x66]), ("g", 34, &[0x67]), ("h", 35, &[0x68]), ("i", 23, &[0x69]), ("j", 36, &[0x6a]),
    ("k", 37, &[0x6b]), ("l", 38, &[0x6c]), ("m", 50, &[0x6d]), ("n", 49, &[0x6e]), ("o", 24, &[0x6f]),
    ("p", 25, &[0x70]), ("q", 16, &[0x71]), ("r", 19, &[0x72]), ("s", 31, &[0x73]), ("t", 20, &[0x74]),
    ("u", 22, &[0x75]), ("v", 47, &[0x76]), ("w", 17, &[0x77]), ("x", 45, &[0x78]), ("y", 21, &[0x79]),
    ("z", 44, &[0x7a]), ("1", 2, &[0x31]), ("2", 3, &[0x32]), ("3", 4, &[0x33]), ("4", 5, &[0x34]),
    ("5", 6, &[0x35]), ("6", 7, &[0x36]), ("7", 8, &[0x37]), ("8", 9, &[0x38]), ("9", 10, &[0x39]),
    ("0", 11, &[0x30]), ("`", 41, &[0x60]), ("-", 12, &[0x2d]), ("=", 13, &[0x3d]), ("[", 26, &[0x5b]),
    ("]", 27, &[0x5d]), ("\\", 43, &[0x5c]), (";", 39, &[0x3b]), ("'", 40, &[0x27]), (",", 51, &[0x2c]),
    (".", 52, &[0x2e]), ("/", 53, &[0x2f]), ("left", 105, &[0xff51]), ("up", 103, &[0xff52]),
    ("right", 106, &[0xff53]), ("down", 108, &[0xff54]), ("home", 102, &[0xff50]), ("end", 107, &[0xff57]),
    ("pageup", 104, &[0xff55]), ("pagedown", 109, &[0xff56]), ("insert", 110, &[0xff63]),
    ("delete", 111, &[0xffff]), ("kp0", 82, &[0xff9e, 0xffb0]), ("kp1", 79, &[0xff9c, 0xffb1]),
    ("kp2", 80, &[0xff99, 0xffb2]), ("kp3", 81, &[0xff9b, 0xffb3]), ("kp4", 75, &[0xff96, 0xffb4]),
    ("kp5", 76, &[0xff9d, 0xffb5]), ("kp6", 77, &[0xff98, 0xffb6]), ("kp7", 71, &[0xff95, 0xffb7]),
    ("kp8", 72, &[0xff97, 0xffb8]), ("kp9", 73, &[0xff9a, 0xffb9]), ("kpplus", 78, &[0xffab]),
    ("kpminus", 74, &[0xffad]), ("kpmultiply", 55, &[0xffaa]), ("kpdivide", 98, &[0xffaf]),
    ("kpdot", 83, &[0xff9f, 0xffae, 0xffac]), ("kpenter", 96, &[0xff8d]), ("capslock", 58, &[0xffe5]),
    ("numlock", 69, &[0xff7f]), ("scrolllock", 70, &[0xff14]), ("printscreen", 99, &[0xff61]),
    ("pause", 119, &[0xff13]), ("menu", 127, &[0xff67]), ("space", 57, &[0x20]), ("enter", 28, &[0xff0d]),
    ("tab", 15, &[0xff09]), ("backspace", 14, &[0xff08]), ("escape", 1, &[0xff1b]), ("f1", 59, &[0xffbe]),
    ("f2", 60, &[0xffbf]), ("f3", 61, &[0xffc0]), ("f4", 62, &[0xffc1]), ("f5", 63, &[0xffc2]),
    ("f6", 64, &[0xffc3]), ("f7", 65, &[0xffc4]), ("f8", 66, &[0xffc5]), ("f9", 67, &[0xffc6]),
    ("f10", 68, &[0xffc7]), ("f11", 87, &[0xffc8]), ("f12", 88, &[0xffc9]),
];

/// How a modifier must be held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Held {
    #[default]
    Not,
    /// Either side or both.
    Any,
    /// Exactly these: left, right.
    Sides([bool; 2]),
}

/// Modifiers and one key, as the config writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combination {
    modifiers: [Held; 4],
    key: &'static str,
}

impl FromStr for Combination {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (modifiers, key) = text.rsplit_once('+').unwrap_or(("", text));
        let found = KEYS.iter().find(|(name, ..)| *name == key);
        let key = found.ok_or_else(|| format!("{text:?} is wrong: there is no key {key:?}"))?.0;
        let mut combination = Self { modifiers: Default::default(), key };
        for name in modifiers.split('+').filter(|_| text != key) {
            combination.add(name).ok_or_else(|| format!("{text:?} is wrong: there is no modifier {name:?}"))?;
        }
        Ok(combination)
    }
}

/// The modifiers in the usual order.
impl fmt::Display for Combination {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (held, (name, sides)) in self.modifiers.iter().zip(MODIFIERS.iter().zip(SIDES)) {
            match held {
                Held::Not => {}
                Held::Any => write!(f, "{name}+")?,
                Held::Sides(held) => {
                    for ((side, ..), _) in sides.iter().zip(held).filter(|(_, is_held)| **is_held) {
                        write!(f, "{side}+")?;
                    }
                }
            }
        }
        f.write_str(self.key)
    }
}

impl Combination {
    fn add(&mut self, name: &str) -> Option<()> {
        for ((held, any), sides) in self.modifiers.iter_mut().zip(MODIFIERS).zip(SIDES) {
            let side = sides.iter().position(|(side, ..)| *side == name);
            match (*held, side) {
                (Held::Not, None) if any == name => *held = Held::Any,
                (_, None) if any == name => {}
                (_, None) => continue,
                (Held::Sides(ref mut sides), Some(side)) => {
                    sides[side] = true;
                    *held = Held::Sides(*sides);
                }
                (_, Some(side)) => *held = Held::Sides([side == 0, side == 1]),
            }
            return Some(());
        }
        None
    }

    pub fn is_of(&self, press: &Press) -> bool {
        press.key == Some(self.key)
            && self.modifiers.iter().zip(press.modifiers).all(|(wanted, held)| match wanted {
                Held::Not => held == [false; 2],
                Held::Any => held != [false; 2],
                Held::Sides(sides) => held == *sides,
            })
    }

    /// How many modifiers name their side.
    pub fn sides(&self) -> usize {
        self.modifiers.iter().filter(|held| matches!(held, Held::Sides(_))).count()
    }
}

/// A key that has just been pressed, or is still held and repeats.
pub struct Press {
    pub code: Keycode,
    /// Its name, unless it is a modifier.
    key: Option<&'static str>,
    /// What is held with it, left and right.
    modifiers: [[bool; 2]; 4],
    pub is_repeated: bool,
    sign: Keysym,
    text: String,
}

/// The keyboard as it is now.
pub struct Keyboard {
    by: ResolveBy,
    keymap: Option<Keymap>,
    /// The first Latin layout of the keymap.
    latin: Option<u32>,
    held: Vec<Keycode>,
    /// How long a key is held before it repeats, `None` when keys do not repeat.
    pub delay: Option<Duration>,
    /// Puts together signs that take several keys. Its rules take long to read and only typing needs them.
    compose: LazyCell<Option<compose::State>>,
}

/// Until the system tells it.
const DELAY: Duration = Duration::from_millis(500);
/// The kernel's codes are smaller than those of xkb by this.
const XKB_OFFSET: u32 = 8;

impl Keyboard {
    pub fn new(by: ResolveBy) -> Self {
        let compose = LazyCell::new(new_compose as fn() -> _);
        Self { by, keymap: None, latin: None, held: Vec::new(), delay: Some(DELAY), compose }
    }

    pub fn follow(&mut self, key: RawKey) -> Option<Press> {
        match key {
            RawKey::Keymap(keymap) => {
                self.latin = (0..keymap.num_layouts()).find(|layout| is_latin(&keymap, *layout));
                self.keymap = Some(keymap);
            }
            RawKey::Delay(delay) => self.delay = delay,
            RawKey::Focused(held) => self.held = held,
            RawKey::Released(code) => self.held.retain(|held| *held != code),
            RawKey::Pressed(code, sign, text) => {
                let is_repeated = self.held.contains(&code);
                if !is_repeated {
                    self.held.push(code);
                }
                return Some(Press { sign, text, ..self.press(code, is_repeated) });
            }
        }
        None
    }

    fn press(&self, code: Keycode, is_repeated: bool) -> Press {
        let modifiers = SIDES.map(|sides| sides.map(|key| self.held.iter().any(|held| self.is(*held, key))));
        let key = KEYS.into_iter().find(|key| self.is(code, *key)).map(|(name, ..)| name);
        Press { code, key, modifiers, is_repeated, sign: Keysym::from(0), text: String::new() }
    }

    pub fn holds(&self, code: Keycode) -> bool {
        self.held.contains(&code)
    }

    /// Presses a key once more, if it is still held. That has no text.
    pub fn repeat(&self, code: Keycode) -> Option<Press> {
        self.holds(code).then(|| self.press(code, true))
    }

    /// The text that a press adds to what is being typed.
    pub fn text(&mut self, press: Press) -> Option<String> {
        let mut text = Some(press.text);
        if let Some(compose) = LazyCell::force_mut(&mut self.compose) {
            compose.feed(press.sign);
            match compose.status() {
                compose::Status::Nothing => {}
                compose::Status::Composed => text = compose.utf8(),
                compose::Status::Composing | compose::Status::Cancelled => text = None,
            }
        }
        // Keys like Enter have a text too, but not one of a name.
        text.filter(|text| !text.is_empty() && !text.contains(char::is_control))
    }

    fn is(&self, code: Keycode, (_, scancode, keysyms): Key) -> bool {
        match (self.by, &self.keymap, self.latin) {
            (ResolveBy::Xkb, Some(keymap), Some(latin)) => {
                keymap.key_get_syms_by_level(code, latin, 0).iter().any(|keysym| keysyms.contains(&keysym.raw()))
            }
            _ => code.raw() == scancode + XKB_OFFSET,
        }
    }
}

/// Whether the layout has most of the Latin letters.
fn is_latin(keymap: &Keymap, layout: u32) -> bool {
    let mut letters = 0;
    keymap.key_for_each(|keymap, code| {
        let keysyms = keymap.key_get_syms_by_level(code, layout, 0);
        letters += keysyms.iter().filter(|keysym| (0x61..=0x7a).contains(&keysym.raw())).count();
    });
    letters > 13
}

/// The rules for putting signs together come from the locale.
fn new_compose() -> Option<compose::State> {
    let variables = ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().filter_map(env::var_os);
    let locale = variables.into_iter().find(|locale| !locale.is_empty()).unwrap_or(OsString::from("C"));
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let table = compose::Table::new_from_locale(&context, &locale, compose::COMPILE_NO_FLAGS).ok()?;
    Some(compose::State::new(&table, compose::STATE_NO_FLAGS))
}
