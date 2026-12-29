use crate::{
    app::*,
    base__terminal::{run, run_at},
    support::*,
};
use pdplay::{
    config::{Config, DEFAULT, places},
    folder::ContentFilter,
    keys::ResolveBy,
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
    time::Duration,
};

/// A config with these settings.
fn settings(list: &str) -> String {
    format!(r#"{{ "behaviour": [{list}] }}"#)
}

fn parse_setting(name: &str, value: &str) -> Result<Config, String> {
    parse(&settings(&format!(r#"{{ "{name}": {value} }}"#)))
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
    let home = |name: &str| (name == "HOME").then(|| media("").into());
    let load = |given: Option<&Path>| Config::load(given, &files[1..], home).unwrap().volume;
    assert_eq!(load(Some(&files[0])), 0.0);
    for (volume, file) in files.iter().enumerate().skip(1) {
        assert_eq!(load(None), volume as f64 / 100.0);
        fs::remove_file(file).unwrap();
    }
    assert_eq!(Config::load(None, &files[1..], home).unwrap(), usual());
}

// Given: `-c` with a path where there is no file, and a good config in the usual place.
// Expected: the player does not start and writes which file is missing.
#[test]
fn i__missing_given_config_stops_start() {
    let folder = Folder::new();
    folder.write("config.json", "{}");
    let (written, succeeds) = run(&folder, &["-c", "missing.json", "-p", "a.mp4"]);
    assert!(written.starts_with("CONFIG: missing.json: The file cannot be read: ") && !succeeds, "{written}");
}

// Given: a config with no setting at all, one with every setting other than its default, and those that lack one of
// them each.
// Expected: the missing setting has the default of the specification, the others are as written.
#[test]
fn i__left_out_setting_has_its_default() {
    let default = Config {
        panel_mode_cycle: vec![Mode::Toggle, Mode::Always, Mode::Hover],
        panel_active_on_startup: true,
        volume: 1.0,
        speed: 1.0,
        second_launch: SecondLaunch::Replace,
        seek_step: 3.0,
        seek_second_step: 10.0,
        tree_content_filter: vec![ContentFilter::All, ContentFilter::OnlyVisible, ContentFilter::OnlyCapable],
        tree_in_open: false,
        background: vec![ChessDark, ChessLight, Color(0), Color(0xffffff)],
        bitrate_unit: BitrateUnit::Bit,
        speed_step: 0.25,
        volume_step: 0.02,
        repeat_rate: 20,
        message_timeout: Duration::from_secs(1),
        osd_timeout: Duration::from_secs(1),
        has_subtitles: true,
        subtitle_scale: vec![1.0, 1.5, 2.0, 0.75],
        subtitle_ground: vec![0x080808bf, 0x000000ff, 0],
        font_mono: "monospace".to_owned(),
        font_sans: "sans-serif".to_owned(),
        goto_path: vec![media("").components().collect()],
        theme: vec![
            Theme {
                name: "dark".to_owned(),
                colors: Colors::new([0x111213, 0x1c1e20, 0x2b2f32, 0x3b3f42, 0x4a5055, 0x7f878c, 0xdfe3e5, 0xe2503c]),
            },
            Theme {
                name: "light".to_owned(),
                colors: Colors::new([0xc6cbce, 0xe6e9ea, 0xd3d8da, 0xb0b7bb, 0x9aa2a7, 0x626a6f, 0x1f2326, 0xd23a26]),
            },
        ],
        resolve_by: ResolveBy::Scancode,
        // They have a test of their own.
        bindings: usual().bindings,
    };
    for empty in ["{}", r#"{ "behaviour": [] }"#, r#"{ "bind": {} }"#, r#"{ "bind": { "list": [] } }"#, DEFAULT] {
        assert_eq!(parse(empty).unwrap(), default, "{empty}");
    }

    let list = [
        r#"{ "panelModeCycle": ["always"] }"#,
        r#"{ "panelActiveOnStartup": false }"#,
        r#"{ "defaultVolume": 40 }"#,
        r#"{ "defaultSpeed": 150 }"#,
        r#"{ "secondLaunch": "instance" }"#,
        r#"{ "seekStep": 1000 }"#,
        r#"{ "seekSecondStep": 2000 }"#,
        r#"{ "treeContentFilter": ["onlyCapable"] }"#,
        r#"{ "treeInOpen": true }"#,
        r#"{ "background": ["chessLight"] }"#,
        r#"{ "bitrateUnit": "byte" }"#,
        r#"{ "speedStep": 50 }"#,
        r#"{ "volumeStep": 10 }"#,
        r#"{ "repeatRate": 100 }"#,
        r#"{ "messageTimeout": 0 }"#,
        r#"{ "osdTimeout": 2500 }"#,
        r#"{ "defaultSubtitle": false }"#,
        r#"{ "subtitleScale": [300] }"#,
        r#"{ "subtitleBackgroundColor": ["10203040"] }"#,
        r#"{ "fontMono": "DejaVu Sans Mono" }"#,
        r#"{ "fontSans": "DejaVu Sans" }"#,
        r#"{ "gotoPath": ["/"] }"#,
    ];
    let without = |left_out: usize| {
        let kept: Vec<&str> = (0..list.len()).filter(|item| *item != left_out).map(|item| list[item]).collect();
        parse(&settings(&kept.join(","))).unwrap()
    };
    let all = || Config {
        panel_mode_cycle: vec![Mode::Always],
        panel_active_on_startup: false,
        volume: 0.4,
        speed: 1.5,
        second_launch: SecondLaunch::Instance,
        seek_step: 1.0,
        seek_second_step: 2.0,
        tree_content_filter: vec![ContentFilter::OnlyCapable],
        tree_in_open: true,
        background: vec![ChessLight],
        bitrate_unit: BitrateUnit::Byte,
        speed_step: 0.5,
        volume_step: 0.1,
        repeat_rate: 100,
        message_timeout: Duration::ZERO,
        osd_timeout: Duration::from_millis(2500),
        has_subtitles: false,
        subtitle_scale: vec![3.0],
        subtitle_ground: vec![0x10203040],
        font_mono: "DejaVu Sans Mono".to_owned(),
        font_sans: "DejaVu Sans".to_owned(),
        goto_path: vec!["/".into()],
        ..default.clone()
    };
    assert_eq!(without(list.len()), all());
    let expected = [
        Config { panel_mode_cycle: default.panel_mode_cycle.clone(), ..all() },
        Config { panel_active_on_startup: default.panel_active_on_startup, ..all() },
        Config { volume: default.volume, ..all() },
        Config { speed: default.speed, ..all() },
        Config { second_launch: default.second_launch, ..all() },
        Config { seek_step: default.seek_step, ..all() },
        Config { seek_second_step: default.seek_second_step, ..all() },
        Config { tree_content_filter: default.tree_content_filter.clone(), ..all() },
        Config { tree_in_open: default.tree_in_open, ..all() },
        Config { background: default.background.clone(), ..all() },
        Config { bitrate_unit: default.bitrate_unit, ..all() },
        Config { speed_step: default.speed_step, ..all() },
        Config { volume_step: default.volume_step, ..all() },
        Config { repeat_rate: default.repeat_rate, ..all() },
        Config { message_timeout: default.message_timeout, ..all() },
        Config { osd_timeout: default.osd_timeout, ..all() },
        Config { has_subtitles: default.has_subtitles, ..all() },
        Config { subtitle_scale: default.subtitle_scale.clone(), ..all() },
        Config { subtitle_ground: default.subtitle_ground.clone(), ..all() },
        Config { font_mono: default.font_mono.clone(), ..all() },
        Config { font_sans: default.font_sans.clone(), ..all() },
        Config { goto_path: default.goto_path.clone(), ..all() },
    ];
    assert_eq!(expected.len(), list.len());
    expected.into_iter().enumerate().for_each(|(left_out, expected)| assert_eq!(without(left_out), expected));

    // What is beside `behaviour` can be left out just the same.
    let xkb = parse(r#"{ "bind": { "resolveBy": "xkb" } }"#).unwrap();
    assert_eq!(xkb, Config { resolve_by: ResolveBy::Xkb, ..default.clone() });
    let theme = Colors::NAMES.map(|name| format!(r#""{name}": "102030""#)).join(", ");
    let mine = parse(&format!(r#"{{ "theme": [{{ "mine": {{ {theme} }} }}] }}"#)).unwrap();
    assert_eq!(mine.theme.len(), 1);
    assert_eq!(mine, Config { theme: mine.theme.clone(), ..default });
}

// Given: each setting with all of its values, or with those at its limits, and with others next to them and of other
// types.
// Expected: the right ones are taken as they are, the wrong ones are refused with the name of the setting.
#[test]
fn i__settings_take_only_their_values() {
    fn check_with<T: PartialEq + std::fmt::Debug>(
        parse: impl Fn(&str) -> Result<Config, String>,
        name: &str,
        read: impl Fn(Config) -> T,
        right: &[(&str, T)],
        wrong: &[&str],
    ) {
        for (value, expected) in right {
            assert_eq!(parse(value).map(&read).as_ref(), Ok(expected), "{name} {value}");
        }
        for value in wrong.iter().chain(&["null", "[]", "{}", r#""""#]) {
            assert!(parse(value).unwrap_err().contains(name), "{name} {value}");
        }
    }
    fn check<T: PartialEq + std::fmt::Debug>(
        name: &str,
        read: impl Fn(Config) -> T,
        right: &[(&str, T)],
        wrong: &[&str],
    ) {
        check_with(|value| parse_setting(name, value), name, read, right, wrong);
    }
    let panels = [
        (r#"["hover"]"#, vec![Mode::Hover]),
        (r#"["always", "hover"]"#, vec![Mode::Always, Mode::Hover]),
        (r#"["hover", "toggle", "always"]"#, vec![Mode::Hover, Mode::Toggle, Mode::Always]),
    ];
    let wrong = [r#""hover""#, r#"["on-hover"]"#, r#"["Always"]"#, r#"["hover", null]"#, "[true]", "true"];
    check("panelModeCycle", |config| config.panel_mode_cycle, &panels, &wrong);
    let volumes = [("0", 0.0), ("30", 0.3), ("100", 1.0), ("250", 2.5)];
    check("defaultVolume", |config| config.volume, &volumes, &["-1", "251", r#""100""#]);
    let steps: Vec<(String, f64)> = (1..=12).map(|step| ((step * 25).to_string(), step as f64 * 0.25)).collect();
    let speeds: Vec<(&str, f64)> = steps.iter().map(|(value, speed)| (value.as_str(), *speed)).collect();
    check("defaultSpeed", |config| config.speed, &speeds, &["0", "325", "110", "1.5", r#""100""#]);
    let launches = [(r#""replace""#, SecondLaunch::Replace), (r#""instance""#, SecondLaunch::Instance)];
    check("secondLaunch", |config| config.second_launch, &launches, &[r#""queue""#, "1"]);
    let steps = [("0", 0.0), ("1", 0.001), ("1500", 1.5), ("60000", 60.0), ("3600000", 3600.0)];
    let wrong = ["-1", "-5000", "3600001", "0.5", "1500.5", r#""5000""#];
    check("seekStep", |config| config.seek_step, &steps, &wrong);
    check("seekSecondStep", |config| config.seek_second_step, &steps, &wrong);
    let filters = [
        (r#"["all"]"#, vec![ContentFilter::All]),
        (r#"["onlyCapable", "onlyVisible"]"#, vec![ContentFilter::OnlyCapable, ContentFilter::OnlyVisible]),
    ];
    let wrong = [r#""all""#, r#"["All"]"#, r#"["all", "visible"]"#, "[true]", "true"];
    check("treeContentFilter", |config| config.tree_content_filter, &filters, &wrong);
    let bools = [("true", true), ("false", false)];
    check("treeInOpen", |config| config.tree_in_open, &bools, &["0", "1", r#""true""#]);
    check("defaultSubtitle", |config| config.has_subtitles, &bools, &["0", "1", r#""true""#]);
    let scales = [("[10]", vec![0.1]), ("[1000, 75, 100]", vec![10.0, 0.75, 1.0])];
    let wrong = ["100", "[9]", "[1001]", "[100, 1.5]", "[-100]", r#"["100"]"#];
    check("subtitleScale", |config| config.subtitle_scale, &scales, &wrong);
    let colors = [(r#"["00000000"]"#, vec![0]), (r#"["ff8000C0", "12345678"]"#, vec![0xff8000c0, 0x12345678])];
    let wrong = [r#""080808BF""#, r##"["#080808BF"]"##, r#"["080808"]"#, r#"["+80808BF"]"#, "[0]", r#"["0808080G"]"#];
    check("subtitleBackgroundColor", |config| config.subtitle_ground, &colors, &wrong);
    check("panelActiveOnStartup", |config| config.panel_active_on_startup, &bools, &["0", "1", r#""true""#]);
    let rates = [("1", 1), ("20", 20), ("100", 100)];
    check("repeatRate", |config| config.repeat_rate, &rates, &["0", "101", "-1", "2.5", r#""20""#]);
    let times = [("0", 0), ("1", 1), ("1000", 1000), ("3600000", 3_600_000)];
    let times = times.map(|(value, time)| (value, Duration::from_millis(time)));
    let wrong = ["-1", "3600001", "0.5", r#""1000""#];
    check("messageTimeout", |config| config.message_timeout, &times, &wrong);
    check("osdTimeout", |config| config.osd_timeout, &times, &wrong);
    let backgrounds = [
        (r#"["chessDark", "chessLight", "000000", "FFFFFF"]"#, usual().background),
        (r#"["FF8000"]"#, vec![Color(0xff8000)]),
        (r#"["chessLight"]"#, vec![ChessLight]),
        (r#"["102030", "chessDark", "102030"]"#, vec![Color(0x102030), ChessDark, Color(0x102030)]),
    ];
    let wrong = [
        r#""chessDark""#,
        "[0]",
        r##"["#FFFFFF"]"##,
        r#"["FFF"]"#,
        r#"["GGGGGG"]"#,
        r#"["+12345"]"#,
        r#"["FFFFFF", null]"#,
        r#"["chess"]"#,
        r#"["ChessDark"]"#,
        r#"["chess-dark"]"#,
        r#"[""]"#,
    ];
    check("background", |config| config.background, &backgrounds, &wrong);
    let units = [(r#""bit""#, BitrateUnit::Bit), (r#""byte""#, BitrateUnit::Byte)];
    check("bitrateUnit", |config| config.bitrate_unit, &units, &[r#""Bit""#, r#""kbit""#, "8"]);
    let steps = [("25", 0.25), ("50", 0.5), ("75", 0.75), ("100", 1.0)];
    check("speedStep", |config| config.speed_step, &steps, &["0", "10", "30", "125", "-25", r#""25""#]);
    let steps = [("1", 0.01), ("2", 0.02), ("33", 0.33), ("100", 1.0)];
    check("volumeStep", |config| config.volume_step, &steps, &["0", "101", "-1", "2.5", r#""2""#]);
    let kinds = [(r#""xkb""#, ResolveBy::Xkb), (r#""scancode""#, ResolveBy::Scancode)];
    let parse_kind = |value: &str| parse(&format!(r#"{{ "bind": {{ "resolveBy": {value} }} }}"#));
    check_with(parse_kind, "resolveBy", |config| config.resolve_by, &kinds, &[r#""layout""#, r#""XKB""#, "1"]);
}

// Given: `gotoPath` with full paths, with one variable and several, in every part of a path; with relative paths,
// folders that are not there, a file, variables that are not set, and what is no list of paths.
// Expected: the folders are those that the paths lead to, in their order. What is wrong is refused, and the message
// tells the path and what is wrong with it.
#[test]
fn i__folders_to_go_to_must_exist() {
    let folder = Folder::with(&["home/films/x/", "home/my music/", "file"]);
    let top = folder.path("").components().collect::<PathBuf>();
    let read = |list: &str| {
        let variable = |name: &str| match name {
            "HOME" => Some(top.join("home").into()),
            "TOP" => Some(top.clone().into()),
            "kind_2" => Some("films".into()),
            "EMPTY" => Some("".into()),
            _ => None,
        };
        Config::parse(&settings(&format!(r#"{{ "gotoPath": {list} }}"#)), variable).map(|config| config.goto_path)
    };
    let full = format!(r#"["{}", "/"]"#, top.join("home/my music").display());
    for (list, expected) in [
        (r#"["$HOME"]"#, &["home"][..]),
        (r#"["$HOME/films", "$TOP", "$HOME"]"#, &["home/films", "", "home"]),
        (r#"["$HOME/$kind_2/x", "$TOP/home/my music/"]"#, &["home/films/x", "home/my music"]),
        (r#"["$HOME$EMPTY/films/../my music"]"#, &["home/my music"]),
        (&full, &["home/my music", "/"]),
    ] {
        let expected: Vec<PathBuf> = expected.iter().map(|path| top.join(path).components().collect()).collect();
        assert_eq!(read(list), Ok(expected), "{list}");
    }
    for (list, told) in [
        (r#"["$HOME", "$MUSIC/x"]"#, &["$MUSIC/x", "\"MUSIC\""][..]),
        (r#"["$HOMES"]"#, &["\"HOMES\""]),
        (r#"["${HOME}"]"#, &["${HOME}", "variable"]),
        (r#"["$HOME/none"]"#, &["$HOME/none", "home/none"]),
        (r#"["$TOP/file"]"#, &["$TOP/file", "no folder"]),
        (r#"["$HOME", "home"]"#, &["\"home\"", "full path"]),
        (r#"["~"]"#, &["\"~\"", "full path"]),
        (r#"["$EMPTY"]"#, &["$EMPTY", "full path"]),
        (r#"[""]"#, &["full path"]),
        (r#"["$HOME", 1]"#, &["1"]),
        (r#""$HOME""#, &["$HOME"]),
        ("[]", &["[]"]),
        ("null", &["null"]),
    ] {
        let error = read(list).unwrap_err();
        assert!(error.contains("gotoPath") && told.iter().all(|told| error.contains(told)), "{list}: {error}");
    }
}

// Given: fonts that are there, in other letters too, the names that every system has, and
// fonts that are not there, also with signs that mean something to the system.
// Expected: those that are there are taken, the others are refused with the setting and the name.
#[test]
fn i__font_must_be_there() {
    for setting in ["fontMono", "fontSans"] {
        let read = |name: &str| parse(&settings(&format!(r#"{{ "{setting}": {} }}"#, json!(name))));
        for name in ["monospace", "sans-serif", "DejaVu Sans", "dejavu sans mono"] {
            let config = read(name).unwrap();
            assert_eq!(if setting == "fontMono" { config.font_mono } else { config.font_sans }, name);
        }
        for name in [
            "No Such Font",
            "DejaVu Sans:bold",
            "DejaVu Sans-12",
            "DejaVu Sans,Arial",
            "DejaVu Sans Condensed",
            "DejaVu",
            "-v",
            " ",
            "é",
        ] {
            let error = read(name).unwrap_err();
            assert!(error.contains(setting) && error.contains(name), "{name}: {error}");
        }
        for wrong in ["1", r#"["DejaVu Sans"]"#, "null"] {
            assert!(parse(&settings(&format!(r#"{{ "{setting}": {wrong} }}"#))).unwrap_err().contains(setting));
        }
    }
}

// Given: no config; the variable HOME that is not set, empty, not a full path, or leads to no folder. Then a config with
// another folder to go to, and no home folder.
// Expected: the player does not start and writes that `gotoPath` is wrong. With the config it does not need the home
// folder.
#[test]
fn i__default_folder_must_exist() {
    let folder = Folder::new();
    for home in [None, Some(""), Some("home"), Some("/no/such/home")] {
        let (written, succeeds) = run_at(&folder, home, &["-p", "a.mp4"]);
        assert!(written.starts_with("CONFIG: default config: \"gotoPath\" ") && !succeeds, "{home:?}: {written}");
    }
    folder.write("config.json", settings(r#"{ "gotoPath": ["/"] }"#));
    let (written, _) = run_at(&folder, None, &["-p", "a.mp4"]);
    assert!(written.starts_with("WINDOW: "), "{written}");
}

// Given: a file opened with the defaults and with other settings.
// Expected: the volume, the speed, the panel and the steps of seeking are those that the config says, from the start.
#[test]
fn i__player_starts_with_settings_of_config() {
    let start = |list: &str| {
        let mut app = App::open_with("audio_of_90_seconds.opus", parse(&settings(list)).unwrap());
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
    assert_eq!(told, (100.0, 1.0, true));
    near(step, 3.0);
    near(second_step, 10.0);
    let (told, step, second_step) = start(
        r#"{ "defaultVolume": 250 }, { "defaultSpeed": 300 }, { "panelModeCycle": ["always"] }, { "seekStep": 1 },
        { "seekSecondStep": 60000 }"#,
    );
    assert_eq!(told, (250.0, 3.0, true));
    near(step, 0.001);
    near(second_step, 60.0);
    assert_eq!(start(r#"{ "defaultVolume": 0 }, { "panelActiveOnStartup": false }"#).0, (0.0, 1.0, false));
}

// Given: the same config without descriptions and with different ones, in all three parts.
// Expected: the configs are the same.
#[test]
fn i__description_changes_nothing() {
    let described = |description: &str| {
        let theme = Colors::NAMES.map(|name| format!(r#""{name}": "102030""#)).join(", ");
        let text = format!(
            r#"{{ "bind": {{ "list": [{{ "all.quit": "x"{description} }}], "resolveBy": "xkb"{description} }},
            "behaviour": [{{ "panelModeCycle": ["always"]{description} }}],
            "theme": [{{ "mine": {{ {theme} }}{description} }}] }}"#
        );
        parse(&text).unwrap()
    };
    let config = described("");
    assert_eq!((config.panel_mode_cycle.len(), config.theme.len()), (1, 1));
    for description in [r#", "description": "defaultVolume: 90""#, r#", "description": """#, r#", "description": 5"#] {
        assert_eq!(described(description), config);
    }
}

// Given: configs with an unknown or repeated setting, a wrong value, a wrong theme or binding, or not in the described
// form.
// Expected: the player does not start and writes the file and what exactly is wrong in it.
#[test]
fn i__wrong_config_stops_start() {
    let list = |bindings: &str| format!(r#"{{ "bind": {{ "list": [{bindings}] }} }}"#);
    let theme = |name: &str, colors: &str| format!(r#"{{ "{name}": {{ {colors} }} }}"#);
    let themes = |themes: &str| format!(r#"{{ "theme": [{themes}] }}"#);
    let seven = ["background", "surface", "raised", "line", "fill", "dim", "text"];
    let seven = seven.map(|name| format!(r#""{name}": "000000""#)).join(", ");
    let whole = format!(r#"{seven}, "accent": "FFFFFF""#);
    let cases = [
        (themes(""), "\"theme\""),
        (themes(&theme("dark", &seven)), "\"accent\""),
        (themes(&theme("dark", &format!(r#"{whole}, "border": "000000""#))), "\"border\""),
        (themes(&theme("dark", &format!(r#"{seven}, "accent": "white""#))), "white"),
        (themes(&theme("dark", &format!(r#"{seven}, "accent": null"#))), "null"),
        (themes(r#"{ "dark": "000000" }"#), "000000"),
        (themes(&format!("{}, {}", theme("dark", &whole), theme("dark", &whole))), "\"dark\""),
        // The names of before.
        (settings(r#"{ "activatePanel": "always" }"#), "activatePanel"),
        (settings(r#"{ "treeShow": "all" }"#), "treeShow"),
        (settings(r#"{ "treeInOpensFile": true }"#), "treeInOpensFile"),
        (settings(r#"{ "backgrounds": ["000000"] }"#), "backgrounds"),
        (settings(r#"{ "defaultTheme": "dark" }"#), "defaultTheme"),
        (settings(r#"{ "bindBy": "xkb" }"#), "bindBy"),
        (settings(r#"{ "resolveBy": "xkb" }"#), "resolveBy"),
        (themes(&theme("dark", &whole)).replace("theme", "themes"), "themes"),
        (list(r#"{ "all.panelModeToggle": "x" }"#), "all.panelModeToggle"),
        (list(r#"{ "player.volumeMute": "x" }"#), "player.volumeMute"),
        (list(r#"{ "player.bitrateToggle": "x" }"#), "player.bitrateToggle"),
        (list(r#"{ "tree.home": "x" }"#), "tree.home"),
        (list(r#"{ "line.selectBegin": "x" }"#), "line.selectBegin"),
        (list(r#"{ "line.selectEnd": "x" }"#), "line.selectEnd"),
        (settings(r#"{ "gotoPath": ["/no/such/folder"] }"#), "/no/such/folder"),
        (settings(r#"{ "gotoPath": ["$NO_SUCH/folder"] }"#), "NO_SUCH"),
        (settings(r#"{ "fontMono": "No Such Font" }"#), "No Such Font"),
        (settings(r#"{ "fontSans": "" }"#), "fontSans"),
        (settings(r#"{ "panelModeCycle": [] }"#), "panelModeCycle"),
        (r#"{ "bind": { "resolveBy": "layout" } }"#.into(), "layout"),
        (r#"{ "bind": { "resolveBy": null } }"#.into(), "resolveBy"),
        (r#"{ "bind": { "resolveBy": "xkb", "resolveBy": "xkb" } }"#.into(), "resolveBy"),
        (settings(r#"{ "volume": 100 }"#), "volume"),
        (settings(r#"{ "defaultVolume": 10 }, { "defaultVolume": 20 }"#), "defaultVolume"),
        (settings(r#"{ "defaultVolume": 10, "defaultVolume": 20 }"#), "defaultVolume"),
        (settings(r#"{ "defaultVolume": 10, "defaultSpeed": 100 }"#), "defaultSpeed"),
        (settings(r#"{ "defaultVolume": 300 }"#), "300"),
        (settings(r#"{ "description": "nothing" }"#), "description"),
        (settings(r#"{ "background": ["chessDark", "chess"] }"#), "\"chess\""),
        (list(r#"{ "all.panelModeCycle": "ctrl+plus" }"#), "plus"),
        (list(r#"{ "all.panelModeCycle": "control+x" }"#), "control"),
        (list(r#"{ "all.panelModeCycle": "Ctrl+x" }"#), "Ctrl"),
        (list(r#"{ "all.panelModeCycle": "x+ctrl" }"#), "x+ctrl"),
        (list(r#"{ "all.panelModeCycle": "ctrl" }"#), "ctrl"),
        (list(r#"{ "all.panelModeCycle": "ctrl+" }"#), "ctrl+"),
        (list(r#"{ "all.panelModeCycle": "" }"#), "\"\""),
        (list(r#"{ "panelModeCycle": "x" }"#), "panelModeCycle"),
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
        let (written, succeeds) = run(&folder, &["-p", "a.mp4"]);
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
    let bind = config["bind"].as_object().unwrap();
    assert_eq!(bind.len(), 4);
    assert_eq!((&bind["clear"], &bind["resolveBy"]), (&json!(false), &json!("scancode")));
    let description = bind["description"].as_str().unwrap();
    assert!(["resolveBy", "\"scancode\"", "\"xkb\""].iter().all(|text| description.contains(text)));
    // A comma is a key too, here it is `.
    let expected = "player.treeShow tab, player.playToggle space, player.frameForward ., player.frameBackward `, \
        player.previous shift+`, player.next shift+., player.repeatToggle r, player.seekForward l right, \
        player.seekBackward h left, player.seekForwardSecond shift+l shift+right, \
        player.seekBackwardSecond shift+h shift+left, player.speedIncrease shift+k shift+up, \
        player.speedDecrease shift+j shift+down, player.volumeIncrease k up, player.volumeDecrease j down, \
        player.volumeReset ctrl+m, player.backgroundCycle b, player.pixelateToggle x, player.pipetteShow c, player.inspectorShow i, \
        player.bitrateGraphToggle g, player.panelToggle p, player.subtitleToggle s, player.subtitleScaleCycle shift+s, \
        player.subtitleBackgroundColorCycle ctrl+s, player.subtitlePlaceReset alt+s, player.quit q, \
        pipette.left h left, pipette.down j down, pipette.up k up, pipette.right l right, pipette.copy enter, pipette.playToggle space, \
        pipette.pipetteHide c escape, inspector.inspectorHide i escape, \
        tree.treeHide tab escape, tree.previous k up, tree.next j down, tree.in l right, tree.out h left, \
        tree.open space enter, tree.filterShow f, tree.filterReset ctrl+f, tree.contentFilterCycle shift+f, tree.goTo g, tree.trash d, tree.rename r, \
        filter.filterHide enter escape, rename.apply enter, rename.cancel escape, question.yes y enter, \
        question.no n escape, line.back left, line.forward right, line.backWord ctrl+left, line.forwardWord ctrl+right, \
        line.backBigWord alt+left, line.forwardBigWord alt+right, line.begin ctrl+q, line.end ctrl+e, \
        line.selectBack shift+left, line.selectForward shift+right, line.selectBackWord ctrl+shift+left, \
        line.selectForwardWord ctrl+shift+right, line.selectBackBigWord alt+shift+left, \
        line.selectForwardBigWord alt+shift+right, \
        line.selectAll ctrl+a, line.deleteBack backspace, line.deleteForward shift+backspace, \
        line.deleteBackWord ctrl+backspace, line.deleteForwardWord ctrl+shift+backspace, \
        line.deleteBackBigWord alt+backspace, line.deleteForwardBigWord alt+shift+backspace, line.copy ctrl+c, \
        line.cut ctrl+x, line.paste ctrl+v, line.undo ctrl+z, line.redo ctrl+shift+z, error.treeShow tab, \
        error.copyReport ctrl+c, all.volumeMute m, all.panelModeCycle shift+p, all.themeCycle t, all.quit ctrl+q";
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
        ("panelModeCycle", json!(["toggle", "always", "hover"]), &["a list", "hover", "always", "toggle"][..]),
        ("panelActiveOnStartup", json!(true), &["true", "false"]),
        ("defaultVolume", json!(100), &["0", "250"]),
        ("defaultSpeed", json!(100), &["25", "300"]),
        ("secondLaunch", json!("replace"), &["replace", "instance"]),
        ("seekStep", json!(3000), &["milliseconds", "from 0 to 3600000"]),
        ("seekSecondStep", json!(10000), &["milliseconds", "from 0 to 3600000"]),
        (
            "treeContentFilter",
            json!(["all", "onlyVisible", "onlyCapable"]),
            &["a list", "all", "onlyVisible", "onlyCapable"],
        ),
        ("treeInOpen", json!(false), &["true", "false"]),
        (
            "background",
            json!(["chessDark", "chessLight", "000000", "FFFFFF"]),
            &["a list", "RRGGBB", "chessDark", "chessLight"],
        ),
        ("bitrateUnit", json!("bit"), &["bit", "byte"]),
        ("speedStep", json!(25), &["25, 50, 75, 100"]),
        ("volumeStep", json!(2), &["from 1 to 100"]),
        ("repeatRate", json!(20), &["from 1 to 100"]),
        ("messageTimeout", json!(1000), &["milliseconds", "from 0 to 3600000"]),
        ("osdTimeout", json!(1000), &["milliseconds", "from 0 to 3600000"]),
        ("defaultSubtitle", json!(true), &["true", "false"]),
        ("subtitleScale", json!([100, 150, 200, 75]), &["a list", "percent", "from 10 to 1000"]),
        ("subtitleBackgroundColor", json!(["080808BF", "000000FF", "00000000"]), &["a list", "RRGGBBAA"]),
        ("fontMono", json!("monospace"), &["the name of a font", "monospace"]),
        ("fontSans", json!("sans-serif"), &["the name of a font", "sans-serif"]),
        ("gotoPath", json!(["$HOME"]), &["a list", "full paths", "$NAME"]),
    ];
    let items = config["behaviour"].as_array().unwrap();
    assert_eq!(items.len(), expected.len());
    for (item, (name, value, values)) in items.iter().map(described).zip(expected) {
        assert_eq!((item.0.as_str(), item.1), (name, value));
        assert!(values.iter().all(|value| item.2.contains(value)), "{name} does not say that it takes {values:?}");
    }
    let themes: Vec<_> = config["theme"].as_array().unwrap().iter().map(described).collect();
    assert_eq!(themes.iter().map(|theme| theme.0.as_str()).collect::<Vec<_>>(), ["dark", "light"]);
    assert!(themes.iter().all(|theme| theme.1.as_object().unwrap().len() == Colors::NAMES.len()));
    for color in ["RRGGBB"].iter().chain(&Colors::NAMES) {
        assert!(themes[0].2.contains(color), "{color} is not described");
    }
}
