//! stdd/specification/interface__subtitles.md

use crate::{app::*, support::*};
use gpui::MouseButton::{Left, Middle};
use pdplay::{config::Config, launch::Launch};
use std::path::PathBuf;

/// Two minutes of one gray that fill the window, with an entry of half a second at every other second.
const TRACK: &str = "subtitles/default_is_second.mkv";
/// The same without a track that is shown.
const GRAY: &str = "subtitles/only_ass.mkv";
const HIDDEN: &str = r#"{ "defaultSubtitle": false }"#;
/// At the usual scale in a window of the usual size.
const LINE: f32 = 42.0;
const BOTTOM: f32 = HEIGHT * 0.97;

/// `from-to text`, one entry after another.
fn srt(entries: &[&str]) -> String {
    let time = |text: &str| {
        let time: f64 = text.parse().unwrap();
        format!("00:00:{:02},{:03}", time as u32, (time.fract() * 1000.0).round() as u32)
    };
    let entry = |entry: &&str| {
        let (times, text) = entry.split_once(' ').unwrap();
        let (from, to) = times.split_once('-').unwrap();
        format!("1\n{} --> {}\n{text}\n\n", time(from), time(to))
    };
    entries.iter().map(entry).collect()
}

/// The paused gray video with these files of entries.
fn with(files: &[&[&str]], config: Config) -> App {
    with_at(files, config, (WIDTH, HEIGHT))
}

fn with_at(files: &[&[&str]], config: Config, (width, height): (f32, f32)) -> App {
    let folder = Folder::new();
    let mut paths: Vec<PathBuf> = Vec::new();
    for (number, entries) in files.iter().enumerate() {
        folder.write(&format!("{number}.srt"), srt(entries));
        paths.push(format!("{number}.srt").into());
    }
    let launch = Launch { wd: folder.path(""), path: Some(media(GRAY)), subtitles: paths };
    let mut app = Setup::new(launch).config(bare(config)).size(width, height).start();
    app.key("space");
    app
}

/// Left, top, right and bottom of what is on the screen of each file.
fn areas(app: &mut App) -> Vec<Option<[f32; 4]>> {
    app.draw();
    app.read(|player, _| {
        let areas = player.subtitles().areas().into_iter();
        areas
            .map(|area| area.map(|area| [area.left(), area.top(), area.right(), area.bottom()].map(f32::from)))
            .collect()
    })
}

#[track_caller]
fn area(app: &mut App) -> [f32; 4] {
    areas(app)[0].expect("nothing is shown")
}

fn has_any(app: &mut App) -> bool {
    areas(app).iter().any(Option::is_some)
}

#[track_caller]
fn assert_area(area: [f32; 4], expected: [f32; 4]) {
    assert!(area.iter().zip(expected).all(|(edge, expected)| (edge - expected).abs() <= 1.0), "{area:?} {expected:?}");
}

fn middle([left, top, right, bottom]: [f32; 4]) -> (f32, f32) {
    ((left + right) / 2.0, (top + bottom) / 2.0)
}

/// Pulls what is there from one place to another.
fn pull(app: &mut App, from: (f32, f32), to: (f32, f32)) {
    app.move_to(from);
    app.press(Left);
    app.move_to(to);
    app.release(Left);
}

// ---- when they are there

