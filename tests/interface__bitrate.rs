use crate::{app::*, support::*};
use gpui::MouseButton::Middle;
use pdplay::{actions::Place, bitrate::Strip, units::BitrateUnit};
use pdplay_engine::{bitrate::Point, playback::Player};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

const VIDEO: &str = "video_with_sound.mp4";
const NUMBERED: &str = "numbered_frames.mp4";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";
/// Where the strip ends.
const BOTTOM: f32 = 140.0;
const STRIP: (Range<f32>, Range<f32>) = (0.0..WIDTH, 0.0..BOTTOM);
/// Where the graph begins and ends in a window of 1280.
const LEFT: f32 = 40.0;
const RIGHT: f32 = 1268.0;
/// So wide is a second of it.
const SECOND: f32 = (RIGHT - LEFT) / 60.0;
/// The area below the line, `fill` at 55%, by its green.
const AREA: std::ops::RangeInclusive<u8> = 48..=56;

/// Whether the line at the bottom of the graph is there from end to end.
fn has_strip(app: &mut App) -> bool {
    let shot = app.shot();
    [42.0, shot.size.0 / 2.0, shot.size.0 - 15.0]
        .iter()
        .all(|x| shot.at((*x, 122.25)) == LINE && shot.at((*x, 123.25)).iter().all(|below| *below < 50))
}

fn points(app: &mut App) -> Vec<Point> {
    app.player(|player| player.bitrate().1)
}

fn play_to_end(app: &mut App) {
    app.wait_until(|app| app.player(Player::has_ended));
    // Until the scale has come to rest.
    app.wait(0.3);
}

// Given: files with a timeline, in both modes of the panel; the key pressed twice; the mouse and other keys over the
// strip.
// Expected: the strip lies over the picture from the left to the right edge of the window, 140 high, at the top
// of the window and with a line at its lower edge, whether the panel is visible or not; nothing else changes. The keys of `player`, the wheel and
// the middle button do what they do without it.
#[test]
fn i__strip_shows_and_hides() {
    for (name, config) in [(VIDEO, always()), (VIDEO, hover()), ("audio.flac", always()), ("audio.flac", bare(usual()))]
    {
        let mut app = App::open_with(name, config);
        app.key("space");
        app.wait(0.1);
        let before = app.shot();
        assert!(!has_strip(&mut app));
        app.key("g");
        let after = app.shot();
        assert!(has_strip(&mut app), "{name}");
        assert!(after.is_same(&before, (0.0..WIDTH, BOTTOM..HEIGHT)));
        assert!([0.5, 640.0, 1279.5].iter().all(|x| after.at((*x, BOTTOM - 0.5)) == LINE));
        if name == VIDEO {
            // The picture is seen through it, 8% of it. The graph does not reach these points.
            for at in [(200.0, 1.0), (600.0, 1.0), (634.0, 72.0), (1100.0, 138.0)] {
                let mixed =
                    |channel: usize| f32::from(before.at(at)[channel]) * 0.08 + f32::from(BACKGROUND[channel]) * 0.92;
                assert!((0..3).all(|part| (mixed(part) - f32::from(after.at(at)[part])).abs() <= 1.5), "{at:?}");
            }
        }
        app.key("g");
        assert!(app.shot().is_same(&before, before.whole()));
    }

    let [with, without] = ["g", "g g"].map(|keys| {
        let mut app = App::open(VIDEO);
        app.keys(keys);
        assert_eq!(app.place(), Place::Player);
        app.keys("space m");
        app.move_to((640.0, 72.0));
        app.turn_wheel(2.0);
        app.click((300.0, 32.0));
        app.press(Middle);
        app.move_to((320.0, 22.0));
        app.release(Middle);
        assert!(!app.is_playing() && app.settings().is_muted);
        app.shot()
    });
    assert!(with.is_same(&without, (0.0..WIDTH, BOTTOM..HEIGHT)) && !with.is_same(&without, STRIP));
}

// Given: the key pressed for files with and without a timeline, also for one whose duration is not known, and a next
// file.
// Expected: only those with a timeline get the strip. For the others the key does nothing, also not for the next file.
#[test]
fn i__only_files_with_timeline_have_strip() {
    for name in [
        VIDEO,
        "video_without_sound.mp4",
        "audio.flac",
        "video_without_duration.mkv",
        "video_without_timestamps.h264",
        "animation.gif",
        "animation.png",
        "animation.webp",
    ] {
        let mut app = App::open(name);
        app.key("g");
        assert!(has_strip(&mut app), "{name}");
    }
    for name in ["image.png", "formats/svg.svg", "image_of_one_frame.gif", "video_of_one_frame.mp4"] {
        let mut app = App::open(name);
        app.key("g");
        assert!(!has_strip(&mut app), "{name}");
        app.drop_files((640.0, 360.0), &[media(VIDEO)]);
        assert!(!has_strip(&mut app), "after {name}");
    }
}

