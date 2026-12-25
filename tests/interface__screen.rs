use crate::{app::*, support::*};
use pdplay::launch::Launch;

/// Where the screens begin in the window: 32 above and to the left of what is drawn.
const NO_FILE: (f32, f32) = (252.0, 164.0);
const ERROR: (f32, f32) = (272.0, 164.0);

/// Where the values of the rows of the error screen begin and end, and the place of `error`. The frame of the log is 12
/// further.
const VALUES: (f32, f32) = (ERROR.0 + 108.0, ERROR.0 + 332.0);
const ERROR_PLACE: (f32, f32) = (ERROR.1 + 257.0, ERROR.1 + 360.0);

fn launch(wd: &str, path: &str) -> Launch {
    Launch { wd: wd.into(), path: Some(path.into()), subtitles: Vec::new() }
}

#[track_caller]
fn cut_rows(app: &mut App) -> [String; 2] {
    app.screen(|screen, window, cx| screen.cut_rows(window, cx))
}

fn log(app: &mut App) -> String {
    app.screen(|screen, _, _| screen.log())
}

// Given: files that do not open, their paths relative, with dots, with a double slash and absolute; the player launched
// from some folder with and without a file.
// Expected: `path` shows each exactly as it was given, `wd` shows the folder, and both are drawn.
#[test]
fn i__path_is_shown_as_given() {
    for path in ["a.mp4", "./b/../a.mp4", "Videos//a.mp4", "/tmp/no such.mp4", "~/a.mp4"] {
        let mut app = Setup::new(launch("/home/user/Videos", path)).start();
        assert_eq!(cut_rows(&mut app), ["/home/user/Videos", path]);
        assert!(log(&mut app).starts_with(&format!("wd: /home/user/Videos\npath: {path}\nerror: ")));
        let shot = app.shot();
        for row in [184.0, 220.0] {
            let place = (VALUES.0..VALUES.1 - 30.0, ERROR.1 + row + 5.0..ERROR.1 + row + 32.0);
            assert_eq!(shot.brightest(place), TEXT[1]);
        }
    }
    let mut app = App::without_file();
    assert_eq!(cut_rows(&mut app)[0], "/home/user");
}

// Given: a video cut off after its beginning, a missing file, a damaged image, and no file.
// Expected: `error` starts with the function that failed and has everything it returned, or tells how to launch the
// player.
#[test]
fn i__error_names_function_and_what_it_returned() {
    let folder = Folder::new();
    folder.write("damaged.png", &std::fs::read(media("image.png")).unwrap()[..60]);
    folder.write("cut.mp4", &std::fs::read(media("video_with_sound.mp4")).unwrap()[..2000]);
    let error = |name: &str| {
        let mut app = Setup::new(launch_in(&folder.path(""), name)).start();
        log(&mut app).split_once("error: ").unwrap().1.to_owned()
    };
    let video = error("cut.mp4");
    assert!(video.starts_with("avformat_open_input:\n"), "{video}");
    for part in ["Invalid data found when processing input", "[mov,mp4,m4a,3gp,3g2,mj2]", "moov atom not found"] {
        assert!(video.contains(part), "{video}");
    }
    assert_eq!(error("missing.mp4"), "File::open:\nNo such file or directory (os error 2)");
    let image = error("damaged.png");
    assert!(image.split_once(":\n").is_some_and(|(function, returned)| !function.is_empty() && !returned.is_empty()));
    assert_eq!(
        log(&mut App::without_file()),
        "wd: /home/user\npath: none\nerror: no file given\nusage: pdplay play PATH"
    );
}

// Given: a folder and a path that are both much longer than their rows, and ones that just fit.
// Expected: "…" stands in the middle of the long ones between their own beginning and end, nothing is drawn past the
// row or over the copy icon, and as much is kept as fits.
#[test]
fn i__long_wd_and_path_are_cut_in_middle() {
    let long: String = (0..60).map(|index| char::from(b'a' + index % 26)).collect();
    let mut app = App::failed_at(launch(&format!("/{long}"), &long), "no");
    let rows = cut_rows(&mut app);
    for (row, whole) in rows.iter().zip([format!("/{long}"), long.clone()]) {
        let (start, end) = row.split_once('…').expect("nothing is cut");
        assert!(whole.starts_with(start) && whole.ends_with(end), "{row}");
        assert!(start.len().abs_diff(end.len()) <= 1 && start.len() > 8, "{row}");
    }
    let shot = app.shot();
    let (x, y) = ERROR;
    // Right of the rows, and right of the copy icon in the first one.
    assert!(!shot.has_drawing((x + 334.0..x + 343.0, y + 190.0..y + 212.0), BACKGROUND));
    assert!(!shot.has_drawing((x + 332.0..x + 343.0, y + 222.0..y + 250.0), BACKGROUND));
    assert!(!shot.has_drawing((x + 344.0..x + 374.0, y + 190.0..y + 250.0), SURFACE));

    // Exactly as many characters as are kept fit, one more does not.
    for (row, kept) in rows.iter().enumerate() {
        let count = kept.chars().count();
        let is_cut = |text: &str| cut_rows(&mut App::failed_at(launch(text, text), "no"))[row].contains('…');
        assert!(!is_cut(&long[..count]) && is_cut(&long[..count + 1]));
    }
}

