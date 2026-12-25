use crate::{app::*, support::*};
use gpui::MouseButton::Middle;
use image::{DynamicImage, Frame, GrayAlphaImage, LumaA, Rgb, RgbImage, Rgba, RgbaImage, codecs::gif::GifEncoder};
use pdplay::actions::Place;

const VIDEO: &str = "video_with_sound.mp4";
const IMAGE: &str = "image.png";

/// A color that no other place near has.
fn speckle(x: i32, y: i32) -> [u8; 3] {
    let number = (x as u32).wrapping_mul(2_654_435_761) ^ (y as u32).wrapping_mul(3_266_489_917);
    let [red, green, blue, _] = (number ^ (number >> 15)).to_le_bytes();
    [red, green, blue]
}

fn speckles(folder: &Folder, width: u32, height: u32) -> pdplay::launch::Launch {
    let image = RgbImage::from_fn(width, height, |x, y| Rgb(speckle(x as i32, y as i32)));
    image.save(folder.path("speckles.png")).unwrap();
    launch_in(&folder.path(""), "speckles.png")
}

fn hex(color: &[u8]) -> String {
    color.iter().map(|value| format!("{value:02X}")).collect()
}

/// The upper left corner of the box when the cursor is here.
fn corner(shot: &Shot, cursor: (f32, f32)) -> (f32, f32) {
    let along = |cursor: f32, length: f32, whole: f32| {
        let start = if cursor + 20.0 + length <= whole { cursor + 20.0 } else { cursor - 20.0 - length };
        start.clamp(0.0, whole - length)
    };
    (along(cursor.0, 170.0, shot.size.0), along(cursor.1, 206.0, shot.size.1))
}

/// Whether the box is there: its edge around the pixels and beside the color.
fn has_box(shot: &Shot, cursor: (f32, f32)) -> bool {
    let (x, y) = corner(shot, cursor);
    let places = [(85.0, 3.0), (3.0, 85.0), (167.0, 85.0), (85.0, 203.0), (150.0, 188.0)];
    places.iter().all(|(right, down)| shot.at((x + right, y + down)) == SURFACE)
}

/// The 11x11 pixels in the box, row by row.
fn cells(shot: &Shot, cursor: (f32, f32)) -> Vec<[u8; 3]> {
    let (x, y) = corner(shot, cursor);
    let middle = |cell: usize| 8.0 + 14.0 * (cell as f32 + 0.5);
    (0..121).map(|cell| shot.at((x + middle(cell % 11), y + middle(cell / 11)))).collect()
}

/// The color beside its number.
fn sample(shot: &Shot, cursor: (f32, f32)) -> [u8; 3] {
    let (x, y) = corner(shot, cursor);
    shot.at((x + 18.0, y + 188.0))
}

/// Shows the pipette and clicks there.
fn copy(app: &mut App, at: (f32, f32)) -> String {
    app.move_to(at);
    app.key("c");
    app.set_clipboard("");
    app.click(at);
    app.clipboard().unwrap()
}

// Given: a video, an image and a sound file; the key of the pipette pressed with the cursor over the picture, beside
// it, over the panel and outside the window.
// Expected: the box is 20 right of the cursor and below it and follows it, and the cursor is a cross, but only over the
// picture. With a sound file there is no pipette.
#[test]
fn i__box_is_next_to_cursor_over_picture() {
    for name in [VIDEO, IMAGE] {
        let mut app = App::open(name);
        app.key("space");
        let assert_seen = |app: &mut App, at: (f32, f32), is_there: bool| {
            app.move_to(at);
            assert_eq!((has_box(&app.shot(), at), app.has_cross()), (is_there, is_there), "{name} at {at:?}");
        };
        assert_seen(&mut app, (500.0, 300.0), false);
        app.key("c");
        assert!(has_box(&app.shot(), (500.0, 300.0)));
        // The video is 890 wide in the middle of the window, the image 906.
        for (x, y, is_there) in [
            (640.0, 200.0, true),
            (200.0, 100.0, true),
            (184.0, 100.0, false),
            (500.0, 0.0, true),
            (1080.0, 100.0, true),
            (1096.0, 100.0, false),
            (700.0, 400.0, true),
            (700.0, PANEL + 30.0, false),
        ] {
            assert_seen(&mut app, (x, y), is_there);
        }
        app.move_to((700.0, 400.0));
        app.leave_window(false);
        assert!(!has_box(&app.shot(), (700.0, 400.0)));
    }
    let mut app = App::open("audio.flac");
    app.move_to((500.0, 300.0));
    app.key("c");
    assert!(!app.shot().has_drawing((0.0..WIDTH, 0.0..PANEL), BACKGROUND) && !app.has_cross());
    app.key("space");
    assert!(!app.is_playing(), "the pipette has the keyboard");
}

