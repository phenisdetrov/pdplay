use crate::{app::*, support::*};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::MouseButton::{Left, Middle, Right};
use pdplay::{
    launch::{Launch, Listener},
    panel::Mode,
    terminal,
};
use pdplay_engine::error::Error;
use std::{
    collections::HashSet,
    fs::{self, File},
    path::Path,
    slice::from_ref,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

const VIDEO: &str = "video_with_sound.mp4";
const SILENT: &str = "video_without_sound.mp4";
const AUDIO: &str = "audio.flac";
const IMAGE: &str = "image.png";
const MAGENTA: [u8; 3] = [255, 0, 255];
const MIDDLE: (f32, f32) = (640.0, 334.0);

/// Takes the files of later launches from the folder `sockets`.
fn listen(app: &mut App, sockets: &Path) -> Listener {
    let (sender, launches): (_, UnboundedReceiver<Launch>) = unbounded();
    let listener = Listener::start(sockets, move |launch| sender.unbounded_send(launch).unwrap()).unwrap();
    app.window(|player, window, cx| player.follow(launches, window, cx));
    listener
}

/// Waits until the window was given the file with this name, and it is open or has failed.
#[track_caller]
fn wait_for(app: &mut App, name: &str) {
    let start = Instant::now();
    while app.read(|player, _| player.path().is_none_or(|path| !path.ends_with(name))) {
        assert!(start.elapsed() < Duration::from_secs(5), "{name} is not given");
        thread::sleep(Duration::from_millis(1));
        app.draw();
    }
    app.settle();
}

fn has_failed(app: &mut App, name: &str) -> bool {
    !app.has_file() && app.screen(|screen, _, _| screen.log()).contains(name)
}

// ---- which file there is

// Given: paths to a video, a video without sound, an audio file and an image, and no path.
// Expected: the window plays or shows each by itself from the beginning; without a path it shows the no-file screen.
#[test]
fn i__launch_opens_file_or_no_file_screen() {
    for (name, colors) in
        [(VIDEO, [RED, GREEN]), (SILENT, [RED, GREEN]), (AUDIO, [BACKGROUND; 2]), (IMAGE, [MAGENTA; 2])]
    {
        let mut app = App::open(name);
        assert_color(app.shot().at(MIDDLE), colors[0]);
        assert_near(app.position(), 0.0, 0.001);
        let has_sound = app.loudness(1.5) > 0.1;
        assert_eq!(has_sound, [VIDEO, AUDIO].contains(&name));
        assert_color(app.shot().at(MIDDLE), colors[1]);
        if name != IMAGE {
            assert!(app.is_playing());
            assert_near(app.position(), 1.5, 0.03);
        }
    }
    let mut app = App::without_file();
    assert!(!app.has_file());
    assert!(app.screen(|screen, _, _| screen.log()).contains("no file given"));
}

// Given: a video, an audio file, an image, animated images and a drawing under names and extensions of something else.
// Expected: each looks as it does under its own name.
#[test]
fn i__type_is_recognized_by_content() {
    let folder = Folder::new();
    for (file, name) in [
        (VIDEO, "video.png"),
        (VIDEO, "video"),
        (AUDIO, "audio.gif"),
        (AUDIO, "audio.txt"),
        (IMAGE, "image.mp4"),
        ("animation.gif", "animation.flac"),
        ("animation.png", "animation.jpg"),
        ("animation.webp", "animation.srt"),
        ("formats/svg.svg", "drawing.txt"),
        ("formats/svgz.svgz", "drawing.png"),
        ("formats/heic.heic", "photo.jpg"),
    ] {
        folder.copy(file, name);
        let [renamed, own] = [launch_in(&folder.path(""), name), launch_in(&media(""), file)].map(|launch| {
            let mut app = Setup::new(launch).start();
            assert!(app.has_file(), "{name}");
            app.wait(0.5);
            app.shot()
        });
        // The files around them, to which the two buttons lead, are not the same.
        for part in [(0.0..WIDTH, 0.0..680.0), (0.0..52.0, 680.0..HEIGHT), (112.0..WIDTH, 680.0..HEIGHT)] {
            assert!(renamed.is_same(&own, part), "{name}");
        }
    }
}

// Given: a missing file, a folder, a text, a damaged image, and an image that is larger than any graphics card takes,
// given at the start and dropped.
// Expected: the window shows the error screen of each and can open another file.
#[test]
fn i__failed_file_shows_error_screen() {
    let folder = Folder::new();
    folder.write("text.mp4", "This is not a video");
    folder.write("damaged.png", &fs::read(media(IMAGE)).unwrap()[..60]);
    let mut files = ["missing.mp4", "", "text.mp4", "damaged.png"].map(|name| folder.path(name)).to_vec();
    files.push(media("image_too_large.png"));
    let too_large = App::open("image_too_large.png").screen(|screen, _, _| screen.log());
    let sizes: Vec<&str> = too_large.split(|sign: char| !sign.is_ascii_digit()).filter(|part| part.len() > 3).collect();
    assert!(sizes.len() == 3 && sizes[0] == "40000" && sizes[1] == sizes[2], "{too_large}");
    for file in files {
        let launch = Launch { wd: "/".into(), path: Some(file.clone()), subtitles: Vec::new() };
        let mut dropped = App::open(VIDEO);
        dropped.drop_files(MIDDLE, from_ref(&file));
        for mut app in [Setup::new(launch).start(), dropped] {
            // The largest one fails only after it is open.
            app.wait_until(|app| !app.has_file());
            assert!(has_failed(&mut app, file.to_str().unwrap()), "{file:?}");
            let shot = app.shot();
            shot.assert_drawn(shot.whole(), SURFACE, [304.0, 196.0, 976.0, 524.0], 1.0);
            app.drop_files((900.0, 360.0), &[media(IMAGE)]);
            assert_color(app.shot().at(MIDDLE), MAGENTA);
        }
    }
}

// Given: videos whose reading fails and crashes after two seconds, also with repeat on.
// Expected: what comes before is played, then the window shows the error screen with what has failed.
#[test]
fn i__file_failing_during_playback_shows_error_screen() {
    for (crashes, repeats) in [(false, false), (false, true), (true, false)] {
        let made = Made { fails_at: Some(50), crashes, ..Made::default() };
        let mut app = Setup::of(SILENT).change(move |_| made.open()).start();
        if repeats {
            app.key("r");
        }
        app.wait(1.9);
        assert_near(app.position(), 1.9, 0.03);
        app.wait(0.2);
        assert!(has_failed(&mut app, SILENT));
        let log = app.screen(|screen, _, _| screen.log());
        assert!(log.contains(if crashes { "crash: it was not made for this" } else { "it is gone" }), "{log}");
    }
}

// Given: a file on which its decoder crashes, in a program that has the player's own handler of crashes.
// Expected: the error screen; the program goes on and writes nothing about it.
#[test]
fn i__crash_of_decoder_shows_error_screen() {
    if std::env::var_os("PDPLAY_TEST_CRASH").is_none() {
        let written = run_alone("i__crash_of_decoder_shows_error_screen", "PDPLAY_TEST_CRASH", "", &[]).unwrap();
        assert!(written.contains("it goes on") && !written.contains("PLAYER: pdplay:"), "{written}");
        return;
    }
    terminal::report_crashes();
    let made = Made { fails_at: Some(5), crashes: true, ..Made::default() };
    let mut app = Setup::of(SILENT).change(move |_| made.open()).start();
    app.wait(0.5);
    assert!(has_failed(&mut app, SILENT));
    assert!(has_failed(&mut App::open("damaged/animation_with_wrong_canvas.webp"), "wrong_canvas"));
    println!("it goes on");
}

// Given: a window with a video, one with a sound file and one with an image, all played for a while; files dropped
// anywhere on it, one, one that is broken, and two at once.
// Expected: the dropped file plays from its beginning in place of the open one, or shows why it does not open. Two
// change nothing.
#[test]
fn i__file_dropped_on_open_file_replaces_it() {
    for name in [VIDEO, AUDIO, IMAGE] {
        for at in [(3.0, 3.0), (640.0, 360.0), (1000.0, HEIGHT - 5.0)] {
            let mut app = App::open(name);
            app.wait(1.2);
            app.drop_files(at, &[media(SILENT), media(VIDEO)]);
            assert_eq!(app.file(), name);
            app.drop_files(at, &[media(SILENT)]);
            assert_color(app.shot().at(MIDDLE), RED);
            app.wait(0.5);
            assert_near(app.position(), 0.5, 0.03);
            app.drop_files(at, &["/missing.mp4".into()]);
            assert!(has_failed(&mut app, "/missing.mp4"));
        }
    }
}

// Given: both screens, a video dropped first beside the field, then on the field under the file tree, then on the
// field.
// Expected: only the last one plays, at once.
#[test]
fn i__file_dropped_on_field_of_screen_plays() {
    for (mut app, beside, field) in
        [(App::without_file(), (452.0, 264.0), (832.0, 360.0)), (App::failed("no"), (472.0, 264.0), (658.0, 206.0))]
    {
        app.drop_files(beside, &[media(VIDEO)]);
        assert!(!app.has_file());
        app.key("tab");
        app.drop_files(field, &[media(VIDEO)]);
        app.key("tab");
        assert!(!app.has_file());
        app.drop_files(field, &[media(VIDEO)]);
        assert_color(app.shot().at(MIDDLE), RED);
        app.wait(0.5);
        assert_near(app.position(), 0.5, 0.03);
    }
}

/// Opens each file only when it is let in.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<HashSet<String>>, Condvar)>);

impl Gate {
    fn let_in(&self, name: &str) {
        self.0.0.lock().unwrap().insert(name.to_owned());
        self.0.1.notify_all();
    }

    fn wait(&self, path: &Path) -> Result<(), Error> {
        let name = path.file_name().unwrap().to_str().unwrap();
        let opened = self.0.0.lock().unwrap();
        let _ = self.0.1.wait_timeout_while(opened, Duration::from_secs(20), |opened| !opened.contains(name)).unwrap();
        Ok(())
    }
}

fn is_opening(app: &mut App) -> bool {
    app.read(|player, _| player.player().is_none() && player.screen().is_none())
}

// Given: files that open only when they are let in; several of them dropped one after another.
// Expected: the file before closes at once, sound and all. Until the next one is open there is only the background, and
// the window obeys. The last of the files wins, whichever is ready first.
#[test]
fn i__window_answers_while_file_opens() {
    let gate = Gate::default();
    let keeper = gate.clone();
    let mut app = Setup::of(VIDEO).before(move |path| keeper.wait(path)).start_at_once();
    let assert_empty = |app: &mut App| {
        let shot = app.shot_at_once();
        assert!(is_opening(app) && !shot.has_drawing(shot.whole(), BACKGROUND));
    };
    assert_empty(&mut app);
    gate.let_in(VIDEO);
    app.settle();
    assert!(app.loudness(0.5) > 0.1);
    app.key("k");

    app.drop_at_once(MIDDLE, &[media(IMAGE)]);
    assert_empty(&mut app);
    // The thread that closes it takes a moment.
    let start = Instant::now();
    while !app.output.play(0.01).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(1), "it is still heard");
    }
    app.key_at_once("tab");
    assert!(app.has_tree());
    app.key_at_once("tab");
    app.key_at_once("t");
    let shot = app.shot_at_once();
    assert_ne!(shot.at(MIDDLE), BACKGROUND);
    app.key_at_once("t");

    app.drop_at_once(MIDDLE, &[media(AUDIO)]);
    app.drop_at_once(MIDDLE, &[media(SILENT)]);
    gate.let_in(SILENT);
    app.settle();
    assert_eq!((app.file(), app.volume()), (SILENT.to_owned(), 102.0));
    for late in [IMAGE, AUDIO] {
        gate.let_in(late);
        thread::sleep(Duration::from_millis(50));
        app.wait(0.05);
        assert!(app.file() == SILENT && app.is_playing() && app.output.play(0.01).is_empty());
    }

    app.drop_at_once(MIDDLE, &["/missing.mp4".into()]);
    assert!(app.has_quit() || is_opening(&mut app) || has_failed(&mut app, "/missing.mp4"));
    app.settle();
    assert!(has_failed(&mut app, "/missing.mp4"));
}