/// How many lines of text there are in the place of `error` when it is long enough to see them all.
fn drawn_lines(shot: &Shot, (left, right): (f32, f32)) -> usize {
    let has_text = |y: f32| shot.count((left..right, y..y + 0.5), |color| color[0] > 0x80) > 0;
    let rows: Vec<bool> = (0..206).map(|row| has_text(ERROR_PLACE.0 + row as f32 / 2.0)).collect();
    // Letters without gaps from top to bottom.
    rows.windows(2).filter(|pair| !pair[0] && pair[1]).count()
}

// Given: an error with a line wider than the log, with spaces and without, and one that is short.
// Expected: it goes on in the next lines, which start where the first one does, and nothing is drawn past the log.
#[test]
fn i__long_error_line_wraps() {
    let (x, y) = ERROR;
    for (returned, lines) in [("HHH HHH", 2), (&*"HHHH ".repeat(9), 3), (&*"H".repeat(70), 4)] {
        let shot = App::failed(returned).shot();
        assert_eq!(drawn_lines(&shot, VALUES), lines, "{returned}");
        assert!(!shot.has_drawing((x + 332.0..x + 343.0, y + 257.0..y + 359.0), BACKGROUND));
        assert!(!shot.has_drawing((x + 34.0..x + 96.0, y + 280.0..y + 359.0), BACKGROUND));
        assert!(!shot.has_drawing((x + 97.0..x + 108.0, y + 257.0..y + 359.0), BACKGROUND));
    }
}

// Given: an error of 10 lines, scrolled down past its end and back up past its beginning; the wheel turned elsewhere.
// Expected: only the place of `error` changes; it stops with the last line whole and at the very beginning.
#[test]
fn i__error_scrolls_in_its_place() {
    let lines: Vec<String> = (1..10).map(|line| format!("line {line}")).collect();
    let mut app = App::failed(&lines.join("\n"));
    let start = app.shot();
    // Up to the frame of the log.
    let (left, right, (top, bottom)) = (VALUES.0, VALUES.1 + 11.0, ERROR_PLACE);
    let is_rest_same = |shot: &Shot| {
        [(0.0..WIDTH, 0.0..top), (0.0..WIDTH, bottom..HEIGHT), (0.0..left, top..bottom), (right..WIDTH, top..bottom)]
            .into_iter()
            .all(|part| shot.is_same(&start, part))
    };
    let is_error_same = |shot: &Shot, other: &Shot| shot.is_same(other, (left..right, top..bottom));

    app.move_to((left, ERROR.1 + 60.0));
    app.scroll_down(40.0);
    assert!(is_error_same(&app.shot(), &start));
    app.move_to((left + 20.0, top + 50.0));
    app.scroll_down(40.0);
    let middle = app.shot();
    assert!(is_rest_same(&middle) && !is_error_same(&middle, &start));
    app.scroll_down(10_000.0);
    let end = app.shot();
    assert!(is_rest_same(&end) && !is_error_same(&end, &middle));
    // The last line is whole and has the same space below as the other rows have.
    assert_eq!(end.brightest((left..right, bottom - 24.0..bottom - 10.0)), TEXT[1]);
    assert!(!end.has_drawing((left..right, bottom - 7.0..bottom - 1.0), BACKGROUND));
    app.scroll_down(-10_000.0);
    assert!(is_error_same(&app.shot(), &start));
}

// Given: errors of 4 lines, which fit, and of 10 lines, at their beginning and scrolled to the end.
// Expected: the bottom edge is fainter the lower it is, down to the color of the log, but only while there is more
// below.
#[test]
fn i__error_fades_while_hidden_below() {
    let error = |count: usize| vec!["HHHHHHHHHH"; count - 1].join("\n");
    let (x, y) = (VALUES.0, ERROR_PLACE.0);
    let brightest = |shot: &Shot, from: f32, to: f32| shot.brightest((x..x + 80.0, y + from..y + to));

    let mut app = App::failed(&error(10));
    let shot = app.shot();
    assert_eq!(brightest(&shot, 40.0, 70.0), TEXT[1]);
    let (upper, lower) = (brightest(&shot, 72.0, 82.0), brightest(&shot, 94.0, 103.0));
    assert!(upper < TEXT[1] && lower < upper - 40, "{upper} {lower}");
    assert!(brightest(&shot, 101.0, 102.0) < 0x20);
    // Beside the letters as well. The gradient may be off by 1.
    assert!(shot.brightest((x + 90.0..x + 200.0, y + 72.0..y + 102.0)) <= BACKGROUND[1] + 1);
    app.move_to((x + 20.0, y + 20.0));
    app.scroll_down(10_000.0);
    assert_eq!(brightest(&app.shot(), 80.0, 92.0), TEXT[1]);
    assert_eq!(brightest(&App::failed(&error(4)).shot(), 72.0, 86.0), TEXT[1]);
}

