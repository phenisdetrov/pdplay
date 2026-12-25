use crate::{
    app::{App, PANEL, Rect, Setup, always, bare, parse, usual},
    support::*,
};
use pdplay::{
    config::Config,
    folder::ContentFilter,
    launch::Launch,
    theme::{Colors, Theme},
};

const FIRST: [u32; 8] = [0xf01428, 0x28dc3c, 0x3c28f0, 0xe6c80a, 0xd21ee6, 0x14d2dc, 0xfa8c14, 0x8cf0a0];
/// Places in the list above.
const BACKGROUND: usize = 0;
const SURFACE: usize = 1;
const RAISED: usize = 2;
const LINE: usize = 3;
const FILL: usize = 4;
const DIM: usize = 5;
const TEXT: usize = 6;
const ACCENT: usize = 7;

/// The middle of this button of the panel.
const REPEAT: (f32, f32) = (140.0, PANEL + 32.0);

/// The rule leaves only this one as it is. No color of the default themes is near.
const FIXED: u8 = 200;
/// How far a pixel on an edge may be from the rule: how an edge is smoothed depends a little on its color.
const SMOOTHING: u8 = 16;

fn rule(color: u8) -> u8 {
    FIXED / 2 + color / 2
}

fn bytes(color: u32) -> [u8; 3] {
    let [_, bytes @ ..] = color.to_be_bytes();
    bytes
}

fn themes() -> Vec<Theme> {
    let second = FIRST.map(|color| u32::from_be_bytes(color.to_be_bytes().map(rule)) & 0xffffff);
    [FIRST, second].map(|colors| Theme { name: String::new(), colors: Colors::new(colors) }).into()
}

/// The file, what to do in the window, and the numbers of the colors that are at some points then.
type Screen<'a> = (&'a str, &'a (dyn Fn(&mut App) + Sync), &'a [((f32, f32), usize)]);

/// The box that floats over the picture in the screen with this number.
fn box_of(number: usize) -> Option<Rect> {
    Some(match number {
        5 => (795.0..846.0, 632.0..660.0),
        9..=12 => (240.0..1040.0, 116.0..604.0),
        // As high as two names and five rows.
        13 => (860.0..1260.0, 20.0..196.0),
        14 => (860.0..1260.0, 20.0..648.0),
        15 => (720.0..890.0, 320.0..526.0),
        _ => return None,
    })
}