// Given: the track of a video while it plays and at places that are sought, also backward and at once at the end;
// entries at the same time in a file.
// Expected: an entry is there from its first moment up to its last, without anything else that changes. Two at the same
// time take twice the height.
#[test]
fn i__entries_are_shown_in_their_time() {
    let mut app = App::open_with(TRACK, bare(usual()));
    app.wait_until(has_any);
    // At 0.7, 2.2, 2.9 and 4.2.
    for (seconds, expected) in [(0.7, false), (1.5, true), (0.7, false), (1.3, true)] {
        app.wait(seconds);
        assert_eq!(app.shot().brightest((0.0..WIDTH, 0.0..HEIGHT)) > 200, expected, "{}", app.position());
    }
    app.key("space");
    for (position, expected) in [(119.0, false), (118.4, true), (0.6, false), (60.0, true), (60.5, false), (2.45, true)]
    {
        app.seek(position);
        app.settle();
        app.wait_until(|app| has_any(app) == expected);
        app.wait_for_changes();
        assert_eq!(has_any(&mut app), expected, "{position}");
    }

    let mut app = with(&[&["0-10 one", "2-4 two", "3-4 three\nfour"]], usual());
    for (position, count) in [(0.0, 1.0), (2.5, 2.0), (3.5, 4.0), (4.0, 1.0), (10.0, 0.0)] {
        app.seek(position);
        app.settle();
        let height = areas(&mut app)[0].map_or(0.0, |[_, top, _, bottom]| bottom - top);
        assert_eq!(height, count * LINE, "{position}");
    }
}

// Given: both values of the setting, the key pressed twice, also in a file that is opened later.
// Expected: the subtitles are there or not as the setting says, each press turns that round.
#[test]
fn i__subtitles_are_switched_on_and_off() {
    for is_on in [true, false] {
        let config = if is_on { usual() } else { behaviour(HIDDEN) };
        let mut app = with(&[&["0-10 text"]], config.clone());
        for expected in [is_on, !is_on, is_on] {
            assert_eq!(has_any(&mut app), expected);
            app.key("s");
        }
        let mut app = App::open_with(TRACK, bare(config));
        app.key("space");
        for expected in [is_on, !is_on, is_on] {
            app.wait_until(|app| has_any(app) == expected);
            app.key("s");
        }
    }
}

// Given: a video with a track of its own and two files with subtitles, of different lengths; then another file in the
// window, and the first one again.
// Expected: each file has its own text at the same time, the track is not shown. The files opened later have only
// what they have themselves.
#[test]
fn i__given_files_are_shown_at_once() {
    let folder = Folder::new();
    folder.write("a.srt", srt(&["0-10 a"]));
    folder.write("b.srt", srt(&["0-10 a much longer text"]));
    let launch =
        Launch { wd: folder.path(""), path: Some(media(TRACK)), subtitles: vec!["a.srt".into(), "b.srt".into()] };
    let mut app = Setup::new(launch).config(bare(usual())).start();
    app.key("space");
    app.wait_for_changes();
    let shown = areas(&mut app);
    let width = |index: usize| shown[index].map(|area| area[2] - area[0]).unwrap();
    assert!(shown.len() == 2 && width(1) > 5.0 * width(0), "{shown:?}");
    app.drop_files((640.0, 360.0), &[media(GRAY)]);
    assert_eq!(areas(&mut app), []);
    app.drop_files((640.0, 360.0), &[media(TRACK)]);
    app.wait_until(has_any);
    let track = areas(&mut app);
    assert!(track.len() == 1 && track != [shown[0]] && track != [shown[1]], "{track:?}");
}

// Given: an image and a sound, both with a file with subtitles; a video without any; the keys of the subtitles.
// Expected: the sound has them. Where there are none, the keys change nothing and tell nothing.
#[test]
fn i__file_without_subtitles_has_no_use_for_their_keys() {
    let folder = Folder::new();
    folder.write("a.srt", srt(&["0-10 text"]));
    let launch = |name: &str| Launch { wd: folder.path(""), path: Some(media(name)), subtitles: vec!["a.srt".into()] };
    assert!(has_any(&mut Setup::new(launch("audio_of_90_seconds.opus")).config(bare(usual())).start()));
    for launch in [launch("image.png"), Launch { subtitles: Vec::new(), ..launch(GRAY) }] {
        let mut app =
            Setup::new(launch).config(Config { message_timeout: std::time::Duration::ZERO, ..usual() }).start();
        app.key("space");
        app.wait(1.1);
        let before = app.shot();
        for key in ["s", "lshift+s", "lctrl+s", "lalt+s"] {
            app.key(key);
            assert_eq!(app.osd(), None, "{key}");
            assert!(!has_any(&mut app) && app.shot().is_same(&before, before.whole()), "{key}");
        }
    }
}

