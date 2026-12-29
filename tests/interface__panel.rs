use crate::{app::*, support::*};
use gpui::MouseButton::{Left, Right};
use pdplay::{config::Config, panel::Mode};
use std::{fs, ops::Range};

const VIDEO: &str = "video_with_sound.mp4";
const SILENT: &str = "video_without_sound.mp4";
const AUDIO: &str = "audio.flac";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";
const ENDLESS: &str = "video_without_duration.mkv";
const IMAGE: &str = "image.png";

/// The middle of the buttons, of the timeline and of the sliders.
const PLAY_PAUSE: (f32, f32) = (20.0, PANEL + 32.0);
const PREVIOUS: (f32, f32) = (60.0, PANEL + 32.0);
const NEXT: (f32, f32) = (100.0, PANEL + 32.0);
const REPEAT: (f32, f32) = (140.0, PANEL + 32.0);
/// From the middle of a button to a point of it beside the icon.
const BESIDE_ICON: f32 = -16.0;
const TIMELINE: f32 = PANEL + 6.0;
const SLIDERS: f32 = PANEL + 32.0;
/// Where the sliders start in a window of 1280. They are 120 long there.
const VOLUME: f32 = 876.0;
const SPEED: f32 = 1090.0;

/// The panel at the bottom of the window.
struct PanelShot(Shot, f32);

impl PanelShot {
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        self.0.at((x, self.1 + y))
    }

    fn has_drawing(&self, x: Range<f32>, y: Range<f32>) -> bool {
        self.0.has_drawing((x, self.1 + y.start..self.1 + y.end), SURFACE)
    }

    /// Whether what is drawn there has these edges: left, right, and top and bottom in the panel.
    #[track_caller]
    fn assert_drawn(&self, x: Range<f32>, [left, right, top, bottom]: [f32; 4]) {
        let part = (x, self.1 + 14.0..self.1 + 50.0);
        self.0.assert_drawn(part, SURFACE, [left, self.1 + top, right, self.1 + bottom], 1.0);
    }

    /// Where the position is on the timeline, which is filled up to there. `None` when there is none.
    fn played(&self) -> Option<f32> {
        let halves = || (0..(self.0.size.0 * 2.0) as i32).map(|x| x as f32 / 2.0);
        // Only the line at the position goes through the one below the timeline.
        let line: Vec<f32> = halves().filter(|x| self.at(*x, 12.0) == ACCENT).collect();
        let (first, last) = (*line.first()?, *line.last()?);
        let played = if first == 0.0 { last - 0.5 } else { first + 1.0 };
        // Above the marks. The head is 6 wide on both sides.
        let is_right = |x: f32| {
            (x - played).abs() < 7.0
                || self.at(x, 1.0) == TEXT
                || self.at(x, 1.0) == if x < played { FILL } else { BACKGROUND }
        };
        let has_head = [-4.0, 4.0]
            .iter()
            .all(|by| !(0.0..self.0.size.0).contains(&(played + by)) || self.at(played + by, 1.0) == ACCENT);
        (has_head && halves().all(is_right)).then_some(played)
    }

    /// Whether there are slanted lines from end to end in the place of the timeline.
    fn is_hatched(&self) -> bool {
        let width = self.0.size.0;
        let has = |part: Range<f32>, y: f32, color| {
            self.0.count((part, self.1 + y..self.1 + y + 1.0), |shown| shown == color) > 0
        };
        let blocks = || (0..(width / 8.0) as i32).map(|block| 8.0 * block as f32);
        [1.0, 5.0, 11.0].iter().all(|y| {
            blocks().all(|x| has(x..x + 8.0, *y, FILL) && has(x..x + 8.0, *y, BACKGROUND))
                && !has(0.0..width, *y, ACCENT)
        })
    }

    /// Whether the button with this middle is lit.
    fn is_lit(&self, x: f32) -> bool {
        self.at(x + BESIDE_ICON, 16.0) == FILL
    }

    /// The middle of the handle of a slider, from its start. `None` when there is no slider.
    fn handle(&self, start: f32) -> Option<f64> {
        // At this height there is only the handle, not the track.
        let bright: Vec<f32> =
            (-20..260).map(|half| start + half as f32 / 2.0).filter(|x| self.at(*x, 25.0) == TEXT).collect();
        let ends = Some((bright.first()?, bright.last()?));
        let has_track = [BACKGROUND, FILL, TEXT].contains(&self.at(start + 118.0, 32.0));
        ends.filter(|_| has_track).map(|(first, last)| f64::from((first + last + 0.5) / 2.0 - start))
    }

    /// Whether the buttons for the previous and the next file are bright or dimmed.
    fn neighbours(&self, first: f32) -> [bool; 2] {
        [first, first + 40.0].map(|x| match self.at(x, 29.0) {
            TEXT => true,
            LINE => false,
            color => panic!("{color:?}"),
        })
    }
}

fn panel(app: &mut App) -> PanelShot {
    let shot = app.shot();
    let top = shot.size.1 - 52.0;
    PanelShot(shot, top)
}

#[track_caller]
fn played(app: &mut App) -> f64 {
    panel(app).played().expect("there is no timeline").into()
}

#[track_caller]
fn handle(app: &mut App, start: f32) -> f64 {
    panel(app).handle(start).expect("there is no slider")
}

fn is_visible(app: &mut App) -> bool {
    panel(app).played().is_some()
}