// Given: the strip shown while other files are opened in the same window: a video, one that does not open, an image, a
// sound.
// Expected: it is there again for each file that has a timeline, with nothing of the files before; the others have
// none.
#[test]
fn i__graph_starts_over_for_next_file() {
    let mut app = App::open(VIDEO);
    app.key("g");
    app.wait(1.0);
    let has_line = |app: &mut App| app.shot().brightest((1150.0..RIGHT - 1.0, 26.0..121.0)) > 200;
    assert!(points(&mut app).len() > 20 && has_line(&mut app));
    for (name, has_timeline) in [
        ("video_without_sound.mp4", true),
        ("missing.mp4", false),
        (VIDEO, true),
        ("image.png", false),
        ("audio.flac", true),
    ] {
        // On the field of the error screen.
        app.drop_files((658.0, 206.0), &[media(name)]);
        assert_eq!(has_strip(&mut app), has_timeline, "{name}");
        if has_timeline {
            let values = app.read(|player, _| player.strip().unwrap().values);
            assert_eq!(values.highest, points(&mut app).iter().map(|point| point.bytes_per_second).fold(0.0, f64::max));
            assert!(points(&mut app).last().unwrap().at < 0.05 && !has_line(&mut app));
            app.wait(0.5);
            assert!(has_line(&mut app));
        }
    }
}

