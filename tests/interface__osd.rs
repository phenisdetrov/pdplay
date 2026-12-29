use crate::{app::*, support::*};
use gpui::MouseButton::{Left, Right};
use pdplay::config::Config;

const VIDEO: &str = "video_with_sound.mp4";
const SILENT: &str = "video_without_sound.mp4";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";
const NUMBERED: &str = "numbered_frames.mp4";
const ENDLESS: &str = "video_without_duration.mkv";
const IMAGE: &str = "image.png";
/// It is not there.
const MISSING: &str = "missing.mp4";

/// Where the box begins, and how high it is.
const PLACE: f32 = 20.0;
const HIGH: f32 = 44.0;

/// Presses the keys and tells what the OSD says after the last one.
#[track_caller]
fn told(app: &mut App, keys: &str) -> Option<String> {
    app.keys(keys);
    app.osd()
}

/// A place inside of the box without text.
fn ground(app: &mut App) -> [u8; 3] {
    app.shot().at((PLACE + 5.0, PLACE + 5.0))
}

/// `0:03.120` of a file that is shorter than ten minutes.
fn written(seconds: f64) -> String {
    let thousandths = (seconds * 1e6).round() as u64 / 1000;
    format!("{}:{:02}.{:03}", thousandths / 60_000, thousandths / 1000 % 60, thousandths % 1000)
}

// Given: a paused sound of 90 seconds and a video, with the default config and one with other steps; every action of
// `player` and `all`, those that hide the inspector and the pipette, files next to each other.
// Expected: the OSD says what the specification has for the action, and nothing for the other ones.
#[test]
fn i__osd_says_what_key_has_done() {
    let steps = r#"{ "seekStep": 2500 }, { "seekSecondStep": 1 }, { "speedStep": 100 }, { "volumeStep": 33 },
        { "defaultVolume": 80 }"#;
    for (config, says) in [
        (
            usual(),
            &[
                ("space", "0:00.000"),
                ("l", "0:03.000 +3s"),
                ("right", "0:06.000 +3s"),
                ("lshift+l", "0:16.000 +10s"),
                ("h", "0:13.000 -3s"),
                ("lshift+h", "0:03.000 -10s"),
                ("k", "Volume 102 +2"),
                ("j", "Volume 100 -2"),
                ("j", "Volume 98 -2"),
                ("lctrl+m", "Volume 100"),
                ("lshift+k", "x1.25 +0.25"),
                ("lshift+j", "x1.00 -0.25"),
                ("r", "Repeat is ON"),
                ("r", "Repeat is OFF"),
                ("m", "Muted"),
                ("m", "Unmuted"),
                ("b", "Background: chessLight"),
                ("b", "Background: 000000"),
                ("b", "Background: FFFFFF"),
                ("b", "Background: chessDark"),
                ("x", "Pixelate is ON"),
                ("x", "Pixelate is OFF"),
                ("lshift+p", "Panel: always"),
                ("lshift+p", "Panel: hover"),
                ("lshift+p", "Panel: toggle"),
                ("t", "Theme: light"),
                ("t", "Theme: dark"),
            ][..],
        ),
        (
            behaviour(steps),
            &[
                ("space", "0:00.000"),
                ("l", "0:02.500 +2.5s"),
                ("lshift+l", "0:02.501 +0.001s"),
                ("lshift+k", "x2.00 +1.00"),
                ("k", "Volume 113 +33"),
                ("lctrl+m", "Volume 80"),
            ],
        ),
    ] {
        let mut app = App::open_with(LONG_AUDIO, config);
        for (keys, expected) in says {
            assert_eq!(told(&mut app, keys).as_deref(), Some(*expected), "{keys}");
        }
        app.wait(1.1);
        for keys in ["tab", "tab", "i", "i", "g", "g", "p", "p"] {
            assert_eq!(told(&mut app, keys), None, "{keys}");
        }
    }

    let mut app = App::open_with("subtitles/default_is_second.mkv", usual());
    for (keys, expected) in [
        ("s", "Subtitles are OFF"),
        ("s", "Subtitles are ON"),
        ("lshift+s", "Subtitle scale: 150"),
        ("lshift+s", "Subtitle scale: 200"),
        ("lshift+s", "Subtitle scale: 75"),
        ("lshift+s", "Subtitle scale: 100"),
        ("lctrl+s", "Subtitle background: 000000FF"),
        ("lctrl+s", "Subtitle background: 00000000"),
        ("lctrl+s", "Subtitle background: 080808BF"),
    ] {
        assert_eq!(told(&mut app, keys).as_deref(), Some(expected), "{keys}");
    }
    app.wait(1.1);
    assert_eq!(told(&mut app, "lalt+s"), None);

    let mut app = App::open_with(VIDEO, usual());
    app.key("space");
    app.wait(1.1);
    ["c", "c"].iter().for_each(|key| assert_eq!(told(&mut app, key), None));
    let folder = Folder::new();
    ["1.mp4", "2 — film.mp4"].iter().for_each(|name| folder.copy(VIDEO, name));
    let mut app = Setup::new(launch_in(&folder.path(""), "1.mp4")).config(usual()).start();
    for (key, name) in [("lshift+.", "2 — film.mp4"), ("lshift+,", "1.mp4")] {
        app.key(key);
        app.wait_until(|app| app.file() == name && app.has_file());
        assert_eq!(app.osd(), Some(format!("File: {name}")));
    }
}