// ---- how they look

// Given: a text of two lines of different length in each of the usual backgrounds, over gray.
// Expected: outside of the lines nothing changes. Beside the text the color is that of the background over the gray, the
// same where one line ends and the next begins. The text is white.
#[test]
fn i__background_lies_only_under_lines() {
    let mut app = with(&[&["0-10 a long line of text\nshort"]], usual());
    app.key("s");
    let hidden = app.shot();
    app.key("s");
    let gray = hidden.at((4.0, 4.0));
    for (opaque, dark) in [(0.75, 8.0), (1.0, 0.0), (0.0, 0.0)] {
        let [left, top, right, bottom] = area(&mut app);
        let shot = app.shot();
        for part in [
            (0.0..WIDTH, 0.0..top),
            (0.0..WIDTH, bottom..HEIGHT),
            (0.0..left, 0.0..HEIGHT),
            (right..WIDTH, 0.0..HEIGHT),
            (left..left + 50.0, top + LINE..bottom),
        ] {
            assert!(shot.is_same(&hidden, part.clone()), "{part:?}");
        }
        let expected = gray.map(|gray| (opaque * dark + (1.0 - opaque) * f32::from(gray)).round() as u8);
        assert_color(shot.at((left + 2.0, top + 2.0)), expected);
        // Beside the short line and just above it.
        if opaque > 0.0 {
            let is_changed = |x: &f32| shot.at((*x, bottom - 2.0)) != hidden.at((*x, bottom - 2.0));
            let start = (left as u32..right as u32).map(|x| x as f32).find(is_changed).unwrap();
            assert!(start > left + 50.0);
            for y in (((top + LINE - 2.0) * 2.0) as u32)..((bottom * 2.0) as u32) {
                assert_color(shot.pixel(((start + 2.0) * 2.0) as u32, y), expected);
            }
        }
        assert_eq!(shot.brightest((left..right, top..bottom)), 255);
        app.key("lctrl+s");
    }
    assert_eq!(app.read(|player, _| player.subtitles().ground), 0x080808bf);
}

// Given: the same words plain, italic, bold and underlined.
// Expected: each looks different from the others, the bold ones have more white, a line runs below the underlined ones.
#[test]
fn i__parts_of_text_have_their_look() {
    let texts = ["0-10 water", "0-10 <i>water</i>", "0-10 <b>water</b>", "0-10 <u>water</u>"];
    let mut shots = texts.map(|text| {
        let mut app = with(&[&[text]], usual());
        (area(&mut app), app.shot())
    });
    let white =
        |(area, shot): &([f32; 4], Shot)| shot.count((area[0]..area[2], area[1]..area[3]), |color| color[1] > 200);
    let counts = shots.each_ref().map(white);
    assert!(counts[2] as f32 > counts[0] as f32 * 1.15, "{counts:?}");
    for (one, other) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
        assert!(!shots[one].1.is_same(&shots[other].1, shots[one].1.whole()), "{one} {other}");
    }
    let longest_row = |(area, shot): &mut ([f32; 4], Shot)| {
        let rows = (area[1] * 2.0) as u32..(area[3] * 2.0) as u32;
        let row = |y| ((area[0] * 2.0) as u32..(area[2] * 2.0) as u32).filter(|x| shot.pixel(*x, y)[1] > 200).count();
        rows.map(row).max().unwrap() as f32 / 2.0 / (area[2] - area[0])
    };
    let rows = shots.each_mut().map(longest_row);
    assert!(rows[3] > 0.75 && rows[0] < 0.65, "{rows:?}");
}