// Given: windows of different sizes, the smallest hardly higher than the box; the cursor at places near every edge.
// Expected: the box is whole inside the window, on the other side of the cursor where it does not fit.
#[test]
fn i__box_is_whole_inside_window() {
    let folder = Folder::new();
    let launch = speckles(&folder, 1000, 600);
    for (width, height) in [(1280.0, 720.0), (324.0, 260.0)] {
        let mut app = Setup::new(launch.clone()).size(width, height).start();
        app.move_to((width / 2.0, 100.0));
        app.turn_wheel(12.0);
        app.key("c");
        for x in [2.0, width / 2.0, width - 189.0, width - 191.0, width - 2.0] {
            for y in
                [2.0, height / 2.0, height - 225.0, height - 227.0, height - 54.0].into_iter().filter(|y| *y >= 0.0)
            {
                app.move_to((x, y));
                assert!(has_box(&app.shot(), (x, y)), "{x} {y} in {width}x{height}");
            }
        }
    }
}

// Given: an image in which every pixel has another color, larger and smaller than its place, zoomed in and moved; the
// cursor in the middle and near the corners.
// Expected: the box shows the 11x11 pixels of the file around the one under the cursor, black where the file has none,
// a black and white frame around the middle one, and its color below.
#[test]
fn i__box_shows_pixels_of_file_at_any_zoom() {
    let folder = Folder::new();
    let mut seen = 0;
    for (width, height) in [(1600, 900), (400, 300), (23, 17)] {
        for (zoom, is_moved) in [(0.0, false), (4.0, false), (14.0, true), (30.0, true)] {
            let mut app = Setup::new(speckles(&folder, width, height)).start();
            app.move_to((500.0, 300.0));
            app.turn_wheel(zoom);
            if is_moved {
                app.press(Middle);
                app.move_to((590.0, 390.0));
                app.release(Middle);
            }
            // Where the wheel and the middle button have brought it, in pixels of the screen. No more than 10000%.
            let place = (1280.0 / f64::from(width)).min(680.0 / f64::from(height)) * 2.0;
            let scale = (place * 1.1f64.powf(zoom.into())).min(100.0);
            let start = |whole: f64, length: u32, cursor: f64| {
                let corner = whole - f64::from(length) * place / 2.0;
                2.0 * cursor + if is_moved { 180.0 } else { 0.0 } - (2.0 * cursor - corner) * scale / place
            };
            let (left, top) = (start(1280.0, width, 500.0), start(680.0, height, 300.0));
            app.key("c");
            let near = |start: f64, length: u32, whole: f64| {
                [start.max(0.0) + 3.0, (start + f64::from(length) * scale).min(whole) - 3.0].map(|at| at / 2.0)
            };
            let (xs, ys) = (near(left, width, 2560.0), near(top, height, 1360.0));
            for (x, y) in [(640.3, 333.0), (700.0, 340.5), (xs[0], ys[0]), (xs[1], ys[1])] {
                let cursor = (x as f32, y as f32);
                app.move_to(cursor);
                let pixel = |cursor: f64, start: f64| ((cursor * 2.0).floor() + 0.5 - start) / scale;
                let (column, row) = (pixel(x, left), pixel(y, top));
                // The picture is put at whole pixels of the screen, so the edge between two may be half of one away.
                let is_near_edge = |place: f64| ((place + 0.5).fract() - 0.5).abs() * scale < 0.6;
                if scale < 1.5 || is_near_edge(column) || is_near_edge(row) {
                    continue;
                }
                seen += 1;
                let color = |x: i32, y: i32| {
                    let is_there = (0..width as i32).contains(&x) && (0..height as i32).contains(&y);
                    if is_there { speckle(x, y) } else { BLACK }
                };
                let (column, row) = (column.floor() as i32, row.floor() as i32);
                let expected: Vec<_> =
                    (0..121).map(|cell| color(column + cell % 11 - 5, row + cell / 11 - 5)).collect();
                let shot = app.shot();
                assert_eq!(cells(&shot, cursor), expected, "{width}x{height}, {zoom} steps, {cursor:?}");
                assert_eq!(sample(&shot, cursor), color(column, row));
                let corner = corner(&shot, cursor);
                let frame = |by: f32| {
                    [(by, 0.0), (-by, 0.0), (0.0, by), (0.0, -by)]
                        .map(|(x, y)| shot.at((corner.0 + 85.0 + x, corner.1 + 85.0 + y)))
                };
                assert_eq!([6.5, 7.5, 8.5].map(frame), [[BLACK; 4], [WHITE; 4], [BLACK; 4]]);
            }
        }
    }
    assert!(seen > 24, "{seen}");
}