// Given: the strip over a sound of a constant bitrate in both units, and over a video whose bitrate goes up and down,
// all played to the end.
// Expected: the line is at the height that the grid gives it, over an area that is a bit lighter than the strip; it
// starts as far from the right edge as was played; lines of the grid every 10 seconds with their times below; the
// position is a line at the right edge.
#[test]
fn i__line_and_grid_are_in_their_places() {
    for (config, unit, name) in [("bit", BitrateUnit::Bit, "Mbit/s"), ("byte", BitrateUnit::Byte, "KB/s")] {
        let config =
            bare(behaviour(&format!(r#"{{ "panelModeCycle": ["always"] }}, {{ "bitrateUnit": "{config}" }}"#)));
        let mut app = App::open_with("formats/pcm.wav", config);
        app.key("g");
        play_to_end(&mut app);
        let value = unit.count(points(&mut app).last().unwrap().bytes_per_second);
        assert_eq!(app.read(|player, _| player.strip().unwrap().prefixed().name), name);
        let (played, shot) = (app.position() as f32, app.shot());
        let green = |x: f32, y: f32| shot.at((x, y))[1];
        let brightest = |x: Range<f32>, y: Range<f32>| shot.brightest((x, y));
        // Steps of 1, 2 or 5, at most four lines.
        let steps = (0..12).flat_map(|power| [1.0, 2.0, 5.0].map(|digit| digit * 10f64.powi(power)));
        let step = steps.into_iter().find(|step| step * 4.0 >= value).unwrap();
        let lines = (value / step).ceil();
        for line in 0..=lines as usize {
            let y = 122.0 - 96.0 * line as f32 / lines as f32;
            let column = (green(LEFT + 5.0, y + 0.25), green(LEFT + 5.0, y + 3.0));
            assert_eq!(column, (LINE[1], BACKGROUND[1]), "line {line}");
        }
        for ten in 0..=6 {
            let x = LEFT + (SECOND * 10.0 * ten as f32).round();
            assert_eq!(shot.at((x + 0.25, 40.0)), if ten == 6 { ACCENT } else { LINE }, "{ten}");
            if (1..6).contains(&ten) {
                assert!(brightest(x - 18.0..x + 18.0, 126.0..137.0) > 0x70, "{ten}");
                assert_eq!(brightest(x + 24.0..x + 170.0, 126.0..137.0), BACKGROUND[1]);
            } else {
                assert_eq!(brightest(x - 20.0..x + 11.0, 127.0..137.0), BACKGROUND[1]);
            }
        }
        let y = 122.0 - 96.0 * (value / (step * lines)) as f32;
        let at_end = |y: Range<f32>| brightest(RIGHT - 3.0..RIGHT - 1.0, y);
        assert!(at_end(y - 1.0..y + 2.0) > 200 && at_end(y - 4.0..y - 1.5) < 70);
        let is_area = |x: f32| AREA.contains(&green(x, 119.0));
        let start = RIGHT - SECOND * played;
        assert!(is_area(RIGHT - 2.0) && is_area(start + 2.0) && green(start - 2.0, 119.0) == BACKGROUND[1]);
        // The name of the unit.
        assert!(brightest(LEFT..LEFT + 40.0, 8.0..18.0) > 200);
    }

    // Every point of a line that goes up and down is on it.
    let mut app = App::open(NUMBERED);
    app.key("g");
    play_to_end(&mut app);
    assert_on_line(&mut app, |point, _| (point.at, point.bytes_per_second));
}

/// All of these are on the line of the graph, which was given time to come to rest.
#[track_caller]
fn assert_on_line(app: &mut App, place: impl Fn(Point, Point) -> (f64, f64)) {
    let (points, shot) = (points(app), app.shot());
    let now = Instant::now() + Duration::from_secs(9);
    let top = app.read(|player, _| player.strip().unwrap().top(now)).unwrap();
    let length = shot.size.0 - 52.0;
    for pair in points.windows(2) {
        let (at, bytes) = place(pair[0], pair[1]);
        let x = LEFT + length * (1.0 - (points.last().unwrap().at - at) / 60.0) as f32;
        // The line of the position covers the last of them.
        if x > LEFT + length - 2.0 {
            continue;
        }
        let y = 122.0 - 96.0 * (BitrateUnit::Bit.count(bytes) / top) as f32;
        assert!(shot.brightest((x - 0.5..x + 0.5, y - 0.5..y + 1.0)) > 110, "nothing at {at}");
    }
}

// Given: bitrates from a few bytes a second to gigabytes, in both units.
// Expected: the prefix suits the top of the scale, so that all numbers of the graph have the same one; a number has two
// or three digits, more of them would only flicker.
#[test]
fn i__unit_suits_scale() {
    for (unit, bytes, name, number) in [
        (BitrateUnit::Bit, 5.0, "Kbit/s", "0.0"),
        (BitrateUnit::Bit, 640.0, "Kbit/s", "5.1"),
        (BitrateUnit::Bit, 24_000.0, "Kbit/s", "192"),
        (BitrateUnit::Bit, 100_000.0, "Kbit/s", "800"),
        // The top line is 1 Mbit/s.
        (BitrateUnit::Bit, 101_000.0, "Mbit/s", "0.81"),
        (BitrateUnit::Bit, 300_000.0, "Mbit/s", "2.40"),
        (BitrateUnit::Bit, 4_737_500.0, "Mbit/s", "37.9"),
        (BitrateUnit::Bit, 50_000_000.0, "Mbit/s", "400"),
        (BitrateUnit::Bit, 150_000_000.0, "Gbit/s", "1.20"),
        (BitrateUnit::Byte, 640.0, "KB/s", "0.6"),
        (BitrateUnit::Byte, 300_000.0, "KB/s", "300"),
        (BitrateUnit::Byte, 2_400_000.0, "MB/s", "2.40"),
        (BitrateUnit::Byte, 1_200_000_000.0, "GB/s", "1.20"),
    ] {
        let mut strip = Strip::new(unit);
        strip.update(made(&[bytes]), Instant::now());
        let shown = strip.prefixed();
        assert_eq!((shown.name, shown.number(unit.count(bytes)).as_str()), (name, number), "{bytes}");
    }
}

// Given: a sound that is played, sought forward and played further, sought back and played over the gap, with the strip
// hidden for a time.
// Expected: the line is only where the file was played, the right edge is the position.
#[test]
fn i__graph_is_piece_of_timeline() {
    let mut app = App::open(LONG_AUDIO);
    // Whether there is a line at each of these times.
    let has_line = |app: &mut App, times: [f64; 4]| {
        let (position, shot) = (app.position(), app.shot());
        times.map(|time| shot.at((RIGHT - 1.5 - SECOND * (position - time) as f32, 119.0))[1] >= *AREA.start())
    };
    app.wait(1.5);
    app.keys("g space");
    app.seek(3.0);
    app.wait(0.3);
    assert_eq!(has_line(&mut app, [0.2, 1.2, 1.8, 2.8]), [true, true, false, false]);
    app.key("space");
    app.wait(0.5);
    app.key("space");
    assert_eq!(has_line(&mut app, [1.2, 2.5, 3.2, 3.4]), [true, false, true, true]);
    app.seek(1.0);
    app.wait(0.3);
    assert_eq!(has_line(&mut app, [0.2, 0.5, 0.8, 0.9]), [true; 4]);
    app.key("space");
    app.wait(2.8);
    app.key("space");
    assert_eq!(has_line(&mut app, [0.2, 1.8, 2.8, 3.7]), [true; 4]);
}

// Given: a sound played for 70 seconds, for the first of them without the strip; points made for the strip alone that
// are not equally far apart.
// Expected: the graph reaches back for 60 seconds. The strip says the last, the average over the played time and the
// highest value.
#[test]
fn i__values_are_of_last_60_seconds() {
    let mut app = App::open(LONG_AUDIO);
    app.keys("lshift+k lshift+k lshift+k lshift+k lshift+k lshift+k");
    app.wait(28.0);
    app.key("g");
    let shot = app.shot();
    let line = |x: f32| shot.at((x + 0.25, 119.0))[1];
    assert!((42..1266).all(|x| line(x as f32) >= *AREA.start()));
    assert_eq!([line(38.0), line(1270.0)], [BACKGROUND[1]; 2]);
    let bytes: Vec<f64> = points(&mut app).iter().map(|point| point.bytes_per_second).collect();
    let values = app.read(|player, _| player.strip().unwrap().values);
    assert_eq!((values.now, values.highest), (bytes[bytes.len() - 1], bytes.iter().copied().fold(0.0, f64::max)));
    assert_near(values.average, bytes.iter().sum::<f64>() / bytes.len() as f64, 1.0);

    let points = [(0.0, 5.0, false), (1.0, 100.0, true), (4.0, 20.0, true), (9.0, 30.0, false), (10.0, 30.0, true)];
    let points = points.map(|(at, bytes_per_second, is_joined)| Point { at, bytes_per_second, is_joined });
    let mut strip = Strip::new(BitrateUnit::Bit);
    strip.update((10.0, points.into()), Instant::now());
    assert_eq!([strip.values.now, strip.values.average, strip.values.highest], [30.0, 38.0, 100.0]);
}

/// Compares the strip with one that was just switched on.
#[track_caller]
fn assert_like_new(app: &mut App) {
    if app.is_playing() {
        app.key("space");
    }
    app.wait(0.3);
    let old = app.shot();
    app.keys("g g");
    let new = app.shot();
    let strip = || (0.0..new.size.0, STRIP.1);
    for y in 0..(BOTTOM * 2.0) as u32 {
        for x in 0..new.image.width() {
            let (old, new) = (old.pixel(x, y), new.pixel(x, y));
            assert!(is_near(old, new, 2), "{old:?} instead of {new:?} at {x} {y}");
        }
    }
    assert!(new.count(strip(), |color| color[1] > 150) > 1000);
    assert_on_line(app, |one, next| ((one.at + next.at) / 2.0, (one.bytes_per_second + next.bytes_per_second) / 2.0));
}

// Given: 13 seconds of a sound and of a film with many sizes of pictures, the strip drawn at every frame of them; the
// film also after a seek back and in a wider window.
// Expected: each time the strip looks exactly like one that is drawn for the first time, and neither its line nor the
// area below has gaps.
#[test]
fn i__moving_graph_looks_like_new_one() {
    let mut app = App::open("video_with_rare_keyframes.mp4");
    app.key("g");
    app.wait(13.0);
    assert_like_new(&mut app);
    app.key("space");
    app.seek(3.0);
    app.wait(4.0);
    assert_like_new(&mut app);
    app.resize(1500.0, HEIGHT);
    assert_like_new(&mut app);
    app.key("space");
    app.wait(9.0);
    assert_like_new(&mut app);

    // Nothing is seen through the area here.
    let mut app = App::open(LONG_AUDIO);
    app.key("g");
    app.wait(13.0);
    assert_like_new(&mut app);
    let (start, shot) = (RIGHT - SECOND * app.position() as f32, app.shot());
    let grid: Vec<i32> = (0..6).map(|ten| (LEFT + (SECOND * 10.0 * ten as f32).round()) as i32).collect();
    for x in (start as i32 + 2)..1267 {
        // A line of the grid is brighter.
        let is_area = |by: f32| AREA.contains(&shot.at((x as f32 + by, 119.0))[1]);
        assert!(grid.contains(&x) || is_area(0.25) && is_area(0.75), "a gap at {x}");
    }
}

fn made(bytes: &[f64]) -> (f64, Vec<Point>) {
    let point = |(at, bytes): (usize, &f64)| Point { at: at as f64, bytes_per_second: *bytes, is_joined: at > 0 };
    (bytes.len() as f64 - 1.0, bytes.iter().enumerate().map(point).collect())
}

// Given: points of many sizes, higher ones that come in and leave again; a paused video whose steps change the scale.
// Expected: the top is the first multiple of 1, 2 or 5 times a power of ten at or above the highest point that is
// reached with at most four steps; it goes there evenly within 200 ms, no point is ever above it, and the window draws
// all of the way.
#[test]
fn i__scale_follows_highest_point() {
    let start = Instant::now();
    let top_of = |unit: BitrateUnit, highest: f64| {
        let mut strip = Strip::new(unit);
        strip.update(made(&[highest / unit.count(1.0)]), start);
        strip.top(start).unwrap()
    };
    for (highest, top) in [
        (5.16, 6.0),
        (112.18, 150.0),
        (0.62, 0.8),
        (4.0, 4.0),
        (4.01, 6.0),
        (8.0, 8.0),
        (8.1, 10.0),
        (10.1, 15.0),
        (20.0, 20.0),
        (20.1, 30.0),
        (0.0007, 0.0008),
        (0.03, 0.03),
        (1.0, 1.0),
        (950.0, 1000.0),
    ] {
        for unit in [BitrateUnit::Bit, BitrateUnit::Byte] {
            assert_near(top_of(unit, highest * 1e6) / 1e6, top, 1e-9);
        }
    }

    let mut strip = Strip::new(BitrateUnit::Byte);
    let at = |milliseconds| start + Duration::from_millis(milliseconds);
    strip.update((0.0, Vec::new()), start);
    assert_eq!(strip.top(start), None);
    strip.update(made(&[3.0]), start);
    assert_eq!((strip.top(start), strip.is_changing(start)), (Some(3.0), false));

    // It grows from 3 to 15 but not from below the new point, shrinks when the point leaves, and turns back on the way.
    for (milliseconds, last, expected) in [
        (1000, 11.0, 11.0),
        (1050, 11.0, 11.0),
        (1150, 11.0, 12.0),
        (1200, 11.0, 15.0),
        (1500, 11.0, 15.0),
        (2000, 3.0, 15.0),
        (2050, 3.0, 12.0),
        (2100, 3.0, 9.0),
        (2100, 14.0, 14.0),
        (2200, 14.0, 14.0),
        (2300, 14.0, 15.0),
        (3000, 3.0, 15.0),
        (3200, 3.0, 3.0),
    ] {
        strip.update(made(&[3.0, last]), at(milliseconds));
        assert_near(strip.top(at(milliseconds)).unwrap(), expected, 1e-6);
        assert_eq!(
            strip.is_changing(at(milliseconds)),
            ![1200, 1500, 2300, 3200].contains(&milliseconds),
            "{milliseconds}"
        );
    }

    let mut app = App::open(NUMBERED);
    app.keys("space g");
    let before = app.shot();
    (0..12).for_each(|_| app.key("."));
    let after = app.shot();
    assert!(app.draws(|app| app.wait(0.25)) >= 19);
    let settled = app.shot();
    assert!(!before.is_same(&after, STRIP) && !settled.is_same(&after, STRIP));
    assert_eq!(app.draws(|app| app.wait(0.25)), 0);
    assert!(app.shot().is_same(&settled, STRIP));
}

// Given: an inspector higher than its place, with and without the strip.
// Expected: it begins 20 below the strip, and 20 below the top of the window when the strip is hidden; it always ends 20
// above the place of the panel.
#[test]
fn i__inspector_begins_below_strip() {
    let mut app = App::open("described/film_with_all_streams.mkv");
    let ends = |app: &mut App| {
        app.wait_until(|app| app.shot().at((877.0, 300.0)) == SURFACE);
        let shot = app.shot();
        // The upper and the lower line of its frame.
        let is_frame = |y: &i32| shot.at((877.0, *y as f32)) == FILL;
        ((0..300).rev().find(is_frame).unwrap(), (300..660).find(is_frame).unwrap() + 1)
    };
    app.keys("space i");
    assert_eq!(ends(&mut app), (20, 648));
    app.keys("i g i");
    assert_eq!(ends(&mut app), (160, 648));
}