// Given: windows of different sizes, all scales of the setting and other ones.
// Expected: a line is 1.3 times as high as the text, which is 4.5 % of the height of the window times the scale.
#[test]
fn i__size_follows_height_of_window_and_scale() {
    let list = r#"{ "subtitleScale": [100, 40, 300] }"#;
    for (config, scales) in [(usual(), &[1.0, 1.5, 2.0, 0.75, 1.0][..]), (behaviour(list), &[1.0, 0.4, 3.0, 1.0])] {
        for (width, height) in [(WIDTH, HEIGHT), (1000.0, 400.0), (400.0, 1000.0)] {
            let mut app = with_at(&[&["0-10 a"]], config.clone(), (width, height));
            for scale in scales {
                let [_, top, _, bottom] = area(&mut app);
                assert_near((bottom - top).into(), (height * 0.045 * 1.3 * scale).into(), 0.51);
                app.key("lshift+s");
            }
        }
    }
}

// Given: a line of many words, one of a single word that is longer than the window is wide, text without spaces of
// another script, at several scales.
// Expected: no line is wider than 80 % of the window, words are not divided where that is possible, nothing is lost.
#[test]
fn i__long_line_goes_on_in_next_one() {
    let words = format!("0-10 {}", "words and more ".repeat(12));
    for text in [words, format!("0-10 {}", "endless".repeat(30)), format!("0-10 {}", "日本語".repeat(30))] {
        let mut app = with(&[&[&text]], usual());
        for _ in 0..4 {
            let [left, top, right, bottom] = area(&mut app);
            assert!(right - left <= WIDTH * 0.8 + 1.0 && bottom - top > LINE * 0.75 * 1.9, "{text}: {left} {right}");
            assert!(right - left > WIDTH * 0.6, "{text}: {left} {right}");
            app.key("lshift+s");
        }
    }
    let height = |text: &str| area(&mut with(&[&[text]], usual()));
    let (one, two) = (height("0-10 a\nbb"), height("0-10 a <i></i>  \n \n bb"));
    assert_eq!(one, two);
}

// ---- where they stand

// Given: one file and three, of which only some have an entry now, and the first one has a larger entry later.
// Expected: the first is in the middle, 3 % of the height above the lower edge. The others stand above its box, which
// keeps the size of its largest entry, so that nothing moves when an entry comes or goes.
#[test]
fn i__files_stand_over_each_other() {
    let mut app = with(&[&["0-10 text"]], usual());
    let [left, top, right, bottom] = area(&mut app);
    assert_near((left + right).into(), WIDTH.into(), 1.0);
    assert_area([left, top, right, bottom], [left, BOTTOM - LINE, right, BOTTOM]);

    let files: [&[&str]; 3] = [&["0-1 one", "2-3 a\nb\nc"], &["0-1 text", "2-4 text\nmore"], &["0-10 above"]];
    let mut app = with(&files, usual());
    let first = areas(&mut app).into_iter().map(Option::unwrap).collect::<Vec<_>>();
    let gap = HEIGHT * 0.045 * 0.25;
    let bottoms = [BOTTOM, BOTTOM - 3.0 * LINE - gap, BOTTOM - 5.0 * LINE - 2.0 * gap];
    for (area, bottom) in first.iter().zip(bottoms) {
        assert_area(*area, [area[0], bottom - LINE, area[2], bottom]);
        assert_near((area[0] + area[2]).into(), WIDTH.into(), 1.0);
    }
    for (position, there) in [(1.5, [false, false, true]), (2.5, [true, true, true]), (3.5, [false, true, true])] {
        app.seek(position);
        app.settle();
        let now = areas(&mut app);
        assert_eq!(now.iter().map(Option::is_some).collect::<Vec<_>>(), there);
        assert!(now.iter().zip(&first).all(|(now, first)| now.is_none_or(|now| now[3] == first[3])), "{now:?}");
        assert_eq!(now[2], Some(first[2]));
    }
}

