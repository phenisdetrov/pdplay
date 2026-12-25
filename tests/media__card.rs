use crate::{app::*, support::*};
use pdplay_engine::{
    ffmpeg::Card,
    file::{self, Held, Opened, Stop},
    playback::Step,
    track::{Advance, Place, Timed},
};
use std::{
    collections::HashSet,
    env,
    process::{self, Command},
    sync::Arc,
    thread,
    time::Duration,
};

const NUMBERED: &str = "numbered_frames.mp4";
/// A keyframe every 10 seconds, 25 pictures a second.
const RARE_KEYFRAMES: &str = "video_with_rare_keyframes.mp4";

fn on(name: &str, on: On) -> App {
    Setup::of(name).on(on).start()
}

/// The same file on the card and on the processor.
fn on_both(name: &str) -> [App; 2] {
    [On::Card, On::Processor].map(|place| on(name, place))
}

/// Compares what is on the screen. With 10 bits, a color may be rounded to the one next to it.
#[track_caller]
fn assert_same(card: &Shot, processor: &Shot, name: &str, when: &str) {
    let most = card.furthest(processor);
    assert!(most <= u8::from(name.contains("10_bit")), "{name} {when}: a color differs by {most}");
}

fn open_on(name: &str, card: &Card) -> Opened {
    file::open(&Arc::new(Held::new(&media(name)).unwrap()), &|| Some(card.clone()), &Stop::default()).unwrap()
}

// Given: files in the formats that graphics cards decode: with 8 and 10 bits, interlaced, cut at the edges, in the full
// range, with the grain of a film, with pictures coded out of their order. Each is opened on the card and on the
// processor.
// Expected: the pictures are the same, pixel by pixel, as the file plays, after seeks both ways and at its end.
#[test]
fn i__card_shows_same_pictures_as_processor() {
    const FILES: [&str; 11] = [
        "card/h264.mp4",
        "card/h264_interlaced.mkv",
        "card/h264_full_range.mp4",
        "card/h264_cropped.mp4",
        "card/hevc.mkv",
        "card/hevc_10_bit.mkv",
        "card/vp9.webm",
        "card/vp9_10_bit.webm",
        "card/av1_10_bit.mkv",
        "card/av1_film_grain.mkv",
        "formats/h264.mp4",
    ];
    if !has_card() {
        return;
    }
    for name in FILES {
        let mut apps = on_both(name);
        let duration = apps[0].player(|player| player.duration()).unwrap();
        let mut compare = |when: &str, act: &dyn Fn(&mut App)| {
            let [card, processor] = apps.each_mut().map(|app| {
                act(app);
                app.shot()
            });
            assert_eq!(apps.each_mut().map(App::decoded_on), [On::Card, On::Processor], "{name} {when}");
            assert_same(&card, &processor, name, when);
        };
        compare("at the beginning", &|_| {});
        (1..6).for_each(|step| compare(&format!("after {step} steps"), &|app| app.wait(0.05)));
        for part in [0.7, 0.3, 0.95] {
            compare(&format!("after a seek to {part}"), &|app| app.seek(duration * part));
        }
        compare("at the end", &|app| app.wait(duration * 0.05 + 0.1));
    }
}

// Given: a video that is 160x96 at first and 240x144 from its 41st picture on.
// Expected: the card goes on with the new size, the pictures are those of the processor.
#[test]
fn i__video_changes_its_size_on_card() {
    if !has_card() {
        return;
    }
    let mut apps = on_both("card/two_sizes.h264");
    let mut widths = Vec::new();
    for _ in 0..19 {
        let [card, processor] = apps.each_mut().map(App::shot);
        assert_eq!(apps.each_mut().map(App::decoded_on), [On::Card, On::Processor]);
        assert_same(&card, &processor, "two sizes", &format!("at {}", apps[0].position()));
        widths.push(apps[0].player(|player| player.picture().unwrap().width));
        apps.iter_mut().for_each(|app| app.wait(0.16));
    }
    widths.dedup();
    assert_eq!(widths, [160, 240]);
}

// Given: videos whose pictures carry their numbers, with and without a duration, and a card that fails: before the
// first picture, in the middle, while the file is paused, and before the end.
// Expected: no picture is missing, repeated or out of order, before and after a seek; the later ones come from the
// processor.
#[test]
fn i__failed_card_gives_way_to_processor() {
    if !has_card() {
        return;
    }
    thread::scope(|scope| {
        for (name, fails_after) in [NUMBERED, "numbered_frames_without_duration.mkv"]
            .into_iter()
            .flat_map(|name| [0, 1, 13, 40, 90].map(|fails_after| (name, fails_after)))
        {
            scope.spawn(move || {
                let mut app = on(name, On::Card);
                assert_eq!(app.decoded_on(), On::Card);
                for step in 0..190 {
                    if step == fails_after * 2 {
                        app.lose_card();
                    }
                    app.wait(0.02);
                    let expected = (app.position() / 0.04 + 1e-6) as usize;
                    assert_eq!(app.shot().number(PANEL), expected, "{name}, the card fails after {fails_after}");
                }
                // The last pictures are ready by then.
                assert_eq!(app.decoded_on(), if fails_after == 90 { On::Card } else { On::Processor });
            });
        }
    });

    let mut app = on(NUMBERED, On::Card);
    app.wait(1.02);
    app.key("space");
    app.lose_card();
    for number in 26..40 {
        app.key(".");
        assert_eq!(app.shot().number(PANEL), number);
    }
    for time in [3.02, 0.54, 2.22] {
        app.seek(time);
        assert_eq!(app.shot().number(PANEL), (time / 0.04) as usize);
    }
    assert_eq!(app.decoded_on(), On::Processor);
}

