use crate::app::*;
use gpui_platform_linux::RawKey;
use pdplay::keys::{Combination, Keyboard, ResolveBy};
use xkbcommon::xkb::{Keycode, State};

const VIDEO: &str = "video_with_sound.mp4";

/// A video in a window where the keys written there switch the mode of the panel, and only they do anything.
fn listening(by: &str, keys: &str) -> App {
    App::open_with(VIDEO, bound(by, &format!(r#""clear": true, "list": [{{ "all.panelModeCycle": {keys} }}]"#)))
}

/// Whether pressing this does what the keys do.
fn works(app: &mut App, pressed: &str) -> bool {
    let before = app.panel_mode();
    app.key(pressed);
    app.panel_mode() != before
}

// Given: every key of the table and a key with each modifier of either side pressed in turn, the US layout, both values
// of `resolveBy`.
// Expected: each is the combination with its name, and none of the others.
#[test]
fn i__every_key_has_its_name() {
    let mut names: Vec<String> = ('a'..='z').chain('0'..='9').chain("`-=[]\\;',./".chars()).map(String::from).collect();
    names.extend((0..=9).map(|digit| format!("kp{digit}")));
    names.extend((1..=12).map(|number| format!("f{number}")));
    let others = "left right up down home end pageup pagedown insert delete \
        kpplus kpminus kpmultiply kpdivide kpdot kpenter \
        capslock numlock scrolllock printscreen pause menu space enter tab backspace escape";
    names.extend(others.split(' ').map(String::from));
    assert_eq!(names.len(), 96);
    let modifiers =
        "lctrl rctrl lalt ralt lshift rshift lsuper rsuper".split(' ').map(|modifier| format!("{modifier}+x"));
    names.extend(modifiers);
    let combinations: Vec<Combination> = names.iter().map(|name| name.parse().unwrap()).collect();
    for by in [ResolveBy::Xkb, ResolveBy::Scancode] {
        let (settings, mut keyboard) = (keymap("us", ""), Keyboard::new(by));
        let signs = State::new(&settings);
        keyboard.follow(RawKey::Keymap(settings));
        for name in &names {
            let codes: Vec<Keycode> = name.split('+').map(code).collect();
            let presses = codes.iter().map(|code| keyboard.follow(RawKey::pressed(&signs, *code)));
            let press = presses.last().flatten().unwrap();
            let is_meant = |(_, keys): &(&String, &Combination)| keys.is_of(&press);
            let meant: Vec<&String> = names.iter().zip(&combinations).filter(is_meant).map(|(name, _)| name).collect();
            assert_eq!(meant, [name], "{by:?}");
            codes.iter().for_each(|code| _ = keyboard.follow(RawKey::Released(*code)));
        }
    }
}

// Given: one combination of three modifiers and a key, written in two orders; the keys pressed in every order.
// Expected: it works each time.
#[test]
fn i__order_of_modifiers_does_not_matter() {
    for written in [r#""ctrl+alt+shift+x""#, r#""shift+ctrl+alt+x""#] {
        let mut app = listening("xkb", written);
        for pressed in ["lctrl+lalt+lshift+x", "lshift+lalt+lctrl+x", "lalt+lctrl+lshift+x"] {
            assert!(works(&mut app, pressed), "{written} {pressed}");
        }
        assert!(!works(&mut app, "lctrl+lalt+x") && !works(&mut app, "x"));
    }
}

// Given: keys that give another sign with shift, bound with it.
// Expected: with shift the key keeps its name, and without it that is another combination.
#[test]
fn i__shift_does_not_change_name_of_key() {
    for by in ["xkb", "scancode"] {
        for key in ["/", "=", "1", "a", ";"] {
            let mut app = listening(by, &format!(r#""shift+{key}""#));
            assert!(works(&mut app, &format!("lshift+{key}")) && !works(&mut app, key), "{by} {key}");
        }
    }
}

// Given: each modifier bound without a side, with the left one and with the right one.
// Expected: without a side it works with either key and with both held, with a side only with that key.
#[test]
fn i__modifier_without_side_matches_both() {
    for by in ["xkb", "scancode"] {
        for modifier in ["ctrl", "alt", "shift", "super"] {
            for (side, expected) in [("", [true, true, true]), ("l", [true, false, false]), ("r", [false, true, false])]
            {
                let mut app = listening(by, &format!(r#""{side}{modifier}+x""#));
                let pressed =
                    [format!("l{modifier}+x"), format!("r{modifier}+x"), format!("l{modifier}+r{modifier}+x")];
                assert_eq!(pressed.map(|pressed| works(&mut app, &pressed)), expected, "{by} {side}{modifier}");
                assert!(!works(&mut app, "x"));
            }
        }
    }
}

// Given: a key bound with `ctrl` to one action and with `lctrl` to another, in both orders.
// Expected: with the left key only the second action works, with the right one only the first.
#[test]
fn i__combination_with_side_goes_first() {
    let (any, left) = (r#"{ "player.repeatToggle": "ctrl+x" }"#, r#"{ "player.playToggle": "lctrl+x" }"#);
    for list in [format!("{any}, {left}"), format!("{left}, {any}")] {
        let mut app = App::open_with(VIDEO, bound("xkb", &format!(r#""list": [{list}]"#)));
        for (pressed, expected) in [("lctrl+x", (false, false)), ("rctrl+x", (false, true))] {
            app.key(pressed);
            assert_eq!((app.is_playing(), app.settings().repeats), expected, "{list}");
        }
    }
}

// Given: a window that gets the keyboard with Ctrl held, and gets it again after Ctrl was released elsewhere.
// Expected: a key pressed after the first is one with Ctrl, a key pressed after the second is not.
#[test]
fn i__keys_held_elsewhere_count_after_focus() {
    let mut app = listening("xkb", r#""ctrl+x""#);
    app.raw_key(RawKey::Focused(vec![code("lctrl")]));
    assert!(works(&mut app, "x"));
    app.raw_key(RawKey::Focused(Vec::new()));
    assert!(!works(&mut app, "x"));
}

// Given: `resolveBy` is `scancode`; keyboard settings with other layouts and with Caps Lock and Ctrl swapped.
// Expected: each key keeps the name that its place has in the US layout, whatever the settings are.
#[test]
fn i__scancode_goes_by_place_on_keyboard() {
    let mut app = listening("scancode", r#"["z", "ctrl+x", "capslock"]"#);
    for (layouts, options) in [("us", ""), ("de", ""), ("ru", ""), ("us", "ctrl:swapcaps")] {
        app.raw_key(RawKey::Keymap(keymap(layouts, options)));
        let pressed = ["z", "lctrl+x", "capslock", "y", "x"];
        let expected = [true, true, true, false, false];
        assert_eq!(pressed.map(|pressed| works(&mut app, pressed)), expected, "{layouts} {options}");
    }
}

// Given: `resolveBy` is `xkb`; settings with another Latin layout, with Caps Lock and Ctrl swapped, and with Caps Lock as
// Escape.
// Expected: a key is what the settings make of it, modifiers too, also after the settings change.
#[test]
fn i__xkb_goes_by_keyboard_settings() {
    let mut app = listening("xkb", r#"["z", "lctrl+x", "escape"]"#);
    for (layouts, options, work, do_not) in [
        ("us", "", ["z", "lctrl+x", "escape"], ["y", "capslock+x", "capslock"]),
        ("de", "", ["y", "lctrl+x", "escape"], ["z", "capslock+x", "capslock"]),
        ("us", "ctrl:swapcaps", ["z", "capslock+x", "escape"], ["y", "lctrl+x", "capslock"]),
        ("us", "caps:escape", ["z", "lctrl+x", "capslock"], ["y", "x", "lctrl"]),
    ] {
        app.raw_key(RawKey::Keymap(keymap(layouts, options)));
        for (pressed, expected) in [(work, true), (do_not, false)] {
            // Two presses of a key that works would look the same as none.
            assert_eq!(
                pressed.map(|pressed| works(&mut app, pressed)),
                [expected; 3],
                "{layouts} {options}: {pressed:?}"
            );
        }
    }
}

// Given: `resolveBy` is `xkb`; settings with a Cyrillic or Greek layout before and after two different Latin ones, and
// each of them active in turn.
// Expected: a key has its name from the first Latin layout of the list.
#[test]
fn i__xkb_names_keys_by_first_latin_layout() {
    let mut app = listening("xkb", r#""z""#);
    for (layouts, z) in
        [("ru,us", "z"), ("us,ru", "z"), ("ru,de", "y"), ("ru,gr,de,us", "y"), ("gr,us,de", "z"), ("de,us", "y")]
    {
        app.raw_key(RawKey::Keymap(keymap(layouts, "")));
        for active in 0..layouts.split(',').count() as u32 {
            app.switch_layout(active);
            for place in ["z", "y"] {
                assert_eq!(works(&mut app, place), place == z, "{layouts}: {place}");
            }
        }
    }
}

// Given: `resolveBy` is `xkb`; settings that have only layouts without Latin letters.
// Expected: each key has the name that its place has in the US layout.
#[test]
fn i__xkb_without_latin_layout_goes_by_place() {
    let mut app = listening("xkb", r#"["z", "rctrl+/"]"#);
    for layouts in ["ru", "gr", "ru,gr"] {
        app.raw_key(RawKey::Keymap(keymap(layouts, "")));
        assert_eq!(["z", "rctrl+/", "y"].map(|pressed| works(&mut app, pressed)), [true, true, false], "{layouts}");
    }
}