// Given: files of every kind of color, with transparent parts too over each background, in a window where a pixel of
// the file is one of the screen; an SVG at two zooms.
// Expected: at many points the pipette copies exactly the color that is on the screen there. That of a file with an
// alpha channel gives it over the background.
#[test]
fn i__color_is_the_one_on_screen() {
    for name in [
        "h264.mp4",
        "hevc.mov",
        "av1.webm",
        "vp9.webm",
        "vp8.webm",
        "mpeg2.ts",
        "prores.mov",
        "ffv1.mkv",
        "animation.mov",
        "png.png",
        "webp.webp",
        "gif.gif",
        "avif.avif",
        "jpegxl.jxl",
        "jpeg.jpg",
        "heic.heic",
        "tiff.tiff",
        "svg.svg",
    ] {
        let name = &format!("formats/{name}");
        let (width, height, has_alpha, panel) = App::open(name).player(|player| {
            let picture = player.picture().unwrap();
            (picture.width as f32, picture.height as f32, picture.has_alpha, panel_of(player))
        });
        let is_drawing = name.ends_with("svg");
        let size = if is_drawing { (450.0, 300.0 + panel) } else { (width.max(648.0) / 2.0, height / 2.0 + panel) };
        let mut app = Setup::of(name).size(size.0, size.1).start();
        app.key("space");
        for (background, zoom) in [(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0), (4, 9.0)] {
            // Nothing is seen through the others.
            if (zoom > 0.0 && !is_drawing) || (background > 0 && !has_alpha) {
                continue;
            }
            app.move_to((size.0 / 2.0, 60.0));
            app.turn_wheel(zoom);
            app.wait(0.05);
            let shot = app.shot();
            let mut seen = 0;
            // Of the drawing there is more than the window shows, of the others exactly this.
            let shown = if is_drawing { size.0 } else { width / 2.0 };
            for number in 0..30 {
                let along = |start: f32, length: f32, number: usize| {
                    start + (length * 2.0 * (number % 30) as f32 / 30.0).floor() / 2.0 + 0.25
                };
                let at = (along((size.0 - shown) / 2.0, shown, number * 17), along(0.0, size.1 - panel, number * 11));
                app.move_to(at);
                app.key("c");
                if !app.has_cross() {
                    app.key("escape");
                    continue;
                }
                app.click(at);
                seen += 1;
                let (copied, shown) = (app.clipboard().unwrap(), shot.at(at));
                let place = format!("{name} at {at:?}, background {background}: {copied} {shown:?}");
                assert_eq!(copied.len(), if has_alpha { 8 } else { 6 });
                if !has_alpha {
                    assert_eq!(copied, hex(&shown), "{place}");
                    continue;
                }
                let part = |at: usize| f32::from(u8::from_str_radix(&copied[at * 2..][..2], 16).unwrap());
                let share = part(3) / 255.0;
                // The two colors of its squares.
                let grays = [[0x5c, 0x4a], [0xd0, 0xff], [0, 0], [0xff, 0xff]][background % 4];
                let is_shown = |under: u8| {
                    let over = |channel: usize| part(channel) * share + f32::from(under) * (1.0 - share);
                    (0..3).all(|channel| (over(channel) - f32::from(shown[channel])).abs() <= 1.01)
                };
                assert!(grays.into_iter().any(is_shown), "{place}");
            }
            assert!(seen > 25, "{name}: {seen}");
            app.key("b");
        }
    }
}

