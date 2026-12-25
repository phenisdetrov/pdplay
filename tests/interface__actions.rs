use crate::{app::*, support::*};
use pdplay::{
    actions::{Place, find_action},
    config::{Config, DEFAULT},
    panel::Mode,
};

const VIDEO: &str = "video_with_sound.mp4";
const IMAGE: &str = "image.png";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";
const NUMBERED: &str = "numbered_frames.mp4";
/// It is not there.
const MISSING: &str = "missing.mp4";

/// Waits until the item with this name is selected.
#[track_caller]
fn expect_selected(app: &mut App, name: &str) {
    app.wait_until(|app| app.selected().as_deref() == Some(name));
}

// Given: no config; a playing sound, a video and a transparent image; every default key of `player`, `pipette`,
// `inspector` and `all`.
// Expected: each does its action.
#[test]
fn i__player_is_on_its_default_keys() {
    let mut app = App::open_with(LONG_AUDIO, bare(usual()));
    app.key("space");
    assert!(!app.is_playing());
    app.key("r");
    assert!(app.settings().repeats);
    for (key, seconds) in [
        ("lshift+l", 10.0),
        ("lshift+right", 20.0),
        ("l", 23.0),
        ("right", 26.0),
        ("h", 23.0),
        ("left", 20.0),
        ("lshift+h", 10.0),
        ("rshift+left", 0.0),
    ] {
        app.key(key);
        assert_near(app.position(), seconds, 0.001);
    }
    for (key, speed) in [("lshift+k", 1.25), ("lshift+up", 1.5), ("lshift+j", 1.25), ("lshift+down", 1.0)] {
        app.key(key);
        assert_eq!(app.speed(), speed, "{key}");
    }
    for (key, volume) in [("k", 102.0), ("up", 104.0), ("j", 102.0), ("down", 100.0)] {
        app.key(key);
        assert_eq!(app.volume(), volume, "{key}");
    }
    app.keys("k k lctrl+m");
    assert_eq!(app.volume(), 100.0);
    app.key("m");
    assert!(app.settings().is_muted);
    for mode in [Mode::Always, Mode::Hover, Mode::Toggle] {
        app.key("lshift+p");
        assert_eq!(app.panel_mode(), mode);
    }
    // The mode before has left it hidden.
    for is_there in [true, false] {
        app.key("p");
        assert_eq!(app.read(|player, cx| player.panel().read(cx).is_visible()), is_there);
    }
    for is_there in [true, false] {
        app.key("g");
        assert_eq!(app.read(|player, _| player.strip().is_some()), is_there);
    }
    for corner in [[0xc6, 0xcb, 0xce], BACKGROUND] {
        app.key("t");
        assert_eq!(app.shot().at((2.0, 2.0)), corner);
    }
    for (keys, place) in [("tab", Place::Tree), ("i", Place::Inspector), ("i escape", Place::Player)] {
        app.keys(keys);
        assert_eq!(app.place(), place);
        app.key(keys.split(' ').next_back().unwrap());
        assert_eq!(app.place(), Place::Player);
    }

    let mut app = App::open_with(NUMBERED, bare(usual()));
    app.key("space");
    for (key, number) in [(".", 1), (".", 2), (",", 1)] {
        app.key(key);
        assert_eq!(app.shot().number(HEIGHT), number, "{key}");
    }
    app.move_to((300.0, 300.0));
    for hide in ["c", "escape", "enter"] {
        app.key("c");
        assert_eq!(app.place(), Place::Pipette);
        app.key(hide);
        assert_eq!(app.place(), Place::Player);
    }

    let mut app = App::open_with("formats/png.png", bare(usual()));
    // The colors of the first two squares of a checkerboard.
    let dark = ([0x5c; 3], [0x4a; 3]);
    for background in [dark, ([0xd0; 3], WHITE), (BLACK, BLACK), (WHITE, WHITE), dark] {
        // The picture is 1080 wide in the middle of the window, its last third is transparent.
        let shot = app.shot();
        let square = |row: f32| shot.at((100.0 + 70.5 * 12.0, (row + 0.5) * 12.0));
        assert_eq!((square(0.0), square(1.0)), background);
        app.key("b");
    }

    let folder = Folder::new();
    ["1.mp4", "2.mp4"].iter().for_each(|name| folder.copy(VIDEO, name));
    let mut app = Setup::new(launch_in(&folder.path(""), "1.mp4")).config(usual()).start();
    for (key, name) in [("lshift+.", "2.mp4"), ("lshift+,", "1.mp4")] {
        app.key(key);
        app.wait_until(|app| app.file() == name && app.has_file());
    }
}

// Given: no config; every default key of `error`, and those that quit, over a video, an image and an error screen, with
// the tree and without it.
// Expected: each does its action. Only `player` has one that quits.
#[test]
fn i__screen_and_quitting_are_on_their_default_keys() {
    let mut app = App::open_with(MISSING, usual());
    app.key("tab");
    assert_eq!(app.place(), Place::Tree);
    app.key("tab");
    app.key("lctrl+c");
    let log = app.screen(|screen, _, _| screen.log());
    assert_eq!(app.clipboard(), Some(log));
    app.key("lshift+p");
    assert_eq!(app.panel_mode(), Mode::Always);

    // The file, and what is pressed before the key.
    for (name, keys, quits) in [
        (VIDEO, "q", true),
        (IMAGE, "q", true),
        (MISSING, "q", false),
        (VIDEO, "tab q", false),
        (VIDEO, "lctrl+q", false),
        (MISSING, "lctrl+q", false),
        (VIDEO, "tab lctrl+q", false),
    ] {
        let mut app = App::open_with(name, usual());
        app.keys(keys);
        assert_eq!(app.has_quit(), quits, "{name}, {keys}");
    }
}