// Given: every screen drawn with two themes. Each color of the second is made of that of the first by one rule, which
// keeps to mixtures of colors too: edges, faded parts and transparent ones.
// Expected: every pixel follows the rule, so that none has a color of its own. Only the picture and its pixels in the
// pipette do not count, and around a box everything may be darker, the red, the green and the blue of a pixel alike. At
// one point of each part it is the color the theme has for it.
#[test]
fn i__every_part_has_color_of_theme() {
    let folder = Folder::with(&["all/folder/", "all/many/"]);
    // It looks the same in both themes, so it is of the one color that the rule leaves.
    image::RgbImage::from_pixel(300, 600, image::Rgb([FIXED; 3])).save(folder.path("all/a.png")).unwrap();
    folder.copy("audio.flac", "all/b.flac");
    folder.copy("numbered_frames_without_duration.mkv", "all/folder/endless.mkv");
    folder.write("all/broken.mp4", "");
    folder.copy("audio.flac", "all/many/20.flac");
    // With this name and these covers, which are none and are not shown, the inspector is higher than its place.
    let long = format!("{}.mp3", "long".repeat(60));
    folder.write(&format!("all/{long}"), sound_with_covers(&[(0, &b"none"[..]); 4]));
    (0..40).for_each(|number| folder.copy("image.png", &format!("all/many/{number}.png")));
    let inspect = |app: &mut App| {
        app.key("i");
        app.wait_until(|app| {
            app.read(|player, cx| player.inspector().is_some_and(|shown| !shown.read(cx).groups.is_empty()))
        });
    };

    let screens: [Screen; 16] = [
        (
            "",
            &|_| {},
            &[
                ((2.0, 2.0), SURFACE),
                ((270.0, 180.0), SURFACE),
                ((300.0, 348.5), LINE),
                ((290.0, 380.0), BACKGROUND),
                ((700.0, 250.0), BACKGROUND),
            ],
        ),
        (
            "broken.mp4",
            &|_| {},
            &[
                ((2.0, 2.0), SURFACE),
                ((290.0, 180.0), SURFACE),
                ((320.0, 348.5), LINE),
                ((553.5, 236.0), TEXT),
                ((664.0, 220.0), TEXT),
            ],
        ),
        ("broken.mp4", &|app| app.key("lctrl+c"), &[]),
        (
            "b.flac",
            &|app| {
                app.wait(0.5);
                app.key("space");
            },
            &[
                ((640.0, 300.0), BACKGROUND),
                ((640.0, 700.0), SURFACE),
                ((640.0, 668.5), LINE),
                ((2.0, 671.0), FILL),
                ((1278.0, 671.0), BACKGROUND),
                ((3.0, 690.0), FILL),
                ((20.0, 700.0), TEXT),
                ((40.5, 700.0), LINE),
                ((60.0, 700.0), TEXT),
                ((139.0, 695.25), DIM),
                ((890.0, 700.0), FILL),
                ((990.0, 700.0), BACKGROUND),
            ],
        ),
        ("b.flac", &|app| app.keys("space r m"), &[]),
        // The time at the cursor.
        (
            "b.flac",
            &|app| {
                app.key("space");
                app.move_to((820.0, PANEL + 6.0));
            },
            &[((798.0, 640.0), SURFACE), ((820.5, 664.0), TEXT)],
        ),
        // The strip of the bitrate, with half a second played.
        (
            "b.flac",
            &|app| {
                app.key("g");
                app.wait(0.5);
                app.key("space");
                app.wait(0.3);
            },
            &[((2.0, 72.0), BACKGROUND), ((2.0, 2.0), BACKGROUND), ((2.0, 139.5), LINE), ((1267.5, 72.0), ACCENT)],
        ),
        (
            "folder/endless.mkv",
            &|app| {
                app.key("space");
                app.move_to(REPEAT);
            },
            &[((60.0, 700.0), LINE), ((100.0, 700.0), LINE), ((123.0, 690.0), RAISED)],
        ),
        (
            "a.png",
            &|_| {},
            &[((100.0, 300.0), BACKGROUND), ((100.0, 675.0), BACKGROUND), ((20.0, 700.0), LINE), ((60.0, 700.0), TEXT)],
        ),
        (
            "b.flac",
            &|app| {
                app.keys("space tab");
                app.move_to((700.0, 184.0));
            },
            &[
                ((240.0, 300.0), FILL),
                ((250.0, 130.0), BACKGROUND),
                ((500.0, 152.0), RAISED),
                ((512.5, 300.0), LINE),
                ((1010.0, 184.0), RAISED),
                ((546.0, 216.0), FILL),
                ((514.0, 248.0), ACCENT),
                // The selected item: its name lies on `text` and is of the color `background`.
                ((1010.0, 248.0), TEXT),
                ((1010.0, 450.0), SURFACE),
                ((1010.0, 590.0), BACKGROUND),
            ],
        ),
        ("b.flac", &|app| app.keys("space tab f"), &[]),
        ("b.flac", &|app| app.keys("space tab f b"), &[]),
        ("many/20.flac", &|app| app.keys("space tab"), &[((282.0, 152.0), FILL)]),
        ("a.png", &inspect, &[((870.0, 100.0), SURFACE), ((1000.0, 25.0), RAISED), ((1000.0, 47.25), LINE)]),
        (
            &long,
            &|app| {
                app.key("space");
                inspect(app);
                app.move_to((1000.0, 300.0));
                app.scroll_down(40.0);
            },
            &[((870.0, 100.0), SURFACE)],
        ),
        (
            "a.png",
            &|app| {
                app.key("c");
                app.move_to((700.0, 300.0));
            },
            &[((725.0, 420.0), SURFACE), ((800.0, 489.5), LINE)],
        ),
    ];
    let shot = |(name, act, _): &Screen, theme: usize| {
        let (mut themes, filter) = (themes(), vec![ContentFilter::All]);
        themes.rotate_left(theme);
        let config = Config { theme: themes, tree_content_filter: filter, ..always() };
        let path = (!name.is_empty()).then(|| name.into());
        let mut app = Setup::new(Launch { wd: folder.path("all"), path, subtitles: Vec::new() }).config(config).start();
        // Until the files around the open one are found.
        app.wait_for_changes();
        act(&mut app);
        app.wait_for_changes();
        app.shot()
    };
    let mut seen = [0; 8];
    for (number, screen) in screens.iter().enumerate() {
        let (first, second) = std::thread::scope(|scope| {
            let second = scope.spawn(|| shot(screen, 1));
            (shot(screen, 0), second.join().unwrap())
        });
        for (x, y) in (0..720).flat_map(|y| (0..1280).map(move |x| (x as f32 + 0.25, y as f32 + 0.25))) {
            let is_pixel = number == 15 && (728.0..882.0).contains(&x) && (328.0..482.0).contains(&y);
            if is_pixel || screen.0.contains("endless") && y < PANEL {
                continue;
            }
            let (first, second) = (first.at((x, y)), second.at((x, y)));
            // A shadow leaves this share of what is under it. It is all that is left of the part that the rule adds.
            let has_shadow = box_of(number).is_some_and(|(xs, ys)| {
                // It is seen in the round corners too.
                !(xs.start + 3.0..xs.end - 3.0).contains(&x) || !(ys.start + 3.0..ys.end - 3.0).contains(&y)
            });
            let added: i32 =
                first.iter().zip(second).map(|(first, second)| i32::from(second) - i32::from(first / 2)).sum();
            let added = if has_shadow { (added / 3).min(rule(0).into()) } else { rule(0).into() };
            let is_right = first
                .iter()
                .zip(second)
                .all(|(first, second)| (added + i32::from(first / 2)).abs_diff(second.into()) <= u32::from(SMOOTHING));
            assert!(is_right, "screen {number}: at {x} {y} {first:x?} became {second:x?}");
            if let Some(color) = FIRST.iter().position(|color| first == bytes(*color)) {
                seen[color] += 1;
            }
        }
        for (at, color) in screen.2 {
            assert_eq!(first.at(*at), bytes(FIRST[*color]), "screen {number}: at {at:?}");
        }
    }
    assert!(seen.iter().all(|count| *count > 100), "{seen:?}");
}

