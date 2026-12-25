use crate::{app::*, base__terminal::run, support::*};
use pdplay::{
    config::{Config, DEFAULT, places},
    folder::Show,
    keys::BindBy,
    launch::SecondLaunch,
    panel::Mode,
    picture::Background::*,
    theme::{Colors, Theme},
    units::BitrateUnit,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A config with these settings.
fn settings(list: &str) -> String {
    format!(r#"{{ "behaviour": [{list}] }}"#)
}

fn parse(name: &str, value: &str) -> Result<Config, String> {
    Config::parse(&settings(&format!(r#"{{ "{name}": {value} }}"#)))
}

// Given: a config in every place where it is looked for, removed one after another; variables that are missing or
// empty.
// Expected: the places go in the order of the specification, the first file that is left is read, and the given one
// goes before all.
#[test]
fn i__first_existing_config_is_used() {
    let named = |name: &str| {
        let value = match name {
            "PDPLAY_HOME_DIR" => "/a",
            "XDG_CONFIG_HOME" => "/b",
            "HOME" => "/c",
            "XDG_CONFIG_DIRS" => "/d:/e",
            _ => return None,
        };
        Some(value.into())
    };
    let expected = [
        "/a",
        "/etc/conf/pdplay",
        "/b/pdplay",
        "/c/.config/pdplay",
        "/d/pdplay",
        "/e/pdplay",
        "/etc/xdg/pdplay",
        "/etc/pdplay",
    ]
    .map(|folder| Path::new(folder).join("config.json"));
    assert_eq!(places(named), expected);
    assert_eq!(places(|_| None), [1, 6, 7].map(|place: usize| expected[place].clone()));
    assert_eq!(places(|_| Some("".into())), places(|_| None));

    // The same files inside a folder, each with its own volume.
    let folder = Folder::new();
    let inside = |path: &PathBuf| path.strip_prefix("/").unwrap().to_str().unwrap().to_owned();
    let names: Vec<String> = ["given.json".to_owned()].into_iter().chain(expected.iter().map(inside)).collect();
    let files: Vec<PathBuf> = names.iter().map(|name| folder.path(name)).collect();
    for (volume, file) in files.iter().enumerate() {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, settings(&format!(r#"{{ "defaultVolume": {volume} }}"#))).unwrap();
    }
    let load = |given: Option<&Path>| Config::load(given, &files[1..]).unwrap().volume;
    assert_eq!(load(Some(&files[0])), 0.0);
    for (volume, file) in files.iter().enumerate().skip(1) {
        assert_eq!(load(None), volume as f64 / 100.0);
        fs::remove_file(file).unwrap();
    }
    assert_eq!(Config::load(None, &files[1..]).unwrap(), Config::default());
}

// Given: `-c` with a path where there is no file, and a good config in the usual place.
// Expected: the player does not start and writes which file is missing.
#[test]
fn i__missing_given_config_stops_start() {
    let folder = Folder::new();
    folder.write("config.json", "{}");
    let (written, succeeds) = run(&folder, &["-c", "missing.json", "play", "a.mp4"]);
    assert!(written.starts_with("CONFIG: missing.json: The file cannot be read: ") && !succeeds, "{written}");
}

// Given: a config with no setting at all, one with every setting other than its default, and those that lack one of
// them each.
// Expected: the missing setting has the default of the specification, the others are as written.
#[test]
fn i__left_out_setting_has_its_default() {
    let default = Config {
        panel: Mode::Hover,
        volume: 1.0,
        speed: 1.0,
        second_launch: SecondLaunch::Replace,
        seek_step: 5.0,
        seek_second_step: 30.0,
        tree_show: Show::OnlyCapable,
        tree_in_opens_file: false,
        backgrounds: vec![ChessDark, ChessLight, Color(0), Color(0xffffff)],
        themes: vec![
            Theme {
                name: "dark".to_owned(),
                colors: Colors::new([0x111213, 0x1c1e20, 0x2b2f32, 0x3b3f42, 0x4a5055, 0x7f878c, 0xdfe3e5, 0xe2503c]),
            },
            Theme {
                name: "light".to_owned(),
                colors: Colors::new([0xc6cbce, 0xe6e9ea, 0xd3d8da, 0xb0b7bb, 0x9aa2a7, 0x626a6f, 0x1f2326, 0xd23a26]),
            },
        ],
        theme: 0,
        bitrate_unit: BitrateUnit::Bit,
        bind_by: BindBy::Xkb,
        // They have a test of their own.
        bindings: Config::default().bindings,
    };
    for empty in ["{}", r#"{ "behaviour": [] }"#, r#"{ "bind": {} }"#, r#"{ "bind": { "list": [] } }"#, DEFAULT] {
        assert_eq!(Config::parse(empty).unwrap(), default, "{empty}");
    }

    let list = [
        r#"{ "activatePanel": "always" }"#,
        r#"{ "defaultVolume": 40 }"#,
        r#"{ "defaultSpeed": 150 }"#,
        r#"{ "secondLaunch": "instance" }"#,
        r#"{ "seekStep": 1000 }"#,
        r#"{ "seekSecondStep": 2000 }"#,
        r#"{ "treeShow": "all" }"#,
        r#"{ "treeInOpensFile": true }"#,
        r#"{ "backgrounds": ["chess-light"] }"#,
        r#"{ "defaultTheme": "light" }"#,
        r#"{ "bitrateUnit": "byte" }"#,
        r#"{ "bindBy": "scancode" }"#,
    ];
    let without = |left_out: usize| {
        let kept: Vec<&str> = (0..list.len()).filter(|item| *item != left_out).map(|item| list[item]).collect();
        Config::parse(&settings(&kept.join(","))).unwrap()
    };
    let all = || Config {
        panel: Mode::Always,
        volume: 0.4,
        speed: 1.5,
        second_launch: SecondLaunch::Instance,
        seek_step: 1.0,
        seek_second_step: 2.0,
        tree_show: Show::All,
        tree_in_opens_file: true,
        backgrounds: vec![ChessLight],
        theme: 1,
        bitrate_unit: BitrateUnit::Byte,
        bind_by: BindBy::Scancode,
        ..default.clone()
    };
    assert_eq!(without(list.len()), all());
    let expected = [
        Config { panel: default.panel, ..all() },
        Config { volume: default.volume, ..all() },
        Config { speed: default.speed, ..all() },
        Config { second_launch: default.second_launch, ..all() },
        Config { seek_step: default.seek_step, ..all() },
        Config { seek_second_step: default.seek_second_step, ..all() },
        Config { tree_show: default.tree_show, ..all() },
        Config { tree_in_opens_file: default.tree_in_opens_file, ..all() },
        Config { backgrounds: default.backgrounds.clone(), ..all() },
        Config { theme: default.theme, ..all() },
        Config { bitrate_unit: default.bitrate_unit, ..all() },
        Config { bind_by: default.bind_by, ..all() },
    ];
    assert_eq!(expected.len(), list.len());
    expected.into_iter().enumerate().for_each(|(left_out, expected)| assert_eq!(without(left_out), expected));
}

// Given: each setting with all of its values, or with those at its limits, and with others next to them and of other
// types.
// Expected: the right ones are taken as they are, the wrong ones are refused with the name of the setting.
#[test]
fn i__settings_take_only_their_values() {
    fn check<T: PartialEq + std::fmt::Debug>(
        name: &str,
        read: impl Fn(Config) -> T,
        right: &[(&str, T)],
        wrong: &[&str],
    ) {
        for (value, expected) in right {
            assert_eq!(parse(name, value).map(&read).as_ref(), Ok(expected), "{name} {value}");
        }
        for value in wrong.iter().chain(&["null", "[]", "{}", r#""""#]) {
            assert!(parse(name, value).unwrap_err().contains(name), "{name} {value}");
        }
    }
    let panels = [(r#""hover""#, Mode::Hover), (r#""always""#, Mode::Always)];
    check("activatePanel", |config| config.panel, &panels, &[r#""on-hover""#, r#""Always""#, "true"]);
    let volumes = [("0", 0.0), ("30", 0.3), ("100", 1.0), ("250", 2.5)];
    check("defaultVolume", |config| config.volume, &volumes, &["-1", "251", r#""100""#]);
    let steps: Vec<(String, f64)> = (1..=10).map(|step| ((step * 25).to_string(), step as f64 * 0.25)).collect();
    let speeds: Vec<(&str, f64)> = steps.iter().map(|(value, speed)| (value.as_str(), *speed)).collect();
    check("defaultSpeed", |config| config.speed, &speeds, &["0", "275", "110", "1.5", r#""100""#]);
    let launches = [(r#""replace""#, SecondLaunch::Replace), (r#""instance""#, SecondLaunch::Instance)];
    check("secondLaunch", |config| config.second_launch, &launches, &[r#""queue""#, "1"]);
    let (steps, wrong) = ([("1", 0.001), ("1500", 1.5), ("60000", 60.0)], ["0", "-5000", "0.5", "1500.5", r#""5000""#]);
    check("seekStep", |config| config.seek_step, &steps, &wrong);
    check("seekSecondStep", |config| config.seek_second_step, &steps, &wrong);
    let shows =
        [(r#""all""#, Show::All), (r#""onlyVisible""#, Show::OnlyVisible), (r#""onlyCapable""#, Show::OnlyCapable)];
    check("treeShow", |config| config.tree_show, &shows, &[r#""All""#, r#""visible""#, "true"]);
    let bools = [("true", true), ("false", false)];
    check("treeInOpensFile", |config| config.tree_in_opens_file, &bools, &["0", "1", r#""true""#]);
    let backgrounds = [
        (r#"["chess-dark", "chess-light", "000000", "FFFFFF"]"#, Config::default().backgrounds),
        (r#"["FF8000"]"#, vec![Color(0xff8000)]),
        (r#"["chess-light"]"#, vec![ChessLight]),
        (r#"["102030", "chess-dark", "102030"]"#, vec![Color(0x102030), ChessDark, Color(0x102030)]),
    ];
    let wrong = [
        r#""chess-dark""#,
        "[0]",
        r##"["#FFFFFF"]"##,
        r#"["FFF"]"#,
        r#"["GGGGGG"]"#,
        r#"["+12345"]"#,
        r#"["FFFFFF", null]"#,
        r#"["chess"]"#,
        r#"["Chess-dark"]"#,
        r#"[""]"#,
    ];
    check("backgrounds", |config| config.backgrounds, &backgrounds, &wrong);
    let themes = [(r#""dark""#, 0), (r#""light""#, 1)];
    check("defaultTheme", |config| config.theme, &themes, &[r#""Dark""#, r#""mine""#, "0"]);
    let units = [(r#""bit""#, BitrateUnit::Bit), (r#""byte""#, BitrateUnit::Byte)];
    check("bitrateUnit", |config| config.bitrate_unit, &units, &[r#""Bit""#, r#""kbit""#, "8"]);
    let kinds = [(r#""xkb""#, BindBy::Xkb), (r#""scancode""#, BindBy::Scancode)];
    check("bindBy", |config| config.bind_by, &kinds, &[r#""layout""#, r#""XKB""#, "1"]);
}

// Given: a file opened with the defaults and with other settings.
// Expected: the volume, the speed, the panel and the steps of seeking are those that the config says, from the start.
#[test]
fn i__player_starts_with_settings_of_config() {
    let start = |list: &str| {
        let mut app = App::open_with("audio_of_90_seconds.opus", Config::parse(&settings(list)).unwrap());
        let has_panel = app.shot().has_drawing((0.0..WIDTH, PANEL..HEIGHT), BACKGROUND);
        let is_as_told = (app.volume(), app.speed(), has_panel);
        app.key("space");
        app.key("l");
        let step = app.position();
        app.key("lshift+l");
        (is_as_told, step, app.position() - step)
    };
    let near = |value: f64, expected: f64| assert_near(value, expected, 1e-6);
    let (told, step, second_step) = start("");
    assert_eq!(told, (100.0, 1.0, false));
    near(step, 5.0);
    near(second_step, 30.0);
    let (told, step, second_step) = start(
        r#"{ "defaultVolume": 250 }, { "defaultSpeed": 25 }, { "activatePanel": "always" }, { "seekStep": 1 },
        { "seekSecondStep": 60000 }"#,
    );
    assert_eq!(told, (250.0, 0.25, true));
    near(step, 0.001);
    near(second_step, 60.0);
    assert_eq!(start(r#"{ "defaultVolume": 0 }"#).0, (0.0, 1.0, false));
}

// Given: the same config without descriptions and with different ones, in all three parts.
// Expected: the configs are the same.
#[test]
fn i__description_changes_nothing() {
    let parse = |description: &str| {
        let theme = Colors::NAMES.map(|name| format!(r#""{name}": "102030""#)).join(", ");
        let text = format!(
            r#"{{ "bind": {{ "list": [{{ "all.quit": "x"{description} }}] }},
            "behaviour": [{{ "activatePanel": "always"{description} }}, {{ "defaultTheme": "mine" }}],
            "themes": [{{ "mine": {{ {theme} }}{description} }}] }}"#
        );
        Config::parse(&text).unwrap()
    };
    let config = parse("");
    assert_eq!((config.panel, config.themes.len()), (Mode::Always, 1));
    for description in [r#", "description": "defaultVolume: 90""#, r#", "description": """#, r#", "description": 5"#] {
        assert_eq!(parse(description), config);
    }
}

// Given: configs with an unknown or repeated setting, a wrong value, a wrong theme or binding, or not in the described
// form.
// Expected: the player does not start and writes the file and what exactly is wrong in it.
#[test]
fn i__wrong_config_stops_start() {
    let list = |bindings: &str| format!(r#"{{ "bind": {{ "list": [{bindings}] }} }}"#);
    let theme = |name: &str, colors: &str| format!(r#"{{ "{name}": {{ {colors} }} }}"#);
    let themes = |themes: &str| format!(r#"{{ "themes": [{themes}] }}"#);
    let seven = ["background", "surface", "raised", "line", "fill", "dim", "text"];
    let seven = seven.map(|name| format!(r#""{name}": "000000""#)).join(", ");
    let whole = format!(r#"{seven}, "accent": "FFFFFF""#);
    let cases = [
        (themes(""), "themes"),
        (themes(&theme("dark", &seven)), "\"accent\""),
        (themes(&theme("dark", &format!(r#"{whole}, "border": "000000""#))), "\"border\""),
        (themes(&theme("dark", &format!(r#"{seven}, "accent": "white""#))), "white"),
        (themes(&theme("dark", &format!(r#"{seven}, "accent": null"#))), "null"),
        (themes(r#"{ "dark": "000000" }"#), "000000"),
        (themes(&format!("{}, {}", theme("dark", &whole), theme("dark", &whole))), "\"dark\""),
        (themes(&theme("mine", &whole)), "\"dark\""),
        (settings(r#"{ "defaultTheme": "mine" }"#), "\"mine\""),
        (settings(r#"{ "defaultTheme": 1 }"#), "defaultTheme"),
        (settings(r#"{ "defaultTheme": "dark" }, { "defaultTheme": "light" }"#), "defaultTheme"),
        (settings(r#"{ "volume": 100 }"#), "volume"),
        (settings(r#"{ "defaultVolume": 10 }, { "defaultVolume": 20 }"#), "defaultVolume"),
        (settings(r#"{ "defaultVolume": 10, "defaultVolume": 20 }"#), "defaultVolume"),
        (settings(r#"{ "defaultVolume": 10, "defaultSpeed": 100 }"#), "defaultSpeed"),
        (settings(r#"{ "defaultVolume": 300 }"#), "300"),
        (settings(r#"{ "description": "nothing" }"#), "description"),
        (settings(r#"{ "backgrounds": ["chess-dark", "chess"] }"#), "\"chess\""),
        (list(r#"{ "all.panelModeToggle": "ctrl+plus" }"#), "plus"),
        (list(r#"{ "all.panelModeToggle": "control+x" }"#), "control"),
        (list(r#"{ "all.panelModeToggle": "Ctrl+x" }"#), "Ctrl"),
        (list(r#"{ "all.panelModeToggle": "x+ctrl" }"#), "x+ctrl"),
        (list(r#"{ "all.panelModeToggle": "ctrl" }"#), "ctrl"),
        (list(r#"{ "all.panelModeToggle": "ctrl+" }"#), "ctrl+"),
        (list(r#"{ "all.panelModeToggle": "" }"#), "\"\""),
        (list(r#"{ "panelModeToggle": "x" }"#), "panelModeToggle"),
        (list(r#"{ "player.treeHide": "x" }"#), "player.treeHide"),
        (list(r#"{ "player.treeHide": null }"#), "player.treeHide"),
        (list(r#"{ "all.quit": "null" }"#), "null"),
        (list(r#"{ "all.quit": "ctrl+null" }"#), "ctrl+null"),
        (list(r#"{ "x": "player.playToggle" }"#), "\"x\""),
        (list(r#"{ "player.playToggle": 1 }"#), "1"),
        (list(r#"{ "player.playToggle": ["x", 1] }"#), "1"),
        (list(r#"{ "player.playToggle": ["x", null] }"#), "null"),
        (list(r#"{ "player.playToggle": ["x", "plus"] }"#), "plus"),
        (list(r#"{ "player.playToggle": "x" }, { "player.playToggle": "y" }"#), "player.playToggle"),
        (list(r#"{ "all.quit": null }, { "all.quit": "y" }"#), "all.quit"),
        (list(r#"{ "player.playToggle": "x" }, { "player.repeatToggle": "x" }"#), "\"x\""),
        (list(r#"{ "tree.in": "ctrl+alt+x" }, { "tree.out": ["y", "alt+ctrl+x"] }"#), "alt+ctrl+x"),
        (r#"{ "bind": { "clear": "yes" } }"#.into(), "yes"),
        (r#"{ "bind": { "keys": [] } }"#.into(), "keys"),
        (r#"{ "defaultVolume": 100 }"#.into(), "defaultVolume"),
        (r#"{ "behaviour": [], "behaviour": [] }"#.into(), "behaviour"),
        (r#"{ "behaviour": { "defaultVolume": 100 } }"#.into(), "line 1"),
        (r#"[{ "defaultVolume": 100 }]"#.into(), "line 1"),
        (r#"{ "behaviour": [{ "defaultVolume": 100 }"#.into(), "line 1"),
        ("".into(), "line 1"),
    ];
    let folder = Folder::new();
    for (config, told) in cases {
        let file = folder.write("config.json", &config);
        let (written, succeeds) = run(&folder, &["play", "a.mp4"]);
        let text = written.strip_prefix(&format!("CONFIG: {}: ", file.display()));
        assert!(text.is_some_and(|text| text.contains(told)) && !succeeds, "{config}: {written:?}");
    }
}

// Given: the default config.
// Expected: every setting with its default and every default binding, each with a description; that of a setting names
// the values it takes. Both themes in full, with descriptions.
#[test]
fn i__default_config_describes_every_setting() {
    let config: Value = serde_json::from_str(DEFAULT).unwrap();
    let described = |item: &Value| {
        let fields = item.as_object().unwrap();
        assert_eq!(fields.len(), 2);
        let (name, value) = fields.iter().find(|(name, _)| *name != "description").unwrap();
        let description = item["description"].as_str().unwrap().to_owned();
        assert!(!description.is_empty());
        (name.clone(), value.clone(), description)
    };
    assert_eq!(config["bind"]["clear"], json!(false));
    // A comma is a key too, here it is `.
    let expected = "player.treeShow tab, player.playToggle space, player.frameForward ., player.frameBackward `, \
        player.previous shift+`, player.next shift+., player.repeatToggle r, player.seekForward l right, \
        player.seekBackward h left, player.seekForwardSecond shift+l shift+right, \
        player.seekBackwardSecond shift+h shift+left, player.speedIncrease shift+k shift+up, \
        player.speedDecrease shift+j shift+down, player.volumeIncrease k up, player.volumeDecrease j down, \
        player.volumeMute m, player.backgroundCycle b, player.pipetteShow c, player.inspectorShow i, \
        player.bitrateToggle g, player.quit q, pipette.pipetteHide c escape, inspector.inspectorHide i escape, \
        tree.treeHide tab escape, tree.previous k up, tree.next j down, tree.in l right, tree.out h left, \
        tree.open space enter, tree.filterShow f, tree.filterReset shift+f, tree.home g, tree.trash d, tree.rename r, \
        filter.filterHide enter escape, rename.apply enter, rename.cancel escape, question.yes y enter, \
        question.no n escape, line.back left, line.forward right, line.backWord ctrl+left, line.forwardWord ctrl+right, \
        line.backBigWord alt+left, line.forwardBigWord alt+right, line.begin ctrl+q, line.end ctrl+e, \
        line.selectBack shift+left, line.selectForward shift+right, line.selectBackWord ctrl+shift+left, \
        line.selectForwardWord ctrl+shift+right, line.selectBackBigWord alt+shift+left, \
        line.selectForwardBigWord alt+shift+right, line.selectBegin ctrl+shift+q, line.selectEnd ctrl+shift+e, \
        line.selectAll ctrl+a, line.deleteBack backspace, line.deleteForward shift+backspace, \
        line.deleteBackWord ctrl+backspace, line.deleteForwardWord ctrl+shift+backspace, \
        line.deleteBackBigWord alt+backspace, line.deleteForwardBigWord alt+shift+backspace, line.copy ctrl+c, \
        line.cut ctrl+x, line.paste ctrl+v, line.undo ctrl+z, line.redo ctrl+shift+z, error.treeShow tab, \
        error.copyReport ctrl+c, all.panelModeToggle p, all.themeCycle t, all.quit null";
    let bindings: Vec<String> = config["bind"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let (action, keys, _) = described(item);
            let keys = match keys {
                Value::Array(keys) => keys.iter().map(|key| key.as_str().unwrap().to_owned()).collect(),
                Value::String(key) => vec![key.replace(',', "`")],
                keys => vec![keys.to_string()],
            };
            format!("{action} {}", keys.join(" "))
        })
        .collect();
    assert_eq!(bindings, expected.split(", ").collect::<Vec<_>>());

    let expected = [
        ("activatePanel", json!("hover"), &["hover", "always"][..]),
        ("defaultVolume", json!(100), &["0", "250"]),
        ("defaultSpeed", json!(100), &["25", "250"]),
        ("secondLaunch", json!("replace"), &["replace", "instance"]),
        ("seekStep", json!(5000), &["milliseconds", "above 0"]),
        ("seekSecondStep", json!(30000), &["milliseconds", "above 0"]),
        ("treeShow", json!("onlyCapable"), &["all", "onlyVisible", "onlyCapable"]),
        ("treeInOpensFile", json!(false), &["true", "false"]),
        (
            "backgrounds",
            json!(["chess-dark", "chess-light", "000000", "FFFFFF"]),
            &["RRGGBB", "chess-dark", "chess-light"],
        ),
        ("defaultTheme", json!("dark"), &["name of a theme"]),
        ("bitrateUnit", json!("bit"), &["bit", "byte"]),
        ("bindBy", json!("xkb"), &["xkb", "scancode"]),
    ];
    let items = config["behaviour"].as_array().unwrap();
    assert_eq!(items.len(), expected.len());
    for (item, (name, value, values)) in items.iter().map(described).zip(expected) {
        assert_eq!((item.0.as_str(), item.1), (name, value));
        assert!(values.iter().all(|value| item.2.contains(value)), "{name} does not say that it takes {values:?}");
    }
    let themes: Vec<_> = config["themes"].as_array().unwrap().iter().map(described).collect();
    assert_eq!(themes.iter().map(|theme| theme.0.as_str()).collect::<Vec<_>>(), ["dark", "light"]);
    assert!(themes.iter().all(|theme| theme.1.as_object().unwrap().len() == Colors::NAMES.len()));
    for color in ["RRGGBB"].iter().chain(&Colors::NAMES) {
        assert!(themes[0].2.contains(color), "{color} is not described");
    }
}