// Given: H.264 with 10 bits and with colors of the full size, which cards do not decode; a file with transparency; one
// that is cut at its left edge, where the processor does not cut exactly.
// Expected: they play from the first picture on as without a card, also after a seek.
#[test]
fn i__format_card_refuses_plays_on_processor() {
    for name in ["card/h264_10_bit.mp4", "card/h264_444.mp4", "formats/vp9.webm", "card/h264_cropped_on_left.mp4"] {
        let mut apps = on_both(name);
        let mut compare = |act: &dyn Fn(&mut App)| {
            let [offered, without] = apps.each_mut().map(|app| {
                act(app);
                assert_eq!(app.decoded_on(), On::Processor, "{name}");
                (app.position(), app.shot())
            });
            assert!(offered.0 == without.0 && offered.1.is_same(&without.1, without.1.whole()), "{name} differs");
        };
        compare(&|_| {});
        compare(&|app| app.wait(0.12));
        compare(&|app| app.seek(0.2));
    }
}

// Given: a video of 320x240 and one of 2560x1920, opened as the player opens them, with a card that decodes both.
// Expected: the card decodes the large one only. It takes longer than the processor to begin with a small one.
#[test]
fn i__small_video_is_decoded_on_processor() {
    let large = if has_card() { On::Card } else { On::Processor };
    for (name, expected) in [("video_with_sound.mp4", On::Processor), ("video_larger_than_window.mp4", large)] {
        assert_eq!(on(name, On::Either).decoded_on(), expected, "{name}");
    }
    assert_eq!(on("video_with_sound.mp4", On::Card).decoded_on(), large);
}

// Given: eight windows with videos in different formats on one card at the same time; one is closed in the middle.
// Expected: each shows its own pictures, the same as on the processor.
#[test]
fn i__several_videos_play_on_one_card() {
    const FILES: [&str; 4] = ["card/h264.mp4", "card/hevc_10_bit.mkv", "card/vp9.webm", "card/av1_10_bit.mkv"];
    let play = |name: &str, place: On, steps: usize| -> Vec<Shot> {
        let mut app = on(name, place);
        assert_eq!(app.decoded_on(), if has_card() { place } else { On::Processor });
        (0..steps).map(|_| (app.wait(0.08), app.shot()).1).collect()
    };
    thread::scope(|scope| {
        let expected = FILES.map(|name| scope.spawn(move || play(name, On::Processor, 15)));
        let expected = expected.map(|playing| playing.join().unwrap());
        let playing = [0, 1, 2, 3, 4, 5, 6, 7].map(|number| {
            let steps = if number == 3 { 5 } else { 15 };
            scope.spawn(move || play(FILES[number % 4], On::Card, steps))
        });
        for (number, playing) in playing.into_iter().enumerate() {
            for (step, (card, processor)) in playing.join().unwrap().iter().zip(&expected[number % 4]).enumerate() {
                assert_same(card, processor, FILES[number % 4], &format!("in window {number} at step {step}"));
            }
        }
    });
}

// Given: videos on the card; places in them asked for one after the other, each while the one before is still on its
// way, so that what was dropped on the way to one is wanted for the next.
// Expected: nothing is given but the picture of the last place and those that follow it, in their order.
#[test]
fn i__place_on_card_may_change_before_it_is_reached() {
    if !has_card() {
        return;
    }
    let card = on("card/hevc.mkv", On::Card).card();
    for name in ["card/hevc.mkv", "card/h264.mp4", "card/vp9.webm", "card/av1_film_grain.mkv", NUMBERED] {
        let times: Vec<f64> = all(&mut *open(name).pictures.unwrap()).iter().map(Timed::time).collect();
        let mut track = open_on(name, &card).pictures.unwrap();
        let end = times.last().unwrap() + 0.04;
        let mut random = Random(3);
        let (mut time, mut given_on) = (0.0, HashSet::new());
        for round in 0..150 {
            time = match random.below(3) {
                0 => end * random.below(1000) as f64 / 1000.0,
                _ => (time + (random.below(12) as f64 - 4.0) * 0.03).clamp(0.0, end),
            };
            track.go(Place::At { time, with_first: false });
            let index = times.iter().rposition(|start| *start <= time + 1e-4).unwrap_or(0);
            let mut given = Vec::new();
            for _ in 0..random.below(50) {
                match track.advance(&mut Vec::new()).unwrap() {
                    Advance::Item(picture) => {
                        given_on.insert(picture.pixels().unwrap().card.is_some());
                        given.push(picture.time());
                    }
                    Advance::First(_) => panic!("{name}, round {round}: nobody wants it"),
                    Advance::Nothing(_) => {}
                    Advance::End => break,
                }
            }
            let is_right = given.iter().zip(&times[index..]).all(|(given, time)| (given - time).abs() < 1e-4);
            assert!(is_right, "{name}, round {round}: {time}, {given:?}");
        }
        assert_eq!(given_on, [true].into(), "{name}");
    }
}