// Given: the file tree, a line that is typed in it, the error screen, and the pipette over an image and one with an
// alpha channel.
// Expected: what works there says the same as over a file. The content filter is told, other keys of the tree say
// nothing. A click of the pipette tells the color that it copies, and so does its key; moving it does not.
#[test]
fn i__osd_says_what_changes_everywhere() {
    let mut app = Setup::new(launch_in(&media(""), VIDEO)).config(usual()).start();
    app.key("tab");
    for (key, expected) in [
        ("lshift+f", "Filter: onlyVisible"),
        ("lshift+f", "Filter: onlyCapable"),
        ("lshift+f", "Filter: all"),
        ("m", "Muted"),
        ("lshift+p", "Panel: always"),
        ("t", "Theme: light"),
    ] {
        assert_eq!(told(&mut app, key).as_deref(), Some(expected), "{key}");
    }
    app.wait(1.1);
    for keys in ["down", "up", "f", "a", "backspace", "left", "escape", "lctrl+f", "d", "n"] {
        assert_eq!(told(&mut app, keys), None, "{keys}");
    }
    let mut app = App::open_with(MISSING, usual());
    for (key, expected) in [("m", "Muted"), ("lshift+p", "Panel: always"), ("t", "Theme: light")] {
        assert_eq!(told(&mut app, key).as_deref(), Some(expected), "{key}");
    }
    app.wait(1.1);
    ["lctrl+c", "tab"].iter().for_each(|keys| assert_eq!(told(&mut app, keys), None));

    for (name, digits) in [(IMAGE, 6), ("formats/png.png", 8)] {
        let mut app = App::open_with(name, usual());
        app.key("c");
        app.click((640.0, 300.0));
        let color = app.clipboard().unwrap();
        assert_eq!((app.osd(), color.len()), (Some(format!("Copied {color}")), digits));
        app.wait(1.1);
        ["c", "l", "j"].iter().for_each(|key| assert_eq!(told(&mut app, key), None));
        let copied = told(&mut app, "enter");
        assert_eq!(copied, Some(format!("Copied {}", app.clipboard().unwrap())));
    }
}

// Given: each button and slider of the panel clicked with both buttons and dragged, the wheel turned, clicks on the
// picture; the button for the next file after the key for it.
// Expected: there is no OSD.
#[test]
fn i__mouse_shows_no_osd() {
    let folder = Folder::new();
    ["1.mp4", "2.mp4", "3.mp4"].iter().for_each(|name| folder.copy(VIDEO, name));
    let mut app = Setup::new(launch_in(&folder.path(""), "1.mp4")).config(usual()).start();
    let controls = [20.0, 140.0, 900.0, 1120.0].map(|x| (x, PANEL + 32.0));
    for at in controls.into_iter().chain([(640.0, PANEL + 6.0), (640.0, 300.0)]) {
        for button in [Left, Right] {
            app.click_with(button, at);
            app.turn_wheel(1.0);
            assert_eq!(app.osd(), None, "{at:?}");
        }
        app.drag(at, (at.0 + 20.0, at.1));
        app.release(Left);
        assert_eq!(app.osd(), None, "{at:?}");
    }
    app.key("lshift+.");
    app.wait_until(|app| app.file() == "2.mp4" && app.has_file());
    app.wait(1.1);
    app.click((100.0, PANEL + 32.0));
    app.wait_until(|app| app.file() == "3.mp4" && app.has_file());
    assert_eq!(app.osd(), None);
}

