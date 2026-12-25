//! The keyboard: keys are pressed at their places, whatever the layout makes of them.

use super::App;
use gpui::{KeyDownEvent, Keystroke};
use gpui_platform_linux::RawKey;
use xkbcommon::xkb::{self, KeyDirection, Keycode, Keymap, State};

/// The keyboard settings of a system: layouts with commas between them, and options.
pub fn keymap(layouts: &str, options: &str) -> Keymap {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let options = (!options.is_empty()).then(|| options.to_owned());
    Keymap::new_from_names(&context, "evdev", "pc105", layouts, "", options, xkb::KEYMAP_COMPILE_NO_FLAGS).unwrap()
}

/// The code of the key at the place that has this name in the US layout.
pub fn code(place: &str) -> Keycode {
    /// Keys whose codes follow one another, from the given one on.
    const ROWS: [(u32, &str); 11] = [
        (1, "escape 1 2 3 4 5 6 7 8 9 0 - = backspace"),
        (15, "tab q w e r t y u i o p [ ] enter lctrl a s d f g h j k l ; ' ` lshift \\ z x c v b n m , . / rshift"),
        (55, "kpmultiply lalt space capslock f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 numlock scrolllock"),
        (71, "kp7 kp8 kp9 kpminus kp4 kp5 kp6 kpplus kp1 kp2 kp3 kp0 kpdot"),
        (
            96,
            "kpenter rctrl kpdivide printscreen ralt linefeed home up pageup left right end down pagedown insert delete",
        ),
        (87, "f11"),
        (88, "f12"),
        (119, "pause"),
        (125, "lsuper"),
        (126, "rsuper"),
        (127, "menu"),
    ];
    let find = |(first, row): (u32, &str)| Some(first + row.split(' ').position(|name| name == place)? as u32);
    let code = ROWS.into_iter().find_map(find);
    Keycode::from(code.unwrap_or_else(|| panic!("there is no place {place}")) + 8)
}

impl App {
    #[track_caller]
    pub fn raw_key(&mut self, key: RawKey) {
        self.raw_key_at_once(key);
        if !self.has_quit() {
            self.settle();
        }
    }

    pub fn raw_key_at_once(&mut self, key: RawKey) {
        if let RawKey::Keymap(keymap) = &key {
            self.signs = State::new(keymap);
        }
        if !self.has_quit() {
            self.window(|player, window, cx| player.key(key, window, cx));
        }
    }

    /// What the system tells when the key at this place is pressed.
    fn pressed(&mut self, place: &str) -> RawKey {
        let key = RawKey::pressed(&self.signs, code(place));
        self.signs.update_key(code(place), KeyDirection::Down);
        key
    }

    /// Presses the key at this place. Once more: the key is still held.
    #[track_caller]
    pub fn hold(&mut self, place: &str) {
        let key = self.pressed(place);
        self.raw_key(key);
    }

    /// Until it has repeated for the first time.
    pub fn hold_long(&mut self, place: &str) {
        self.hold(place);
        self.wait(0.5);
    }

    pub fn hold_at_once(&mut self, place: &str) {
        let key = self.pressed(place);
        self.raw_key_at_once(key);
    }

    #[track_caller]
    pub fn let_go(&mut self, place: &str) {
        self.signs.update_key(code(place), KeyDirection::Up);
        self.raw_key(RawKey::Released(code(place)));
    }

    /// Presses the keys at these places one after another, then lets them go: `lshift+l`.
    #[track_caller]
    pub fn key(&mut self, places: &str) {
        places.split('+').for_each(|place| self.hold(place));
        places.split('+').rev().for_each(|place| self.let_go(place));
    }

    /// Presses and releases the key at this place so many times before the window is drawn again.
    pub fn tap_at_once(&mut self, place: &str, times: usize) {
        let mut keys = Vec::new();
        for _ in 0..times {
            keys.push(self.pressed(place));
            self.signs.update_key(code(place), KeyDirection::Up);
            keys.push(RawKey::Released(code(place)));
        }
        self.window(|player, window, cx| keys.into_iter().for_each(|key| player.key(key, window, cx)));
    }

    /// The same without waiting for the file.
    pub fn key_at_once(&mut self, places: &str) {
        places.split('+').for_each(|place| self.hold_at_once(place));
        for place in places.split('+').rev() {
            self.signs.update_key(code(place), KeyDirection::Up);
            self.raw_key_at_once(RawKey::Released(code(place)));
        }
        self.draw();
    }

    /// Several combinations one after another: `i m lshift+l`.
    #[track_caller]
    pub fn keys(&mut self, combinations: &str) {
        combinations.split(' ').for_each(|places| self.key(places));
    }

    /// Switches to the layout with this number among those of the keymap.
    pub fn switch_layout(&mut self, layout: u32) {
        self.signs.update_mask(0, 0, 0, 0, 0, layout);
    }

    /// A key as GPUI itself hears of it, by which it hides the cursor when it is not told otherwise.
    pub fn gpui_key(&mut self, key: &str) {
        let keystroke = Keystroke { key: key.to_owned(), key_char: Some(key.to_owned()), ..Default::default() };
        self.send_at_once(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
        self.settle();
    }
}