// Given: a paused video with a keyframe every 10 seconds that takes time to decode, on the card and on the processor;
// dragged, moved to a place without that, and stepped by a picture.
// Expected: while it is dragged, the keyframe before the place comes first and then the exact picture. Otherwise the
// exact picture comes next, without a keyframe before it.
#[test]
fn i__dragged_video_shows_keyframe_first_on_card() {
    /// The times of the pictures that come on the way, up to this one if there is one, must be these.
    #[track_caller]
    fn expect(app: &mut App, end: Option<f64>, expected: &[f64]) {
        let is_at = |time: f64, expected: f64| (time - expected).abs() < 0.03;
        let mut shown: Vec<f64> = Vec::new();
        loop {
            let (is_ready, time) = app.player(|player| (player.is_ready(), player.picture().unwrap().time));
            if shown.last() != Some(&time) {
                shown.push(time);
            }
            if is_ready || end.is_some_and(|end| is_at(time, end)) {
                break;
            }
        }
        let is_right = shown.len() == expected.len() && shown.iter().zip(expected).all(|(time, at)| is_at(*time, *at));
        assert!(is_right, "{shown:?} instead of {expected:?}");
    }
    let check = |place: On| {
        let slow = Watched { delay: Duration::from_millis(1), ..Watched::default() };
        let mut app = Setup::of(RARE_KEYFRAMES).on(place).change(move |opened| slow.pictures(opened)).start();
        assert_eq!(app.decoded_on(), if has_card() { place } else { On::Processor });
        app.key("space");
        let start = app.player(|player| player.picture().unwrap().time);
        app.player(|player| player.set_held(true));
        app.player(|player| player.drag(18.0));
        expect(&mut app, Some(10.0), &[start, 10.0]);
        expect(&mut app, None, &[10.0, 18.0]);
        // Decoding goes on from there.
        app.player(|player| player.drag(18.6));
        expect(&mut app, None, &[18.0, 18.6]);
        app.player(|player| player.drag(58.0));
        expect(&mut app, Some(50.0), &[18.6, 50.0]);
        // The next keyframe does not wait for the exact picture of the last one.
        app.player(|player| player.drag(38.0));
        expect(&mut app, Some(30.0), &[50.0, 30.0]);
        app.player(|player| player.set_held(false));
        expect(&mut app, None, &[30.0, 38.0]);

        app.player(|player| player.seek(7.0));
        expect(&mut app, None, &[38.0, 7.0]);
        app.player(|player| player.seek(12.0));
        expect(&mut app, None, &[7.0, 12.0]);
        app.player(|player| player.step(Step::Backward, player.picture().as_ref()));
        expect(&mut app, None, &[12.0, 11.96]);
    };
    thread::scope(|scope| [On::Card, On::Processor].map(|place| scope.spawn(move || check(place))).map(drop));
}

// Given: a program that exits while other threads decode on the card.
// Expected: it ends with the code it exits with. The driver crashes when it is used while it is being unloaded.
#[test]
fn i__exit_during_decoding_on_card_is_clean() {
    const EXITS: &str = "PDPLAY_TEST_EXITS";
    if !has_card() {
        return;
    }
    if env::var_os(EXITS).is_some() {
        let mut app = on("card/h264.mp4", On::Card);
        assert_eq!(app.decoded_on(), On::Card);
        let card = app.card();
        for _ in 0..4 {
            let card = card.clone();
            thread::spawn(move || {
                loop {
                    all(&mut *open_on("card/h264.mp4", &card).pictures.unwrap());
                }
            });
        }
        thread::sleep(Duration::from_millis(300));
        process::exit(7);
    }
    let name = "media__card::i__exit_during_decoding_on_card_is_clean";
    let run = || Command::new(env::current_exe().unwrap()).args(["--exact", name]).env(EXITS, "1").output().unwrap();
    thread::scope(|scope| {
        for exit in [0; 3].map(|_| scope.spawn(run)) {
            let output = exit.join().unwrap();
            assert_eq!(output.status.code(), Some(7), "{output:?}");
        }
    });
}