// Given: files of each kind with the keys of what they have no use for; steps of 0; lists of one value; the only file of
// its folder.
// Expected: there is no OSD, only seeking in a file of unknown duration says that it cannot.
#[test]
fn i__action_without_use_shows_no_osd() {
    let everything = "space . , l h lshift+l lshift+h k j lctrl+m lshift+k lshift+j r s lshift+s lctrl+s lalt+s";
    for (name, useless) in [
        (IMAGE, everything),
        (SILENT, "k j lctrl+m s lshift+s lctrl+s lalt+s"),
        (ENDLESS, ","),
        ("audio.flac", ". ,"),
        (LONG_AUDIO, "lshift+. lshift+, p"),
    ] {
        let folder = Folder::new();
        folder.copy(name, name);
        let mut app = Setup::new(launch_in(&folder.path(""), name)).config(usual()).start();
        for keys in useless.split(' ') {
            app.keys(keys);
            app.wait_for_changes();
            assert_eq!(app.osd(), None, "{name} {keys}");
        }
    }
    let mut app = App::open_with(ENDLESS, usual());
    for keys in ["l", "h", "lshift+l", "lshift+h"] {
        assert_eq!(told(&mut app, keys).as_deref(), Some("Can’t seek"), "{keys}");
        app.wait(1.1);
    }

    let single = r#"{ "seekStep": 0 }, { "seekSecondStep": 0 }, { "panelModeCycle": ["always"] },
        { "background": ["000000"] }, { "treeContentFilter": ["all"] }"#;
    let theme = r#"{ "background": "111111", "surface": "222222", "raised": "333333", "line": "444444",
        "fill": "555555", "dim": "666666", "text": "777777", "accent": "888888" }"#;
    let config = format!(r#"{{ "behaviour": [{single}], "theme": [{{ "mine": {theme} }}] }}"#);
    for name in [VIDEO, ENDLESS] {
        let mut app = App::open_with(name, parse(&config).unwrap());
        for keys in ["l", "h", "lshift+l", "lshift+h", "lshift+p", "b", "t", "tab", "lshift+f"] {
            assert_eq!(told(&mut app, keys), None, "{keys}");
        }
    }
    let single = r#"{ "subtitleScale": [100] }, { "subtitleBackgroundColor": ["00000000"] }"#;
    let mut app = App::open_with("subtitles/default_is_second.mkv", behaviour(single));
    ["lshift+s", "lctrl+s"].iter().for_each(|keys| assert_eq!(told(&mut app, keys), None, "{keys}"));
}

// Given: the keys pressed at the ends of what there is: the beginning and the end of the file, the highest and the
// lowest volume and speed, the last frame.
// Expected: the OSD says where it stays, with the step.
#[test]
fn i__osd_is_shown_at_end_of_range() {
    let steps = r#"{ "speedStep": 100 }, { "volumeStep": 100 }, { "seekSecondStep": 60000 }"#;
    let mut app = App::open_with(LONG_AUDIO, behaviour(steps));
    app.key("space");
    for (keys, expected) in [
        ("h", "0:00.000 -3s"),
        ("lshift+l lshift+l", "1:30.006 +60s"),
        ("lshift+l", "1:30.006 +60s"),
        ("lshift+k lshift+k lshift+k", "x3.00 +1.00"),
        ("lshift+j lshift+j lshift+j", "x0.25 -1.00"),
        ("k k k", "Volume 250 +100"),
        ("j j j", "Volume 0 -100"),
        ("j", "Volume 0 -100"),
    ] {
        assert_eq!(told(&mut app, keys).as_deref(), Some(expected), "{keys}");
    }
    let mut app = App::open_with(VIDEO, usual());
    app.wait(4.5);
    assert_eq!(told(&mut app, ".").as_deref(), Some("0:04.000"));
}