// Given: the panel shown and hidden in all of its modes, with the subtitles at their usual place and moved.
// Expected: they rise by its height and come down again. Those that were moved stay.
#[test]
fn i__usual_place_is_above_panel() {
    let mut app = with(&[&["0-10 text"]], usual());
    let below = area(&mut app);
    let above = [below[0], below[1] - 52.0, below[2], below[3] - 52.0];
    for expected in [above, below] {
        app.key("p");
        assert_eq!(area(&mut app), expected);
    }
    app.key("lshift+p");
    assert_eq!(area(&mut app), above);
    app.key("lshift+p");
    app.move_to((640.0, 300.0));
    app.wait(0.5);
    assert_eq!(area(&mut app), below);
    app.move_to((640.0, HEIGHT - 5.0));
    app.wait(0.5);
    assert_eq!(area(&mut app), above);

    let from = middle(area(&mut app));
    pull(&mut app, from, (640.0, 600.0));
    let moved = area(&mut app);
    app.move_to((640.0, 300.0));
    app.wait(0.5);
    assert_eq!(area(&mut app), moved);
}

// Given: one of two files grabbed at its text, also beside the middle, and moved over the window and far outside; the
// place between two lines of different length; an entry that goes and comes while it is held.
// Expected: it follows the cursor, the other one stays. It stops where the box of its largest entry reaches the edge.
// What is not a text cannot be grabbed.
#[test]
fn i__text_is_moved_with_mouse() {
    let mut app = with(&[&["0-1 text", "2-3 a much longer text\nof two lines"], &["0-10 other"]], usual());
    let start = areas(&mut app);
    let (first, other) = (start[0].unwrap(), start[1]);
    let from = (first[0] + 3.0, first[1] + 5.0);
    app.move_to(from);
    app.press(Left);
    for (right, down) in [(0.0, 0.0), (-100.0, -200.0), (350.0, -33.0), (0.0, 0.0), (20.0, -300.0)] {
        app.move_to((from.0 + right, from.1 + down));
        assert_area(area(&mut app), [first[0] + right, first[1] + down, first[2] + right, first[3] + down]);
        assert_eq!(areas(&mut app)[1], other);
    }
    app.release(Left);
    let moved = area(&mut app);
    app.move_to((300.0, 300.0));
    assert_eq!(area(&mut app), moved);

    // The size of the largest one.
    app.seek(2.5);
    app.settle();
    let largest = area(&mut app);
    let needed = (largest[2] - largest[0], largest[3] - largest[1]);
    assert_eq!(needed.1, 2.0 * LINE);
    app.seek(0.5);
    app.settle();
    let width = moved[2] - moved[0];
    for (to, at) in [
        ((-500.0, -500.0), (needed.0 / 2.0, needed.1)),
        ((5000.0, -500.0), (WIDTH - needed.0 / 2.0, needed.1)),
        ((5000.0, 5000.0), (WIDTH - needed.0 / 2.0, HEIGHT)),
        ((-500.0, 5000.0), (needed.0 / 2.0, HEIGHT)),
    ] {
        let from = middle(area(&mut app));
        pull(&mut app, from, to);
        let expected = [at.0 - width / 2.0, at.1 - LINE, at.0 + width / 2.0, at.1];
        let area = area(&mut app);
        assert!(
            area.iter().zip(expected).all(|(edge, expected)| (edge - expected).abs() <= 6.0),
            "{area:?} {expected:?}"
        );
    }
    let before = areas(&mut app);
    pull(&mut app, (640.0, 100.0), (700.0, 200.0));
    assert_eq!(areas(&mut app), before);

    // Its entry goes while it is held.
    let from = middle(area(&mut app));
    app.move_to(from);
    app.press(Left);
    app.seek(1.5);
    app.settle();
    app.move_to((640.0, 300.0));
    app.release(Left);
    app.seek(0.5);
    app.settle();
    assert_near(middle(area(&mut app)).0.into(), 640.0, 1.0);
}