/// A config with themes of these names and colors of the window.
fn config_with(themes: &[(&str, &str)]) -> Config {
    let theme = |(name, window): &(&str, &str)| {
        let colors = Colors::NAMES.map(|color| {
            let value = if ["background", "surface"].contains(&color) { window } else { "7F0000" };
            format!(r#""{color}": "{value}""#)
        });
        format!(r#"{{ "{name}": {{ {} }} }}"#, colors.join(", "))
    };
    let list: Vec<String> = themes.iter().map(theme).collect();
    parse(&format!(r#"{{ "theme": [{}] }}"#, list.join(", "))).unwrap()
}

// Given: the default themes and a list of three others, one of which has the name of a default one; `all.themeCycle` over a file, on the error screen and in the file tree, and `t`
// while the filter is typed.
// Expected: the window starts with the first theme and goes through the list in its order, after the last one to the
// first. Nothing is left of the default ones when there are others. While keys type, the theme stays.
#[test]
fn i__theme_cycle_goes_through_themes() {
    let mine = [("a", "102030"), ("dark", "405060"), ("b", "708090")];
    // Those of the window around a file and of the error screen.
    let (dark, light) = ([0x111213, 0x1c1e20], [0xc6cbce, 0xe6e9ea]);
    let colors = [0x102030, 0x405060, 0x708090].map(|color| [color; 2]);
    for (config, colors) in
        [(usual(), &[dark, light][..]), (config_with(&mine), &colors), (config_with(&mine[1..]), &colors[1..])]
    {
        for (file, before) in [("audio.flac", ""), ("audio.flac", "tab"), ("missing.mp4", ""), ("missing.mp4", "tab")] {
            let mut app = App::open_with(file, bare(config.clone()));
            let of_window = usize::from(file == "missing.mp4");
            before.split_whitespace().for_each(|key| app.key(key));
            for color in colors.iter().chain(colors).chain(&colors[..1]) {
                assert_eq!(app.shot().at((2.0, 2.0)), bytes(color[of_window]), "{file} {before}");
                app.key("t");
            }
            if !before.is_empty() {
                app.keys("f t");
                assert_eq!(app.shot().at((2.0, 2.0)), bytes(colors[1][of_window]), "{file}");
            }
        }
    }
}

// Given: a paused video with a subtitle and the panel, and the screen without a file, with the usual fonts and with
// another one in the place of each.
// Expected: `fontMono` changes the panel and the log and nothing else, `fontSans` the subtitle and the drop field.
#[test]
fn i__texts_have_fonts_of_config() {
    let folder = Folder::new();
    folder.write("a.srt", "1\n0:0:0,0 --> 0:1:0,0\nSome text");
    let shots = |fonts: &str| {
        let config = parse(&format!(r#"{{ "behaviour": [{fonts}] }}"#)).unwrap();
        let paths = [Some(media("subtitles/only_ass.mkv")), None];
        paths.map(|path| {
            let subtitles = path.iter().map(|_| "a.srt".into()).collect();
            let launch = Launch { wd: folder.path(""), path, subtitles };
            let mut app =
                Setup::new(launch).config(Config { message_timeout: Default::default(), ..config.clone() }).start();
            app.key("space");
            app.wait(2.0);
            app.shot()
        })
    };
    let before = shots("");
    let (panel, above) = ((0.0..1280.0, PANEL..720.0), (0.0..1280.0, 0.0..PANEL));
    let (log, drop) = ((280.0..640.0, 340.0..530.0), (660.0..1000.0, 200.0..530.0));
    for (font, is_mono) in [(r#"{ "fontMono": "DejaVu Serif" }"#, true), (r#"{ "fontSans": "DejaVu Serif" }"#, false)] {
        let after = shots(font);
        for (index, part, of_mono) in [(0, &panel, true), (0, &above, false), (1, &log, true), (1, &drop, false)] {
            assert_eq!(after[index].is_same(&before[index], part.clone()), is_mono != of_mono, "{font} {part:?}");
        }
    }
}