// Given: a file with a transparent part, zoomed, over a checkerboard; the cursor at many points of that part.
// Expected: the box shows what is seen on the screen there: the square under the cursor, and around it the squares
// around it.
#[test]
fn i__transparent_pixels_are_shown_with_background() {
    let mut app = App::open("formats/png.png");
    let own =
        app.player(|player| player.picture().map(|picture| (picture.width as f32, picture.height as f32)).unwrap());
    app.move_to((1000.0, 300.0));
    app.turn_wheel(12.0);
    let shot = app.shot();
    app.key("c");
    let scale = (1280.0 / own.0).min(PANEL_OF_IMAGE / own.1) * 1.1f32.powi(12);
    let (mut squares, mut compared) = ([0; 2], 0);
    for number in 0..40 {
        let (x, y) = (1000.25 + (number * 7 % 40) as f32 * 1.5, 300.25 + (number * 11 % 40) as f32 * 1.5);
        app.move_to((x, y));
        let shown = app.shot();
        let color = shot.at((x, y));
        assert_eq!(sample(&shown, (x, y)), color, "{x} {y}");
        squares[usize::from(color[0] == 0x4a)] += 1;
        for (cell, color) in cells(&shown, (x, y)).into_iter().enumerate() {
            let place = |cursor: f32, cell: usize| cursor + (cell as f32 - 5.0) * scale;
            let (x, y) = (place(x, cell % 11), place(y, cell / 11));
            // The square of a pixel is that of its middle, which may lie in another one than this point does.
            let around = [(-0.6, 0.0), (0.6, 0.0), (0.0, -0.6), (0.0, 0.6)];
            if y < PANEL_OF_IMAGE
                && x < 1280.0
                && around.iter().all(|(right, down)| shot.at((x + right, y + down)) == shot.at((x, y)))
            {
                assert_eq!(color, shot.at((x, y)), "cell {cell}");
                compared += 1;
            }
        }
    }
    assert!(squares[0] > 5 && squares[1] > 5 && compared > 100, "{squares:?} {compared}");
}

const SMALL: (u32, u32) = (16, 9);

/// The middle of a pixel of an image of that size in the window.
fn middle_of((x, y): (u32, u32)) -> (f32, f32) {
    let scale = PANEL_OF_IMAGE / SMALL.1 as f32;
    (640.0 + (x as f32 + 0.5 - SMALL.0 as f32 / 2.0) * scale, (y as f32 + 0.5) * scale)
}