/// Whether the edges of a box are drawn around this place in this color: how far it goes to the left, up, right and down.
fn outline(app: &mut App, from: (f32, f32), color: [u8; 3]) -> Option<[f32; 4]> {
    let shot = app.shot();
    let go = |(right, down): (f32, f32)| {
        let places = (0..2600).map(|step| (from.0 + right * step as f32, from.1 + down * step as f32));
        let mut seen = places.take_while(|(x, y)| (0.0..WIDTH).contains(x) && (0.0..HEIGHT).contains(y));
        let (x, y) = seen.find(|place| shot.at(*place) == color)?;
        // It is 2 wide.
        let next = (x + right * 2.0, y + down * 2.0);
        (shot.at(next) == color).then_some(if right == 0.0 { y } else { x })
    };
    Some([go((-0.5, 0.0))?, go((0.0, -0.5))?, go((0.5, 0.0))?, go((0.0, 0.5))?])
}

// Given: a text that has a larger entry later, pressed, moved, without its entry and released; the same in the other
// theme.
// Expected: from the press to the release the edge of the box, which has the size of the largest entry, is drawn in the
// accent of the theme. Before and afterwards there is nothing of it.
#[test]
fn i__held_box_has_outline() {
    let mut app = with(&[&["0-1 text", "2-3 a much longer text\nof two lines"]], usual());
    app.seek(2.5);
    app.settle();
    let largest = area(&mut app);
    app.seek(0.5);
    app.settle();
    for accent in [[0xe2, 0x50, 0x3c], [0xd2, 0x3a, 0x26]] {
        let [left, top, right, _] = area(&mut app);
        let from = ((left + right) / 2.0, top - 10.0);
        assert_eq!(outline(&mut app, from, accent), None);
        app.move_to((left + 4.0, top + 4.0));
        app.press(Left);
        let seen = outline(&mut app, from, accent).expect("the press shows nothing");
        assert!(seen.iter().zip(largest).all(|(seen, edge)| (seen - edge).abs() <= 3.0), "{seen:?} {largest:?}");
        app.move_to((left - 96.0, top - 196.0));
        let seen = outline(&mut app, (from.0 - 100.0, from.1 - 200.0), accent).expect("the movement hides it");
        let expected = [largest[0] - 100.0, largest[1] - 200.0, largest[2] - 100.0, largest[3] - 200.0];
        assert!(seen.iter().zip(expected).all(|(seen, edge)| (seen - edge).abs() <= 3.0), "{seen:?} {expected:?}");
        app.seek(1.5);
        app.settle();
        assert!(outline(&mut app, (from.0 - 100.0, from.1 - 200.0), accent).is_some());
        app.release(Left);
        assert_eq!(outline(&mut app, (from.0 - 100.0, from.1 - 200.0), accent), None);
        app.seek(0.5);
        app.settle();
        app.keys("lalt+s t");
    }
}

#[track_caller]
fn assert_apart(app: &mut App) {
    let areas: Vec<[f32; 4]> = areas(app).into_iter().map(Option::unwrap).collect();
    for (index, one) in areas.iter().enumerate() {
        for other in &areas[index + 1..] {
            let is_apart = one[2] <= other[0] || other[2] <= one[0] || one[3] <= other[1] || other[3] <= one[1];
            assert!(is_apart, "{one:?} {other:?}");
        }
    }
}

