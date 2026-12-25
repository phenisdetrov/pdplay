//! Keys as the display server reports them: every press and release, modifiers included, by the place
//! of the key on the keyboard, along with the keymap that gives them meaning.

use std::{cell::RefCell, time::Duration};
use xkbcommon::xkb::{Keycode, Keymap, Keysym, State};

/// All codes are xkb keycodes: the kernel's code plus 8.
#[derive(Clone)]
pub enum RawKey {
    /// The keyboard settings of the system, at the start and after each change.
    Keymap(Keymap),
    /// How long a key is held before it repeats, `None` when keys do not repeat. At the start and after each change.
    Delay(Option<Duration>),
    /// A window has got the keyboard while these keys were held.
    Focused(Vec<Keycode>),
    /// Comes again and again while the key is held. The sign and the text go by the active layout.
    Pressed(Keycode, Keysym, String),
    Released(Keycode),
}

#[derive(Default)]
struct RawKeys {
    listener: Option<Box<dyn Fn(RawKey)>>,
    keymap: Option<Keymap>,
    delay: Option<Option<Duration>>,
}

thread_local! {
    static RAW_KEYS: RefCell<RawKeys> = RefCell::default();
}

/// Passes all keys of this thread's windows to `listener`, which must not call the platform.
pub fn listen_to_raw_keys(listener: impl Fn(RawKey) + 'static) {
    RAW_KEYS.with_borrow_mut(|keys| {
        if let Some(keymap) = &keys.keymap {
            listener(RawKey::Keymap(keymap.clone()));
        }
        if let Some(delay) = keys.delay {
            listener(RawKey::Delay(delay));
        }
        keys.listener = Some(Box::new(listener));
    });
}

impl RawKey {
    pub fn pressed(state: &State, key: Keycode) -> Self {
        Self::Pressed(key, state.key_get_one_sym(key), state.key_get_utf8(key))
    }
}

pub(crate) fn tell_raw_key(key: RawKey) {
    RAW_KEYS.with_borrow_mut(|keys| {
        if let RawKey::Keymap(keymap) = &key {
            keys.keymap = Some(keymap.clone());
        }
        if let RawKey::Delay(delay) = &key {
            keys.delay = Some(*delay);
        }
        if let Some(listener) = &keys.listener {
            listener(key);
        }
    });
}