// Given: images in which every pixel has its own color and transparency, written in several formats, over each
// background.
// Expected: the pipette copies the color and the transparency that are in the file, whatever is under it.
#[test]
fn i__color_with_alpha_is_that_of_file() {
    let color = |x: u32, y: u32| {
        let [red, green, blue] = speckle(x as i32, y as i32);
        match (x, y) {
            (0, 0) => [255, 0, 0, 128],
            // Transparent through and through, it still has a color.
            (1, 0) => [10, 200, 30, 0],
            _ => [red, green, blue, [0, 1, 5, 77, 128, 254, 255][(x + y * 16) as usize % 7]],
        }
    };
    let folder = Folder::new();
    let image = RgbaImage::from_fn(SMALL.0, SMALL.1, |x, y| Rgba(color(x, y)));
    for name in ["a.png", "a.webp", "a.tiff", "a.qoi"] {
        image.save(folder.path(name)).unwrap();
        let mut app = Setup::new(launch_in(&folder.path(""), name)).start();
        for number in 0..SMALL.0 * SMALL.1 {
            let (x, y) = (number % SMALL.0, number / SMALL.0);
            if number % 40 == 0 {
                app.key("b");
            }
            assert_eq!(copy(&mut app, middle_of((x, y))), hex(&color(x, y)), "{name} {x} {y}");
        }
    }
    let gray = GrayAlphaImage::from_fn(SMALL.0, SMALL.1, |x, y| LumaA([(x * 15) as u8, (y * 30) as u8]));
    gray.save(folder.path("gray.png")).unwrap();
    let mut app = Setup::new(launch_in(&folder.path(""), "gray.png")).start();
    assert_eq!(copy(&mut app, middle_of((3, 2))), "2D2D2D3C");
}

// Given: images that have an alpha channel and are opaque; the first, opaque frame of an animation with transparent
// ones; files of every kind.
// Expected: the color has eight digits when the file has an alpha channel and six when it has not, in the box too.
#[test]
fn i__only_files_with_alpha_have_eight_digits() {
    let folder = Folder::new();
    let opaque = RgbaImage::from_pixel(SMALL.0, SMALL.1, Rgba([1, 2, 3, 255]));
    opaque.save(folder.path("opaque.png")).unwrap();
    DynamicImage::from(opaque.clone()).to_rgb8().save(folder.path("without.png")).unwrap();
    let write = |name: &str, frames: [&RgbaImage; 2]| {
        let mut encoder = GifEncoder::new(std::fs::File::create(folder.path(name)).unwrap());
        encoder.encode_frames(frames.map(|frame| Frame::new(frame.clone()))).unwrap();
    };
    write("later.gif", [&opaque, &RgbaImage::new(SMALL.0, SMALL.1)]);
    write("never.gif", [&opaque, &opaque]);
    let mut ends = Vec::new();
    for (name, expected) in
        [("opaque.png", "010203FF"), ("without.png", "010203"), ("later.gif", "010203FF"), ("never.gif", "010203")]
    {
        let mut app = Setup::new(launch_in(&folder.path(""), name)).start();
        app.key("space");
        let at = middle_of((7, 4));
        assert_eq!(copy(&mut app, at), expected, "{name}");
        app.key("c");
        let shot = app.shot();
        let (x, y) = corner(&shot, at);
        ends.push(shot.extent((x + 32.0..x + 165.0, y + 176.0..y + 196.0), SURFACE).unwrap()[2]);
    }
    assert_near((ends[0] - ends[1]).into(), 18.0, 2.0);

    // The part of a drawing where there is nothing.
    assert_eq!(copy(&mut App::open("formats/svg.svg"), (1000.0, 334.0)), "00000000");
    for (digits, names) in [
        (
            8,
            "png.png webp.webp gif.gif avif.avif jpegxl.jxl tiff.tiff animation.mov prores.mov vp9.webm vp8.webm ffv1.mkv \
             qoi.qoi ico.ico heic.heic apng.png jpegxl_animated.jxl avif_animated.avif svg.svg \
             ../palette_with_transparency.nut ../opaque_with_alpha.mkv",
        ),
        (6, "jpeg.jpg bmp.bmp pnm.ppm h264.mp4 vp9_opaque.webm mjpeg.mkv ../palette.nut"),
    ] {
        for name in names.split_whitespace() {
            let copied = copy(&mut App::open(&format!("formats/{name}")), (640.0, 334.0));
            assert_eq!(copied.len(), digits, "{name}: {copied}");
            assert!(!name.contains("palette") || copied.starts_with("FF0000"), "{name}: {copied}");
        }
    }
}