// Given: three files; one is pulled over the others, straight, slowly and in one go, and let go there; then the panel,
// all scales and other windows.
// Expected: no text ever lies over another, and those that are not held do not move. When the panel comes, the pulled
// one stays. In the end, with the first scale and window, everything is where it was.
#[test]
fn i__boxes_do_not_overlap() {
    let long = "0-10 a rather long line of text that is there all the time";
    let mut app = with(&[&["0-10 first\nof two lines"], &[long], &["0-10 third"]], usual());
    assert_apart(&mut app);
    let start = areas(&mut app);
    let from = middle(start[0].unwrap());
    app.move_to(from);
    app.press(Left);
    for step in 0..60 {
        app.move_to((from.0 + step as f32, from.1 - 5.0 * step as f32));
        assert_apart(&mut app);
        assert_eq!(areas(&mut app)[1..], start[1..]);
    }
    let over = middle(start[1].unwrap());
    for to in [(100.0, 100.0), over, (over.0 - 300.0, over.1 - 10.0), (over.0, over.1 - 60.0), over] {
        app.move_to(to);
        assert_apart(&mut app);
        assert_eq!(areas(&mut app)[1..], start[1..]);
    }
    app.release(Left);
    let pulled = areas(&mut app);
    // Its lower edge is where the upper one of another is, or the other way round.
    app.key("p");
    assert_apart(&mut app);
    assert_eq!(areas(&mut app)[0], pulled[0]);
    app.key("p");
    assert_eq!(areas(&mut app), pulled);
    for _ in 0..4 {
        app.key("lshift+s");
        assert_apart(&mut app);
    }
    assert_eq!(areas(&mut app), pulled);
    for (width, height) in [(900.0, 900.0), (2000.0, 500.0), (640.0, 360.0), (WIDTH, HEIGHT)] {
        app.resize(width, height);
        assert_apart(&mut app);
    }
    assert_eq!(areas(&mut app), pulled);
}

// Given: two texts apart from each other; one is pulled against the side of the other one, further along it and
// out on its other side.
// Expected: it stops at the edge, goes on along it with the cursor, and once the cursor is past the middle of the other
// one it is on the other side.
#[test]
fn i__box_goes_past_others() {
    let mut app = with(&[&["0-10 wall"], &["0-10 text"]], usual());
    let at = middle(areas(&mut app)[0].unwrap());
    pull(&mut app, at, (640.0, 400.0));
    let wall = areas(&mut app)[0].unwrap();
    let at = middle(areas(&mut app)[1].unwrap());
    app.move_to(at);
    app.press(Left);
    let mut now = |to: (f32, f32)| {
        app.move_to(to);
        let areas = areas(&mut app);
        assert_eq!(areas[0], Some(wall));
        areas[1].unwrap()
    };
    let y = middle(wall).1;
    let away = now((300.0, y));
    assert_near(middle(away).0.into(), 300.0, 1.0);
    let stopped = now((wall[0] - 5.0, y));
    assert_near(stopped[2].into(), wall[0].into(), 1.0);
    let along = now((wall[0] - 5.0, y - 8.0));
    assert_near(along[2].into(), wall[0].into(), 1.0);
    assert_near((stopped[1] - along[1]).into(), 8.0, 1.0);
    let below = now((640.0, y + 10.0));
    assert_near(below[1].into(), wall[3].into(), 1.0);
    let above = now((640.0, y - 10.0));
    assert_near(above[3].into(), wall[1].into(), 1.0);
    let past = now((wall[2] + 5.0, y));
    assert_near(past[0].into(), wall[2].into(), 1.0);
}

// Given: a click on a text; the wheel and the middle button over it; the pipette over it.
// Expected: the click changes nothing, also when the panel comes afterwards. The wheel and the middle button do with
// the picture what they do beside it. A click with the pipette copies the color of the picture and moves nothing.
#[test]
fn i__other_buttons_go_to_picture_below() {
    let mut app = with(&[&["0-10 text"]], usual());
    let (shown, before) = (area(&mut app), app.shot());
    let at = middle(shown);
    app.click(at);
    app.move_to((640.0, 300.0));
    app.key("p");
    assert_eq!(area(&mut app)[3], shown[3] - 52.0);
    app.key("p");
    assert_eq!(area(&mut app), shown);

    app.move_to(at);
    app.turn_wheel(-3.0);
    // The picture is smaller now.
    assert_eq!(app.shot().at((4.0, 4.0)), BACKGROUND);
    app.press(Middle);
    app.move_to((at.0 + 100.0, at.1 - 100.0));
    app.release(Middle);
    assert!(!app.shot().is_same(&before, (0.0..WIDTH, 0.0..500.0)));
    assert_eq!(area(&mut app), shown);

    let mut app = with(&[&["0-10 text"]], usual());
    app.key("c");
    pull(&mut app, at, (300.0, 300.0));
    assert_eq!(app.clipboard(), Some("404040".to_owned()));
    assert_eq!(area(&mut app), shown);
}