fn toggle() -> Config {
    bare(behaviour(r#"{ "panelModeCycle": ["toggle", "hover", "always"] }"#))
}

fn narrow(name: &str, width: f32) -> PanelShot {
    panel(&mut Setup::of(name).size(width, 400.0).start())
}

// ---- the controls

// Given: a video with sound, one without it, one without a duration, an audio file, animated images, still ones, and
// animated ones of a single picture.
// Expected: each has exactly the controls that it has a use for, and always the buttons for the previous and the next
// file.
#[test]
fn i__file_has_only_its_controls() {
    let controls = |name: &str| {
        let panel = panel(&mut App::open(name));
        // Above the tip of the other icons.
        let has_play_pause = panel.at(16.25, 26.25) == TEXT;
        panel.neighbours(if has_play_pause { PREVIOUS.0 } else { PLAY_PAUSE.0 });
        let sliders = [SPEED, VOLUME].map(|start| panel.handle(start).is_some());
        let has_repeat = panel.has_drawing(130.0..150.0, 22.0..42.0);
        [panel.played().is_some() || panel.is_hatched(), has_play_pause, has_repeat, sliders[0], sliders[1]]
    };
    for name in [VIDEO, AUDIO, ENDLESS] {
        assert_eq!(controls(name), [true; 5], "{name}");
    }
    for name in [SILENT, "animation.gif", "animation.png", "animation.webp"] {
        assert_eq!(controls(name), [true, true, true, true, false], "{name}");
    }
    for name in [IMAGE, "image_of_one_frame.gif", "video_of_one_frame.mp4"] {
        assert_eq!(controls(name), [false; 5], "{name}");
        let panel = panel(&mut App::open(name));
        assert!(panel.has_drawing(10.0..30.0, 22.0..42.0) && panel.has_drawing(50.0..70.0, 22.0..42.0));
        assert!(!panel.has_drawing(0.0..40.0, 13.0..22.0) && !panel.has_drawing(81.0..WIDTH, 13.0..52.0));
    }
}

// Given: a video with sound, a sound, a video without sound and an image, in windows of three widths.
// Expected: the buttons stand 40 apart from the left edge and the sliders from the right one; where a control is not
// shown, the others take its place.
#[test]
fn i__controls_stand_in_row_without_gaps() {
    for width in [1280.0, 608.0, 396.0] {
        // What is drawn below the timeline, where less than 8 pixels are between two parts.
        let parts = |name: &str| {
            let panel = narrow(name, width);
            let mut parts: Vec<(f32, f32)> = Vec::new();
            for x in (0..width as usize * 2).map(|half| half as f32 / 2.0) {
                let is_separator = [15.0, 49.0].iter().all(|y| panel.at(x, *y) == LINE);
                if !is_separator && panel.has_drawing(x..x + 0.5, 14.0..50.0) {
                    match parts.last_mut().filter(|(_, end)| x - *end < 8.0) {
                        Some((_, end)) => *end = x + 0.5,
                        None => parts.push((x, x + 0.5)),
                    }
                }
            }
            parts
        };
        let (mut full, mut silent, image) = (parts(VIDEO), parts(SILENT), parts(IMAGE));
        assert_eq!(parts(AUDIO), full, "{width}");
        // The time after the buttons is no control. In the narrower windows there is no room for it beside the volume.
        let is_control = |(start, _): &(f32, f32)| !(160.0..280.0).contains(start);
        silent.retain(is_control);
        if width == WIDTH {
            full.retain(is_control);
        }
        assert_eq!((image.len(), &full[..4]), (2, &silent[..4]), "{width}: {image:?}");
        for buttons in [&full[..4], &image] {
            for (place, (start, end)) in buttons.iter().enumerate() {
                assert_near(((start + end) / 2.0).into(), 20.0 + 40.0 * place as f64, 1.0);
            }
        }
        // The speed is at the right edge, with or without the volume beside it.
        let of_speed = silent.len() - 4;
        assert_eq!(full[full.len() - of_speed..], silent[4..], "{width}");
        assert_eq!(full.len(), 4 + 2 * of_speed, "{width}: {full:?}");
    }
}

// Given: windows of several sizes with a video that fills the space above the panel.
// Expected: the panel takes exactly the 52 lowest pixels along the whole width, the timeline the 12 upper ones of
// these, wherever the cursor is.
#[test]
fn i__panel_is_52_high_and_as_wide_as_window() {
    for (width, height) in [(324.0, 295.0), (570.0, 480.0), (1264.0, 1000.0)] {
        let mut app = Setup::of("video_larger_than_window.mp4").size(width, height).start();
        app.wait(0.2);
        for y in [-60.0, 6.0, 13.0, 51.0] {
            app.move_to((width / 2.0, height - 52.0 + y));
            let panel = panel(&mut app);
            for x in [0.5, 8.0, width - 0.5] {
                assert_color(panel.at(x, -0.5), RED);
                assert_eq!(panel.at(x, 0.5), LINE);
                assert!([1.5, 11.5].iter().all(|y| [FILL, BACKGROUND, ACCENT].contains(&panel.at(x, *y))));
                assert_eq!([panel.at(x, 12.5), panel.at(x, 51.5)], [LINE, SURFACE]);
            }
        }
    }
}

// Given: an image that fills the window and a video, in both modes of the panel; a folder with both, the cursor held where
// the timeline of the video is.
// Expected: the panel of the image is 40 high, its buttons look like those of the video and are as far from the lower
// edge of the window. In the `hover` mode only these 40 bring the panel up, and it goes and comes back with the files.
#[test]
fn i__panel_without_timeline_is_lower() {
    const LARGE_IMAGE: &str = "image_larger_than_window.png";
    let is_panel = |app: &mut App| {
        let shot = app.shot();
        [0.5, 1.5, 39.5].map(|y| shot.at((640.0, PANEL_OF_IMAGE + y))) == [LINE, SURFACE, SURFACE]
    };
    let (image, video) = (App::open(LARGE_IMAGE).shot(), App::open(VIDEO).shot());
    let end = PANEL_OF_IMAGE;
    assert_eq!(image.at((640.0, end + 0.5)), LINE);
    assert!(![LINE, SURFACE, BACKGROUND].contains(&image.at((640.0, end - 0.5))), "the picture does not reach it");
    for (x, y) in (1..80).flat_map(|x| (0..40).map(move |y| (x as f32 + 0.25, end + y as f32 + 0.25))) {
        assert_eq!(image.at((x, y)), video.at((x + 40.0, y)), "{x} {y}");
    }

    let folder = Folder::new();
    folder.copy(LARGE_IMAGE, "a.png");
    folder.copy(VIDEO, "b.mp4");
    let mut app = Setup::new(launch_in(&folder.path(""), "a.png")).config(hover()).start();
    app.move_to((640.0, end - 2.0));
    app.wait(0.5);
    assert!(!is_panel(&mut app));
    app.move_to((640.0, end + 2.0));
    app.wait(0.35);
    assert!(is_panel(&mut app));
    app.move_to((640.0, end - 2.0));
    app.wait(0.35);
    assert!(!is_panel(&mut app));
    for (key, name, has_panel) in [("lshift+.", "b.mp4", true), ("lshift+,", "a.png", false)] {
        app.key(key);
        app.wait_until(|app| app.file() == name);
        app.settle();
        app.wait(0.4);
        assert_eq!(is_panel(&mut app), has_panel, "{name}");
    }
}

// Given: the play/pause and the repeat button clicked, and the keys of the same actions pressed.
// Expected: they do the same: playing stops and goes on from there, repeating turns on and off. The first button shows
// what it would do and is lit while the file is paused, the second one is lit while repeating is on.
#[test]
fn i__buttons_play_pause_and_repeat() {
    for (toggle, repeat) in [
        ((|app| app.click(PLAY_PAUSE)) as fn(&mut App), (|app| app.click(REPEAT)) as fn(&mut App)),
        (|app| app.key("space"), |app| app.key("r")),
    ] {
        let mut app = App::open(VIDEO);
        app.wait(0.5);
        // The icon for pausing has two bars with a gap, the one for playing is a triangle.
        let shows_pause = |app: &mut App| {
            app.move_to((640.0, 300.0));
            let panel = panel(app);
            let shows_pause = panel.at(20.0, 32.0) == SURFACE;
            assert!(shows_pause || panel.at(20.0, 32.0) == TEXT);
            assert_eq!(panel.is_lit(PLAY_PAUSE.0), !shows_pause);
            shows_pause
        };
        assert!(shows_pause(&mut app));
        toggle(&mut app);
        assert!(!app.is_playing() && !shows_pause(&mut app));
        assert_eq!(app.loudness(0.5), 0.0);
        assert_near(app.position(), 0.5, 0.03);
        toggle(&mut app);
        assert!(app.is_playing() && shows_pause(&mut app));
        assert!(app.loudness(0.5) > 0.1);
        assert_near(app.position(), 1.0, 0.03);

        // A point on the horizontal line of the icon.
        for (repeats, color) in [(false, DIM), (true, TEXT), (false, DIM)] {
            assert_eq!(app.player(|player| player.settings().repeats), repeats);
            app.move_to((640.0, 300.0));
            let panel = panel(&mut app);
            assert_eq!((panel.at(139.0, 27.25), panel.is_lit(REPEAT.0)), (color, repeats));
            repeat(&mut app);
        }
    }
}

// Given: a folder of a video, an image, a sound file and another video, the first one open; the buttons for the
// previous and the next file and their keys; a button pressed and released beside it.
// Expected: each opens the file before or after the open one. The release beside it does nothing.
#[test]
fn i__previous_and_next_open_other_files() {
    let folder = Folder::new();
    let files = [(VIDEO, "a.mp4"), (IMAGE, "b.png"), (AUDIO, "c.flac"), (SILENT, "d.mp4")];
    files.iter().for_each(|(file, name)| folder.copy(file, name));
    let mut app = Setup::new(launch_in(&folder.path(""), "a.mp4")).start();
    let click = |app: &mut App, place: usize| {
        let first = if app.player(|player| player.is_still()) { PLAY_PAUSE } else { PREVIOUS };
        app.click((first.0 + 40.0 * place as f32, first.1));
    };
    for by_key in [false, true] {
        for (place, key, names) in
            [(1, "lshift+.", ["b.png", "c.flac", "d.mp4"]), (0, "rshift+,", ["c.flac", "b.png", "a.mp4"])]
        {
            for name in names {
                app.wait_until(|app| {
                    let first = if app.player(|player| player.is_still()) { PLAY_PAUSE.0 } else { PREVIOUS.0 };
                    panel(app).neighbours(first)[place]
                });
                if by_key {
                    app.key(key)
                } else {
                    click(&mut app, place)
                }
                app.wait_until(|app| app.file() == name);
                app.settle();
            }
        }
    }
    app.drag(NEXT, (NEXT.0 + 40.0, NEXT.1));
    app.release(Left);
    app.wait(0.1);
    assert_eq!(app.file(), "a.mp4");
}

// Given: a folder of three images, opened at the first, the middle and the last one; a folder of one image; files that
// appear and disappear while an image is open.
// Expected: the previous button is dimmed at the first file, the next button at the last one, and there neither the
// button nor its key does anything.
#[test]
fn i__button_is_dimmed_at_first_and_last_file() {
    let folder = Folder::new();
    fs::create_dir(folder.path("one")).unwrap();
    let copy = |name: &str| folder.copy(IMAGE, name);
    ["a.png", "b.png", "c.png", "one/b.png"].into_iter().for_each(copy);
    let first = PLAY_PAUSE.0;
    for (name, bright) in
        [("a.png", [false, true]), ("b.png", [true; 2]), ("c.png", [true, false]), ("one/b.png", [false; 2])]
    {
        let mut app = Setup::new(launch_in(&folder.path(""), name)).start();
        app.wait_until(|app| panel(app).neighbours(first) == bright);
        let name = app.file();
        for (is_bright, x, key) in [(bright[0], first, "lshift+,"), (bright[1], first + 40.0, "lshift+.")] {
            if !is_bright {
                app.click((x, SLIDERS));
                app.key(key);
                app.wait(0.05);
                assert_eq!(app.file(), name);
            }
        }
    }
    let mut app = Setup::new(launch_in(&folder.path("one"), "b.png")).start();
    copy("one/a.png");
    app.wait_until(|app| panel(app).neighbours(first) == [true, false]);
    copy("one/c.png");
    app.wait_until(|app| panel(app).neighbours(first) == [true; 2]);
    fs::remove_file(folder.path("one/a.png")).unwrap();
    app.wait_until(|app| panel(app).neighbours(first) == [false, true]);
}

// Given: a sound muted at two volumes, and one whose volume is 0.
// Expected: the number and the slider stay as they are and the speaker is crossed out, also when the volume changes
// meanwhile.
#[test]
fn i__muted_sound_keeps_its_volume() {
    let mut app = App::open(AUDIO);
    // The icon, and the slider with its number.
    let (icon, slider) = ((840.0..868.0, PANEL + 20.0..PANEL + 44.0), (868.0..1050.0, PANEL + 14.0..PANEL + 50.0));
    let loud = app.shot();
    app.key("m");
    let muted = app.shot();
    assert!(!muted.is_same(&loud, icon.clone()) && muted.is_same(&loud, slider.clone()));
    assert_eq!((app.volume(), app.loudness(0.3)), (100.0, 0.0));
    app.key("k");
    let changed = app.shot();
    assert!(changed.is_same(&muted, icon.clone()) && !changed.is_same(&muted, slider));
    assert_eq!((app.volume(), app.loudness(0.3)), (102.0, 0.0));
    app.key("m");
    assert!(app.shot().is_same(&loud, icon.clone()) && app.loudness(0.3) > 0.1);
    app.click((VOLUME, SLIDERS));
    assert!(app.shot().is_same(&muted, icon));
}

// Given: a video between two others, the cursor over each button; repeating switched on; the only file of a folder; a
// slider dragged over a button.
// Expected: the button under the cursor and no other one is highlighted, with a bright icon. A lit button stays as it
// is, a dimmed one too, and nothing is highlighted during the drag.
#[test]
fn i__button_under_cursor_is_highlighted() {
    let folder = Folder::new();
    ["a.mp4", "b.mp4", "c.mp4", "one/a.mp4"].iter().for_each(|name| {
        fs::create_dir_all(folder.path("one")).unwrap();
        folder.copy(VIDEO, name);
    });
    let mut app = Setup::new(launch_in(&folder.path(""), "b.mp4")).start();
    app.wait_until(|app| panel(app).neighbours(PREVIOUS.0) == [true; 2]);
    let buttons = [PLAY_PAUSE, PREVIOUS, NEXT, REPEAT];
    let grounds = |app: &mut App| {
        let panel = panel(app);
        buttons.map(|(x, _)| [BESIDE_ICON, -BESIDE_ICON].map(|by| panel.at(x + by, 50.0))).map(|[left, right]| {
            assert_eq!(left, right);
            left
        })
    };
    for (place, button) in buttons.into_iter().enumerate() {
        app.move_to(button);
        let mut expected = [SURFACE; 4];
        expected[place] = RAISED;
        assert_eq!(grounds(&mut app), expected);
    }
    assert_eq!(panel(&mut app).at(139.0, 27.25), TEXT);
    app.click(REPEAT);
    assert_eq!(grounds(&mut app), [SURFACE, SURFACE, SURFACE, FILL]);
    app.drag((VOLUME, SLIDERS), NEXT);
    assert_eq!(grounds(&mut app), [SURFACE, SURFACE, SURFACE, FILL]);
    app.release(Left);
    assert_eq!(grounds(&mut app), [SURFACE, SURFACE, RAISED, FILL]);

    let mut app = Setup::new(launch_in(&folder.path("one"), "a.mp4")).start();
    app.wait_until(|app| panel(app).neighbours(PREVIOUS.0) == [false; 2]);
    app.move_to(NEXT);
    assert_eq!((grounds(&mut app), panel(&mut app).neighbours(PREVIOUS.0)), ([SURFACE; 4], [false; 2]));
}

// ---- the sliders

// Given: each slider pressed away from its handle, then moved without releasing, then released and the cursor moved on.
// Expected: the handle is at the pressed point at once, goes on to the cursor and stays at the point of release, and
// the picture, the loudness and the speed already follow it while it is held.
#[test]
fn i__press_moves_handle_and_goes_on_as_drag() {
    let mut app = App::open(VIDEO);
    app.move_to((960.0, TIMELINE));
    app.press(Left);
    for (x, color) in [(960.0, YELLOW), (320.0, GREEN), (800.0, BLUE), (100.0, RED), (640.0, BLUE)] {
        app.move_to((x, TIMELINE));
        assert_near(played(&mut app), x.into(), 1.0);
        assert_near(app.position(), f64::from(x) / 320.0, 0.01);
        assert_color(app.shot().at((640.0, 300.0)), color);
    }
    app.release(Left);
    app.move_to((1000.0, TIMELINE));
    assert_near(played(&mut app), 640.0, 1.0);
    app.wait(0.5);
    assert_near(app.position(), 2.5, 0.03);

    app.seek(0.0);
    let normal = app.loudness(0.2);
    app.drag((VOLUME + 90.0, SLIDERS), (VOLUME + 90.0, SLIDERS));
    assert_near(handle(&mut app, VOLUME), 90.0, 1.0);
    app.move_to((VOLUME + 24.0, SLIDERS));
    assert_near(handle(&mut app, VOLUME), 24.0, 1.0);
    app.wait(0.1);
    assert_near(app.loudness(0.2).into(), f64::from(normal) / 2.0, 0.03);
    app.release(Left);
    app.move_to((VOLUME + 5.0, SLIDERS));
    assert_near(handle(&mut app, VOLUME), 24.0, 1.0);

    // The speed goes by steps, this is the place of 200%.
    app.drag((SPEED + 76.0, SLIDERS), (SPEED + 76.0, SLIDERS));
    assert_near(handle(&mut app, SPEED), 76.0, 1.0);
    app.move_to((SPEED + 120.0, SLIDERS));
    assert_near(handle(&mut app, SPEED), 120.0, 1.0);
    let start = app.position();
    app.wait(0.4);
    assert_near(app.position() - start, 1.2, 0.05);
    app.release(Left);
    app.move_to((SPEED + 5.0, SLIDERS));
    assert_near(handle(&mut app, SPEED), 120.0, 1.0);
}

// Given: each slider dragged with the cursor to the corners of the window and out of it, past both ends of the slider.
// Expected: the drag goes on until the release, and the handle is as far as the cursor is, no further than the ends.
#[test]
fn i__drag_goes_anywhere() {
    let mut app = App::open(VIDEO);
    app.drag((VOLUME + 10.0, SLIDERS), (VOLUME + 24.0, HEIGHT - 1.0));
    assert_eq!(app.volume(), 50.0);
    for (x, y, volume) in
        [(48.0, 300.0, 100.0), (72.0, 8.0, 150.0), (2000.0, -900.0, 250.0), (-2000.0, 90.0, 0.0), (24.0, 0.0, 50.0)]
    {
        app.move_to((VOLUME + x, y));
        assert_eq!(app.volume(), volume, "at {x} {y}");
    }
    app.release(Left);
    app.move_to((VOLUME + 72.0, SLIDERS));
    assert_eq!(app.volume(), 50.0);

    app.drag((SPEED + 10.0, SLIDERS), (SPEED + 33.0, 168.0));
    assert_eq!(app.speed(), 1.0);
    app.move_to((0.0, 168.0));
    assert_eq!(app.speed(), 0.25);
    app.move_to((SPEED + 33.0, 0.0));
    app.release(Left);

    app.move_to((100.0, TIMELINE));
    app.press(Left);
    for (x, y, position) in
        [(640.0, 68.0, 2.0), (960.0, 1100.0, 3.0), (-300.0, 300.0, 0.0), (3000.0, 9.0, 4.0), (320.0, 500.0, 1.0)]
    {
        app.move_to((x, y));
        assert_near(app.position(), position, 0.01);
        assert_near(played(&mut app), f64::from(x).clamp(0.0, 1280.0), 1.0);
    }
    app.wait(0.2);
    assert_near(app.position(), 1.0, 0.01);
    app.release(Left);
    app.wait(0.2);
    assert_near(app.position(), 1.2, 0.03);
}

// Given: a playing and a paused video with sound, the timeline of each dragged, held for a second and released.
// Expected: while held, nothing sounds and the position stands still. Then the first plays on from there, the second
// stands.
#[test]
fn i__dragged_timeline_holds_file() {
    for is_paused in [false, true] {
        let mut app = App::open(VIDEO);
        app.wait(0.3);
        if is_paused {
            app.click(PLAY_PAUSE);
        }
        app.drag((100.0, TIMELINE), (640.0, TIMELINE));
        // What was on its way to the sound card fades out.
        app.wait(0.05);
        assert_eq!(app.loudness(1.0), 0.0);
        assert_near(app.position(), 2.0, 0.01);
        app.release(Left);
        assert_eq!(app.is_playing(), !is_paused);
        assert_eq!(app.loudness(0.5) == 0.0, is_paused);
        assert_near(app.position(), if is_paused { 2.0 } else { 2.5 }, 0.03);
    }
}

// Given: a video with a keyframe every 10 seconds whose decoding takes time; its timeline clicked, pressed and held,
// released right after a move, and dragged further.
// Expected: only what is dragged shows the keyframe before the exact picture. A click seeks once.
#[test]
fn i__click_seeks_and_moving_press_drags() {
    let made = Made { cost: std::time::Duration::from_micros(500), ..Made::default() };
    let counts = made.counts.clone();
    let mut app = Setup::of(SILENT).change(move |_| made.open()).start();
    app.key("space");
    let x = |time: f64| (time / 60.0 * f64::from(WIDTH)) as f32;
    // The pictures that are shown until the right one is there.
    let shown = |app: &mut App| {
        let mut shown = Vec::new();
        let start = std::time::Instant::now();
        while !app.player(|player| player.is_ready()) || shown.is_empty() {
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            let number = app.player(|player| number(&player.picture().unwrap()));
            if shown.last() != Some(&number) {
                shown.push(number);
            }
        }
        let last = app.player(|player| number(&player.picture().unwrap()));
        if shown.last() != Some(&last) {
            shown.push(last);
        }
        shown
    };
    let has_keyframe = |shown: &[usize]| shown.iter().any(|number| *number > 0 && number % 250 == 0);

    app.move_at_once((x(18.0), TIMELINE));
    app.press_at_once(Left, 1, false);
    let on_press = shown(&mut app);
    assert!(!has_keyframe(&on_press) && on_press.last().unwrap().abs_diff(450) <= 1, "{on_press:?}");
    let decoded = || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        Counts::take(&counts.decoded)
    };
    // Until what follows the picture is decoded too.
    while decoded() > 0 {}
    app.release_at_once(Left);
    app.settle();
    assert_eq!(decoded(), 0);

    app.press_at_once(Left, 1, false);
    app.move_at_once((x(37.0), TIMELINE));
    app.release_at_once(Left);
    let released = shown(&mut app);
    assert!(released.last().unwrap().abs_diff(925) <= 1, "{released:?}");

    app.press_at_once(Left, 1, false);
    app.move_at_once((x(58.0), TIMELINE));
    let dragged = shown(&mut app);
    assert!(has_keyframe(&dragged) && dragged.last().unwrap().abs_diff(1450) <= 1, "{dragged:?}");
    assert_near(app.position(), 58.0, 0.05);
}

// Given: files played with a volume and a speed of the config, both changed; clicks with the right button on each
// slider, on the timeline and on a button, one that is released elsewhere, one under the file tree, one while the
// slider is dragged and one while the sound is muted.
// Expected: the player starts with the values of the config and sounds so. A click on the volume or the speed sets that
// one to the value of the config, nothing else does anything, and a muted sound stays muted.
#[test]
fn i__config_gives_first_volume_and_speed() {
    let config = |volume: f64| {
        behaviour(&format!(
            r#"{{ "panelModeCycle": ["always"] }}, {{ "defaultVolume": {volume} }}, {{ "defaultSpeed": 150 }}"#
        ))
    };
    let normal = App::open(AUDIO).loudness(0.3);
    let mut app = App::open_with(AUDIO, config(50.0));
    assert_eq!((app.volume(), app.speed()), (50.0, 1.5));
    assert_near(app.loudness(0.3).into(), f64::from(normal) / 2.0, 0.02);
    assert_near(app.position(), 0.45, 0.02);

    let mut app = App::open_with(VIDEO, config(40.0));
    app.click((VOLUME + 90.0, SLIDERS));
    app.click((SPEED + 10.0, SLIDERS));
    let (volume, speed, position) = (app.volume(), app.speed(), app.position());
    assert!(volume > 180.0 && speed == 0.5);
    app.click_with(Right, (960.0, TIMELINE));
    app.click_with(Right, PLAY_PAUSE);
    app.click_with(Right, (VOLUME - 22.0, SLIDERS));
    for to in [(SPEED + 20.0, SLIDERS), (VOLUME + 20.0, 500.0)] {
        app.move_to((VOLUME + 20.0, SLIDERS));
        app.press(Right);
        app.move_to(to);
        app.release(Right);
    }
    assert_eq!((app.volume(), app.speed(), app.is_playing()), (volume, speed, true));
    assert_near(app.position(), position, 0.01);
    app.click_with(Right, (VOLUME + 110.0, SLIDERS));
    assert_eq!((app.volume(), app.speed()), (40.0, speed));
    app.click_with(Right, (SPEED + 110.0, SLIDERS));
    assert_eq!((app.volume(), app.speed()), (40.0, 1.5));

    app.click((VOLUME + 90.0, SLIDERS));
    app.key("m");
    app.click_with(Right, (VOLUME + 110.0, SLIDERS));
    assert_eq!((app.volume(), app.settings().is_muted), (40.0, true));
    app.drag((VOLUME + 10.0, SLIDERS), (VOLUME + 96.0, SLIDERS));
    app.press(Right);
    app.release(Right);
    assert_eq!(app.volume(), 200.0);

    // In a window this low the file tree covers a part of the panel.
    let mut app = Setup::of(VIDEO).config(config(40.0)).size(608.0, 300.0).start();
    let on_slider = (264.0, 300.0 - 52.0 + 26.0);
    app.click(on_slider);
    app.key("tab");
    app.click_with(Right, on_slider);
    assert_eq!(app.volume(), 125.0);
    app.key("tab");
    app.click_with(Right, on_slider);
    assert_eq!(app.volume(), 40.0);
}

// Given: the volume and the speed slider pressed at their ends, the speed slider dragged over its whole length pixel by
// pixel.
// Expected: the volume goes from 0% to 250% and is that loud, the speed from 25% to 300% in steps of 25. At 0 nothing
// is heard and the file goes on.
#[test]
fn i__sliders_have_their_ranges() {
    let mut app = App::open(AUDIO);
    let normal = f64::from(app.loudness(0.3));
    app.click((VOLUME + 120.0, SLIDERS));
    assert_eq!(app.volume(), 250.0);
    app.wait(0.05);
    assert_near(app.loudness(0.3).into(), normal * 2.5, 0.03);
    app.click((VOLUME, SLIDERS));
    assert_eq!(app.volume(), 0.0);
    app.wait(0.05);
    assert_eq!(app.loudness(0.3), 0.0);
    assert_near(app.position(), 1.0, 0.03);

    app.move_to((SPEED, SLIDERS));
    app.press(Left);
    let mut met = vec![app.speed()];
    for x in 1..=120 {
        app.move_to((SPEED + x as f32, SLIDERS));
        met.push(app.speed());
    }
    met.dedup();
    assert_eq!(met, (1..=12).map(|step| f64::from(step) * 0.25).collect::<Vec<_>>());
}

// Given: a video played for two seconds; the cursor away from the panel, over several places of it and above it; the
// volume and the speed at the ends of their sliders.
// Expected: the timeline is always the 12 upper pixels of the panel along its whole length, the first of them is a line.
// The numbers stand where the
// mockup has them, the volume without a percent sign, the speed always with an x and two digits after the point.
#[test]
fn i__timeline_and_numbers_are_as_in_mockup() {
    let mut app = App::open(VIDEO);
    app.key("space");
    app.seek(2.0);
    for y in [-60.0, -5.0, 6.0, 13.0, 20.0, 51.0] {
        app.move_to((640.0, PANEL + y));
        let shot = app.shot();
        // Beside the handle.
        for (x, color) in
            [(1.0, FILL), (300.0, FILL), (600.0, FILL), (680.0, BACKGROUND), (900.0, BACKGROUND), (1279.0, BACKGROUND)]
        {
            let column = [0.5, 1.5, 11.5, 12.5].map(|y| shot.at((x, PANEL + y)));
            assert_eq!(column, [LINE, color, color, LINE], "{x} {y}");
        }
    }
    let usual = app.shot();
    for (from, to, left, right) in [(1004.0, 1046.0, 1013.0, 1037.5), (1218.0, 1280.0, 1225.0, 1267.5)] {
        usual.assert_drawn((from..to, PANEL + 14.0..HEIGHT), SURFACE, [left, PANEL + 26.5, right, PANEL + 37.5], 0.5);
    }
    // One digit, and three of them.
    for (x, digits) in [(VOLUME, 1.0), (VOLUME + 120.0, 3.0)] {
        app.click((x, SLIDERS));
        let [left, _, right, _] = app.shot().extent((1004.0..1046.0, PANEL + 14.0..HEIGHT), SURFACE).unwrap();
        assert_near((right - left).into(), digits * 8.65 - 1.5, 1.2);
    }
    // Five characters each; the x, the point and the last zero of 3.00 stay.
    for (x, stays) in [(SPEED, 0.0..8.6), (SPEED + 120.0, 35.0..44.0)] {
        app.click((x, SLIDERS));
        let shot = app.shot();
        let is_same = |x: Range<f32>| shot.is_same(&usual, (1224.0 + x.start..1224.0 + x.end, PANEL + 14.0..HEIGHT));
        assert!(is_same(0.0..8.6) && is_same(17.3..25.9) && is_same(stays) && !is_same(8.65..17.3));
    }
}

// Given: windows from 700 to 396 wide, and one a pixel narrower than the one where the numbers have room.
// Expected: the sliders are 120 long down to 608, 60 from 488 on, and in between in proportion. Below 488 there are no
// numbers.
#[test]
fn i__sliders_shrink_in_narrow_window() {
    for (width, length) in [(700.0, 120.0), (608.0, 120.0), (548.0, 90.0), (488.0, 60.0), (440.0, 60.0), (396.0, 60.0)]
    {
        let panel = narrow(VIDEO, width);
        let edge = if width >= 488.0 { 12.0 + 58.0 } else { 12.0 };
        let (start, end) = (width - edge - length, width - edge);
        assert_eq!([panel.at(start - 9.0, 32.0), panel.at(end + 1.0, 32.0)], [SURFACE; 2], "{width}");
        assert_eq!([panel.at(start + 2.0, 32.0), panel.at(end - 2.0, 32.0)], [FILL, BACKGROUND], "{width}");
        // The handle at 100%: 75 of the 275 from 25% to 300%.
        assert_eq!(panel.at(start + length * 75.0 / 275.0, 25.0), TEXT, "{width}");
    }
    let panel = narrow(VIDEO, 488.0);
    assert!(panel.has_drawing(266.0..306.0, 22.0..42.0) && panel.has_drawing(422.0..476.0, 22.0..42.0));
    // Without numbers the volume ends where the icon of the speed begins.
    let panel = narrow(VIDEO, 487.0);
    assert_eq!([panel.at(473.0, 32.0), panel.at(357.0, 32.0)], [BACKGROUND; 2]);
    assert!(!panel.has_drawing(476.0..486.0, 14.0..46.0) && !panel.has_drawing(360.0..370.0, 14.0..46.0));
}

// ---- the time

/// Where the time has got after so many characters: 8.65 wide each, from 176 on.
fn after(characters: f32) -> f32 {
    176.0 + 8.65 * characters
}

// Given: a file of 4 s, of 90 s and of unknown duration at several places.
// Expected: the position and the duration stand after the buttons, where the mockup has them, the position as
// long as the duration, both without parts of a second; without a duration there is the position and the note.
#[test]
fn i__time_is_shown_after_buttons() {
    let mut app = App::open(VIDEO);
    let start = app.shot();
    let is_same = |shot: &Shot, other: &Shot, x: Range<f32>| shot.is_same(other, (x, PANEL + 14.0..HEIGHT));
    app.wait(0.9);
    assert!(is_same(&app.shot(), &start, 165.0..700.0));
    app.wait(1.2);
    let later = app.shot();
    assert!(!is_same(&later, &start, 165.0..211.0) && is_same(&later, &start, 211.0..700.0));
    let shown = panel(&mut app);
    shown.assert_drawn(165.0..211.0, [after(0.0) + 0.5, after(4.0) - 0.5, 26.5, 37.5]);
    shown.assert_drawn(211.0..800.0, [after(5.0) + 0.5, after(9.0) - 0.5, 26.5, 37.5]);
    assert_eq!(later.brightest((165.0..211.0, PANEL + 14.0..HEIGHT)), TEXT[1]);
    assert!(later.brightest((after(5.0)..300.0, PANEL + 14.0..HEIGHT)).abs_diff(DIM[1]) <= 6);
    app.wait(3.0);
    // 0:04 0:04
    let shot = app.shot();
    let digit = |character: f32| {
        shot.extent((after(character)..after(character + 1.0), PANEL + 14.0..HEIGHT), SURFACE).unwrap()
    };
    assert_near((digit(8.0)[0] - digit(3.0)[0]).into(), 5.0 * 8.65, 1.0);

    let mut app = App::open(ENDLESS);
    app.wait(1.1);
    let shown = panel(&mut app);
    shown.assert_drawn(165.0..211.0, [after(0.0) + 0.5, after(4.0) - 0.5, 26.5, 37.5]);
    shown.assert_drawn(211.0..800.0, [after(5.0) + 1.0, after(15.0), 26.5, 37.5]);
    let brightest = shown.0.brightest((211.0..310.0, PANEL + 24.0..PANEL + 40.0));
    assert!((0x70..=DIM[1]).contains(&brightest), "{brightest}");
    assert!(!panel(&mut App::open(VIDEO)).has_drawing(256.0..800.0, 14.0..52.0));
}

/// A video that is as long as this, at this place, of which nothing is ever decoded there.
fn time_of(position: f64, duration: Option<f64>) -> f32 {
    let made = Made::default();
    let change = move |_| pdplay_engine::file::Opened { duration, ..made.open() };
    let mut app = Setup::of(SILENT).change(change).start();
    app.key("space");
    app.seek(position);
    app.wait(0.02);
    let panel = panel(&mut app);
    let [left, _, right, _] = panel.0.extent((165.0..800.0, PANEL + 14.0..PANEL + 50.0), SURFACE).unwrap();
    assert_near(left.into(), after(0.0).into(), 2.0);
    (right - after(0.0)) / 8.65
}

// Given: durations from seconds to many hours.
// Expected: hours are there only when the duration has them, and nothing has more digits before the minutes than it
// needs. The position is written as long as the duration.
#[test]
fn i__time_is_as_long_as_duration_needs() {
    // The number of characters without the space is twice that of the duration.
    for (duration, text) in [
        (4.0, "0:04"),
        (307.0, "5:07"),
        (760.0, "12:40"),
        (3599.9, "59:59"),
        (3600.0, "1:00:00"),
        (36_000.0, "10:00:00"),
    ] {
        for position in [0.0, 3.0] {
            assert_near(time_of(position, Some(duration)).into(), 2.0 * text.len() as f64 + 1.0, 0.2);
        }
    }
}

// Given: files of several lengths, at their start and near their end.
// Expected: marks at every multiple of the smallest step that leaves 8 pixels, 3 high; those of the next two steps are 5
// and 9 high. The highest are brighter, and all are brighter in the played part.
#[test]
fn i__timeline_has_marks_at_round_times() {
    const HOUR: u32 = 3600;
    for (duration, steps) in [
        (4.5, [1, 5, 15]),
        (90.0, [1, 5, 15]),
        (300.0, [5, 15, 60]),
        (7500.0, [60, 300, 900]),
        (100_000.0, [900, HOUR, 4 * HOUR]),
        (2_000_000.0, [4 * HOUR, 24 * HOUR, u32::MAX]),
    ] {
        let made = Made::default();
        let change = move |_| pdplay_engine::file::Opened { duration: Some(duration), ..made.open() };
        let mut app = Setup::of(SILENT).change(change).start();
        app.key("space");
        for (position, usual, high) in [(0.0, FILL, DIM), (duration * 0.99, DIM, TEXT)] {
            app.seek(position);
            app.wait(0.02);
            let panel = panel(&mut app);
            let ground = if position == 0.0 { BACKGROUND } else { FILL };
            let shown = if position == 0.0 { 8..1280 } else { 0..1260 };
            let mut marks = vec![None; 1280];
            for time in (steps[0]..).step_by(steps[0] as usize).take_while(|time| f64::from(*time) < duration) {
                let is_of = |step: u32| time % step == 0;
                let (height, color) = match (is_of(steps[1]), is_of(steps[2])) {
                    (_, true) => (9.0, high),
                    (true, _) => (5.0, usual),
                    _ => (3.0, usual),
                };
                marks[(f64::from(time) / duration * 1280.0) as usize] = Some((height, color));
            }
            for x in shown {
                let (height, color) = marks[x].unwrap_or((0.0, ground));
                let column = [12.0 - height - 0.5, 12.0 - height, 11.5].map(|y| panel.at(x as f32 + 0.25, y));
                let first = if height == 0.0 { LINE } else { color };
                assert_eq!(column, [ground, first, color], "{duration} at {x}");
            }
        }
    }
}

/// The edges of the box with the time at the cursor: left, right, and top and bottom from the panel.
fn time_box(app: &mut App) -> Option<[f32; 4]> {
    let panel = panel(app);
    let is_box = |x: f32, y: f32| panel.at(x, y) == SURFACE;
    // Above the text and beside it.
    let row: Vec<f32> = (0..panel.0.size.0 as i32 * 2).map(|x| x as f32 / 2.0).filter(|x| is_box(*x, -31.0)).collect();
    let (first, last) = (*row.first()?, *row.last()?);
    let column: Vec<f32> = (-120..0).map(|y| y as f32 / 2.0).filter(|y| is_box((first + last) / 2.0, *y)).collect();
    // The frame is 1 wide.
    Some([first - 1.0, last + 1.5, column[0] - 1.0, column[column.len() - 1] + 1.5])
}

#[track_caller]
fn assert_box(app: &mut App, left: f32) {
    // 4 characters of 8.65 and 8 on both sides.
    let (expected, actual) = ([left, left + 50.6, -36.0, -8.0], time_box(app).expect("there is no box"));
    assert!(
        actual.iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() <= 1.0),
        "{actual:?} {expected:?}"
    );
}