// Given: keys of seeking pressed and held while a sound plays, steps through frames that are held too, a pause in the
// middle of a file; files whose durations have hours or not.
// Expected: the OSD has the time that the key goes to and keeps it while the file plays on. After each repeat it is the
// new one. It has as many digits before the thousandths as the duration needs.
#[test]
fn i__time_is_the_one_that_key_goes_to() {
    let mut app = App::open_with(LONG_AUDIO, usual());
    app.wait(1.0);
    let from = app.position();
    app.key("l");
    assert_eq!(app.osd(), Some(format!("{} +3s", written(from + 3.0))));
    app.wait(0.5);
    assert!(app.position() > from + 3.4);
    assert_eq!(app.osd(), Some(format!("{} +3s", written(from + 3.0))));
    app.key("space");
    assert_eq!(app.osd(), Some(written(app.position())));
    app.hold_long("l");
    for _ in 0..12 {
        assert_eq!(app.osd(), Some(format!("{} +3s", written(app.position()))));
        app.wait(0.02);
    }
    app.let_go("l");

    let mut app = App::open_with(NUMBERED, usual());
    app.wait(0.33);
    for key in [".", ","] {
        app.hold_long(key);
        let first = app.shot().number(HEIGHT);
        for _ in 0..12 {
            assert_eq!(app.osd(), Some(written(app.position())));
            app.wait(0.02);
        }
        assert_ne!(app.shot().number(HEIGHT), first);
        app.let_go(key);
    }

    for (duration, expected) in [(4.0, "0:03.120"), (760.0, "00:03.120"), (3600.0, "0:00:03.120")] {
        let made = Made::default();
        let change = move |_| pdplay_engine::file::Opened { duration: Some(duration), ..made.open() };
        let mut app = Setup::of(SILENT).config(usual()).change(change).start();
        app.key("space");
        app.seek(3.12);
        app.keys("space space");
        assert_eq!(app.osd().as_deref(), Some(expected));
    }
}

// Given: a paused video in the middle of which was sought to, so that the frame before is not decoded; a step back.
// Expected: the OSD is there at once, and once the frame is there it has the time of that one.
#[test]
fn i__time_follows_step_that_waits() {
    let mut app = App::open_with("video_with_rare_keyframes.mp4", usual());
    app.key("space");
    let mut has_waited = false;
    for seconds in [3.5, 2.5, 3.0, 2.0, 3.7] {
        app.seek(seconds);
        app.settle();
        let before = app.position();
        app.tap_at_once(",", 1);
        let at_once = app.osd().expect("it is not there at once");
        has_waited |= at_once == written(before);
        app.settle();
        let after = app.position();
        assert!(after < before);
        assert_eq!(app.osd(), Some(written(after)));
    }
    assert!(has_waited);
}