// Given: no config but a home folder; the file tree over a video; every default key of `tree`, `filter`, `rename` and `question`.
// Expected: each does its action.
#[test]
fn i__tree_is_on_its_default_keys() {
    let folder = Folder::with(&["a/1/", "a/2/", "b/"]);
    folder.copy(VIDEO, "video.mp4");
    let home = Folder::with(&["x"]);
    let config = parse_at(&home.path(""), "{}").unwrap();
    let mut app = Setup::new(launch_in(&folder.path(""), "video.mp4")).config(config).start();
    app.key("tab");
    app.expect_names(&["a", "b", "video.mp4"]);
    for (key, name) in [("k", "b"), ("up", "a"), ("j", "b"), ("down", "video.mp4")] {
        app.key(key);
        assert_eq!(app.selected().as_deref(), Some(name), "{key}");
    }
    app.keys("up up");
    for (into, out) in [("l", "h"), ("right", "left")] {
        app.key(into);
        assert_eq!(app.folder(), folder.path("a"), "{into}");
        app.key(out);
        expect_selected(&mut app, "a");
    }
    app.expect_names(&["a", "b", "video.mp4"]);

    app.keys("f v");
    app.expect_names(&["video.mp4"]);
    app.key("enter");
    assert_eq!(app.place(), Place::Tree);
    app.key("f");
    // Held on, it does not go on to the tree.
    (0..2).for_each(|_| app.hold("escape"));
    app.let_go("escape");
    assert_eq!(app.place(), Place::Tree);
    app.expect_names(&["video.mp4"]);
    app.key("lctrl+f");
    app.expect_names(&["a", "b", "video.mp4"]);
    folder.write(".hidden", "");
    folder.write("c.txt", "");
    for names in [&["a", "b", "c.txt", "video.mp4"][..], &["a", "b", "video.mp4"]] {
        app.key("lshift+f");
        app.expect_names(names);
    }
    app.key("lshift+f");
    app.expect_names(&["a", "b", ".hidden", "c.txt", "video.mp4"]);
    [".hidden", "c.txt"].iter().for_each(|name| std::fs::remove_file(folder.path(name)).unwrap());
    app.expect_names(&["a", "b", "video.mp4"]);

    app.select("b");
    for no in ["n", "escape"] {
        app.key("d");
        assert_eq!(app.place(), Place::Question);
        app.key(no);
        assert_eq!((app.place(), app.names().len()), (Place::Tree, 3));
    }
    app.keys("d y");
    app.expect_names(&["a", "video.mp4"]);
    app.select("a");
    app.keys("r c escape");
    app.expect_names(&["a", "video.mp4"]);
    app.keys("r a a enter");
    app.expect_names(&["aa", "video.mp4"]);
    assert_eq!(app.selected().as_deref(), Some("aa"));
    app.keys("d enter");
    app.expect_names(&["video.mp4"]);

    let open = app.folder();
    app.key("g");
    assert_eq!(app.folder(), home.path("").components().collect::<std::path::PathBuf>());
    app.keys("tab tab");
    assert_eq!(app.folder(), open);
    app.key("escape");
    assert!(!app.has_tree());
    for key in ["space", "enter"] {
        app.key("tab");
        app.select("video.mp4");
        app.key(key);
        assert!(!app.has_tree(), "{key}");
    }
}

// Given: no config; a line that is typed into; every default key of `line`.
// Expected: each does its action.
#[test]
fn i__line_is_on_its_default_keys() {
    let mut app = Setup::new(launch_in(&media(""), MISSING)).config(usual()).start();
    app.keys("tab f");
    for (from, keys, after) in [
        ("one t|wo/a b", "left", "one |two/a b"),
        ("one t|wo/a b", "right", "one tw|o/a b"),
        ("one two/a| b", "lctrl+left", "one two/|a b"),
        ("one t|wo/a b", "lctrl+right", "one two|/a b"),
        ("one two/a| b", "lalt+left", "one |two/a b"),
        ("one t|wo/a b", "lalt+right", "one two/a| b"),
        ("one t|wo/a b", "lctrl+q", "|one two/a b"),
        ("one t|wo/a b", "lctrl+e", "one two/a b|"),
        ("one t|wo/a b", "lshift+left", "one [t]wo/a b<"),
        ("one t|wo/a b", "lshift+right", "one t[w]o/a b"),
        ("one two/a| b", "lctrl+lshift+left", "one two/[a] b<"),
        ("one t|wo/a b", "lctrl+lshift+right", "one t[wo]/a b"),
        ("one two/a| b", "lalt+lshift+left", "one [two/a] b<"),
        ("one t|wo/a b", "lalt+lshift+right", "one t[wo/a] b"),
        ("one t|wo/a b", "lctrl+a", "[one two/a b]"),
        ("one t|wo/a b", "backspace", "one |wo/a b"),
        ("one t|wo/a b", "lshift+backspace", "one t|o/a b"),
        ("one two/a| b", "lctrl+backspace", "one two/| b"),
        ("one t|wo/a b", "lctrl+lshift+backspace", "one t|/a b"),
        ("one two/a| b", "lalt+backspace", "one | b"),
        ("one t|wo/a b", "lalt+lshift+backspace", "one t| b"),
        ("one [two]/a b", "lctrl+x", "one |/a b"),
    ] {
        app.set_line(from);
        app.key(keys);
        assert_eq!(app.line(), after, "{keys}");
    }
    app.assert_line(
        "one [two]/a b",
        "ctrl+c one_[two]/a_b, right one_two|/a_b, ctrl+v one_twotwo|/a_b, ctrl+z one_two|/a_b, \
         ctrl+shift+z one_twotwo|/a_b",
    );
}