// Given: a sound of 90 s; the cursor over the timeline, at its ends, beside it, dragging it and dragging another
// slider; windows of several widths; the panel on hover.
// Expected: the time at the cursor is in a box 28 high, 8 above the timeline, 8 around the text, centered on the cursor
// but whole inside the window, and a line goes from it to the lower edge of the timeline, only while the cursor is over the timeline or drags it.
#[test]
fn i__time_at_cursor_is_shown_above_timeline() {
    let mut app = App::open(LONG_AUDIO);
    assert_eq!(time_box(&mut app), None);
    for y in [0.0, 6.0, 11.5] {
        app.move_to((820.0, PANEL + y));
        assert_box(&mut app, 820.0 - 25.3);
    }
    let shot = app.shot();
    let brightest = |from: f32, to: f32| shot.brightest((802.5..837.5, PANEL + from..PANEL + to));
    assert_eq!(brightest(-35.0, -9.0), TEXT[1]);
    // The baseline is 19 below the upper edge of the box.
    let is_empty = |from: f32, to: f32| brightest(from, to) == SURFACE[1];
    assert!(is_empty(-35.0, -28.0) && brightest(-18.0, -17.0) > 0xc0 && is_empty(-16.0, -9.0));
    assert!(
        [-7.5, 0.0, 11.5].iter().all(|y| shot.at((820.5, PANEL + y)) == TEXT) && shot.at((820.5, PANEL + 12.5)) == LINE
    );
    for (x, y) in [(820.0, -10.0), (820.0, 13.0), (900.0, 32.0)] {
        app.move_to((x, PANEL + y));
        assert_eq!(time_box(&mut app), None, "{x} {y}");
    }

    // At the ends the box stays while the time changes, a second is 14.2 wide.
    let mut at = |x: f32| {
        app.move_to((x, TIMELINE));
        assert_box(&mut app, if x < 640.0 { 0.0 } else { WIDTH - 50.6 });
        app.shot()
    };
    let is_same = |one: &Shot, other: &Shot, x: Range<f32>| one.is_same(other, (x, PANEL - 36.0..PANEL - 8.0));
    let (start, still, second) = (at(0.0), at(13.0), at(15.0));
    assert!(
        is_same(&start, &still, 0.0..51.0)
            && !is_same(&start, &second, 0.0..51.0)
            && is_same(&start, &second, 0.0..32.0)
    );
    assert!(!is_same(&at(1278.0), &at(1279.0), 1229.0..1280.0));
    app.leave_window(false);
    assert_eq!(time_box(&mut app), None);

    // Dragged from anywhere, but not with another slider.
    app.drag((640.0, TIMELINE), (400.0, SLIDERS));
    assert_box(&mut app, 400.0 - 25.3);
    for (at, left) in [((700.0, 368.0), 700.0 - 25.3), ((-500.0, 9.0), 0.0), ((3000.0, 900.0), WIDTH - 50.6)] {
        app.move_to(at);
        assert_box(&mut app, left);
    }
    app.move_to((700.0, 368.0));
    app.release(Left);
    assert_eq!(time_box(&mut app), None);
    app.drag((VOLUME + 10.0, SLIDERS), (VOLUME + 40.0, TIMELINE));
    assert_eq!(time_box(&mut app), None);
    app.release(Left);

    for width in [608.0, 396.0] {
        let mut app = Setup::of(LONG_AUDIO).size(width, 400.0).start();
        app.move_to((200.0, 400.0 - 46.0));
        assert_box(&mut app, 200.0 - 25.3);
    }
    let mut app = App::open_with(LONG_AUDIO, hover());
    app.move_to((820.0, TIMELINE));
    assert_eq!(time_box(&mut app), None);
    app.wait(0.4);
    assert_box(&mut app, 820.0 - 25.3);
}