// Given: the pipette over a playing video whose frames carry their numbers.
// Expected: the box always shows the pixels of the frame that is on the screen.
#[test]
fn i__box_follows_playing_video() {
    let mut app = App::open("numbered_frames.mp4");
    // On the edge between the columns of the two lowest digits, see `Shot::number`.
    let column = PANEL * 160.0 / 96.0 / 10.0;
    let cursor = (640.0 - column * 4.0, 100.0);
    app.move_to(cursor);
    app.key("c");
    let mut numbers = Vec::new();
    for _ in 0..40 {
        app.wait(0.03);
        let shot = app.shot();
        let number = shot.number(PANEL);
        let digit = |cell: usize| usize::from(cells(&shot, cursor)[cell][1] > 128);
        assert_eq!([digit(55), digit(65)], [number & 1, number >> 1 & 1], "frame {number}");
        numbers.push(number);
    }
    numbers.dedup();
    assert!(numbers.len() > 20);
}

// Given: the pipette over a video; clicks over the panel, beside the picture and on it; the wheel and the middle
// button.
// Expected: a click on the picture copies the color without `#` and closes the pipette. A click elsewhere does what it
// always does, and the wheel and the middle button too, and the pipette stays.
#[test]
fn i__click_copies_color_and_closes_pipette() {
    let mut app = App::open(VIDEO);
    app.move_to((300.0, 300.0));
    app.key("c");
    app.click((20.0, PANEL + 32.0));
    assert!(!app.is_playing());
    app.click((60.0, 300.0));
    app.move_to((300.0, 300.0));
    app.turn_wheel(3.0);
    app.press(Middle);
    app.move_to((320.0, 310.0));
    app.release(Middle);
    assert_eq!(app.clipboard(), None);
    let shot = app.shot();
    assert!(has_box(&shot, (320.0, 310.0)));
    let color = hex(&sample(&shot, (320.0, 310.0)));
    app.click((320.0, 310.0));
    assert_eq!(app.clipboard(), Some(color.clone()));
    assert!(!has_box(&app.shot(), (320.0, 310.0)) && !app.has_cross());
    // It is an ordinary click now, and the player has the keyboard.
    app.set_clipboard("other");
    app.click((700.0, 310.0));
    assert_eq!(app.clipboard().unwrap(), "other");
    app.key("space");
    assert!(app.is_playing());
}

// Given: the pipette, closed by each of its default keys and shown again, and its key held.
// Expected: it closes, and the clipboard stays as it was. Held, the key works once.
#[test]
fn i__pipette_hides_without_copying() {
    let mut app = App::open(IMAGE);
    let cursor = (300.0, 300.0);
    app.move_to(cursor);
    for key in ["c", "escape"] {
        app.key("c");
        assert!(has_box(&app.shot(), cursor));
        app.key(key);
        assert!(!has_box(&app.shot(), cursor) && !app.has_cross(), "{key}");
        assert_eq!(app.clipboard(), None);
    }
    (0..4).for_each(|_| app.hold("c"));
    app.let_go("c");
    assert!(has_box(&app.shot(), cursor));
}

// Given: the pipette over a video; an image dropped on the window, then a sound file.
// Expected: over the image the box is still there without a key and shows its pixels, a click copies one and closes it.
// The sound file closes it.
#[test]
fn i__pipette_stays_for_next_file() {
    let mut app = App::open(VIDEO);
    let cursor = (640.0, 300.0);
    app.move_to(cursor);
    app.key("c");
    app.drop_files(cursor, &[media(IMAGE)]);
    assert_eq!((app.place(), app.has_cross()), (Place::Pipette, true));
    let shot = app.shot();
    assert!(has_box(&shot, cursor));
    // On the screen the shadow of the box lies on it.
    assert_color(sample(&shot, cursor), [0xff, 0, 0xff]);
    app.click(cursor);
    assert_eq!(app.clipboard(), Some(hex(&sample(&shot, cursor))));
    app.key("c");
    app.drop_files(cursor, &[media("audio.flac")]);
    assert_eq!((app.place(), app.has_cross()), (Place::Player, false));
}