// Given: several timeouts, also one shorter than the flash; a key pressed once, again before the time is over, another
// one, and one that is held and repeats.
// Expected: the OSD is there for its time after the last press or repeat. Another key takes its place at once. With 0
// there is none.
#[test]
fn i__osd_stays_for_its_timeout() {
    let with = |timeout: u32| Config {
        panel_active_on_startup: false,
        ..behaviour(&format!(r#"{{ "osdTimeout": {timeout} }}"#))
    };
    for timeout in [20, 500, 1000] {
        let seconds = f64::from(timeout) / 1000.0;
        let mut app = App::open_with(VIDEO, with(timeout));
        let empty = app.shot().at((PLACE + 5.0, PLACE + 5.0));
        for (key, expected) in [("m", "Muted"), ("m", "Unmuted"), ("r", "Repeat is ON")] {
            assert_eq!(told(&mut app, key).as_deref(), Some(expected));
            app.wait(seconds - 0.01);
            assert_eq!(app.osd().as_deref(), Some(expected));
            assert_ne!(ground(&mut app), empty);
        }
        app.wait(0.02);
        assert_eq!(app.osd(), None);
        assert_eq!(ground(&mut app), empty);
        app.hold("k");
        app.wait(0.53);
        assert_eq!(app.osd().is_some(), timeout > 20);
        app.let_go("k");
        app.wait(seconds + 0.06);
        assert_eq!(app.osd(), None);
    }
    let mut app = App::open_with(VIDEO, with(0));
    let empty = ground(&mut app);
    app.key("m");
    assert_eq!((app.osd(), ground(&mut app)), (None, empty));
}

// Given: a key pressed twice in a row, and one that is held and repeats 20 times a second.
// Expected: for 30 ms after each press and each repeat the box is `raised`, then it is `surface` at once. Nothing else
// in it changes.
#[test]
fn i__osd_flashes_with_every_press() {
    let mut app = App::open_with(LONG_AUDIO, usual());
    app.key("space");
    app.wait(1.1);
    let flashes = |app: &mut App| {
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(ground(app));
            app.wait(0.01);
        }
        assert_eq!(seen, [RAISED, RAISED, RAISED, SURFACE]);
    };
    app.key("lctrl+m");
    let lit = app.shot();
    flashes(&mut app);
    let shot = app.shot();
    let inside = || (PLACE + 1.0..PLACE + 140.0, PLACE + 1.0..PLACE + HIGH - 1.0);
    assert_eq!(lit.extent(inside(), RAISED), shot.extent(inside(), SURFACE));
    let bright = |shot: &Shot| shot.count(inside(), |shown| shown == TEXT);
    assert!(bright(&shot) > 50 && bright(&shot) == bright(&lit));
    app.key("lctrl+m");
    flashes(&mut app);

    app.hold_long("k");
    for _ in 0..5 {
        flashes(&mut app);
        assert_eq!(ground(&mut app), SURFACE);
        app.wait(0.01);
    }
}

// Given: a video with the panel and without it, with the bitrate, with the file tree, the inspector and the pipette, in
// a window so small that the tree covers all of it, and the error screen.
// Expected: the box stands in the upper left corner, below the bitrate when that is there, whole and over the rest. It
// is as wide as its text.
#[test]
fn i__osd_stands_in_upper_left_corner() {
    for (name, before, size, down) in [
        (VIDEO, "", (WIDTH, HEIGHT), 0.0),
        (VIDEO, "p", (WIDTH, HEIGHT), 0.0),
        (VIDEO, "g", (WIDTH, HEIGHT), 140.0),
        (IMAGE, "g", (WIDTH, HEIGHT), 0.0),
        (VIDEO, "tab", (400.0, 260.0), 0.0),
        (VIDEO, "g tab", (500.0, 400.0), 140.0),
        (VIDEO, "i", (420.0, 300.0), 0.0),
        (VIDEO, "c", (WIDTH, HEIGHT), 0.0),
        (MISSING, "", (WIDTH, HEIGHT), 0.0),
    ] {
        let mut app = Setup::of(name).config(usual()).size(size.0, size.1).start();
        app.move_to((60.0, 60.0));
        before.split_whitespace().for_each(|key| app.key(key));
        app.wait(1.1);
        assert_eq!(app.osd(), None);
        app.key("m");
        app.wait(0.04);
        assert_eq!(app.osd().as_deref(), Some("Muted"));
        let (shot, top) = (app.shot(), PLACE + down);
        // 12.36 for each of the 5 letters and 14 on both sides.
        let right = PLACE + (5.0f32 * 12.36 + 28.0).ceil();
        let (middle, center) = ((PLACE + right) / 2.0, top + HIGH / 2.0);
        for edge in [(PLACE, center), (right - 1.0, center), (middle, top), (middle, top + HIGH - 1.0)] {
            assert_eq!(shot.at((edge.0 + 0.5, edge.1 + 0.5)), FILL, "{name} {before} {edge:?}");
        }
        for beside in [(PLACE - 1.0, center), (right + 0.5, center)] {
            assert_ne!(shot.at(beside), FILL, "{name} {before} {beside:?}");
        }
        let inside = (PLACE + 4.0..right - 4.0, top + 1.0..top + HIGH - 1.0);
        let [left, _, end, bottom] = shot.extent(inside, SURFACE).unwrap();
        assert_near((left - PLACE).into(), 15.0, 1.5);
        assert_near((right - end).into(), 15.0, 1.5);
        assert_near((bottom - top).into(), 29.0, 1.0);
    }
}

// Given: files with long names that differ only in the middle, only at the end or not at all, opened by the key in a
// narrow window; one that fits.
// Expected: the box ends 20 before the edge of the window or a little earlier. The middle of the name is left out, its end is seen.
#[test]
fn i__long_text_is_cut_in_middle() {
    let show = |name: &str| {
        let folder = Folder::new();
        ["0.png", name].iter().for_each(|name| folder.copy(IMAGE, name));
        let config = Config { message_timeout: std::time::Duration::ZERO, ..usual() };
        let mut app = Setup::new(launch_in(&folder.path(""), "0.png")).config(config).size(400.0, 300.0).start();
        app.key("lshift+.");
        app.wait_until(|app| app.file() == name && app.has_file());
        app.wait(0.05);
        app.settle();
        app.shot()
    };
    let long = |middle: &str, end: &str| format!("{}{middle}{}{end}.png", "a".repeat(40), "b".repeat(40));
    let first = show(&long("x", "1"));
    let right = |shot: &Shot| (0..400).rev().find(|x| shot.at((*x as f32, PLACE + 22.0)) == FILL).unwrap() as f32 + 1.0;
    // A character more would not fit.
    assert!((380.0 - 12.36..=380.0).contains(&right(&first)), "{}", right(&first));
    let whole = first.whole();
    assert!(first.is_same(&show(&long("y", "1")), whole.clone()));
    assert!(!first.is_same(&show(&long("x", "2")), whole));
    let short = show("short.png");
    assert_near(right(&short).into(), (PLACE + 15.0 * 12.36 + 28.0).into(), 1.0);
}