// Given: a playing video of unknown duration, the cursor coming up to its timeline, pressing and dragging.
// Expected: in the place of the timeline there are slanted lines, 12 high, and no played part. It does not change, and the file goes on as if nothing happened.
#[test]
fn i__timeline_of_unknown_duration_is_hatched() {
    let mut app = App::open(ENDLESS);
    app.wait(0.5);
    let before = app.shot();
    for y in [40.0, 20.0, 7.0] {
        app.move_to((644.0, PANEL + y));
        assert!(app.shot().is_same(&before, (0.0..WIDTH, PANEL - 40.0..HEIGHT)), "at {y}");
    }
    app.press(Left);
    app.move_to((960.0, TIMELINE));
    assert!(app.loudness(0.5) > 0.1);
    app.release(Left);
    assert_near(app.position(), 1.0, 0.03);
    let panel = panel(&mut app);
    assert!(panel.is_hatched() && (0..1280).all(|x| panel.at(x as f32, 12.5) == LINE));
}

// Given: videos with and without sound and one of unknown duration, in windows where a little more and a little less
// than 24 pixels are left between the time and the next control, and in the narrow ones of the mockup.
// Expected: the time is there only with 24 pixels or more; without a duration the position stays when its note has no
// room.
#[test]
fn i__time_needs_24_pixels() {
    // The icon of the volume starts 436 from the right edge in a wide window, that of the speed 222.
    let end = |name: &str, width: f32, right: f32| {
        let part = (165.0..width - right - 13.0, 400.0 - 38.0..400.0 - 2.0);
        narrow(name, width).0.extent(part, SURFACE).map(|[_, _, end, _]| end)
    };
    for (name, right, length) in [(VIDEO, 436.0, 9.0), (ENDLESS, 436.0, 15.0)] {
        // The text has a little space around its last character.
        let narrowest = after(length) + 24.0 + right;
        let shown = end(name, narrowest + 2.0, right).unwrap();
        assert!((after(length) - 3.0..=after(length)).contains(&shown), "{name}: {shown}");
        let shown = end(name, narrowest - 2.0, right);
        if name == ENDLESS {
            assert_near(shown.unwrap().into(), after(4.0).into(), 1.5);
        } else {
            assert_eq!(shown, None);
        }
    }
    // Without the volume it stands closer to the edge, where the sliders are shorter: 9 characters
    // and 24 need 278 up to the icon.
    let has_time = |name: &str, width: f32| {
        let panel = narrow(name, width);
        let icon = width - if width >= 488.0 { 70.0 } else { 12.0 } - ((width - 368.0) / 2.0).clamp(60.0, 120.0) - 32.0;
        (panel.has_drawing(165.0..icon - 13.0, 14.0..50.0), icon)
    };
    for width in [300, 340, 380, 384, 390, 420, 480, 500, 560].map(|width| width as f32) {
        let (is_shown, icon) = has_time(SILENT, width);
        assert_eq!(is_shown, after(9.0) + 24.0 <= icon, "{width}");
    }
    for (width, icon) in [(608.0, 172.0), (488.0, 172.0), (396.0, 176.0)] {
        for name in [VIDEO, ENDLESS] {
            assert!(!narrow(name, width).has_drawing(162.0..icon - 4.0, 14.0..50.0), "{name} {width}");
        }
    }
}