// Given: a moved text, windows of other sizes, also much smaller ones; a larger scale at the edge of the window.
// Expected: the middle of its lower edge is at the same part of the window, or as near as its box can be, and comes
// back with the size.
#[test]
fn i__place_is_part_of_window() {
    let mut app = with(&[&["0-10 some text"]], usual());
    let from = middle(area(&mut app));
    pull(&mut app, from, (400.0, 200.0));
    let moved = area(&mut app);
    let part = (middle(moved).0 / WIDTH, moved[3] / HEIGHT);
    for (width, height) in [(1000.0, 900.0), (2000.0, 500.0), (640.0, 360.0), (WIDTH, HEIGHT)] {
        app.resize(width, height);
        let [left, _, right, bottom] = area(&mut app);
        assert_near(((left + right) / 2.0).into(), (width * part.0).into(), 1.0);
        assert_near(bottom.into(), (height * part.1).into(), 1.0);
    }
    assert_eq!(area(&mut app), moved);
    pull(&mut app, middle(moved), (0.0, 0.0));
    let small = area(&mut app);
    app.keys("lshift+s lshift+s");
    let [left, top, right, bottom] = area(&mut app);
    assert!(left >= -1.0 && top >= -1.0 && right > 2.0 * small[2] - 6.0 && bottom > 2.0 * small[3] - 6.0);
    app.keys("lshift+s lshift+s");
    assert_eq!(area(&mut app), small);
}

// Given: two texts that were moved, then the key.
// Expected: both are where they were at first, and above the panel again.
#[test]
fn i__key_brings_subtitles_back() {
    let mut app = with(&[&["0-10 one"], &["0-10 two"]], usual());
    let before = areas(&mut app);
    for (index, to) in [(0, (300.0, 300.0)), (1, (900.0, 200.0))] {
        let from = middle(areas(&mut app)[index].unwrap());
        pull(&mut app, from, to);
    }
    assert!(areas(&mut app).iter().zip(&before).all(|(now, before)| now != before));
    app.key("lalt+s");
    assert_eq!(areas(&mut app), before);
    app.key("p");
    assert_eq!(area(&mut app)[3], before[0].unwrap()[3] - 52.0);
}

// Given: a video with everything about the subtitles changed, then others, also an image between them.
// Expected: the subtitles of the next file have the scale, the background and the place of the first, and are hidden if
// those were.
#[test]
fn i__next_file_finds_subtitles_as_they_were() {
    let mut app = App::open_with(TRACK, bare(usual()));
    app.wait_until(has_any);
    app.keys("space lshift+s lctrl+s");
    let from = middle(area(&mut app));
    pull(&mut app, from, (400.0, 300.0));
    let moved = area(&mut app);
    for name in [TRACK, "image.png", TRACK] {
        app.drop_files((640.0, 360.0), &[media(name)]);
        if name == TRACK {
            app.wait_until(has_any);
            assert_eq!(area(&mut app), moved);
            assert_eq!(app.shot().at((moved[0] + 2.0, moved[1] + 2.0)), [0, 0, 0]);
        }
    }
    app.key("s");
    app.drop_files((640.0, 360.0), &[media(TRACK)]);
    app.wait_for_changes();
    assert!(!has_any(&mut app));
}