/// Whether this program still reads the file.
fn is_read(path: &Path) -> bool {
    let files = fs::read_dir("/proc/self/fd").unwrap();
    files.flatten().any(|file| fs::read_link(file.path()).is_ok_and(|open| open == path))
}

#[track_caller]
fn wait_until_left(path: &Path) {
    let start = Instant::now();
    while is_read(path) {
        assert!(start.elapsed() < Duration::from_secs(2), "{path:?} is still read");
        thread::sleep(Duration::from_millis(1));
    }
}

// Given: an FLV and an MKV of which only the beginning has been downloaded: the rest of the 8 GB is zeros, through
// which ffmpeg looks for the next piece. The first is left while it is being opened, the second one while more of it is
// looked for.
// Expected: a file that is left is read no more, and the window goes on at once.
#[test]
fn i__left_file_is_read_no_more() {
    // Not in one folder, where the neighbours of an open file are looked at too.
    let folders = [Folder::new(), Folder::new()];
    let [first, second] = [(0, "part_of_download.flv"), (1, "part_of_download.mkv")].map(|(index, name)| {
        let path = folders[index].write(name, fs::read(media("damaged").join(name)).unwrap());
        File::options().write(true).open(&path).unwrap().set_len(8 << 30).unwrap();
        path
    });
    let mut app =
        Setup::new(Launch { wd: "/".into(), path: Some(first.clone()), subtitles: Vec::new() }).start_at_once();
    let start = Instant::now();
    while !is_read(&first) {
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    thread::sleep(Duration::from_millis(200));
    app.draw();
    assert!(is_opening(&mut app));
    app.drop_at_once(MIDDLE, from_ref(&second));
    wait_until_left(&first);
    while !app.has_file() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.draw();
    }
    // It has played all there is of it.
    for _ in 0..50 {
        app.pass();
        app.draw();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(is_read(&second));
    let start = Instant::now();
    app.drop_at_once(MIDDLE, &[media(IMAGE)]);
    wait_until_left(&second);
    app.settle();
    assert_eq!(app.file(), IMAGE);
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
}

// Given: a window with a video that has played to its third second, one with an error and one without a file; other
// launches with a file whose path is relative to where they were made, with the same file, with a missing one, and
// without any.
// Expected: the window opens them from their beginning; the launch without a file finds nobody to take it.
#[test]
fn i__second_launch_replaces_file() {
    for mut app in [App::open(VIDEO), App::failed("no"), App::without_file()] {
        let sockets = Folder::new();
        let _listener = listen(&mut app, &sockets.path("pdplay"));
        app.wait(2.5);
        assert!(!Launch { wd: media(""), path: None, subtitles: Vec::new() }.hand_over(&sockets.path("pdplay")));
        for (wd, name) in [("exact", "video_of_wide_pixels.mp4"), ("", VIDEO), ("", VIDEO), ("", "missing.mp4")] {
            assert!(launch_in(&media(wd), name).hand_over(&sockets.path("pdplay")));
            // Until it has arrived.
            thread::sleep(Duration::from_millis(100));
            wait_for(&mut app, name);
            if name == "missing.mp4" {
                assert!(has_failed(&mut app, name));
                let wd = app.screen(|screen, window, cx| {
                    screen.log().starts_with(&format!("wd: {}\n", media("").display()))
                        && !screen.cut_rows(window, cx)[0].is_empty()
                });
                assert!(wd);
            } else {
                assert_near(app.position(), 0.0, 0.01);
                app.wait(0.5);
                assert_near(app.position(), 0.5, 0.03);
            }
        }
    }
}

// Given: a folder with the sockets of two open players, of one that has gone, and of one that ended without closing its
// own; a folder that does not exist.
// Expected: the newest player that is still there gets the file. The dead socket is deleted. Nobody is found where
// there is nobody.
#[test]
fn i__newest_player_gets_file() {
    let sockets = Folder::new();
    let launch = launch_in(Path::new("/some where"), "ü 1.mp4");
    assert!(!launch.hand_over(&sockets.path("missing")) && !launch.hand_over(&sockets.path("")));
    let (sender, got) = std::sync::mpsc::channel();
    let start = |name: &str| {
        let (sender, name) = (sender.clone(), name.to_owned());
        let give = move |launch| sender.send((name.clone(), launch)).unwrap();
        thread::sleep(Duration::from_millis(20));
        Listener::start(&sockets.path(""), give).unwrap()
    };
    let own = sockets.path(&format!("{}.sock", std::process::id()));
    // All are of this process here, so each has to get out of the way of the next one.
    let old = start("old");
    fs::rename(&own, sockets.path("1.sock")).unwrap();
    let new = start("new");
    fs::rename(&own, sockets.path("2.sock")).unwrap();
    drop(std::os::unix::net::UnixListener::bind(sockets.path("3.sock")).unwrap());
    let gone = start("gone");
    drop(gone);
    assert!(!own.exists());

    assert!(launch.hand_over(&sockets.path("")));
    assert_eq!(got.recv_timeout(Duration::from_secs(5)).unwrap(), ("new".to_owned(), launch));
    assert!(!sockets.path("3.sock").exists() && sockets.path("1.sock").exists());
    drop((old, new));
}

// Given: a playing file with everything changed that the next file finds as it was; another file dropped, given by a
// second launch or picked in the file tree, also with an error screen, an image or a video without sound in between.
// Expected: all of it stays, and the new file sounds as it says.
#[test]
fn i__next_file_finds_everything_as_it_was() {
    fn by_drop(app: &mut App, name: &str) {
        app.drop_files((900.0, 360.0), &[media(name)]);
    }
    fn by_second_launch(app: &mut App, name: &str) {
        let sockets = Folder::new();
        let _listener = listen(app, &sockets.path(""));
        assert!(Launch { wd: "/".into(), path: Some(media(name)), subtitles: Vec::new() }.hand_over(&sockets.path("")));
        wait_for(app, name);
    }
    fn by_tree(app: &mut App, name: &str) {
        app.key("tab");
        app.select(name);
        app.key("enter");
    }
    let config = r##"{ "panelModeCycle": ["hover", "always"] }, { "treeContentFilter": ["all"] }, { "background": ["chessLight", "FFFFFF", "123456"] }"##;
    let ways: [(fn(&mut App, &str), &[Option<&str>]); 3] = [
        (by_drop, &[None, Some("missing.mp4"), Some(IMAGE), Some(SILENT)]),
        (by_second_launch, &[None, Some("missing.mp4"), Some(IMAGE), Some(SILENT)]),
        (by_tree, &[None, Some(IMAGE), Some(SILENT)]),
    ];
    for (replace, others) in ways {
        for &between in others {
            let mut app = App::open_with(AUDIO, behaviour(config));
            app.keys("down down lshift+up r lshift+p t b b g");
            for name in between.into_iter().chain([VIDEO]) {
                replace(&mut app, name);
            }
            assert_eq!((app.volume(), app.speed()), (96.0, 1.25), "{between:?}");
            assert!(app.player(|player| player.settings().repeats && !player.settings().is_muted), "{between:?}");
            assert_eq!(app.read(|player, cx| player.panel().read(cx).mode()), Mode::Always);
            assert!(app.read(|player, _| player.strip().is_some()));
            // The theme is the light one.
            assert_eq!(app.shot().at((4.0, 4.0)), [0xc6, 0xcb, 0xce], "{between:?}");
            assert!(app.loudness(0.4) > 0.05);
            assert_near(app.position(), 0.5, 0.05);

            app.key("m");
            for name in between.into_iter().chain([AUDIO]) {
                replace(&mut app, name);
            }
            assert!(app.settings().is_muted, "{between:?}");
            assert_eq!((app.volume(), app.loudness(0.4)), (96.0, 0.0));
        }
    }
    let mut app = App::open_with(AUDIO, behaviour(config));
    app.keys("b b");
    app.drop_files(MIDDLE, &[media("formats/png.png")]);
    app.wait(0.05);
    // Its last third is transparent.
    assert_eq!(app.shot().at((1100.0, 300.0)), [0x12, 0x34, 0x56]);
}

// ---- what lies over what

// Given: a video with the panel in both modes, the inspector and the file tree; both screens and a sound file; the
// wheel turned and the middle button dragged over each of them.
// Expected: the picture gets only what happens over itself, and it never covers the panel.
#[test]
fn i__topmost_gets_the_mouse() {
    let top = (0.0..WIDTH, 0.0..100.0);
    let is_same_after = |app: &mut App, at: (f32, f32)| {
        app.move_to(at);
        app.wait(0.4);
        let before = app.shot();
        app.turn_wheel(2.0);
        app.wait(0.05);
        let is_same = app.shot().is_same(&before, top.clone());
        app.press(Middle);
        app.move_to((at.0 + 20.0, at.1 - 20.0));
        app.release(Middle);
        assert_eq!(app.shot().is_same(&before, top.clone()), is_same);
        is_same
    };
    for config in [always(), hover()] {
        let mut app = App::open_with(VIDEO, config);
        app.key("space");
        assert!(is_same_after(&mut app, (640.0, 705.0)));
        assert!(!is_same_after(&mut app, (300.0, 300.0)));
        app.key("i");
        app.wait_until(|app| app.shot().at((1100.0, 30.0)) == RAISED);
        assert!(is_same_after(&mut app, (1240.0, 50.0)));
        app.keys("i tab");
        assert!(is_same_after(&mut app, (640.0, 360.0)));
        assert!(!is_same_after(&mut app, (100.0, 300.0)));
    }
    assert!(is_same_after(&mut App::open(IMAGE), (640.0, 705.0)));
    assert!(is_same_after(&mut App::failed("no"), (100.0, 100.0)));
    assert!(is_same_after(&mut App::open(AUDIO), (100.0, 100.0)));
    // The strip of the bitrate has no use for it.
    let mut app = App::open(VIDEO);
    app.keys("space g");
    assert!(!is_same_after(&mut app, (640.0, 72.0)));

    let mut app = App::open(VIDEO);
    app.key("space");
    let before = app.shot();
    app.move_to((640.0, 300.0));
    app.turn_wheel(20.0);
    let after = app.shot();
    assert!(!after.is_same(&before, (0.0..WIDTH, 0.0..PANEL)) && after.is_same(&before, (0.0..WIDTH, PANEL..HEIGHT)));
}

// Given: the middle button pressed over the picture, the tree, the inspector and the panel and moved over the others;
// the volume slider held with the left button while others are pressed and released elsewhere; the button released
// outside the window.
// Expected: what was pressed keeps the button until it is released, wherever the cursor is.
#[test]
fn i__press_belongs_to_what_it_was_made_on() {
    let mut app = App::open(VIDEO);
    app.key("space");
    let corner =
        |app: &mut App| app.shot().extent((0.0..200.0, 0.0..PANEL), BACKGROUND).map(|[left, top, _, _]| (left, top));
    let drag = |app: &mut App, from: (f32, f32), through: &[(f32, f32)]| {
        app.move_to(from);
        app.press(Middle);
        through.iter().for_each(|at| app.move_to(*at));
        app.release(Middle);
    };
    app.move_to((640.0, 300.0));
    app.turn_wheel(-1.0);
    drag(&mut app, (640.0, 300.0), &[(520.0, 300.0)]);
    let (left, top) = corner(&mut app).unwrap();
    app.key("tab");
    drag(&mut app, (640.0, 360.0), &[(100.0, 100.0)]);
    drag(&mut app, (100.0, 100.0), &[(640.0, 360.0), (110.0, 100.0)]);
    app.key("tab");
    assert_eq!(corner(&mut app), Some((left + 10.0, top)));
    drag(&mut app, (640.0, 700.0), &[(100.0, 100.0)]);
    app.key("i");
    app.wait_until(|app| app.shot().at((1100.0, 30.0)) == RAISED);
    drag(&mut app, (1240.0, 50.0), &[(640.0, 360.0), (600.0, 300.0)]);
    app.key("i");
    assert_eq!(corner(&mut app), Some((left + 10.0, top)));

    app.drag((900.0, 700.0), (924.0, 300.0));
    let volume = app.volume();
    for button in [Right, Middle] {
        app.press(button);
        app.release(button);
    }
    // GPUI tells only of the button that was pressed last, but this one is still held.
    app.move_to((948.0, 300.0));
    assert_eq!(app.volume(), volume + 50.0);
    app.release(Left);
    app.move_to((900.0, 300.0));
    assert_eq!(app.volume(), volume + 50.0);

    // Out of the window and back, with the button still held and without it.
    app.drag((900.0, 700.0), (924.0, 300.0));
    app.leave_window(false);
    app.move_to((948.0, 300.0));
    assert_eq!(app.volume(), volume + 50.0);
    app.leave_window(true);
    app.move_to((924.0, 300.0));
    assert_eq!(app.volume(), volume + 50.0);
}

// Given: the cursor moving over both screens, the file tree, a video on hover and always, the pipette and a drag of the
// timeline, and then held still; keys, buttons and the wheel used meanwhile.
// Expected: it is seen while it moves and for 1 second after that, and nothing else hides or shows it. The panel, the
// pipette and the time above the timeline stay as if it was seen.
#[test]
fn i__cursor_hides_1_second_after_moving() {
    /// Moves the cursor for longer than a second, then holds it.
    #[track_caller]
    fn check(app: &mut App, (x, y): (f32, f32)) {
        for step in 0..6 {
            app.move_to((x + step as f32, y));
            assert!(app.has_cursor());
            app.wait(0.3);
            assert!(app.has_cursor());
        }
        app.wait(0.65);
        assert!(app.has_cursor());
        app.wait(0.1);
        assert!(!app.has_cursor());
    }
    check(&mut App::without_file(), (300.0, 300.0));
    check(&mut App::open(IMAGE), (300.0, 300.0));

    let mut app = App::open("audio_of_90_seconds.opus");
    check(&mut app, (640.0, 674.0));
    app.wait(2.0);
    // The time above the timeline.
    assert_eq!(app.shot().at((645.0, 637.0)), SURFACE);
    for button in [Left, Right] {
        app.press(button);
        app.release(button);
    }
    app.turn_wheel(1.0);
    app.gpui_key("m");
    app.key("m");
    assert!(!app.has_cursor());
    check(&mut app, (640.0, 674.0));

    // A press does not count, what is dragged moves.
    app.move_to((640.0, 674.0));
    app.wait(0.5);
    app.press(Left);
    app.gpui_key("m");
    assert!(app.has_cursor());
    app.wait(0.6);
    assert!(!app.has_cursor());
    check(&mut app, (200.0, 300.0));
    app.release(Left);
    app.key("tab");
    check(&mut app, (640.0, 300.0));

    let mut app = App::open_with(VIDEO, hover());
    check(&mut app, (640.0, 700.0));
    app.wait(1.0);
    assert!(app.read(|player, cx| player.panel().read(cx).is_visible()));

    let mut app = App::open(IMAGE);
    app.key("c");
    check(&mut app, (640.0, 300.0));
    assert!(app.window(|player, window, cx| player.pipette(window, cx).is_some()));
    // Coming back it is seen again, although it hid before it left.
    app.leave_window(false);
    check(&mut app, (640.0, 300.0));
}

// Given: a video that is played to its end 40 times. Time passes also while a frame is drawn, so the end comes at any
// moment of that.
// Expected: what is seen in the end is always the same, with the whole duration as the time.
#[test]
fn i__end_of_file_is_always_drawn() {
    let mut app = Setup::of(VIDEO).asking(0.0005).start();
    app.wait(4.2);
    app.seek(4.0);
    let ended = app.shot();
    for time in 0..40 {
        app.seek(3.95 + f64::from(time) * 0.0005);
        app.key("space");
        app.wait(0.1);
        assert!(app.player(|player| player.has_ended()));
        assert!(app.shot().is_same(&ended, ended.whole()), "{time}");
    }
}

// Given: a paused video, an image, a video that has ended, and a screen; a video of 25 pictures a second that plays
// without the panel, and a sound file of 90 seconds with it. A second passes in 100 frames of the screen. Then the
// mouse moves over the paused video, over its timeline and away from it, and with the pipette.
// Expected: the first are not drawn again at all, the video once for each picture, the sound file once for each pixel
// by which its timeline and its time have moved. The mouse changes what is drawn only on the timeline, where it leaves
// it, and with the pipette.
#[test]
fn i__window_is_drawn_only_when_it_changes() {
    let second = |app: &mut App| app.wait(1.0);
    let mut paused = App::open(VIDEO);
    paused.key("space");
    let mut ended = App::open(VIDEO);
    ended.wait(4.2);
    for mut app in [paused, ended, App::open(IMAGE), App::failed("no")] {
        let (name, draws) = (app.read(|player, _| player.path().cloned()), app.draws(second));
        assert_eq!(draws, 0, "{name:?}");
    }
    let draws = App::open_with(VIDEO, hover()).draws(second);
    assert!((24..=26).contains(&draws), "{draws}");
    let draws = App::open("audio_of_90_seconds.opus").draws(second);
    assert!((14..=30).contains(&draws), "{draws}");

    let mut app = App::open(VIDEO);
    app.key("space");
    app.move_to((300.0, 300.0));
    let mut draws = |to| app.draws(|app| app.move_to(to));
    let timeline = PANEL + 6.0;
    let moves = [(310.0, 300.0), (320.0, 640.0), (330.0, timeline), (340.0, timeline), (340.0, 300.0), (350.0, 300.0)];
    assert_eq!(moves.map(&mut draws), [0, 0, 1, 1, 1, 0]);
    app.key("c");
    assert_eq!(app.draws(|app| app.move_to((360.0, 300.0))), 1);
}