// ---- the pressed key

/// A config where the panel is always there and shows the pressed keys for so many milliseconds.
fn telling(timeout: u32) -> Config {
    Config {
        osd_timeout: std::time::Duration::ZERO,
        ..behaviour(&format!(r#"{{ "panelModeCycle": ["always"] }}, {{ "messageTimeout": {timeout} }}"#))
    }
}

/// Where the text of the panel begins and ends, looked for from the last button up to `end`.
fn text_of(app: &mut App, start: f32, end: f32) -> Option<(f32, f32)> {
    let shot = app.shot();
    let (width, height) = shot.size;
    let extent = shot.extent((start..end.min(width), height - 38.0..height - 2.0), SURFACE);
    extent.map(|[left, _, right, _]| (left, right))
}

/// Whether anything of the text of the panel has this color.
fn has_color(app: &mut App, color: [u8; 3]) -> bool {
    app.shot().count((165.0..700.0, PANEL + 14.0..HEIGHT - 2.0), |shown| shown == color) > 0
}

// Given: files of each kind; keys of the file, of the file tree, of a line that is typed, of the inspector and of the
// pipette, also ones that change nothing and those that are bound to one side; letters that are typed; the buttons of
// the panel.
// Expected: the key and the action stand after the buttons instead of the time or the note, as the config names them. A
// letter and a button are not shown.
#[test]
fn i__pressed_key_is_shown_in_place_of_time() {
    for (name, before, keys, expected) in [
        (VIDEO, "", "b", "b: player.backgroundCycle"),
        (VIDEO, "", "x", "x: player.pixelateToggle"),
        (VIDEO, "", "lshift+k", "shift+k: player.speedIncrease"),
        (VIDEO, "", "rshift+up", "shift+up: player.speedIncrease"),
        (VIDEO, "", ".", ".: player.frameForward"),
        (VIDEO, "", "lshift+p", "shift+p: all.panelModeCycle"),
        (VIDEO, "", "p", "p: player.panelToggle"),
        (VIDEO, "b", "l", "l: player.seekForward"),
        (VIDEO, "c", "escape", "escape: pipette.pipetteHide"),
        (VIDEO, "i", "i", "i: inspector.inspectorHide"),
        (VIDEO, "", "tab", "tab: player.treeShow"),
        (VIDEO, "tab", "down", "down: tree.next"),
        (VIDEO, "tab", "m", "m: all.volumeMute"),
        (VIDEO, "tab f", "lctrl+a", "ctrl+a: line.selectAll"),
        (VIDEO, "tab f", "backspace", "backspace: line.deleteBack"),
        (SILENT, "", "k", "k: player.volumeIncrease"),
        (AUDIO, "", "space", "space: player.playToggle"),
        (ENDLESS, "", "l", "l: player.seekForward"),
        (IMAGE, "", "b", "b: player.backgroundCycle"),
        (IMAGE, "", "space", "space: player.playToggle"),
    ] {
        let mut app = App::open_with(name, telling(1000));
        before.split_whitespace().for_each(|key| app.key(key));
        app.key(keys);
        assert_eq!(app.message().as_deref(), Some(expected), "{name} {before} {keys}");
        let start = if name == IMAGE { 96.0 } else { 176.0 };
        let (left, right) = text_of(&mut app, start - 13.0, 700.0).unwrap();
        assert_near(left.into(), start.into(), 4.0);
        assert_near(right.into(), (start + 8.65 * expected.len() as f32).into(), 4.0);
        app.wait(1.1);
        assert_eq!(app.message(), None);
        assert_eq!(text_of(&mut app, start - 13.0, 700.0).is_some(), name != IMAGE, "{name}");
    }

    let config = parse(r#"{ "bind": { "list": [{ "player.repeatToggle": ["lctrl+x", "alt+ctrl+y"] }] } }"#).unwrap();
    let mut app = App::open_with(VIDEO, config);
    for (keys, expected) in [("lctrl+x", "lctrl+x"), ("lctrl+lalt+y", "ctrl+alt+y")] {
        app.key(keys);
        assert_eq!(app.message(), Some(format!("{expected}: player.repeatToggle")));
    }
    app.wait(1.1);
    app.keys("tab f");
    app.wait(1.1);
    for key in ["a", "lshift", "z", "lctrl+f5"] {
        app.key(key);
        assert_eq!(app.message(), None, "{key}");
    }
    let mut app = App::open_with(VIDEO, telling(1000));
    [PLAY_PAUSE, REPEAT, (VOLUME + 10.0, SLIDERS), (640.0, TIMELINE)].iter().for_each(|at| app.click(*at));
    assert_eq!(app.message(), None);
}

// Given: a key pressed over a video.
// Expected: the text is on the line of the time, all of it in the color `accent`: no point of the text is brighter in
// any other way. The key is bolder than the action.
#[test]
fn i__pressed_key_looks_as_in_mockup() {
    let mut app = App::open_with(VIDEO, telling(1000));
    assert!(has_color(&mut app, TEXT) && !has_color(&mut app, ACCENT));
    app.key("b");
    assert!(has_color(&mut app, ACCENT));
    let shot = app.shot();
    let is_between = |shown: [u8; 3]| {
        // As far from the ground as the letter covers the point.
        let share = |color: usize| {
            (f64::from(shown[color]) - f64::from(SURFACE[color]))
                / (f64::from(ACCENT[color]) - f64::from(SURFACE[color]))
        };
        (share(0) - share(1)).abs() < 0.15 && (-0.05..=1.05).contains(&share(0))
    };
    let text = (165.0..700.0, PANEL + 14.0..HEIGHT - 2.0);
    assert_eq!(shot.count(text, |shown| !is_between(shown)), 0);
    // The colon and the points of the letters stand on the line of the digits of the time.
    let colon = (after(1.0)..after(2.0), PANEL + 14.0..HEIGHT - 2.0);
    assert_near(shot.extent(colon, SURFACE).unwrap()[3].into(), (PANEL + 37.0).into(), 0.75);
}

// Given: several timeouts; a key pressed once, again before the time is over, another one, one that is held and does
// not repeat, also when the system tells of no repeat, and one that repeats; the window that loses the keyboard.
// Expected: it is there for its time, counted from the last press. Another key takes its place at once. While a key is
// held it stays, and goes when the key is released if its time is over. With 0 it is never there.
#[test]
fn i__pressed_key_stays_for_its_timeout() {
    use gpui_platform_linux::RawKey;
    let (b, r) = (Some("b: player.backgroundCycle"), Some("r: player.repeatToggle"));
    for timeout in [100, 1000, 1500] {
        let seconds = f64::from(timeout) / 1000.0;
        let mut app = App::open_with(VIDEO, telling(timeout));
        app.key("b");
        app.wait(seconds - 0.02);
        assert_eq!(app.message().as_deref(), b);
        app.key("b");
        app.wait(seconds - 0.02);
        assert_eq!(app.message().as_deref(), b);
        app.key("r");
        assert_eq!(app.message().as_deref(), r);
        app.wait(seconds - 0.02);
        assert_eq!(app.message().as_deref(), r);
        app.wait(0.04);
        assert_eq!(app.message(), None);
        assert!(!has_color(&mut app, ACCENT));

        app.hold("b");
        app.wait(seconds + 0.5);
        assert_eq!(app.message().as_deref(), b);
        app.let_go("b");
        assert_eq!(app.message(), None);
        app.hold("b");
        app.wait(seconds + 0.5);
        app.raw_key(RawKey::Focused(Vec::new()));
        assert_eq!(app.message(), None);
        app.hold_long("j");
        app.wait(seconds + 0.5);
        app.let_go("j");
        assert_eq!(app.message().as_deref(), Some("j: player.volumeDecrease"));
        app.wait(seconds + 0.02);
        assert_eq!(app.message(), None);
    }
    let mut app = App::open_with(VIDEO, telling(0));
    app.hold("b");
    assert_eq!(app.message(), None);
    assert!(!has_color(&mut app, ACCENT));
}

// Given: windows in which a little more and a little less than 24 pixels are left after the text: a video, one without
// sound, one of unknown duration and an image.
// Expected: with less the time stays as it was without the key, and an image has nothing there.
#[test]
fn i__pressed_key_needs_24_pixels() {
    // From the right edge to the icon after the text.
    for (name, right) in [(VIDEO, 436.0), (SILENT, 222.0), (ENDLESS, 436.0), (IMAGE, 0.0)] {
        // As long as `space: player.playToggle` is.
        let start = if name == IMAGE { 96.0 } else { 176.0 };
        let narrowest: f32 = start + 8.65 * 24.0 + 24.0 + right;
        for (width, expected) in [(narrowest + 2.0, true), (narrowest - 2.0, false)] {
            // The wide sliders need this much.
            assert!(name == IMAGE || width >= 608.0 || right == 222.0, "{width}");
            let mut app = Setup::of(name).config(telling(1000)).size(width.ceil(), 400.0).start();
            app.player(|player| player.set_playing(false));
            let before = app.shot();
            app.key("space");
            let shot = app.shot();
            let place = (start - 13.0..width - right - 13.0, 362.0..398.0);
            let has_message = shot.count(place.clone(), |shown| shown == ACCENT) > 0;
            assert_eq!(has_message, expected, "{name} {width}");
            assert_eq!(shot.is_same(&before, place), !expected, "{name} {width}");
        }
    }
}

// ---- when it is visible

// Given: the "always" mode, a window whose height above the panel fits the video exactly; the cursor never near the
// panel, on it, and out of the window.
// Expected: the panel is there all the time, and the video fills the part above it up to its corners.
#[test]
fn i__always_mode_has_space_of_its_own() {
    let mut app = Setup::of("video_larger_than_window.mp4").size(800.0, 652.0).start();
    let check = |app: &mut App| {
        assert!(is_visible(app));
        let shot = app.shot();
        [(2.0, 2.0), (797.0, 2.0), (2.0, 597.0), (797.0, 597.0)].iter().for_each(|at| assert_color(shot.at(*at), RED));
    };
    check(&mut app);
    app.move_to((400.0, 630.0));
    app.wait(0.4);
    app.move_to((400.0, 100.0));
    app.wait(0.4);
    check(&mut app);
    app.leave_window(false);
    app.wait(0.4);
    check(&mut app);
}

// Given: the "hover" mode, a window of the video's proportions.
// Expected: the video fills the whole window before the panel appears, and does not move when it does.
#[test]
fn i__hover_mode_lies_over_picture() {
    let mut app = Setup::of("video_larger_than_window.mp4").config(hover()).size(800.0, 600.0).start();
    let shot = app.shot();
    [(2.0, 2.0), (797.0, 2.0), (2.0, 597.0), (797.0, 597.0)].iter().for_each(|at| assert_color(shot.at(*at), RED));
    app.move_to((400.0, 580.0));
    app.wait(0.35);
    assert!(is_visible(&mut app));
    let shot = app.shot();
    [(2.0, 2.0), (797.0, 2.0), (2.0, 546.0), (797.0, 546.0)].iter().for_each(|at| assert_color(shot.at(*at), RED));
    // An image has the panel too, without a timeline.
    let mut app = App::open_with("image_larger_than_window.png", hover());
    let is_covered = |app: &mut App| app.shot().at((640.0, 719.0)) == SURFACE;
    assert!(!is_covered(&mut app));
    app.move_to((640.0, 700.0));
    app.wait(0.35);
    assert!(is_covered(&mut app));
}

// Given: the "hover" mode, the cursor held over the place of the panel, then over the video or out of the window, each
// also for less than 300 ms.
// Expected: the panel appears and hides after 300 ms without a break, not earlier.
#[test]
fn i__hover_mode_takes_300_ms() {
    let mut app = App::open_with(VIDEO, hover());
    app.move_to((640.0, 688.0));
    app.wait(0.2);
    app.move_to((640.0, 300.0));
    app.wait(0.5);
    assert!(!is_visible(&mut app));
    app.move_to((640.0, 688.0));
    app.wait(0.28);
    assert!(!is_visible(&mut app));
    app.wait(0.03);
    assert!(is_visible(&mut app));
    let leaves: [fn(&mut App); 2] = [|app| app.move_to((640.0, 667.0)), |app| app.leave_window(false)];
    for leave in leaves {
        leave(&mut app);
        app.wait(0.2);
        assert!(is_visible(&mut app));
        app.move_to((640.0, 688.0));
        app.wait(0.2);
        leave(&mut app);
        app.wait(0.2);
        // Moving outside does not start the time over.
        app.move_to((640.0, 638.0));
        app.wait(0.08);
        assert!(is_visible(&mut app));
        app.wait(0.04);
        assert!(!is_visible(&mut app));
        app.wait(0.5);
        assert!(!is_visible(&mut app));
        app.move_to((640.0, 688.0));
        app.wait(0.35);
        assert!(is_visible(&mut app));
    }
}

// Given: the "hover" mode, a slider dragged for a while with the cursor above the panel; the button released there, and
// another file dropped meanwhile.
// Expected: the panel stays during the drag and hides 300 ms after it. When the cursor comes back in that time, it
// stays.
#[test]
fn i__hover_mode_stays_while_slider_is_dragged() {
    let ends: [fn(&mut App); 2] = [|app| app.release(Left), |app| app.drop_files((700.0, 663.0), &[media(SILENT)])];
    for end in ends {
        for comes_back in [true, false] {
            let mut app = App::open_with(VIDEO, hover());
            app.move_to((640.0, 688.0));
            app.wait(0.35);
            app.drag((640.0, TIMELINE), (700.0, 663.0));
            app.wait(0.5);
            assert!(is_visible(&mut app));
            end(&mut app);
            app.wait(0.2);
            if comes_back {
                app.move_to((700.0, 688.0));
                app.wait(0.4);
                assert!(is_visible(&mut app));
            } else {
                app.wait(0.08);
                assert!(is_visible(&mut app));
                app.wait(0.04);
                assert!(!is_visible(&mut app));
            }
        }
    }
}

// Given: the "hover" mode, the file paused by the button, then clicks, moves and keys away from the panel.
// Expected: none of them brings the panel up.
#[test]
fn i__hover_mode_ignores_everything_else() {
    let mut app = App::open_with(VIDEO, hover());
    app.move_to(PLAY_PAUSE);
    app.wait(0.35);
    app.click(PLAY_PAUSE);
    assert!(!app.is_playing());
    app.move_to((640.0, 300.0));
    for _ in 0..3 {
        app.wait(0.4);
        assert!(!is_visible(&mut app));
        app.press(Left);
        app.release(Left);
        app.keys("space k right");
        app.move_to((600.0, 200.0));
    }
}

// Given: the "toggle" mode from the start and after a switch, with the panel hidden; a window of the video's proportions; the key P pressed with
// the cursor away from the panel and over it; the cursor held in both places for long; another file.
// Expected: the panel is hidden until the key is pressed and then there at once, over the picture, until it is pressed
// again. The cursor changes nothing, the buttons work while the panel is there, and the next file has it too.
#[test]
fn i__toggle_mode_obeys_only_its_key() {
    let folder = Folder::new();
    ["a.mp4", "b.mp4"].iter().for_each(|name| folder.copy("video_larger_than_window.mp4", name));
    for (config, start) in [(toggle(), ""), (always(), "lshift+p p"), (hover(), "lshift+p lshift+p p")] {
        let mut app = Setup::new(launch_in(&folder.path(""), "a.mp4")).config(config).size(800.0, 600.0).start();
        start.split_whitespace().for_each(|key| app.key(key));
        let (inside, outside) = ((400.0, 580.0), (400.0, 300.0));
        let stays = |app: &mut App, expected: bool| {
            for at in [outside, inside, outside, inside] {
                app.move_to(at);
                app.wait(0.5);
                assert_eq!(is_visible(app), expected, "{start} {at:?}");
            }
        };
        stays(&mut app, false);
        let hidden = app.shot();
        [(2.0, 2.0), (797.0, 597.0)].iter().for_each(|at| assert_color(hidden.at(*at), RED));
        for at in [inside, outside] {
            app.move_to(at);
            app.key("p");
            assert!(is_visible(&mut app));
            let shot = app.shot();
            [(2.0, 2.0), (797.0, 2.0), (2.0, 546.0), (797.0, 546.0)]
                .iter()
                .for_each(|at| assert_color(shot.at(*at), RED));
            stays(&mut app, true);
            app.move_to(at);
            app.key("p");
            assert!(!is_visible(&mut app));
        }
        stays(&mut app, false);

        let was_playing = app.is_playing();
        app.click((20.0, 580.0));
        assert_eq!(app.is_playing(), was_playing, "nothing is there");
        app.key("p");
        app.click((20.0, 580.0));
        assert_ne!(app.is_playing(), was_playing);
        app.click((100.0, 580.0));
        app.wait_until(|app| app.file() == "b.mp4");
        app.settle();
        stays(&mut app, true);
    }
}

// Given: every mode as the first one, `panelActiveOnStartup` left out and with both values; a file and none that opens.
// Expected: in the "toggle" mode the panel is there from the start or not, as the config says; without the setting it
// is. In the other modes it changes nothing. Before a file is open there is no panel, the next file has it.
#[test]
fn i__config_says_whether_panel_is_there_at_start() {
    for (mode, setting, expected) in [
        ("toggle", "", true),
        ("toggle", r#", { "panelActiveOnStartup": true }"#, true),
        ("toggle", r#", { "panelActiveOnStartup": false }"#, false),
        ("always", r#", { "panelActiveOnStartup": false }"#, true),
        ("hover", r#", { "panelActiveOnStartup": true }"#, false),
    ] {
        let config = behaviour(&format!(r#"{{ "panelModeCycle": ["{mode}"] }}{setting}"#));
        let mut app = App::open_with(VIDEO, config.clone());
        assert_eq!(is_visible(&mut app), expected, "{mode}{setting}");
        app.wait(0.5);
        assert_eq!(is_visible(&mut app), expected, "{mode}{setting}");
        let mut app = App::open_with("missing.mp4", config);
        assert!(!app.shot().has_drawing((0.0..WIDTH, PANEL..HEIGHT), SURFACE));
        app.drop_files((840.0, 360.0), &[media(VIDEO)]);
        assert_eq!(is_visible(&mut app), expected, "{mode}{setting}");
    }
}

// Given: the panel in the mode "always", in the mode "hover" under the cursor, away from it and while it is about to
// appear, and in the "toggle" mode shown by its key; then switches until the mode is "toggle".
// Expected: the panel is there afterwards if it was there right before, and stays so.
#[test]
fn i__switch_to_toggle_mode_leaves_panel() {
    let with = |list: &str| bare(behaviour(&format!(r#"{{ "panelModeCycle": {list} }}"#)));
    let (over, beside) = ((640.0, 688.0), (640.0, 300.0));
    for (list, at, waits, keys, expected) in [
        (r#"["always", "toggle"]"#, beside, 0.0, "lshift+p", true),
        (r#"["hover", "toggle"]"#, beside, 0.0, "lshift+p", false),
        (r#"["hover", "toggle"]"#, over, 0.35, "lshift+p", true),
        (r#"["hover", "toggle"]"#, over, 0.2, "lshift+p", false),
        (r#"["toggle", "always"]"#, beside, 0.0, "lshift+p lshift+p", true),
        (r#"["toggle", "hover"]"#, beside, 0.0, "p lshift+p lshift+p", false),
        (r#"["toggle"]"#, beside, 0.0, "p lshift+p", true),
    ] {
        let mut app = App::open_with(VIDEO, with(list));
        app.move_to(at);
        app.wait(waits);
        app.keys(keys);
        assert_eq!((app.panel_mode(), is_visible(&mut app)), (Mode::Toggle, expected), "{list} {keys}");
        app.move_to(beside);
        app.wait(0.5);
        assert_eq!(is_visible(&mut app), expected, "{list} {keys}");
    }
}

// Given: the other two modes, the key P pressed with the cursor away from the panel.
// Expected: the panel stays as it is.
#[test]
fn i__other_modes_ignore_key_of_toggle_mode() {
    for (config, expected) in [(always(), true), (hover(), false)] {
        let mut app = App::open_with(VIDEO, config);
        for _ in 0..2 {
            app.key("p");
            app.wait(0.4);
            assert_eq!(is_visible(&mut app), expected);
        }
    }
}

// Given: lists of one, two and three modes, and the keys Shift+P pressed so often that each list is gone through more than
// once while a video plays; the screens in all modes.
// Expected: the first mode of the list is there at start, each press brings the next one, after the last one the first.
// The panel is there in the mode "always" and stays in "toggle" after it, and the video plays on. The screens never
// have it.
#[test]
fn i__modes_are_those_of_config() {
    use Mode::{Always, Hover, Toggle};
    for (list, modes) in [
        (r#"["hover"]"#, &[Hover][..]),
        (r#"["always"]"#, &[Always]),
        (r#"["hover", "always"]"#, &[Hover, Always]),
        (r#"["always", "toggle", "hover"]"#, &[Always, Toggle, Hover]),
        (r#"["toggle", "always", "hover"]"#, &[Toggle, Always, Hover]),
    ] {
        let config = bare(behaviour(&format!(r#"{{ "panelModeCycle": {list} }}"#)));
        let mut app = App::open_with(VIDEO, config.clone());
        let mut was_visible = false;
        for mode in modes.iter().cycle().take(5) {
            was_visible = *mode == Always || *mode == Toggle && was_visible;
            assert_eq!((app.panel_mode(), is_visible(&mut app)), (*mode, was_visible), "{list}");
            app.key("lshift+p");
        }
        app.wait(0.5);
        assert_near(app.position(), 0.5, 0.03);

        let mut app = Setup::new(launch_in(&media(""), "missing.mp4")).config(config).start();
        app.move_to((640.0, 688.0));
        app.wait(0.5);
        for _ in 0..3 {
            assert!(!app.shot().has_drawing((0.0..WIDTH, PANEL..HEIGHT), SURFACE));
            app.keys("p lshift+p");
        }
    }

    // With nothing to switch to, the panel stays as it is.
    let mut app = App::open_with(VIDEO, bare(behaviour(r#"{ "panelModeCycle": ["toggle"] }"#)));
    app.keys("p lshift+p");
    assert!(is_visible(&mut app));
}
