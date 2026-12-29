use crate::{app::*, support::*};
use gpui::MouseButton::Middle;
use image::{Rgb, RgbImage};
use pdplay::panel::Mode;
use pdplay_engine::playback::Player;

/// The edges of the picture above the panel: left, top, right and bottom.
#[track_caller]
fn edges(app: &mut App) -> [f32; 4] {
    let (shot, panel) = (app.shot(), app.player(panel_of));
    shot.extent((0.0..shot.size.0, 0.0..shot.size.1 - panel), BACKGROUND).expect("there is no picture")
}

#[track_caller]
fn width(app: &mut App) -> f64 {
    let [left, _, right, _] = edges(app);
    f64::from(right - left)
}

/// Drags the picture with the middle button.
#[track_caller]
fn drag(app: &mut App, from: (f32, f32), through: &[(f32, f32)]) {
    app.move_to(from);
    app.press(Middle);
    through.iter().for_each(|at| app.move_to(*at));
    app.release(Middle);
}

/// A window in which nothing but the picture is, on black.
fn alone(launch: pdplay::launch::Launch) -> App {
    Setup::new(launch).config(bare(behaviour(r#"{ "background": ["000000"] }"#))).start()
}

fn save(folder: &Folder, width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> pdplay::launch::Launch {
    RgbImage::from_fn(width, height, |x, y| Rgb(color(x, y))).save(folder.path("image.png")).unwrap();
    launch_in(&folder.path(""), "image.png")
}

// Given: videos, images and drawings smaller and larger than their place, one with pixels that are wider than high; a
// window that gets several sizes, with the panel in a space of its own.
// Expected: the whole picture is in the middle of its place, touches two of its edges and keeps its proportions.
#[test]
fn i__picture_fills_its_place() {
    for (name, proportions) in [
        ("video_with_sound.mp4", 4.0 / 3.0),
        ("animation.gif", 4.0 / 3.0),
        ("video_larger_than_window.mp4", 4.0 / 3.0),
        ("image.png", 4.0 / 3.0),
        ("image_larger_than_window.png", 16.0 / 9.0),
        ("formats/svg.svg", 1.5),
        ("formats/heic.heic", 1.5),
        ("exact/video_of_wide_pixels.mp4", 2.0),
    ] {
        let mut app = App::open(name);
        for (width, height) in [(1000.0, 452.0), (400.0, 900.0), (1280.0, 720.0), (301.0, 333.0)] {
            app.resize(width, height);
            app.wait(0.05);
            let place = (f64::from(width), f64::from(height - app.player(panel_of)));
            let size = (place.0.min(place.1 * proportions), (place.0 / proportions).min(place.1));
            let expected =
                [place.0 - size.0, place.1 - size.1, place.0 + size.0, place.1 + size.1].map(|edge| edge / 2.0);
            for (edge, expected) in edges(&mut app).into_iter().zip(expected) {
                assert_near(edge.into(), expected, 1.0);
            }
        }
    }
}

// Given: a video, an image and a drawing with the cursor in the middle; a wheel with notches and a touchpad.
// Expected: each step up makes the picture larger by a tenth, each step down takes that back exactly, parts of a step
// add up.
#[test]
fn i__wheel_zooms_by_a_tenth() {
    for name in ["video_with_sound.mp4", "image.png", "formats/svg.svg"] {
        let mut app = App::open(name);
        app.move_to((640.0, 300.0));
        app.turn_wheel(-4.0);
        app.wait(0.05);
        let mut expected = width(&mut app);
        for steps in [1.0, 1.0, 1.0, -1.0, -2.0, -3.0, 3.0, 0.5, 0.25, 0.25, -1.0] {
            app.turn_wheel(steps);
            app.wait(0.05);
            expected *= 1.1f64.powf(steps.into());
            assert_near(width(&mut app), expected, 1.0);
        }
        // A finger that moves as far as a notch of a wheel does, in small parts.
        (0..45).for_each(|_| app.scroll_down(-1.0));
        app.wait(0.05);
        assert_near(width(&mut app), expected * 1.1, 1.0);
    }
}

// Given: an image of a green and a red half; the cursor on the border between them, which is moved elsewhere at times,
// and on a corner of the picture.
// Expected: the border and the corner stay under the cursor however far it is zoomed.
#[test]
fn i__point_under_cursor_stays() {
    let folder = Folder::new();
    let launch = save(&folder, 200, 100, |x, _| if x < 100 { GREEN } else { RED });
    let mut app = alone(launch.clone());
    let border = |app: &mut App, y: f32| {
        let shot = app.shot();
        f64::from((0..2560).find(|x| shot.at((*x as f32 / 2.0, y))[0] > 128).unwrap()) / 2.0
    };
    let mut x = 640.0;
    for (y, to) in [(360.0, 700.0), (200.0, 300.0), (500.0, 1000.0)] {
        for steps in [1.0, 5.0, 10.0, -9.0, -12.0, 5.5] {
            app.move_to((x, y));
            app.turn_wheel(steps);
            assert_near(border(&mut app, y), x.into(), 1.0);
        }
        drag(&mut app, (x, y), &[(to, y)]);
        x = to;
        assert_near(border(&mut app, y), x.into(), 1.0);
    }

    let mut app = alone(launch);
    app.move_to((1.0, 41.0));
    for steps in [-3.0, -8.0, 4.0] {
        app.turn_wheel(steps);
        let shot = app.shot();
        let [left, top, _, _] = shot.extent(shot.whole(), BACKGROUND).unwrap();
        assert!(left <= 1.0 && (top - 41.0).abs() <= 1.0, "{left}, {top}");
    }
}

// Given: an image of 2560x1440, one of 64x48 with stripes of a pixel, and one of a single pixel; the wheel turned far
// both ways.
// Expected: the picture is never smaller than a hundredth of its own size in pixels of the screen and never larger than
// a hundred times that. The single pixel, larger than that when it fills the window, does not grow and can get smaller.
#[test]
fn i__zoom_goes_from_1_to_10000_percent() {
    let on_screen = |app: &mut App| {
        app.move_to((640.0, 360.0));
        let shot = app.shot();
        let [left, top, right, bottom] = shot.extent(shot.whole(), BACKGROUND).unwrap();
        [right - left, bottom - top].map(|length| (length * shot.scale) as i32)
    };
    let folder = Folder::new();
    let mut app = Setup::of("image_larger_than_window.png").config(hover()).start();
    app.move_to((640.0, 360.0));
    app.turn_wheel(-200.0);
    let [width, height] = on_screen(&mut app);
    assert!((25..=27).contains(&width) && (13..=15).contains(&height), "{width}x{height}");
    app.turn_wheel(100f32.log(1.1));
    assert_eq!(on_screen(&mut app), [2560, 1440]);

    let mut app = alone(save(&folder, 64, 48, |x, _| if x % 2 == 0 { RED } else { GREEN }));
    app.move_to((640.0, 360.0));
    app.turn_wheel(200.0);
    let shot = app.shot();
    let is_red: Vec<bool> = (0..2560).map(|x| shot.pixel(x, 720)[0] > shot.pixel(x, 720)[1]).collect();
    let borders: Vec<usize> = (1..2560).filter(|x| is_red[*x] != is_red[*x - 1]).collect();
    assert!(borders.len() >= 25);
    assert!(borders.windows(2).all(|pair| (pair[1] - pair[0]).abs_diff(100) <= 1), "{borders:?}");

    let mut app = alone(save(&folder, 1, 1, |_, _| RED));
    for (steps, size) in [(0.0, 1440), (5.0, 1440), (-1.0, 1309), (-40.0, 29), (200.0, 100)] {
        app.move_to((640.0, 360.0));
        app.turn_wheel(steps);
        assert!(
            on_screen(&mut app).iter().all(|length| length.abs_diff(size) <= 1),
            "{steps}: {:?}",
            on_screen(&mut app)
        );
    }
}

// Given: a zoomed video and image and a video that fills its place; the middle button held while the cursor moves, also
// out of the window, and the cursor moved without it.
// Expected: the picture moves exactly with the cursor and without a limit, only while the button is held.
#[test]
fn i__middle_button_moves_picture() {
    for (name, steps) in [("video_with_sound.mp4", -10.0), ("image.png", -10.0), ("video_with_sound.mp4", 0.0)] {
        let mut app = App::open(name);
        app.move_to((640.0, 300.0));
        app.turn_wheel(steps);
        let [left, top, _, _] = edges(&mut app);
        drag(&mut app, (640.0, 300.0), &[(645.0, 305.0), (660.0, 310.0)]);
        assert_eq!(edges(&mut app)[..2], [left + 20.0, top + 10.0]);
        app.move_to((100.0, 100.0));
        assert_eq!(edges(&mut app)[..2], [left + 20.0, top + 10.0]);
        drag(&mut app, (100.0, 100.0), &[(-3000.0, -2000.0)]);
        assert_eq!(app.shot().extent((0.0..WIDTH, 0.0..PANEL), BACKGROUND), None);
        drag(&mut app, (10.0, 10.0), &[(3110.0, 2110.0)]);
        assert_eq!(edges(&mut app)[..2], [left + 20.0, top + 10.0]);
    }
}

// Given: a zoomed and moved video; the middle button pressed and released in place, after the compositor told the same
// position or a part of a pixel, after the mouse has moved by a pixel, and after it came back to where it was pressed.
// Expected: the first three make it fill its place again, also after the window changes; the others leave it as it is.
#[test]
fn i__middle_click_fits_picture_again() {
    let mut app = Setup::of("video_with_sound.mp4").config(hover()).start();
    app.key("space");
    let first = app.shot();
    let is_first = |app: &mut App| app.shot().is_same(&first, first.whole());
    let click = |app: &mut App, moves: &[(f32, f32)]| {
        let through: Vec<_> = moves.iter().map(|(x, y)| (400.0 + x, 200.0 + y)).collect();
        drag(app, (400.0, 200.0), &through);
    };
    for zoom in [4.0, -4.0] {
        app.move_to((300.0, 200.0));
        app.turn_wheel(zoom);
        // A pixel of the screen is half of ours here.
        for moves in [&[(0.5, 0.0)][..], &[(0.0, 50.0), (0.0, 0.0)], &[(1.0, 1.0), (0.0, 0.0)]] {
            click(&mut app, moves);
            assert!(!is_first(&mut app), "{moves:?}");
        }
        click(&mut app, &[(0.0, 0.0), (0.2, 0.1)]);
        assert!(is_first(&mut app));
        click(&mut app, &[]);
        assert!(is_first(&mut app));
    }
    app.turn_wheel(3.0);
    click(&mut app, &[]);
    app.resize(400.0, 900.0);
    let shot = app.shot();
    assert_eq!(shot.extent(shot.whole(), BACKGROUND), Some([0.0, 300.0, 400.0, 600.0]));
}

// Given: a video, an image and a drawing, zoomed out and moved, zoomed in, and only moved; windows of several sizes,
// also one after the other, and the panel that takes a space of its own and gives it back.
// Expected: the picture keeps its size, and what was in the middle of its place is in the middle again. Back in the
// first window everything is as it was.
#[test]
fn i__middle_stays_when_place_changes() {
    let middle = |app: &mut App| {
        let (size, mode) = (app.shot().size, app.panel_mode());
        let panel = if mode == Mode::Always { app.player(panel_of) } else { 0.0 };
        (size.0 / 2.0, (size.1 - panel) / 2.0)
    };
    for name in ["video_with_sound.mp4", "image.png", "formats/svg.svg"] {
        let mut app = App::open(name);
        app.key("space");
        app.move_to((640.0, 300.0));
        app.turn_wheel(-14.0);
        drag(&mut app, (640.0, 300.0), &[(700.0, 280.0)]);
        app.wait(0.05);
        let (first, before) = (edges(&mut app), middle(&mut app));
        for (width, height) in [(1000.0, 600.0), (700.0, 500.0), (1600.0, 1000.0), (WIDTH, HEIGHT)] {
            app.resize(width, height);
            app.wait(0.05);
            let now = middle(&mut app);
            let way = [now.0 - before.0, now.1 - before.1];
            assert_eq!(edges(&mut app), [0, 1, 2, 3].map(|edge| first[edge] + way[edge % 2]), "{name} {width}");
        }
        app.key("lshift+p");
        assert_ne!(app.panel_mode(), Mode::Always);
        app.wait(0.05);
        let way = middle(&mut app).1 - before.1;
        assert!(way > 15.0);
        assert_eq!(edges(&mut app), [first[0], first[1] + way, first[2], first[3] + way], "{name}");
    }

    // Each of its pixels has its own color.
    let folder = Folder::new();
    let launch = save(&folder, 160, 90, |x, y| [x as u8, y as u8 * 2, 200]);
    for (steps, to) in [(14.0, (500.0, 330.0)), (0.0, (700.0, 320.0))] {
        let mut app = alone(launch.clone());
        app.move_to((640.0, 300.0));
        app.turn_wheel(steps);
        drag(&mut app, (640.0, 300.0), &[to]);
        let around = |app: &mut App| {
            let ((x, y), shot) = (middle(app), app.shot());
            [(0.0, 0.0), (-60.0, 0.0), (60.0, 0.0), (0.0, -60.0), (0.0, 60.0)]
                .map(|(right, down)| shot.at((x + right, y + down)))
        };
        let before = around(&mut app);
        assert!(!before.contains(&BACKGROUND));
        for (width, height) in [(900.0, 400.0), (400.0, 900.0), (1500.0, 800.0)] {
            app.resize(width, height);
            assert_eq!(around(&mut app), before, "{steps} in {width}x{height}");
        }
    }
}

// Given: a zoomed and moved video, after which the same and another file is opened.
// Expected: they fill their places.
#[test]
fn i__next_file_starts_without_zoom() {
    let mut app = App::open("video_with_sound.mp4");
    let first = edges(&mut app);
    for name in ["video_with_sound.mp4", "video_larger_than_window.mp4"] {
        app.move_to((640.0, 300.0));
        app.turn_wheel(-10.0);
        drag(&mut app, (640.0, 300.0), &[(700.0, 250.0)]);
        assert_ne!(edges(&mut app), first);
        app.drop_files((640.0, 300.0), &[media(name)]);
        assert_eq!(edges(&mut app), first, "{name}");
    }
}

fn draw(folder: &Folder, (width, height): (u32, u32), inside: &str) -> pdplay::launch::Launch {
    let start = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">"#);
    folder.write("drawing.svg", format!("{start}{inside}</svg>"));
    launch_in(&folder.path(""), "drawing.svg")
}

// Given: drawings larger than the window, with lines much thinner than a pixel and with an edge; a window that gets
// another size; a small drawing that is zoomed and moved.
// Expected: at each size the drawing is as if it was drawn for this size, and not scaled from another one.
#[test]
fn i__svg_is_sharp_at_any_size() {
    let folder = Folder::new();
    let lines: String = (0..100).map(|line| format!("M{} 0h1v4320h-1z", line * 3)).collect();
    let mut app = alone(draw(&folder, (7680, 4320), &format!(r##"<path fill="#fff" d="{lines}"/>"##)));
    app.wait(0.05);
    let shot = app.shot();
    // A third of each pixel is white. In a picture that is scaled from the full size some would be white.
    assert!((2..98).all(|x| (45..=125).contains(&shot.pixel(x, 600)[0])));
    // At 100% each line has a pixel of its own.
    app.move_to((0.0, 0.0));
    app.turn_wheel(3f32.log(1.1));
    app.wait(0.05);
    let shot = app.shot();
    assert!((0..98).all(|x| shot.pixel(x, 600)[0] == if x % 3 == 0 { 255 } else { 0 }));

    let mut app = alone(draw(&folder, (7680, 4320), r##"<path fill="#fff" d="M0 0H3840V4320H0z"/>"##));
    for (width, height) in [(640.0, 360.0), (1280.0, 720.0), (1000.0, 700.0), (400.0, 720.0)] {
        app.resize(width, height);
        app.wait(0.05);
        let shot = app.shot();
        let row: Vec<u8> = (0..shot.image.width()).map(|x| shot.pixel(x, shot.image.height() / 2)[0]).collect();
        let half = row.len() / 2;
        assert!(
            row[..half].iter().all(|value| *value == 255) && row[half..].iter().all(|value| *value == 0),
            "{width}"
        );
    }

    // Its red band ends where the green one begins, in one pixel.
    let bands = r##"<path fill="#f00" d="M0 0H5V10H0z"/><path fill="#0f0" d="M5 0H10V10H5z"/>"##;
    let mut app = alone(draw(&folder, (10, 10), bands));
    for steps in [0.0, 1.0, 3.0, 2.5, 8.0, 5.0, -4.0, -30.0, 12.0] {
        app.move_to((640.0, 360.0));
        app.turn_wheel(steps);
        for moved in [0.0, 90.0, 300.0, -390.0] {
            let (x, y) = (640.0 + moved, 360.0 - moved / 2.0);
            drag(&mut app, (640.0, 360.0), &[(x, y)]);
            app.wait(0.05);
            let shot = app.shot();
            let is_mixed = |x: &u32| ![RED, GREEN, BACKGROUND].contains(&shot.pixel(*x, (y * 2.0) as u32));
            assert!((0..2560).filter(is_mixed).count() <= 1, "{steps}, {moved}");
            assert_eq!([shot.at((x - 2.0, y)), shot.at((x + 2.0, y))], [RED, GREEN], "{steps}, {moved}");
            drag(&mut app, (x, y), &[(640.0, 360.0)]);
        }
    }
}

/// The colors in the middle of the three bands of the pictures in `formats`.
#[track_caller]
fn bands(app: &mut App) -> [[u8; 3]; 3] {
    let shot = app.shot();
    let [left, top, right, bottom] = shot.extent(shot.whole(), BACKGROUND).unwrap();
    [1.0, 3.0, 5.0].map(|sixth| shot.at((left + (right - left) * sixth / 6.0, (top + bottom) / 2.0)))
}

// Given: a file of every format with transparency: a red band, a green one that is half transparent, and one that is
// transparent; two backgrounds; seeks, and a file that is repeated.
// Expected: the first background is seen through at the start and nowhere around the picture, `b` switches to the
// second one and from that back to the first one.
#[test]
fn i__transparent_parts_show_background() {
    let backgrounds = [[0xff, 0x80, 0x00], [0x20, 0x40, 0x60]];
    for name in [
        "vp8.webm",
        "vp9.webm",
        "prores.mov",
        "ffv1.mkv",
        "animation.mov",
        "png.png",
        "apng.png",
        "gif.gif",
        "webp.webp",
        "tiff.tiff",
        "ico.ico",
        "qoi.qoi",
        "avif.avif",
        "avif_animated.avif",
        "heic.heic",
        "jpegxl.jxl",
        "jpegxl_animated.jxl",
        "svg.svg",
        "svgz.svgz",
    ] {
        let config = bare(behaviour(r#"{ "background": ["FF8000", "204060"] }"#));
        let mut app = App::open_with(&format!("formats/{name}"), config);
        for background in [backgrounds[0], backgrounds[1], backgrounds[0]] {
            app.wait(0.05);
            let [red, half, clear] = bands(&mut app);
            // An image in GIF has no half transparent pixels.
            let mixed =
                |index: usize| ((u32::from(background[index]) * 127 + u32::from(GREEN[index]) * 128) / 255) as u8;
            let mixed = if name == "gif.gif" { background } else { [0, 1, 2].map(mixed) };
            assert!(is_near(red, RED, 14) && is_near(clear, background, 2), "{name}: {red:?}, {clear:?}");
            assert!(is_near(half, mixed, 10), "{name}: {half:?} is not {mixed:?}");
            app.key("b");
        }
        app.key("b");
        if app.player(|player| !player.is_still()) {
            app.key("r");
            for (to, wait) in [(0.1, 0.05), (0.75, 0.05), (0.8, 0.5)] {
                app.seek(to);
                app.wait(wait);
                assert!(is_near(bands(&mut app)[2], backgrounds[0], 2), "{name} after a seek to {to}");
            }
        }
    }
}

// Given: an image and a drawing with a transparent third on a checkerboard, zoomed and moved.
// Expected: the squares keep their size of 12 and move with the picture.
#[test]
fn i__checkerboard_moves_with_picture() {
    for name in ["png.png", "svg.svg"] {
        for steps in [0.0, -3.0, 5.0, 15.0] {
            let config = bare(behaviour(r#"{ "background": ["chessDark"] }"#));
            let mut app = App::open_with(&format!("formats/{name}"), config);
            // Its corner is here and stays here while it is zoomed.
            app.move_to((100.0, 0.0));
            app.turn_wheel(steps);
            let size = 1080.0 * 1.1f32.powf(steps);
            // The beginning of the transparent third is moved to the middle of the window.
            let corner = (560.0 - (size * 0.7).round(), if steps > 0.0 { -90.0 } else { 30.0 });
            drag(&mut app, (100.0, 0.0), &[corner]);
            app.wait(0.1);
            let shot = app.shot();
            let squares = (0..(size / 12.0) as i32).flat_map(|x| (0..(size / 18.0) as i32).map(move |y| (x, y)));
            let mut seen = 0;
            for (x, y) in squares {
                let at = (corner.0 + x as f32 * 12.0, corner.1 + y as f32 * 12.0);
                if (560.0..=1260.0).contains(&at.0) && (0.0..=700.0).contains(&at.1) {
                    let color = if (x + y) % 2 == 0 { [0x5c; 3] } else { [0x4a; 3] };
                    let corners = [1.0, 11.0].map(|inside| shot.at((at.0 + inside, at.1 + inside)));
                    assert_eq!(corners, [color; 2], "{name}, {steps}, {at:?}");
                    seen += 1;
                }
            }
            assert!(seen > 500, "{seen}");
        }
    }
}

/// Opens an MP3 with this cover and waits until it is decoded.
fn open_cover(folder: &Folder, image: &str, config: pdplay::config::Config) -> App {
    let image = std::fs::read(media(image)).unwrap();
    folder.write("a.mp3", sound_with_covers(&[(3, &image)]));
    let mut app = Setup::new(launch_in(&folder.path(""), "a.mp3")).config(config).start();
    app.wait_until(|app| app.player(|player| player.picture().is_some()));
    app
}

// Given: sounds with a cover that has transparent parts, one that is larger than the graphics card takes, and a usual
// one, and the same images as files, each in a window without its
// panel; both are zoomed, moved, get other backgrounds and other sizes of the window, and are fitted again; the sound
// with the panel in a space of its own.
// Expected: both windows always look the same. The cover fills the place above the panel.
#[test]
fn i__cover_is_shown_like_image() {
    let folder = Folder::new();
    for image in ["formats/png.png", "formats/jpeg.jpg", "image_of_40000x8.png"] {
        let mut apps = [open_cover(&folder, image, hover()), App::open_with(image, hover())];
        let mut last: Option<Shot> = None;
        let doings: [fn(&mut App); 6] = [
            |_| {},
            |app| {
                app.move_to((500.0, 300.0));
                app.turn_wheel(-6.0);
            },
            |app| drag(app, (500.0, 300.0), &[(560.0, 270.0)]),
            |app| app.key("b"),
            |app| app.resize(900.0, 700.0),
            |app| drag(app, (450.0, 300.0), &[]),
        ];
        for (number, doing) in doings.into_iter().enumerate() {
            let [cover, own] = apps.each_mut().map(|app| {
                doing(app);
                app.wait(0.05);
                app.shot()
            });
            assert!(cover.is_same(&own, own.whole()), "{image} after {number}");
            // An opaque one hides the background.
            let changes = number != 3 || image == "formats/png.png";
            let is_changed = last.is_none_or(|last| last.size != own.size || !last.is_same(&own, own.whole()));
            assert_eq!(is_changed, changes, "{image}: {number}");
            last = Some(own);
        }
    }
    let mut app = open_cover(&folder, "formats/png.png", always());
    let [left, top, right, bottom] = edges(&mut app);
    assert_near((right - left).into(), f64::from(PANEL) * 1.5, 1.0);
    assert_eq!([top, bottom], [0.0, PANEL]);
}

// ---- giant pictures

/// Drawn in parts, both beside and below each other.
const GIANT: (u32, u32) = (17000, 1500);

/// A color that tells where it is, and next to it are quite different ones.
fn speckle(x: u32, y: u32) -> [u8; 3] {
    let mixed = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).wrapping_mul(0xc2b2_ae3d);
    [(mixed >> 24) as u8, (mixed >> 16) as u8 / 2 + (x / 160) as u8 / 2, (y / 6) as u8]
}

/// Where the pixel that is shown there is stored, by the number that EXIF has for the turn.
fn stored_at(turn: u32, (x, y): (u32, u32)) -> (u32, u32) {
    let (right, bottom) = (GIANT.0 - 1, GIANT.1 - 1);
    match turn {
        1 => (x, y),
        2 => (right - x, y),
        3 => (right - x, bottom - y),
        4 => (x, bottom - y),
        5 => (y, x),
        6 => (y, bottom - x),
        7 => (right - y, bottom - x),
        _ => (right - y, x),
    }
}

/// Where a picture of this size is in a window of 1280x720 that has nothing else.
struct Lies {
    own: (f64, f64),
    origin: (f64, f64),
    scale: f64,
}

impl Lies {
    fn new(own: (f64, f64)) -> Self {
        let scale = (2560.0 / own.0).min(1440.0 / own.1);
        Self { own, origin: ((2560.0 - own.0 * scale) / 2.0, (1440.0 - own.1 * scale) / 2.0), scale }
    }

    /// Turns the wheel, over this point of the window.
    fn zoom(&mut self, app: &mut App, at: (f32, f32), steps: i32) {
        app.move_to(at);
        let step = if steps < 0 { -1.0 } else { 1.0 };
        for _ in 0..steps.abs() {
            app.turn_wheel(step);
            let scale = (self.scale * 1.1f64.powf(step.into())).clamp(0.01, 100.0);
            let cursor = (f64::from(at.0) * 2.0, f64::from(at.1) * 2.0);
            let follow = |origin: f64, cursor: f64| cursor - (cursor - origin) * scale / self.scale;
            self.origin = (follow(self.origin.0, cursor.0), follow(self.origin.1, cursor.1));
            self.scale = scale;
        }
    }

    /// Turns the wheel, over this point of the window, until a pixel of the picture takes so many of the screen.
    fn zoom_to(&mut self, app: &mut App, at: (f32, f32), scale: f64) {
        app.move_to(at);
        app.turn_wheel((scale / self.scale).log(1.1) as f32);
        let follow = |origin: f64, cursor: f32| {
            let cursor = f64::from(cursor) * 2.0;
            cursor - (cursor - origin) * scale / self.scale
        };
        self.origin = (follow(self.origin.0, at.0), follow(self.origin.1, at.1));
        self.scale = scale;
    }

    /// Where in the picture the middle of this pixel of the screen is, in its pixels.
    fn place(&self, (x, y): (u32, u32)) -> (f64, f64) {
        let place =
            |at: u32, origin: f64, own: f64| (f64::from(at) + 0.5 - origin.round()) * own / (own * self.scale).round();
        (place(x, self.origin.0, self.own.0), place(y, self.origin.1, self.own.1))
    }

    /// Compares every seventh pixel of the screen with the mean of the four of the file around that place. `color` is
    /// that of a pixel as it is shown, over the background.
    #[track_caller]
    fn compare(&self, app: &mut App, what: &str, color: impl Fn(u32, u32) -> [f64; 3]) {
        let shot = app.shot();
        let mut seen = 0;
        for (x, y) in (0..1440).flat_map(|y| (y % 7..2560).step_by(7).map(move |x| (x, y))) {
            let (at_x, at_y) = self.place((x, y));
            let is_there = (0.0..self.own.0).contains(&at_x) && (0.0..self.own.1).contains(&at_y);
            let expected = if is_there {
                seen += 1;
                let near = |at: f64, own: f64| {
                    let first = (at - 0.5).floor();
                    let [first_at, second_at] = [first, first + 1.0].map(|at| at.clamp(0.0, own - 1.0) as u32);
                    [(first_at, 1.0 - (at - 0.5 - first)), (second_at, at - 0.5 - first)]
                };
                let mut sum = [0.0; 3];
                for (row, down) in near(at_y, self.own.1) {
                    for (column, right) in near(at_x, self.own.0) {
                        let color = color(column, row);
                        (0..3).for_each(|channel| sum[channel] += color[channel] * down * right);
                    }
                }
                sum
            } else {
                BACKGROUND.map(f64::from)
            };
            let found = shot.pixel(x, y);
            let is_right =
                found.iter().zip(expected).all(|(found, expected)| (f64::from(*found) - expected).abs() < 4.0);
            assert!(is_right, "{what}, scale {}: {found:?} at {x}, {y} is not {expected:?}", self.scale);
        }
        assert!(seen > 1000, "{what}: only {seen} pixels are seen");
    }

    /// Compares every seventh pixel of the screen with the one of the file that is there. `pixels` is how many of those
    /// there are in each direction, `color` is the color of one.
    #[track_caller]
    fn compare_squares(&self, app: &mut App, what: &str, pixels: (u32, u32), color: impl Fn(u32, u32) -> [u8; 3]) {
        let shot = app.shot();
        let (wide, high) = (f64::from(pixels.0) / self.own.0, f64::from(pixels.1) / self.own.1);
        // On the very edge between two of them it may be either.
        let is_on_edge = |at: f64, part: f64| (at - at.round()).abs() * self.scale / part < 0.05;
        let mut seen = 0;
        for (x, y) in (0..1440).flat_map(|y| (y % 7..2560).step_by(7).map(move |x| (x, y))) {
            let (at_x, at_y) = self.place((x, y));
            let is_there = (0.0..self.own.0).contains(&at_x) && (0.0..self.own.1).contains(&at_y);
            let (at_x, at_y) = (at_x * wide, at_y * high);
            if is_on_edge(at_x, wide) || is_on_edge(at_y, high) {
                continue;
            }
            seen += usize::from(is_there);
            let expected = if is_there { color(at_x as u32, at_y as u32) } else { BACKGROUND };
            let found = shot.pixel(x, y);
            assert!(
                is_near(found, expected, 1),
                "{what}, scale {}: {found:?} at {x}, {y} is not {expected:?}",
                self.scale
            );
        }
        assert!(seen > 500, "{what}: only {seen} pixels are seen");
    }
}

/// What the picture of this size looks like when it is turned.
fn size_of(turn: u32) -> (f64, f64) {
    let (width, height) = (f64::from(GIANT.0), f64::from(GIANT.1));
    if turn > 4 { (height, width) } else { (width, height) }
}

// Given: an image of 17000x1500 in which no two pixels near each other are alike, turned in all eight ways of EXIF, at
// zooms from 100% to 10000%, moved so that each of its corners and its middle are seen.
// Expected: each pixel of the screen is the one that the file has there, also where two parts meet.
#[test]
fn i__giant_picture_is_drawn_like_any_other() {
    std::thread::scope(|scope| {
        for turn in 1..=8 {
            scope.spawn(move || {
                let folder = Folder::new();
                folder.write("image.tiff", tiff(GIANT, turn, speckle));
                let mut app = alone(launch_in(&folder.path(""), "image.tiff"));
                let mut lies = Lies::new(size_of(turn));
                let color = |x: u32, y: u32| {
                    let (x, y) = stored_at(turn, (x, y));
                    speckle(x, y).map(f64::from)
                };
                // Over a corner, near the other one, and in the middle.
                let (left, top) = (lies.origin.0 as f32 / 2.0, lies.origin.1 as f32 / 2.0);
                for at in [(left + 0.5, top + 0.5), (1279.5 - left, 719.5 - top), (640.0, 360.0)] {
                    let steps = (1.0 / lies.scale).ln() / 1.1f64.ln();
                    lies.zoom(&mut app, at, steps.ceil() as i32);
                    lies.compare(&mut app, &format!("turn {turn} at {at:?}"), color);
                    lies.zoom(&mut app, at, 12);
                    lies.compare(&mut app, &format!("turn {turn} at {at:?}"), color);
                    lies.zoom(&mut app, at, 40);
                    lies.compare(&mut app, &format!("turn {turn} at {at:?}"), color);
                    app.click_with(Middle, at);
                    lies = Lies::new(size_of(turn));
                }
            });
        }
    });
}

// Given: an image of 17000x1500 whose pixels are transparent to different degrees, over a color.
// Expected: each pixel of the screen is the one of the file over that color, as it would be under a small one.
#[test]
fn i__giant_transparent_picture_shows_background() {
    let alpha = |x: u32, y: u32| (speckle(x, y)[0] / 2).wrapping_add((x / 8) as u8);
    let folder = Folder::new();
    folder.write(
        "image.tiff",
        tiff(GIANT, 1, |x, y| {
            let [red, green, blue] = speckle(x, y);
            [red, green, blue, alpha(x, y)]
        }),
    );
    let launch = launch_in(&folder.path(""), "image.tiff");
    let mut app = Setup::new(launch).config(bare(behaviour(r#"{ "background": ["204060"] }"#))).start();
    let color = |x: u32, y: u32| {
        let part = f64::from(alpha(x, y)) / 255.0;
        let (own, below) = (speckle(x, y), [0x20, 0x40, 0x60]);
        [0, 1, 2].map(|channel| f64::from(own[channel]) * part + f64::from(below[channel]) * (1.0 - part))
    };
    let mut lies = Lies::new(size_of(1));
    for (at, steps) in [((640.0, 360.0), 29), ((300.0, 350.0), 5), ((900.0, 300.0), 20)] {
        lies.zoom(&mut app, at, steps);
        lies.compare(&mut app, "transparent", color);
    }
}

// Given: images of 17000x1500: stripes of a pixel in black and white in both directions, and black with one white line;
// at zooms from 1% to 90%.
// Expected: the stripes are an even gray at every zoom, and the line has the same light at all of them, wherever it is.
#[test]
fn i__giant_picture_made_smaller_is_smooth() {
    let folder = Folder::new();
    let gray = |x: u32, y: u32| if (x + y).is_multiple_of(2) { [255; 3] } else { [0; 3] };
    folder.write("stripes.tiff", tiff(GIANT, 1, gray));
    folder.write("line.tiff", tiff(GIANT, 1, |x, _| if x == 8011 { [255; 3] } else { [0; 3] }));
    let [mut stripes, mut line] = ["stripes.tiff", "line.tiff"].map(|name| alone(launch_in(&folder.path(""), name)));
    let mut lies = [Lies::new(size_of(1)), Lies::new(size_of(1))];
    for steps in [0, -19, 21, 3, 3, 4, 4, 5, 3, 3] {
        lies[0].zoom(&mut stripes, (640.0, 360.0), steps);
        lies[1].zoom(&mut line, (640.0, 360.0), steps);
        let scale = lies[0].scale;
        if scale > 0.95 {
            break;
        }
        let (half, high) = ((8500.0 * scale).min(1280.0) as u32, (750.0 * scale).min(720.0) as u32);
        let shot = stripes.shot();
        for (x, y) in [(1280 - half + 3, 720), (1280, 720 - high + 2), (1280, 720), (1500.min(1278 + half), 721)] {
            let found = shot.pixel(x, y)[0];
            assert!(found.abs_diff(127) < 16, "scale {scale}: {found} at {x}, {y}");
        }
        let shot = line.shot();
        let light: f64 = (1280 - half..1280 + half).map(|x| f64::from(shot.pixel(x, 720)[1])).sum::<f64>() / 255.0;
        assert!((light / scale - 1.0).abs() < 0.2, "scale {scale}: {light}");
    }
}

// ---- pixels as squares

const MIDDLE: (f32, f32) = (640.0, 360.0);

/// An image in which no two pixels near each other are alike.
fn speckled(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| Rgb(speckle(x, y)))
}

// Given: images, also turned and with transparent parts, videos, also with colors for four pixels at once, with 10 bits,
// cut at the edges and with wide pixels, and an image of 17000x1500 in which no two pixels near each other are alike;
// `x` pressed, zooms from 130% to 10000%.
// Expected: each pixel of the screen has the color of the pixel of the file that is there, and nothing of its
// neighbours.
#[test]
fn i__pixelated_picture_shows_its_pixels_as_squares() {
    let folder = Folder::new();
    speckled(90, 60).save(folder.path("image.png")).unwrap();
    let image = folder.path("image.png");
    for name in [
        image.to_str().unwrap(),
        "turned/6.jpg",
        "formats/png.png",
        "turned/6.mp4",
        "card/h264.mp4",
        "card/h264_cropped.mp4",
        "card/hevc_10_bit.mkv",
    ] {
        for on in [On::Card, On::Processor] {
            let mut app = Setup::of(name).config(bare(behaviour(r#"{ "background": ["000000"] }"#))).on(on).start();
            app.keys("space x");
            app.wait(0.05);
            let (own, pixels) = app.player(|player| {
                let picture = player.picture().unwrap();
                (picture.own_size(), picture.turn.size((picture.width, picture.height)))
            });
            let mut lies = Lies::new(own);
            // At 100% each has at least one pixel of the screen for itself.
            lies.zoom_to(&mut app, MIDDLE, 1.0);
            let shot = app.shot();
            let on_screen = |number: u32, origin: f64, own: f64, pixels: u32| {
                (origin.round() + (f64::from(number) + 0.5) * own / f64::from(pixels)) as u32
            };
            let color = |x: u32, y: u32| {
                shot.pixel(on_screen(x, lies_at(own).0, own.0, pixels.0), on_screen(y, lies_at(own).1, own.1, pixels.1))
            };
            for (at, scale) in [(MIDDLE, 1.31), (MIDDLE, 2.0), ((600.0, 340.0), 7.4), (MIDDLE, 41.0), (MIDDLE, 100.0)] {
                lies.zoom_to(&mut app, at, scale);
                lies.compare_squares(&mut app, &format!("{name} on {on:?}"), pixels, color);
            }
        }
    }

    for turn in [1, 6] {
        let folder = Folder::new();
        folder.write("image.tiff", tiff(GIANT, turn, speckle));
        let mut app = alone(launch_in(&folder.path(""), "image.tiff"));
        app.key("x");
        let mut lies = Lies::new(size_of(turn));
        let pixels = (lies.own.0 as u32, lies.own.1 as u32);
        let color = |x: u32, y: u32| {
            let (x, y) = stored_at(turn, (x, y));
            speckle(x, y)
        };
        for (at, scale) in [(MIDDLE, 1.3), ((500.0, 350.0), 3.0), (MIDDLE, 20.0), ((700.0, 380.0), 100.0)] {
            lies.zoom_to(&mut app, at, scale);
            lies.compare_squares(&mut app, &format!("turn {turn}"), pixels, color);
        }
    }
}

/// Where a picture of this size begins at 100% in the middle of the window.
fn lies_at(own: (f64, f64)) -> (f64, f64) {
    (1280.0 - own.0 / 2.0, 720.0 - own.1 / 2.0)
}

// Given: an image and a video that fill the window; `x` pressed over the image, then the video opened as the next file
// and the image dropped; `x` pressed again.
// Expected: at the start the image is smooth. After `x` it and what is opened later look as when `x` was pressed over
// them, after the second one as when it was not.
#[test]
fn i__pixelation_stays_for_next_file() {
    let folder = Folder::new();
    speckled(90, 60).save(folder.path("1.png")).unwrap();
    folder.copy("card/h264.mp4", "2.mp4");
    let shot = |name: &str, keys: &str| {
        let mut app = alone(launch_in(&folder.path(""), name));
        app.keys(keys);
        // The video is compared at its first picture.
        app.seek(0.0);
        app.wait(0.05);
        app.shot()
    };
    let [smooth, squares] = ["space", "space x"].map(|keys| ["1.png", "2.mp4"].map(|name| shot(name, keys)));
    let is_same = |app: &mut App, expected: &Shot| {
        if app.player(Player::is_playing) {
            app.key("space");
        }
        app.seek(0.0);
        app.wait(0.05);
        app.shot().is_same(expected, expected.whole())
    };
    (0..2).for_each(|file| assert!(!smooth[file].is_same(&squares[file], smooth[file].whole())));

    let mut app = alone(launch_in(&folder.path(""), "1.png"));
    assert!(is_same(&mut app, &smooth[0]));
    app.key("x");
    assert!(is_same(&mut app, &squares[0]));
    app.key("lshift+.");
    app.wait_until(|app| app.file() == "2.mp4" && app.has_file());
    assert!(is_same(&mut app, &squares[1]));
    app.drop_files(MIDDLE, &[folder.path("1.png")]);
    app.wait_until(|app| app.file() == "1.png" && app.has_file());
    assert!(is_same(&mut app, &squares[0]));
    app.key("x");
    assert!(is_same(&mut app, &smooth[0]));
}

// Given: images and a video at 100% and smaller, one of them a giant one; a drawing at several sizes, also larger than
// its own.
// Expected: with and without `x` they look the same.
#[test]
fn i__pixelation_changes_only_what_is_made_larger() {
    let folder = Folder::new();
    folder.write("giant.tiff", tiff(GIANT, 1, speckle));
    speckled(90, 60).save(folder.path("small.png")).unwrap();
    speckled(2560, 1440).save(folder.path("large.png")).unwrap();
    folder.copy("card/h264.mp4", "video.mp4");
    folder.copy("formats/svg.svg", "drawing.svg");
    for (name, scales) in [
        ("small.png", &[1.0, 0.6][..]),
        ("large.png", &[1.0, 0.71, 0.2]),
        ("video.mp4", &[1.0, 0.5]),
        ("giant.tiff", &[1.0, 0.8, 0.1, 0.05]),
        ("drawing.svg", &[1.0, 5.3, 0.5, 30.0]),
    ] {
        let mut app = alone(launch_in(&folder.path(""), name));
        app.key("space");
        let mut lies = Lies::new(app.player(|player| player.picture().unwrap().own_size()));
        for scale in scales {
            lies.zoom_to(&mut app, MIDDLE, *scale);
            app.wait(0.05);
            let before = app.shot();
            app.key("x");
            assert_eq!(app.shot().furthest(&before), 0, "{name} at {scale}");
            app.key("x");
        }
    }
}