/// Every action with its place and the key that it is bound to here.
fn bound_apart() -> (Vec<(String, Place, String)>, Config) {
    let config: serde_json::Value = serde_json::from_str(DEFAULT).unwrap();
    let modifiers = ["", "lctrl+", "lalt+", "lshift+", "lctrl+lalt+", "lctrl+lshift+", "lalt+lshift+"];
    let listed = config["bind"]["list"].as_array().unwrap().iter().enumerate();
    let actions: Vec<_> = listed
        .map(|(number, binding)| {
            let name = binding.as_object().unwrap().keys().find(|key| *key != "description").unwrap();
            let key = format!("{}f{}", modifiers[number / 12], number % 12 + 1);
            (name.clone(), find_action(name).unwrap().0, key)
        })
        .collect();
    let list: Vec<String> = actions.iter().map(|(name, _, key)| format!(r#"{{ "{name}": "{key}" }}"#)).collect();
    let config = parse(&format!(r#"{{ "bind": {{ "clear": true, "list": [{}] }} }}"#, list.join(", ")));
    (actions, config.unwrap())
}

// Given: every action on a key of its own, and each place with the keyboard in turn: over a paused video, over a
// playing sound and an error screen, the file tree over both, its filter, a name in it, a question.
// Expected: the keys of every other place change nothing, those of `all` work in each where keys do not type, those of
// `line` only where they do. The key that ends a place still does, and the one below has the keyboard again.
#[test]
fn i__only_actions_of_place_with_keyboard_work() {
    let (actions, config) = bound_apart();
    let key = |wanted: &str| actions.iter().find(|(name, ..)| name == wanted).unwrap().2.as_str();
    // The panel is there from the start on, so that the mode in which it is hidden comes next.
    let config = Config { panel_mode_cycle: always().panel_mode_cycle, ..config };
    // The file, the actions that lead to the place, and the one that ends it.
    for (file, place, way, end) in [
        (VIDEO, Place::Player, "player.playToggle", None),
        (LONG_AUDIO, Place::Player, "", None),
        (VIDEO, Place::Pipette, "player.playToggle player.pipetteShow", Some("pipette.pipetteHide")),
        (VIDEO, Place::Inspector, "player.playToggle player.inspectorShow", Some("inspector.inspectorHide")),
        (VIDEO, Place::Tree, "player.playToggle player.treeShow", Some("tree.treeHide")),
        (MISSING, Place::Error, "", None),
        (MISSING, Place::Tree, "error.treeShow", Some("tree.treeHide")),
        (VIDEO, Place::Filter, "player.playToggle player.treeShow tree.filterShow", Some("filter.filterHide")),
        (VIDEO, Place::Rename, "player.playToggle player.treeShow tree.rename", Some("rename.cancel")),
        (VIDEO, Place::Question, "player.playToggle player.treeShow tree.trash", Some("question.no")),
    ] {
        let folder = Folder::new();
        if file != MISSING {
            folder.copy(file, file);
        }
        let mut app = Setup::new(launch_in(&folder.path(""), file)).config(config.clone()).start();
        app.move_to((640.0, 300.0));
        let mut below = app.place();
        for action in way.split_whitespace() {
            below = app.place();
            app.key(key(action));
            if action == "player.treeShow" {
                app.expect_names(&[file]);
            }
        }
        // Until the panel is gone and the inspector is there.
        app.wait(1.0);
        assert_eq!(app.place(), place, "{file}, {way}");

        let state = |app: &mut App| {
            let played = app.has_file().then(|| (app.is_playing(), app.settings()));
            let tree = app.has_tree().then(|| (app.selected(), app.folder(), app.tree(|tree| tree.told().is_some())));
            let filter = app.has_tree().then(|| app.tree(|tree| tree.content_filter()));
            let colors = app.read(|player, _| player.colors());
            ((app.place(), app.file(), played, tree, filter, app.clipboard()), app.panel_mode(), colors)
        };
        let types = matches!(place, Place::Filter | Place::Rename);
        let common = if types { Place::Line } else { Place::All };
        let (before, shot) = (state(&mut app), app.shot());
        for (name, _, key) in actions.iter().filter(|(_, of, _)| ![place, common].contains(of)) {
            app.key(key);
            assert!(!app.has_quit(), "{name} in {place:?}");
            assert_eq!(state(&mut app), before, "{name} in {place:?}");
        }
        assert!(app.shot().is_same(&shot, shot.whole()), "{file}, {way}");

        app.key(key("all.panelModeCycle"));
        app.key(key("all.themeCycle"));
        let after = state(&mut app);
        assert_eq!((after.1 == before.1, after.2 == before.2), (types, types), "{place:?}");
        if types {
            app.keys(&format!("{} a {}", key("line.selectAll"), key("line.selectBack")));
            assert_eq!(app.line(), "[a]<");
        }
        if let Some(end) = end {
            app.key(key(end));
            assert_eq!(app.place(), below, "{file}, {way}");
            app.key(key(way.split_whitespace().next_back().unwrap()));
            assert_eq!(app.place(), place);
        }
        app.key(key("all.quit"));
        assert_eq!(app.has_quit(), !types, "{place:?}");
    }
}

// Given: keys typing into the filter and into the name of an item; the default keys of every other place and of `all`,
// and all actions of `all` on other keys with a sign and without one; a key held since before typing started.
// Expected: they type what is on them, keys without a sign do nothing, only the actions of that place and of `line`
// act. After it the actions of `all` work again.
#[test]
fn i__keys_type_into_filter_and_name() {
    let folder = Folder::new();
    folder.copy(LONG_AUDIO, "sound.opus");
    let start = |config: Config| {
        let mut app = Setup::new(launch_in(&folder.path(""), "sound.opus")).config(config).start();
        app.key("tab");
        app.expect_names(&["sound.opus"]);
        app
    };
    let mut app = start(usual());
    let look = |app: &mut App| (app.panel_mode(), app.read(|player, _| player.colors()));
    let before = look(&mut app);
    (0..2).for_each(|_| app.hold("f"));
    app.let_go("f");
    assert_eq!(app.line(), "|");
    app.keys("p t r m h j k l space f lshift+f 1 lshift+1 kp5 lalt+x");
    assert_eq!(app.line(), "ptrmhjkl fF1!x|");
    app.keys("tab up down home delete f1 lctrl+c lctrl+b lshift+tab capslock capslock");
    assert_eq!(app.line(), "ptrmhjkl fF1!x|");
    assert!(app.is_playing() && !app.settings().is_muted && !app.settings().repeats);
    (0..2).for_each(|_| app.hold("x"));
    app.let_go("x");
    assert_eq!(app.line(), "ptrmhjkl fF1!xxx|");
    app.keys("escape lctrl+f r p t d g n y tab space f1 up lctrl+b");
    assert_eq!(app.line(), "ptdgny |.opus");
    app.keys("lctrl+left x");
    assert_eq!(app.line(), "x|ptdgny .opus");
    assert_eq!(look(&mut app), before);
    app.keys("escape lshift+p t");
    let after = look(&mut app);
    assert!(after.0 != before.0 && after.1 != before.1);

    let list =
        r#"{ "all.panelModeCycle": ["z", "f5"] }, { "all.themeCycle": ["y", "f6"] }, { "all.quit": ["x", "f7"] }"#;
    let mut app = start(bound("xkb", &format!(r#""list": [{list}]"#)));
    let before = look(&mut app);
    app.keys("f z y x f5 f6 f7");
    assert_eq!(app.line(), "zyx|");
    assert_eq!(look(&mut app), before);
    app.keys("escape f7");
    assert!(app.has_quit());
}

// Given: one combination bound in `all`, in `player` and not in `error`, in both orders.
// Expected: with a file open the action of `player` works, on the error screen the one of `all`.
#[test]
fn i__binding_of_place_goes_before_all() {
    let (everywhere, here) = (r#"{ "all.panelModeCycle": "x" }"#, r#"{ "player.playToggle": "x" }"#);
    for list in [format!("{everywhere}, {here}"), format!("{here}, {everywhere}")] {
        let config = bound("xkb", &format!(r#""list": [{list}]"#));
        let mut app = App::open_with(VIDEO, config.clone());
        app.key("x");
        assert_eq!((app.is_playing(), app.panel_mode()), (false, Mode::Always), "{list}");
        let mut app = App::open_with(MISSING, config);
        app.key("x");
        assert_eq!(app.panel_mode(), Mode::Toggle, "{list}");
    }
}

// Given: an image, a video without sound, one that does not seek and so has no step back, a sound; the keys of what
// they have no use for.
// Expected: nothing changes, and the keys that they do have a use for work. Muting is for the next file too, so it
// always works.
#[test]
fn i__action_without_use_does_nothing() {
    let (volume, seeking) = (["k", "lctrl+m", "j"], ["l", "h", "lshift+l", "lshift+h"]);
    let (steps, others) = ([".", ","], ["space", "r", "lshift+k", "lshift+j"]);
    let everything = [&volume[..], &seeking, &steps, &others].concat();
    for (name, useless) in [
        (IMAGE, &everything[..]),
        ("video_without_sound.mp4", &volume),
        ("numbered_frames_without_duration.mkv", &["l", "h", "lshift+l", "lshift+h", ","]),
        ("audio.flac", &steps),
    ] {
        let mut app = App::open(name);
        app.wait(0.5);
        let state = |app: &mut App| (app.is_playing(), app.settings(), app.position());
        for key in &everything {
            let before = state(&mut app);
            app.key(key);
            assert_eq!(state(&mut app) == before, useless.contains(key), "{key} for {name}");
        }
        let was_muted = app.settings().is_muted;
        app.key("m");
        assert_ne!(app.settings().is_muted, was_muted, "{name}");
    }
}

// Given: each kind of default key pressed and then held: the system repeats it three times at once, and there is time for
// two repeats more at the default rate.
// Expected: seeking, frame steps, volume, speed, moving through the file tree, typing and the actions of `line` go four
// times, everything else once.
#[test]
fn i__held_key_repeats_only_some_actions() {
    let hold = |app: &mut App, places: &str| {
        let places: Vec<&str> = places.split('+').collect();
        places.iter().for_each(|place| app.hold(place));
        (0..3).for_each(|_| app.hold(places[places.len() - 1]));
        app.wait(0.62);
        places.iter().for_each(|place| app.let_go(place));
    };
    let mut app = App::open(LONG_AUDIO);
    ["space", "r", "m", "lshift+p"].iter().for_each(|key| hold(&mut app, key));
    assert!(!app.is_playing() && app.settings().repeats && app.settings().is_muted);
    assert_eq!(app.panel_mode(), Mode::Toggle);
    for (places, seconds) in [("l", 12.0), ("h", 0.0), ("lshift+l", 40.0), ("lshift+h", 0.0)] {
        hold(&mut app, places);
        assert_near(app.position(), seconds, 0.01);
    }
    for (places, volume, speed) in
        [("k", 108.0, 1.0), ("j", 100.0, 1.0), ("lshift+k", 100.0, 2.0), ("lshift+j", 100.0, 1.0)]
    {
        hold(&mut app, places);
        assert_eq!((app.volume(), app.speed()), (volume, speed), "{places}");
    }

    let mut app = App::open(NUMBERED);
    app.key("space");
    for (key, number) in [(".", 4), (",", 0)] {
        hold(&mut app, key);
        assert_eq!(app.shot().number(PANEL), number, "{key}");
    }

    // Of this image a pixel is as large as one of the screen.
    let folder = Folder::new();
    image::RgbImage::from_fn(2560, 1360, |x, _| image::Rgb([(x / 256) as u8, (x % 256) as u8, 0]))
        .save(folder.path("a.png"))
        .unwrap();
    let mut app = Setup::new(launch_in(&folder.path(""), "a.png")).config(always()).start();
    app.move_to((300.0, 300.0));
    for (key, color) in [("l", "025C00"), ("h", "025400")] {
        app.key("c");
        hold(&mut app, key);
        app.key("enter");
        assert_eq!(app.clipboard().as_deref(), Some(color), "{key}");
    }

    let mut app = App::open("formats/svg.svg");
    hold(&mut app, "b");
    // The second background, a square of one of its colors.
    assert!([[0xd0; 3], WHITE].contains(&app.shot().at((1000.0, 334.0))));

    let folder = Folder::with(&["1/1/1/1/1/1/", "2/", "3/", "4/", "5/", "6/"]);
    let mut app = Setup::new(launch_in(&folder.path(""), "none")).config(all_items()).start();
    app.key("tab");
    app.expect_names(&["1", "2", "3", "4", "5", "6"]);
    for (key, name) in [("down", "5"), ("up", "1"), ("j", "5"), ("k", "1")] {
        hold(&mut app, key);
        assert_eq!(app.selected().as_deref(), Some(name), "{key}");
    }
    // An item is there as soon as its folder is read.
    let first = |app: &mut App, path: &str| {
        app.wait_until(|app| app.folder() == folder.path(path) && app.selected().is_some());
    };
    for (into, out) in [("right", "left"), ("l", "h")] {
        app.hold(into);
        first(&mut app, "1");
        app.wait(0.5);
        ["1/1", "1/1/1", "1/1/1/1"].iter().for_each(|path| first(&mut app, path));
        app.let_go(into);
        hold(&mut app, out);
        assert_eq!(app.folder().components().count(), folder.path("").components().count());
        first(&mut app, "");
    }

    app.key("f");
    for (from, places, after) in [
        ("|", "a", "aaaa|"),
        ("abcdef|", "left", "ab|cdef"),
        ("a b c d e|", "lctrl+lshift+left", "a [b c d e]<"),
        ("abcdef|", "backspace", "ab|"),
        ("ab[c]def", "lctrl+x", "ab|def"),
        ("|abcdef", "lshift+backspace", "|ef"),
    ] {
        app.set_line(from);
        hold(&mut app, places);
        assert_eq!(app.line(), after, "{places}");
    }
    app.set_line("ab|");
    app.set_clipboard("xy");
    for (places, after) in [("lctrl+v", "abxyxyxyxy|"), ("lctrl+z", "ab|"), ("lctrl+lshift+z", "abxyxyxyxy|")] {
        hold(&mut app, places);
        assert_eq!(app.line(), after, "{places}");
    }
    app.key("escape");
    for has_tree in [false, true] {
        hold(&mut app, "tab");
        assert_eq!(app.has_tree(), has_tree);
    }
}

// Given: a held key of seeking, of the volume and of the frames, repeated by the system 25 times a second, with rates
// below and above that; a video whose window is not drawn between two steps.
// Expected: after the press and the first repeat of the system the action is done as many times a second as the config
// says. The system still decides when it begins.
#[test]
fn i__held_key_repeats_at_rate_of_config() {
    /// Holds it for so many tenths of a second after the first repeat.
    fn hold(app: &mut App, key: &str, tenths: usize) {
        app.hold_long(key);
        for _ in 0..tenths {
            app.wait(0.04);
            app.hold(key);
            app.wait(0.04);
            app.hold(key);
            app.wait(0.02);
        }
        app.let_go(key);
    }
    for rate in [1, 7, 20, 25, 60, 100] {
        let list = format!(r#"{{ "repeatRate": {rate} }}, {{ "seekStep": 100 }}, {{ "volumeStep": 1 }}"#);
        let mut app = App::open_with(LONG_AUDIO, bare(behaviour(&list)));
        app.key("space");
        hold(&mut app, "l", 10);
        // A step more or less, by when the last one falls due.
        assert_near(app.position(), f64::from(rate + 2) * 0.1, 0.101);
        hold(&mut app, "k", 10);
        assert_near(app.volume(), f64::from(rate + 102), 1.0);

        let mut app = App::open_with(NUMBERED, bare(behaviour(&list)));
        app.key("space");
        hold(&mut app, ".", 5);
        assert_near(app.shot().number(HEIGHT) as f64, f64::from(rate) * 0.5 + 2.0, 1.0);
    }

    let mut app = App::open_with(NUMBERED, bare(usual()));
    app.key("space");
    app.hold(".");
    app.wait(0.49);
    assert_eq!(app.shot().number(HEIGHT), 1);
    app.let_go(".");
    // A step that waits for its picture leaves out the next one, so they are all decoded before.
    for key in [".", ".", ".", ",", ",", ","] {
        app.key(key);
        app.settle();
    }
    app.tap_at_once(".", 3);
    assert_eq!(app.shot().number(HEIGHT), 4);
}

// Given: a letter held in the filter, which the system repeats four times in half a second; the config with the highest
// rate.
// Expected: it is typed as often as the system tells.
#[test]
fn i__typing_repeats_at_rate_of_system() {
    let config = bare(behaviour(r#"{ "repeatRate": 100 }"#));
    let mut app = Setup::new(launch_in(&media(""), MISSING)).config(config).start();
    app.keys("tab f");
    app.hold("a");
    for _ in 0..4 {
        app.wait(0.1);
        app.hold("a");
    }
    app.wait(0.1);
    app.let_go("a");
    assert_eq!(app.line(), "aaaaa|");
}

// Given: a key of seeking that is held and repeats; then it is released, the file tree is shown, or the window
// loses the keyboard. Then shift pressed while the key is held.
// Expected: nothing repeats from then on. With shift it goes on by the other step.
#[test]
fn i__repeating_ends_with_key() {
    use gpui_platform_linux::RawKey;
    let ends: [fn(&mut App); 3] =
        [|app| app.let_go("l"), |app| app.hold("tab"), |app| app.raw_key(RawKey::Focused(Vec::new()))];
    let start = || {
        let mut app = App::open(LONG_AUDIO);
        app.key("space");
        app.hold_long("l");
        app.wait(0.12);
        assert_near(app.position(), 12.0, 0.01);
        app
    };
    for end in ends {
        let mut app = start();
        end(&mut app);
        app.wait(0.5);
        assert_near(app.position(), 12.0, 0.01);
    }
    let mut app = start();
    app.hold("lshift");
    app.wait(0.06);
    assert_near(app.position(), 22.0, 0.01);
}

// Given: two keys held at the same time, pressed together or one after the other, one of them released before or after
// it repeats, while the system repeats only the last one: up and left with the pipette, seeking and the volume.
// Expected: each does what it does alone, and the other goes on when one is released. The panel and the OSD tell of the
// one that was pressed last, and of the other after it is released.
#[test]
fn i__held_keys_repeat_together() {
    let folder = Folder::new();
    image::RgbImage::from_fn(2560, 1360, |x, y| image::Rgb([(x / 256 * 16 + y / 256) as u8, x as u8, y as u8]))
        .save(folder.path("a.png"))
        .unwrap();
    // How long both are held and then only the first, and how far each has come.
    for (first, second, both, one, ways) in [
        ("k", "h", 0.56, 0.0, (3, 3)),
        ("up", "left", 0.56, 0.1, (3, 5)),
        ("left", "up", 0.1, 0.46, (3, 1)),
        ("h", "k", 0.3, 0.0, (1, 1)),
    ] {
        let mut app = Setup::new(launch_in(&folder.path(""), "a.png")).config(always()).start();
        app.move_to((300.0, 300.0));
        app.key("c");
        app.hold(first);
        app.hold(second);
        app.wait(both / 2.0);
        app.hold(second);
        app.wait(both / 2.0);
        app.let_go(second);
        app.wait(one);
        app.let_go(first);
        app.wait(1.0);
        app.key("enter");
        let (x, y) = (600 - ways.0, 600 - ways.1);
        let expected = format!("{:02X}{:02X}{:02X}", x / 256 * 16 + y / 256, x % 256, y % 256);
        assert_eq!(app.clipboard(), Some(expected), "{first} and {second}");
    }

    let mut app = App::open_with(LONG_AUDIO, usual());
    app.key("space");
    app.hold("l");
    app.wait(0.2);
    app.hold("k");
    for _ in 0..70 {
        app.wait(0.01);
        assert_eq!(app.message().as_deref(), Some("k: player.volumeIncrease"));
        assert!(app.osd().unwrap().starts_with("Volume"));
    }
    // One has repeated for 0.4 seconds, the other for 0.2.
    assert_near(app.position(), 30.0, 3.01);
    assert_near(app.volume(), 112.0, 2.01);
    app.let_go("k");
    app.wait(0.06);
    assert_eq!(app.message().as_deref(), Some("l: player.seekForward"));
    assert!(app.osd().unwrap().ends_with("+3s"));
}

// Given: a key held in a system where keys repeat after another time, or not at all.
// Expected: the first repeat comes after that time, or never.
#[test]
fn i__first_repeat_comes_when_system_says() {
    for (delay, before, after) in [(Some(200), 3.0, 6.0), (Some(900), 3.0, 6.0), (None, 3.0, 3.0)] {
        let mut app = App::open(LONG_AUDIO);
        app.key("space");
        app.raw_key(gpui_platform_linux::RawKey::Delay(delay.map(std::time::Duration::from_millis)));
        app.hold("l");
        app.wait(delay.unwrap_or(2000) as f64 / 1000.0 - 0.01);
        assert_near(app.position(), before, 0.01);
        app.wait(0.02);
        assert_near(app.position(), after, 0.01);
    }
}

// Given: the volume changed by keys and by the slider, with sound and muted, with the default config and another volume
// in it; a video without sound.
// Expected: the key brings back the volume of the config and leaves the sound muted or not.
#[test]
fn i__reset_volume_is_that_of_config() {
    for (list, expected) in [("", 100.0), (r#"{ "defaultVolume": 35 }"#, 35.0), (r#"{ "defaultVolume": 0 }"#, 0.0)] {
        for is_muted in [false, true] {
            let mut app = App::open_with(LONG_AUDIO, behaviour(list));
            if is_muted {
                app.key("m");
            }
            for keys in ["k k k lctrl+m", "j lctrl+m", "lctrl+m"] {
                app.keys(keys);
                assert_eq!((app.volume(), app.settings().is_muted), (expected, is_muted), "{list} {keys}");
            }
            app.click((900.0, PANEL + 32.0));
            assert_ne!(app.volume(), expected);
            app.key("lctrl+m");
            assert_eq!(app.volume(), expected);
        }
    }
}

// Given: a file of 4 seconds and one of 90, seeking by keys further than there is.
// Expected: the position is the beginning or the end, and a playing file ends there as usual.
#[test]
fn i__seeking_stops_at_beginning_and_end() {
    let steps = || behaviour(r#"{ "seekStep": 5000 }, { "seekSecondStep": 30000 }"#);
    let mut app = App::open_with(VIDEO, steps());
    app.wait(1.0);
    app.key("h");
    assert_near(app.position(), 0.0, 0.001);
    assert_color(app.shot().at((640.0, 334.0)), RED);
    assert!(app.is_playing());
    app.key("l");
    app.wait(0.1);
    assert_near(app.position(), 4.0, 0.001);
    assert_color(app.shot().at((640.0, 334.0)), YELLOW);
    assert!(!app.is_playing());
    // The end is still the end: play starts over from here.
    app.keys("l space");
    app.wait(0.5);
    assert_near(app.position(), 0.5, 0.05);

    let mut app = App::open_with(LONG_AUDIO, steps());
    app.key("space");
    for seconds in [30.0, 60.0, 90.0, 90.0] {
        app.key("lshift+l");
        assert_near(app.position(), seconds, 0.01);
    }
}

// Given: a paused sound and configs with the smallest and the largest steps and some between; the keys of seeking, the
// speed and the volume, also up to the ends of what there is.
// Expected: each key changes what it is for by its step. At 0 the keys of seeking do nothing, also in a playing file.
#[test]
fn i__steps_are_those_of_config() {
    for (list, seek, second, speeds, volumes) in [
        (r#"{ "speedStep": 100 }, { "volumeStep": 100 }"#, 3.0, 10.0, [2.0, 3.0, 3.0, 2.0], [200.0, 250.0, 150.0]),
        (r#"{ "seekStep": 0 }, { "speedStep": 75 }"#, 0.0, 10.0, [1.75, 2.5, 3.0, 2.25], [102.0, 104.0, 102.0]),
        (r#"{ "seekSecondStep": 0 }, { "volumeStep": 1 }"#, 3.0, 0.0, [1.25, 1.5, 1.75, 1.5], [101.0, 102.0, 101.0]),
        (
            r#"{ "seekStep": 1 }, { "seekSecondStep": 3600000 }, { "speedStep": 50 }, { "volumeStep": 33 }"#,
            0.001,
            90.0,
            [1.5, 2.0, 2.5, 2.0],
            [133.0, 166.0, 133.0],
        ),
    ] {
        let mut app = App::open_with(LONG_AUDIO, behaviour(list));
        app.key("space");
        for (forward, back, step) in [("l", "h", seek), ("lshift+l", "lshift+h", second)] {
            app.key(forward);
            assert_near(app.position(), step, 0.01);
            assert_eq!(app.position() == 0.0, step == 0.0, "{forward}, {list}");
            app.key(back);
            assert_near(app.position(), 0.0, 1e-6);
        }
        for (key, speed) in ["k", "k", "k", "j"].iter().zip(speeds) {
            app.key(&format!("lshift+{key}"));
            assert_eq!(app.speed(), speed, "{list}");
        }
        for (key, volume) in ["k", "k", "j"].iter().zip(volumes) {
            app.key(key);
            assert_eq!(app.volume(), volume, "{list}");
        }
    }

    let mut app = App::open_with(LONG_AUDIO, behaviour(r#"{ "seekStep": 0 }, { "seekSecondStep": 0 }"#));
    app.wait(1.0);
    app.keys("l h lshift+l lshift+h right left");
    assert!(app.is_playing());
    assert_near(app.position(), 1.0, 0.03);
}

// Given: `m` pressed over a sound, a video without sound and an image, with the file tree, a question in it, the
// inspector and the pipette there, on the no-file and the error screen, and while a file is still opening; then a file
// with sound opened. The same with a file that was muted before it failed to be followed by another.
// Expected: the sound is switched each time, and the next file opens as it was left: silent, or with its sound after a
// second press. Its volume stays.
#[test]
fn i__sound_is_muted_everywhere() {
    let is_muted = |app: &mut App| app.settings().is_muted;
    for (name, way) in [
        (LONG_AUDIO, ""),
        ("video_without_sound.mp4", ""),
        (IMAGE, ""),
        (VIDEO, "tab"),
        (VIDEO, "tab d"),
        (VIDEO, "i"),
        (VIDEO, "c"),
        (MISSING, ""),
        (MISSING, "tab"),
    ] {
        for (presses, expected) in [("m", true), ("m m", false)] {
            let mut app = Setup::new(launch_in(&media(""), name)).config(always()).start();
            way.split_whitespace().for_each(|key| app.key(key));
            if way == "tab d" {
                app.wait_until(|app| {
                    app.place() == Place::Question || {
                        app.key("d");
                        false
                    }
                });
            }
            for key in presses.split(' ') {
                let before = app.has_file().then(|| is_muted(&mut app));
                app.key(key);
                assert_eq!(app.has_file().then(|| !is_muted(&mut app)), before, "{name} {way}");
            }
            app.window(|player, window, cx| player.open(media(LONG_AUDIO), window, cx));
            app.settle();
            assert_eq!((is_muted(&mut app), app.volume()), (expected, 100.0), "{name} {way}");
            app.wait(0.1);
            assert_eq!(app.loudness(0.3) == 0.0, expected, "{name} {way}");
        }
    }

    // The sound is muted by a file, the next one does not open.
    let mut app = App::open(LONG_AUDIO);
    app.key("m");
    for (name, key, expected) in [(MISSING, "m", false), (MISSING, "m", true)] {
        app.window(|player, window, cx| player.open(media(name), window, cx));
        app.settle();
        app.key(key);
        app.window(|player, window, cx| player.open(media(LONG_AUDIO), window, cx));
        app.settle();
        assert_eq!(is_muted(&mut app), expected);
    }

    let (sender, may_open) = std::sync::mpsc::channel::<()>();
    let may_open = std::sync::Mutex::new(may_open);
    let wait = move |_: &std::path::Path| {
        let _ = may_open.lock().unwrap().recv();
        Ok(())
    };
    let mut app = Setup::of(LONG_AUDIO).before(wait).start_at_once();
    assert!(!app.has_file());
    app.key_at_once("m");
    sender.send(()).unwrap();
    app.settle();
    assert!(is_muted(&mut app));
}

// Given: `clear` is `false` or left out; one action with a new combination, one with two that are default ones of other
// actions, one of them in another place, and one with a default combination of an action that has two.
// Expected: the listed actions have only the listed keys, the others keep their default ones without those listed in
// the same place.
#[test]
fn i__listed_bindings_are_added_to_default_ones() {
    let list = r#""list": [{ "player.playToggle": "x" }, { "player.speedIncrease": ["r", "ctrl+c"] }, { "player.volumeIncrease": "right" }]"#;
    for bind in [format!(r#""clear": false, {list}"#), list.to_owned()] {
        let mut app = App::open_with(VIDEO, bound("xkb", &bind));
        let mut check = |key: &str, plays: bool, speed: f64, volume: f64| {
            app.key(key);
            assert_eq!((app.is_playing(), app.speed(), app.volume()), (plays, speed, volume), "{key}, {bind}");
            assert!(!app.settings().repeats);
        };
        for (key, plays, speed, volume) in [
            ("space", true, 1.0, 100.0),
            ("x", false, 1.0, 100.0),
            ("lshift+k", false, 1.0, 100.0),
            ("r", false, 1.25, 100.0),
            ("lctrl+c", false, 1.5, 100.0),
            ("j", false, 1.5, 98.0),
            ("down", false, 1.5, 96.0),
            ("k", false, 1.5, 96.0),
            ("up", false, 1.5, 96.0),
            ("right", false, 1.5, 98.0),
        ] {
            check(key, plays, speed, volume);
        }
        assert_eq!(app.position(), 0.0);
        app.keys("l lshift+p");
        assert!(app.position() > 0.0 && app.panel_mode() == Mode::Toggle, "{bind}");

        let mut app = App::open_with(MISSING, bound("xkb", &bind));
        app.key("lctrl+c");
        assert!(app.clipboard().is_some(), "{bind}");
    }
}

// Given: `clear` is `true` and one combination is listed; then no list at all.
// Expected: the listed one works, no default one does.
#[test]
fn i__clear_leaves_only_listed_bindings() {
    for (bind, works) in
        [(r#""clear": true, "list": [{ "player.playToggle": "x" }]"#, true), (r#""clear": true"#, false)]
    {
        let mut app = App::open_with(VIDEO, bound("xkb", bind));
        app.key("x");
        assert_eq!(app.is_playing(), !works);
        let state = |app: &mut App| (app.is_playing(), app.settings(), app.position(), app.panel_mode());
        let before = state(&mut app);
        app.keys("space r l right lshift+l lshift+k k up m lshift+p");
        assert_eq!(state(&mut app), before);
    }
}

// Given: `clear` is `false` or left out; several actions bound to `null`. Then a key for `all.quit`, which is bound to
// `null` by default.
// Expected: the default keys of those actions do nothing, all the others still work. The given key quits, but not where
// keys type.
#[test]
fn i__action_bound_to_null_has_no_keys() {
    let list = r#""list": [{ "player.playToggle": null }, { "player.volumeIncrease": null }, { "player.treeShow": null },
        { "all.panelModeCycle": null }, { "tree.treeHide": null }]"#;
    for bind in [format!(r#""clear": false, {list}"#), list.to_owned()] {
        let mut app = App::open_with(VIDEO, bound("xkb", &bind));
        app.keys("down space k up tab lshift+p");
        assert!(app.is_playing() && !app.has_tree(), "{bind}");
        assert_eq!((app.volume(), app.panel_mode()), (98.0, Mode::Always), "{bind}");
        app.keys("r m");
        assert!(app.settings().repeats && app.settings().is_muted, "{bind}");

        // The same name in another place is another action, and so is another one on the same key.
        let mut app = App::open_with(MISSING, bound("xkb", &bind));
        app.key("tab");
        assert!(app.has_tree(), "{bind}");
        app.keys("tab escape");
        assert!(app.has_tree(), "{bind}");
    }

    for (name, keys, quits) in [
        (VIDEO, "lctrl+q", true),
        (MISSING, "lctrl+q", true),
        (VIDEO, "tab lctrl+q", true),
        (VIDEO, "tab f lctrl+q", false),
    ] {
        let mut app = App::open_with(name, bound("xkb", r#""list": [{ "all.quit": "ctrl+q" }]"#));
        app.keys(keys);
        assert_eq!(app.has_quit(), quits, "{name}, {keys}");
    }
}