// Given: an error screen with a long folder, a long path and an error of 10 lines; the log copied with the icon and
// with the key; a click beside the icon, and one that begins or ends beside it.
// Expected: the clipboard has all of it as plain text, each row with its name from a new line. The others copy nothing.
#[test]
fn i__whole_log_is_copied() {
    let (wd, path) = (format!("/{}", "w".repeat(80)), "p".repeat(80));
    let error: Vec<String> = (1..10).map(|line| format!("line {line}")).collect();
    let error = error.join("\n");
    let mut app = App::failed_at(launch(&wd, &path), &error);
    let (icon, beside) = ((ERROR.0 + 320.0, ERROR.1 + 202.0), (ERROR.0 + 200.0, ERROR.1 + 204.0));
    app.click(beside);
    for (from, to) in [(beside, icon), (icon, beside)] {
        app.drag(from, to);
        app.release(gpui::MouseButton::Left);
    }
    app.click_with(gpui::MouseButton::Right, icon);
    assert_eq!(app.clipboard(), None);
    let whole = format!("wd: {wd}\npath: {path}\nerror: function:\n{error}");
    app.click(icon);
    assert_eq!(app.clipboard().unwrap(), whole);
    app.set_clipboard("");
    app.key("lctrl+c");
    assert_eq!(app.clipboard().unwrap(), whole);
}

// Given: both screens, the log copied with a click and with a key, also twice in a row.
// Expected: the icon turns into the check mark for 1.5 seconds after the last copy, then it is as before.
#[test]
fn i__copied_log_shows_check_mark() {
    for (mut app, (x, y), left) in [(App::failed("no"), ERROR, 312.0), (App::without_file(), NO_FILE, 352.0)] {
        let (x, y) = (x + 32.0 + left - 26.0, y + 184.0 + 11.0);
        let is_mark = |app: &mut App| {
            let shot = app.shot();
            // The long stroke of the mark, the lower corner of the front sheet of the icon.
            let (mark, icon) = (shot.at((x + 9.5, y + 7.75))[0] > 0xb0, shot.at((x + 0.75, y + 10.0))[0] > 0x70);
            assert_ne!(mark, icon);
            mark
        };
        assert!(!is_mark(&mut app));
        for by_key in [false, true] {
            let copy = |app: &mut App| if by_key { app.key("lctrl+c") } else { app.click((x + 7.0, y + 7.0)) };
            copy(&mut app);
            assert!(is_mark(&mut app));
            app.wait(1.4);
            assert!(is_mark(&mut app));
            copy(&mut app);
            app.wait(1.4);
            assert!(is_mark(&mut app));
            app.wait(0.2);
            assert!(!is_mark(&mut app));
        }
    }
}

// Given: both screens in windows too low and too narrow for them.
// Expected: everything is as large as fits with 32 around it at full size, with the same proportions.
#[test]
fn i__screen_gets_smaller_in_small_window() {
    let broken = launch_in(&media(""), "missing.mp4");
    for (width, launch) in [(776.0, Launch { wd: media(""), path: None, subtitles: Vec::new() }), (736.0, broken)] {
        for (window, scale) in [((width / 2.0, 700.0), 0.5), ((1280.0, 392.0 * 0.75), 0.75), ((width, 392.0), 1.0)] {
            let shot = Setup::new(launch.clone()).size(window.0, window.1).start().shot();
            let (left, top) = ((window.0 - width * scale) / 2.0, (window.1 - 392.0 * scale) / 2.0);
            let edges = [
                left + 32.0 * scale,
                top + 32.0 * scale,
                window.0 - left - 32.0 * scale,
                window.1 - top - 32.0 * scale,
            ];
            shot.assert_drawn(shot.whole(), SURFACE, edges, 1.5);
            // The drop field, just inside and outside of its edges, and a corner that is drawn in it.
            let at = |x: f32, y: f32| shot.at((left + x * scale, top + y * scale));
            let field = width - 32.0 - 328.0;
            for (x, y, color) in [
                (field - 6.0, 200.0, SURFACE),
                (field + 6.0, 200.0, BACKGROUND),
                (field + 164.0, 26.0, SURFACE),
                (field + 164.0, 38.0, BACKGROUND),
                (field + 164.0, 354.0, BACKGROUND),
                (field + 164.0, 365.0, SURFACE),
            ] {
                assert_eq!(at(x, y), color, "{x} {y} of {width} at {scale}");
            }
            assert!(at(field + 16.0, 62.0)[1] > 0x80 && at(field + 16.0, 90.0) == BACKGROUND);
        }
    }
}
