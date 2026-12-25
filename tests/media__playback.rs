use crate::support::*;
use pdplay_engine::{
    file::{Cover, Opened},
    picture::Picture,
    playback::{Player, Settings, Step},
    sound::SoundFormat,
    track::{Advance, Place, Timed, Track},
};
use std::{
    sync::{Arc, Mutex, Weak},
    thread,
    time::{Duration, Instant},
};

/// 100 pictures of 0.04 s, coded out of their order; a tone from 2 s on.
const NUMBERED: &str = "numbered_frames.mp4";
/// The same without a duration.
const ENDLESS: &str = "numbered_frames_without_duration.mkv";
/// 80 pictures of 0.08 and 0.02 s in turn, one of 0.48 s after the first 33.
const UNEVEN: &str = "numbered_frames_of_different_lengths.mkv";
/// 16 pictures of 0.16 and 0.04 s in turn.
const ANIMATION: &str = "numbered_frames.gif";
/// A steady tone of 4 s.
const AUDIO: &str = "audio.flac";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";
/// A minute of pictures with one second of sound, and the other way round.
const SHORT_SOUND: &str = "video_with_short_sound.mp4";
const SHORT_VIDEO: &str = "sound_with_short_video.mp4";

const VIDEOS: [&str; 20] = [
    NUMBERED,
    ANIMATION,
    UNEVEN,
    ENDLESS,
    "numbered/numbered_frames.avi",
    "numbered/numbered_frames.flv",
    "numbered/numbered_frames.mkv",
    "numbered/numbered_frames.mpg",
    "numbered/numbered_frames.ts",
    "short_video/short_video.webm",
    "short_video/short_video.ogv",
    "video_with_rare_keyframes.mp4",
    "video_with_frequent_keyframes.mp4",
    "animation.webp",
    "animation.png",
    "formats/avif_animated.avif",
    "formats/jpegxl_animated.jxl",
    "formats/hevc.mov",
    "formats/mpeg2.ts",
    "formats/av1.webm",
];

fn at_speed(speed: f64) -> Settings {
    Settings { speed, ..USUAL }
}

/// How many times the sound goes from below zero to above it.
fn waves(heard: &[f32]) -> f64 {
    heard.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count() as f64
}

// ---- playing

// Given: a video with sound, a video without, a sound, an animated image, a file without a duration.
// Expected: each plays from its beginning by itself, as fast as time goes, to its end.
#[test]
fn i__open_file_plays_from_beginning() {
    for (name, duration) in
        [(NUMBERED, 4.0), ("video_without_sound.mp4", 4.0), (AUDIO, 4.0), (ANIMATION, 1.6), (ENDLESS, 4.0)]
    {
        let mut playing = Playing::new(name);
        assert!(playing.player.is_playing(), "{name}");
        assert_eq!(playing.position(), 0.0, "{name}");
        for _ in 0..3 {
            playing.wait(0.4);
            assert!(playing.player.is_playing(), "{name}");
            if playing.player.has_pictures() {
                let picture = playing.picture();
                let position = playing.position();
                assert!(picture.time <= position + 0.001 && position <= picture.end() + 0.001, "{name}: {position}");
            }
        }
        assert_near(playing.position(), 1.2, 0.03);
        playing.wait(duration - 1.2 + 0.1);
        assert!(!playing.player.is_playing() && playing.player.has_ended(), "{name}");
        assert_near(playing.position(), duration, 0.03);
    }
}

// Given: a video with sound, and sound cards that ask for a tenth less or more sound than time passes; no two clocks go
// alike.
// Expected: the picture stays with the sound that is heard.
#[test]
fn i__picture_follows_sound_card() {
    for (asked, expected) in [(0.009, 2.7), (0.011, 3.3)] {
        let playing = Playing::new("video_with_sound.mp4");
        for _ in 0..300 {
            playing.settle();
            playing.output.play(asked);
            *playing.time.lock().unwrap() += 0.01;
        }
        playing.settle();
        assert_near(playing.position(), expected, 0.06);
        assert_near(playing.shown(), expected, 0.06);
    }
}

// Given: a video whose sound starts at 1.5 seconds; one without sound from 1 to 3 seconds, played through at two speeds
// and entered in the middle of the gap.
// Expected: silence there, and what follows sounds at its time.
#[test]
fn i__gap_in_sound_stays_a_gap() {
    let mut playing = Playing::new("video_with_late_sound.mkv");
    assert_eq!(playing.loudness(1.4), 0.0);
    assert_near(playing.position(), 1.4, 0.02);
    playing.wait(0.15);
    assert!(playing.loudness(0.4) > 0.05);
    assert_near(playing.position(), 1.95, 0.02);

    const GAP: &str = "video_with_gap_in_sound.mkv";
    for speed in [1.0, 2.0] {
        let mut playing = Playing::with(open(GAP), at_speed(speed));
        assert!(playing.loudness(0.9 / speed) > 0.05);
        playing.wait(0.2 / speed);
        assert_near(playing.position(), 1.1, 0.03);
        assert_eq!(playing.loudness(1.8 / speed), 0.0);
        assert_near(playing.position(), 2.9, 0.03);
        assert_near(playing.shown(), 2.9, 0.06);
        playing.wait(0.2 / speed);
        assert!(playing.loudness(0.5 / speed) > 0.05);
        assert_near(playing.position(), 3.6, 0.03);
    }
    let mut playing = Playing::new(GAP);
    playing.player.seek(2.0);
    assert_eq!(playing.loudness(0.9), 0.0);
    assert_near(playing.position(), 2.9, 0.03);
    playing.wait(0.2);
    assert!(playing.loudness(0.5) > 0.05);
}

// Given: a minute of pictures with one second of sound, and a minute of sound with one second of pictures.
// Expected: the longer one plays on to its end, in silence or with the last picture.
#[test]
fn i__stream_that_ends_early_does_not_stop_the_other() {
    for name in [SHORT_SOUND, SHORT_VIDEO] {
        let mut playing = Playing::new(name);
        assert!(playing.loudness(0.9) > 0.05);
        playing.wait(1.1);
        assert_eq!(playing.loudness(1.0) > 0.05, name == SHORT_VIDEO, "{name}");
        assert_near(playing.position(), 3.0, 0.03);
        for place in [3.0, 31.0] {
            playing.player.seek(place - 1.0);
            playing.wait(1.0);
            assert_near(playing.position(), place, 0.05);
            assert_near(playing.shown(), if name == SHORT_VIDEO { 0.96 } else { place - 0.02 }, 0.03);
        }
        playing.player.seek(59.5);
        playing.wait(1.0);
        assert!(playing.player.has_ended(), "{name}");
    }
}

// Given: videos of half a second of red and half a second of blue with 3 seconds of sound, in eight containers.
// Expected: the blue stays until the sound ends and after it, also after a seek to where there are no pictures, and
// when the file is repeated.
#[test]
fn i__last_picture_stays_until_sound_ends() {
    for kind in ["mp4", "mkv", "ts", "webm", "avi", "mpg", "flv", "ogv"] {
        let mut playing = Playing::new(&format!("short_video/short_video.{kind}"));
        // Red has much of the second color plane, blue of the first.
        let color = |playing: &Playing| {
            let picture = playing.picture();
            let [blue, red] = [1, 2].map(|plane| rows(&picture, plane)[10]);
            (red > 200, blue > 200)
        };
        assert_eq!(color(&playing), (true, false), "{kind}");
        playing.wait(0.8);
        while playing.player.is_playing() {
            assert_eq!(color(&playing), (false, true), "{kind} at {}", playing.position());
            playing.wait(0.1);
        }
        assert_near(playing.position(), 3.0, 0.1);
        assert_eq!(color(&playing), (false, true), "{kind} at its end");
        for (to, expected) in [(2.0, (false, true)), (0.1, (true, false)), (2.8, (false, true))] {
            playing.player.seek(to);
            playing.wait(0.1);
            assert_eq!(color(&playing), expected, "{kind} after a seek to {to}");
        }
        playing.player.set_repeats(true);
        playing.player.set_playing(true);
        playing.wait(0.5);
        assert_eq!(color(&playing), (true, false), "{kind} again");
    }
}

// Given: a video that decodes two times slower than it plays, with a keyframe every second.
// Expected: the picture leaves out what it has no time for and stays close to the position, which goes on.
#[test]
fn i__slow_video_catches_up_with_time() {
    // Time goes five times faster: a picture is on for 8 ms and takes 16 to decode.
    let made = Made { distance: 25, cost: Duration::from_millis(16), ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    let start = Instant::now();
    let mut furthest: f64 = 0.0;
    let mut shown = vec![0];
    while playing.position() < 9.0 {
        *playing.time.lock().unwrap() = start.elapsed().as_secs_f64() * 5.0;
        let picture = playing.picture();
        if shown.last() != Some(&number(&picture)) {
            shown.push(number(&picture));
        }
        furthest = furthest.max(playing.position() - picture.time);
        thread::sleep(Duration::from_millis(1));
    }
    assert!(start.elapsed() < Duration::from_millis(2000), "{:?}", start.elapsed());
    assert!(furthest < 2.0, "the picture has been {furthest} s behind");
    assert!(shown.len() > 8 && shown.is_sorted(), "{shown:?}");
}

// Given: a file with sound whose sound card is not there at the start or goes away while it plays, and later one that
// takes another format.
// Expected: the file plays on without it to its end, also with repeat. The sound is heard again, at the position the
// file has reached by then and with the same pitch.
#[test]
fn i__sound_comes_back_with_its_card() {
    let mut playing = Playing::new(LONG_AUDIO);
    playing.wait(1.0);
    playing.heard.clear();
    playing.wait(1.0);
    let left: Vec<f32> = playing.heard.iter().step_by(playing.heard.len() / 48000).copied().collect();
    let usual = waves(&left);
    assert!(usual > 100.0);

    let format = SoundFormat { rate: 32000, channels: 1 };
    for is_there_at_start in [true, false] {
        let mut playing = Playing::on(Output::new(is_there_at_start, None), open(LONG_AUDIO), USUAL);
        playing.wait(1.0);
        playing.output.disappear();
        playing.wait(2.0);
        assert_near(playing.position(), 3.0, 0.03);
        playing.output.appear(format);
        // The card is looked for in real time.
        let start = Instant::now();
        while playing.loudness(0.01) < 0.05 {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(1));
        }
        let before = playing.position();
        playing.heard.clear();
        playing.wait(1.0);
        assert_near(playing.position(), before + 1.0, 0.03);
        assert_eq!(playing.heard.len(), 32000);
        assert_near(waves(&playing.heard), usual, usual * 0.02);
    }

    for repeats in [false, true] {
        let mut playing = Playing::with(open(NUMBERED), Settings { repeats, ..USUAL });
        playing.wait(1.0);
        playing.output.disappear();
        playing.wait(2.5);
        assert_near(playing.position(), 3.5, 0.03);
        assert_near(playing.shown(), 3.48, 0.041);
        playing.wait(0.8);
        assert_eq!(playing.player.has_ended(), !repeats);
        if repeats {
            assert_near(playing.position(), 0.3, 0.07);
        }
    }
}

// Given: a video that is played for a second; one with a sound that is over; one that stands still.
// Expected: not much more is read than what these seconds need.
#[test]
fn i__reads_only_what_is_soon_needed() {
    let made = Made::default();
    let mut playing = Playing::with(made.open(), USUAL);
    playing.wait(1.0);
    thread::sleep(Duration::from_millis(50));
    let read = Counts::take(&made.counts.read);
    assert!((25..45).contains(&read), "{read}");
    playing.player.set_playing(false);
    playing.wait(1.0);
    thread::sleep(Duration::from_millis(50));
    assert!(Counts::take(&made.counts.read) < 2);

    // All of the file is 1500 pictures.
    let watched = Watched::default();
    let mut playing = Playing::with(watched.sound(open(SHORT_SOUND)), USUAL);
    playing.wait(4.0);
    let read = Counts::take(&watched.read);
    assert!(read < 500, "{read}");
}

// Given: a video whose pictures take 50 MB each, dragged from one to the next, forward and back, and stepped through.
// Expected: of all that were shown, no more are kept than what fits into 256 MB before the current one and after it.
#[test]
fn i__shown_pictures_do_not_fill_memory() {
    let made = Made { bytes: 50_000_000, ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    let mut shown: Vec<Weak<Picture>> = Vec::new();
    let mut check = |number_expected: usize| {
        playing.settle();
        let picture = playing.picture();
        assert_eq!(number(&picture), number_expected);
        shown.retain(|other| other.strong_count() > 0 && !other.ptr_eq(&Arc::downgrade(&picture)));
        shown.push(Arc::downgrade(&picture));
        assert!(shown.len() <= 11, "{} are kept at {number_expected}", shown.len());
    };
    playing.player.set_held(true);
    for place in (0..60).chain((0..60).rev()) {
        playing.player.drag(place as f64 * 0.04 + 0.01);
        check(place);
    }
    playing.player.set_held(false);
    playing.player.set_playing(false);
    for (step, places) in [(Step::Forward, (1..60).collect::<Vec<_>>()), (Step::Backward, (0..59).rev().collect())] {
        for place in places {
            playing.player.step(step, Some(&playing.picture()));
            check(place);
        }
    }
}

/// A GIF of 800x800 with as many frames of 0.1 seconds, each of which adds a white pixel to the first row.
fn growing_gif(frames: u16) -> Vec<u8> {
    let side = 800u16.to_le_bytes();
    let mut file = [&b"GIF89a"[..], &side, &side, &[0x80, 0, 0, 0, 0, 0, 255, 255, 255]].concat();
    for frame in 0..frames {
        file.extend([0x21, 0xf9, 4, 4, 10, 0, 0, 0, 0x2c]);
        file.extend([frame.to_le_bytes(), [0, 0], [1, 0], [1, 0]].concat());
        // A single pixel of the second color.
        file.extend([0, 2, 2, 0x4c, 1, 0]);
    }
    file.push(0x3b);
    file
}

// Given: a GIF of 300 frames, which would take 770 MB together, in a program of its own; its last frame is gone to at
// once, then some are stepped back to.
// Expected: the right frames are shown, and the program has never taken more than 300 MB.
#[test]
fn i__long_animation_takes_little_memory() {
    const NAME: &str = "PDPLAY_TEST_ANIMATION";
    if std::env::var(NAME).is_err() {
        let written = run_alone("i__long_animation_takes_little_memory", NAME, "1", &[]);
        assert!(written.as_ref().is_ok_and(|written| written.contains("it goes on")), "{written:?}");
        return;
    }
    let folder = Folder::new();
    let playing = Playing::with(open_path(&folder.write("a.gif", growing_gif(300))).unwrap(), USUAL);
    playing.player.set_playing(false);
    let check = |frame: u32| {
        playing.settle();
        let picture = playing.picture();
        let [own, next] = [frame, frame + 1].map(|x| color(&picture, ((f64::from(x) + 0.5) / 800.0, 0.0005)));
        assert!(own == [255; 3] && next != [255; 3], "{frame}: {own:?}, {next:?}");
    };
    playing.player.seek(29.95);
    check(299);
    for frame in (290..299).rev() {
        playing.player.step(Step::Backward, Some(&playing.picture()));
        check(frame);
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let most = status.lines().find_map(|line| line.strip_prefix("VmHWM:")).unwrap();
    let most: u64 = most.trim().trim_end_matches(" kB").parse().unwrap();
    assert!(most < 300_000, "{most} kB");
    println!("it goes on");
}

// Given: a file whose pictures are missing for seven seconds in its middle.
// Expected: the last one stays for so long, then they go on.
#[test]
fn i__gap_in_pictures_keeps_last_one() {
    let made = Made { gap: 61..250, ..Made::default() };
    let mut playing = Playing::with(made.open(), USUAL);
    for position in [3.0, 9.98] {
        playing.wait(position - playing.position());
        assert_eq!(number(&playing.picture()), 60);
        assert_near(playing.position(), position, 0.011);
    }
    playing.wait(0.51);
    assert_eq!(number(&playing.picture()), 262);
}

// Given: a sound whose cover does not get decoded before it is let to, while the sound plays and while it is paused.
// Expected: the sound is heard from its beginning at once. The cover appears as soon as it is decoded, and until then
// the player says that something will change.
#[test]
fn i__cover_does_not_delay_sound() {
    for is_paused in [false, true] {
        let gate = Arc::new(Mutex::new(()));
        let (held, waits) = (gate.lock().unwrap(), gate.clone());
        let cover = move || {
            drop(waits.lock().unwrap());
            Some(Picture::of_bytes(&[1, 2, 3], 3, (1, 1), false))
        };
        let mut playing = Playing::with(Opened { cover: Some(Box::new(cover)), ..open(AUDIO) }, USUAL);
        assert!(playing.loudness(0.02) > 0.05);
        playing.wait(0.98);
        assert_near(playing.position(), 1.0, 0.03);
        assert!(playing.player.picture().is_none() && playing.player.has_pictures());
        playing.player.set_playing(!is_paused);
        assert!(playing.player.is_changing());
        drop(held);
        playing.wait_until(|player| player.picture().is_some());
        assert_eq!(playing.player.is_changing(), !is_paused);
        assert_near(playing.position(), 1.0, 0.03);
    }
}

// Given: the same sound with and without a cover; both are played, paused, sought, dragged, stepped, repeated and
// played to their end.
// Expected: both are always at the same position and sound the same, and the cover stays the same picture.
#[test]
fn i__sound_plays_alike_with_cover() {
    let doings: [fn(&Player); 11] = [
        |_| {},
        |player| player.step(Step::Forward, player.picture().as_ref()),
        |player| player.step(Step::Backward, player.picture().as_ref()),
        |player| player.seek(3.0),
        |player| player.set_playing(false),
        |player| player.step(Step::Forward, player.picture().as_ref()),
        |player| player.seek(1.0),
        |player| player.set_playing(true),
        |player| {
            player.drag(3.5);
            player.set_repeats(true);
        },
        |player| player.set_repeats(false),
        |player| player.seek(4.0),
    ];
    let play = |has_cover: bool| {
        let cover = || Some(Picture::of_bytes(&[1, 2, 3], 3, (1, 1), false));
        let cover = has_cover.then(|| Box::new(cover) as Cover);
        let mut playing = Playing::with(Opened { cover, ..open(AUDIO) }, USUAL);
        playing.wait_until(|player| player.picture().is_some() == has_cover);
        let first = playing.player.picture();
        let mut states = Vec::new();
        for doing in doings {
            doing(&playing.player);
            playing.wait(0.6);
            let player = &playing.player;
            states.push((player.position(), player.is_playing(), player.has_ended(), player.is_changing()));
            let picture = player.picture();
            assert!(picture.iter().zip(&first).all(|(now, first)| Arc::ptr_eq(now, first)));
            assert_eq!(picture.is_some(), has_cover);
        }
        assert!(!playing.player.bitrate().1.is_empty());
        (states, playing.heard)
    };
    let (with, without) = (play(true), play(false));
    assert_eq!(with.0, without.0);
    assert!(with.0.iter().any(|(_, _, has_ended, _)| *has_ended));
    assert!(with.1 == without.1, "they sound different");
}

// ---- seeking

// Given: videos of many formats; every place in them asked for in turn.
// Expected: each has the picture that is there when the file is decoded from its beginning, and those that follow it.
#[test]
fn i__every_place_has_its_picture() {
    for name in VIDEOS {
        let mut track = open(name).pictures.unwrap();
        let pictures = all(&mut *track);
        let marks: Vec<_> = pictures.iter().map(mark).collect();
        assert!(marks.len() > 1);
        let step = (marks.len() / 12).max(1);
        for (index, picture) in pictures.iter().enumerate().step_by(step) {
            for time in [picture.time(), (picture.time() + picture.end()) / 2.0] {
                track.go(at(time));
                assert_eq!(next(&mut *track).as_ref().map(mark), Some(marks[index]), "{name} at {time}");
                assert_eq!(next(&mut *track).as_ref().map(mark), marks.get(index + 1).copied(), "{name} after {time}");
            }
            track.go(Place::After(picture.time()));
            assert_eq!(next(&mut *track).as_ref().map(mark), marks.get(index + 1).copied(), "{name} after {index}");
            track.go(Place::Before(picture.time()));
            let before: Vec<_> = all(&mut *track).iter().map(mark).collect();
            assert!(marks[..index].ends_with(&before) && before.is_empty() == (index == 0), "{name} before {index}");
        }
    }
}

// Given: the same videos; places asked for one after the other, each while the one before is still on its way.
// Expected: nothing is given but the picture of the last place, those that follow it, and one from the way when asked
// for.
#[test]
fn i__place_may_change_before_it_is_reached() {
    for name in VIDEOS {
        let mut track = open(name).pictures.unwrap();
        let pictures = all(&mut *track);
        let marks: Vec<_> = pictures.iter().map(mark).collect();
        let end = pictures.last().unwrap().end();
        let mut random = Random(7);
        let mut time = 0.0;
        for round in 0..200 {
            time = match random.below(3) {
                0 => end * random.below(1000) as f64 / 1000.0,
                _ => (time + random.below(10) as f64 * 0.03).min(end),
            };
            let with_first = random.below(2) > 0;
            track.go(Place::At { time, with_first });
            let index = pictures.iter().rposition(|picture| picture.time() <= time + 1e-4).unwrap_or(0);
            let mut given = Vec::new();
            for _ in 0..random.below(60) {
                match track.advance(&mut Vec::new()).unwrap() {
                    Advance::Item(item) => given.push(mark(&item)),
                    Advance::First(item) => {
                        assert!(with_first && given.is_empty() && marks[..=index].contains(&mark(&item)), "{name}");
                    }
                    Advance::Nothing(_) => {}
                    Advance::End => break,
                }
            }
            assert!(marks[index..].starts_with(&given), "{name}, round {round}: {time}, {given:?}");
        }
    }
}

// Given: a video with a keyframe every 10 seconds, moved to places far from one and right after one.
// Expected: decoding begins at the last keyframe before the place, and leaves out what no other picture depends on.
#[test]
fn i__seek_decodes_only_what_it_needs() {
    for is_listed in [true, false] {
        let made = Made { is_listed, ..Made::default() };
        let mut track = made.track();
        for (target, expected) in [(500, 1), (505, 6), (700, 110), (990, 135), (251, 4), (749, 130), (748, 130)] {
            track.go(at(target as f64 * 0.04 + 0.01));
            let [_, _] = [&made.counts.decoded, &made.counts.left_out].map(Counts::take);
            assert_eq!(next(&mut track).as_ref().map(number), Some(target));
            let decoded = Counts::take(&made.counts.decoded);
            assert!(decoded <= expected + 6, "{decoded} for {target}");
        }
    }
}

// Given: videos of different formats with a keyframe every second or 10 seconds, played for a few pictures from the
// beginning, when some of the formats have not told yet where the next keyframes are; one with a single keyframe, moved
// to right after it; one that never tells it, played far beyond its keyframe.
// Expected: a jump over a keyframe does not decode everything up to it; one to the last picture before a keyframe does,
// one to the end when no keyframe is left, and one that is nearer than the last keyframe.
#[test]
fn i__far_place_is_not_decoded_up_to() {
    for (name, from, near) in [
        (NUMBERED, 1.3, 2.23),
        ("numbered/numbered_frames.mkv", 1.3, 2.23),
        ("numbered/numbered_frames.avi", 0.6, 0.99),
        ("numbered/numbered_frames.ts", 1.3, 2.23),
    ] {
        let mut track = open(name).pictures.unwrap();
        (0..3).for_each(|_| _ = next(&mut *track));
        assert!(track.leads_to(0.5) && !track.leads_to(3.5), "{name}");
        track.go(at(from));
        next(&mut *track);
        assert!(track.leads_to(near) && !track.leads_to(3.5), "{name}");
    }
    let mut track = open("short_video/short_video.mkv").pictures.unwrap();
    track.go(at(0.1));
    next(&mut *track);
    assert!(track.leads_to(2.9));
    let mut track = Made { is_listed: false, ..Made::default() }.track();
    track.go(at(5.0));
    next(&mut track);
    assert!(track.leads_to(9.5) && !track.leads_to(10.5));
}

// Given: two seeks close to each other, as a click with a moving cursor makes them; the second one while the first is
// on its way, or when its picture is there.
// Expected: the second goes on from where the first has come to.
#[test]
fn i__near_seek_goes_on_from_the_last_one() {
    let made = Made { cost: Duration::from_micros(300), ..Made::default() };
    let mut playing = Playing::with(made.open(), USUAL);
    playing.player.set_playing(false);
    let mut seek = |target: f64, then: Option<(f64, bool)>| {
        Counts::take(&made.counts.decoded);
        playing.player.seek(target);
        let last = then.map_or(target, |(moved, waits)| {
            if waits {
                playing.settle()
            } else {
                thread::sleep(Duration::from_millis(10))
            }
            playing.player.seek(moved);
            moved
        });
        playing.wait(0.0);
        assert_eq!(number(&playing.picture()), (last / 0.04 + 1e-6) as usize);
        Counts::take(&made.counts.decoded)
    };
    let once = seek(18.01, None);
    assert!(once > 90, "{once}");
    for (first, moved, waits) in
        [(28.01, 28.09, false), (38.01, 37.97, false), (48.01, 48.09, true), (18.01, 18.02, true)]
    {
        let twice = seek(first, Some((moved, waits)));
        assert!(twice < once + 20, "{twice} from {first} to {moved}, {once} for one seek");
    }
}

// Given: a video with sound, playing and paused, moved to places in it, before its beginning and after its end.
// Expected: the picture and the position of each are there next, with no other picture before, and the file goes on
// only if it did before. A paused file is silent and stands still.
#[test]
fn i__seek_keeps_playing_or_pause() {
    for plays in [true, false] {
        let mut playing = Playing::new(NUMBERED);
        playing.wait(0.5);
        playing.player.set_playing(plays);
        for (to, number) in [(3.0, 75), (1.99, 49), (0.5, 12), (0.53, 13), (3.5, 87), (0.0, 0), (-5.0, 0)] {
            let before = playing.picture();
            playing.player.seek(to);
            assert_near(playing.position(), to.max(0.0), 1e-6);
            while !playing.player.is_ready() {
                let picture = playing.picture();
                assert!(Arc::ptr_eq(&picture, &before) || carried(&picture) == number, "{to}");
            }
            assert_eq!(carried(&playing.picture()), number, "{to}");
            playing.heard.clear();
            playing.wait(0.3);
            assert_near(playing.position(), to.max(0.0) + if plays { 0.3 } else { 0.0 }, 0.021);
            let is_heard = playing.heard.iter().any(|sample| sample.abs() > 0.05);
            assert_eq!(is_heard, plays && to >= 1.9, "{to}");
            assert_eq!(playing.player.is_playing(), plays);
        }
        playing.player.seek(100.0);
        playing.wait(0.1);
        assert_near(playing.position(), 4.0, 0.021);
        assert_eq!(carried(&playing.picture()), 99);
        assert_eq!(playing.player.has_ended(), plays);
    }
}

// Given: a video with sound, paused for a second and then played.
// Expected: meanwhile it stands still in silence; it goes on with the next moment of its sound.
#[test]
fn i__paused_file_goes_on_from_there() {
    let mut playing = Playing::new(NUMBERED);
    playing.wait(2.5);
    playing.player.set_playing(false);
    let (position, picture) = (playing.position(), playing.picture());
    assert_eq!(playing.loudness(1.0), 0.0);
    assert_eq!(playing.position(), position);
    assert!(Arc::ptr_eq(&playing.picture(), &picture));
    assert!(!playing.player.is_changing());
    playing.player.set_playing(true);
    assert!(playing.loudness(0.05) > 0.05);
    playing.wait(0.45);
    assert_near(playing.position(), position + 0.5, 0.011);
}

// Given: a file with an unknown duration, asked to seek and to drag.
// Expected: it plays on.
#[test]
fn i__file_without_duration_does_not_seek() {
    let mut playing = Playing::new(ENDLESS);
    assert_eq!(playing.player.duration(), None);
    playing.wait(1.0);
    playing.player.seek(3.0);
    playing.player.drag(0.0);
    playing.wait(0.5);
    assert_near(playing.position(), 1.5, 0.02);
    assert_near(playing.shown(), 1.48, 0.021);
}

// ---- dragging

// Given: a playing video with sound, held and dragged to several places, held for a second at the last one and let go;
// then the same while it is paused.
// Expected: the picture is that of each place; while held, nothing sounds and the position stands still. When it is let
// go it plays on only if it played before.
#[test]
fn i__held_file_stands_still() {
    let mut playing = Playing::new(NUMBERED);
    playing.wait(0.3);
    for plays in [true, false] {
        playing.player.set_playing(plays);
        playing.player.set_held(true);
        for to in [1.0, 3.9, 1.98, 2.5] {
            playing.player.drag(to);
            playing.settle();
            assert_near(playing.shown(), to, 0.041);
        }
        assert_eq!(playing.loudness(1.0), 0.0);
        assert_near(playing.position(), 2.5, 1e-6);
        playing.player.set_held(false);
        assert_eq!(playing.loudness(0.5) > 0.05, plays);
        assert_near(playing.position(), if plays { 3.0 } else { 2.5 }, 0.021);
    }
}

/// All pictures that come on the screen after this is done, until `is_enough` or until the player has what it needs.
/// While it is done nothing is decoded, however long it takes.
fn watch(made: &Made, playing: &Playing, act: impl FnOnce(), is_enough: impl Fn(&[usize]) -> bool) -> Vec<usize> {
    let gate = made.gate.lock().unwrap();
    let mut shown = vec![number(&playing.picture())];
    act();
    drop(gate);
    loop {
        let is_ready = playing.player.is_ready();
        let last = number(&playing.picture());
        if shown.last() != Some(&last) {
            shown.push(last);
        }
        if is_ready || is_enough(&shown) {
            return shown;
        }
    }
}

// Given: a video with a keyframe every 10 seconds that takes time to decode, dragged: past a new keyframe, on after the
// same one, and to other keyframes while the exact picture is still on its way.
// Expected: the keyframe before the place comes first and then the exact picture. The next keyframe does not wait for
// the exact picture of the one before it. The position is that of the hand all the time.
#[test]
fn i__dragged_file_shows_keyframe_first() {
    let made = Made { cost: Duration::from_millis(2), ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    playing.player.set_held(true);
    let drag = |to: usize| {
        playing.player.drag(to as f64 * 0.04);
        assert_near(playing.position(), to as f64 * 0.04, 1e-6);
    };
    let first = |act: &dyn Fn()| watch(&made, &playing, act, |shown| shown.len() > 1);
    let all = |act: &dyn Fn()| watch(&made, &playing, act, |_| false);
    assert_eq!(first(&|| drag(450)), [0, 250]);
    assert_near(playing.position(), 18.0, 1e-6);
    assert_eq!(all(&|| ()), [250, 450]);
    // Decoding goes on from there.
    assert_eq!(all(&|| drag(475)), [450, 475]);
    for (from, to, keyframe) in [(475, 700, 500), (500, 1450, 1250), (1250, 950, 750)] {
        assert_eq!(first(&|| drag(to)), [from, keyframe]);
    }
    assert_eq!(first(&|| playing.player.set_held(false)), [750, 950]);
}

// Given: the same video; seeks without a drag, one of them after a drag that was on its way, and a step.
// Expected: the exact picture comes next, without a keyframe before it.
#[test]
fn i__only_dragged_file_shows_keyframes() {
    let made = Made { cost: Duration::from_millis(1), ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    let player = &playing.player;
    player.set_playing(false);
    let all = |act: &dyn Fn()| watch(&made, &playing, act, |_| false);
    assert_eq!(all(&|| player.seek(18.0)), [0, 450]);
    let seek_after_drag = || {
        player.drag(37.0);
        player.seek(37.0);
    };
    assert_eq!(all(&seek_after_drag), [450, 925]);
    assert_eq!(all(&|| player.seek(42.0)), [925, 1050]);
    assert_eq!(all(&|| player.step(Step::Backward, Some(&playing.picture()))), [1050, 1049]);
}

// Given: a video that takes 100 ms from a keyframe to what is far from it, dragged without a stop for a second and a
// half, forward and back.
// Expected: the picture changes all the way, and the last one is that of the last place.
#[test]
fn i__dragged_file_shows_pictures_on_the_way() {
    let made = Made { cost: Duration::from_micros(800), ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    playing.player.set_held(true);
    for is_back in [false, true] {
        let mut shown = Vec::new();
        for step in 1..=180 {
            let place = if is_back { 181 - step } else { step };
            playing.player.drag(place as f64 * 0.33);
            thread::sleep(Duration::from_millis(8));
            let picture = number(&playing.picture());
            if shown.last() != Some(&picture) {
                shown.push(picture);
            }
        }
        assert!(shown.len() > 12, "only {shown:?}");
        playing.settle();
        assert_eq!(number(&playing.picture()), if is_back { 8 } else { 1485 });
    }
}

// ---- frame by frame

fn times(name: &str) -> Vec<f64> {
    match name {
        UNEVEN => (0..80).map(|n| (n * 50 + n % 2 * 30 + usize::from(n >= 33) * 400) as f64 / 1000.0).collect(),
        ANIMATION => (0..16).map(|n| (n * 10 + n % 2 * 6) as f64 / 100.0).collect(),
        _ => (0..100).map(|n| n as f64 / 25.0).collect(),
    }
}

fn step(playing: &mut Playing, step: Step) -> usize {
    let seen = playing.player.picture();
    playing.player.step(step, seen.as_ref());
    playing.settle();
    carried(&playing.picture())
}

// Given: files whose pictures carry their numbers: coded out of their order, of different lengths, an animated image,
// one that does not seek; each at three speeds; paused, playing, and while the picture on the screen is behind the
// clock.
// Expected: each step pauses the file and shows exactly the next or the previous picture, the position is where it
// starts, and nothing is heard. The file that does not seek goes only forward, and a step back leaves it playing.
#[test]
fn i__steps_show_every_picture_in_turn() {
    use Step::{Backward, Forward};
    for (name, speed) in
        [NUMBERED, UNEVEN, ANIMATION, ENDLESS].into_iter().flat_map(|name| [1.0, 0.25, 3.0].map(|speed| (name, speed)))
    {
        let mut playing = Playing::with(open(name), at_speed(speed));
        let times = times(name);
        let steps = |playing: &mut Playing, direction: Step, numbers: &mut dyn Iterator<Item = usize>| {
            for number in numbers {
                playing.heard.clear();
                assert_eq!(step(playing, direction), number, "{name} at {speed}, {direction:?}");
                assert!(!playing.player.is_playing());
                assert_near(playing.position(), times[number], 0.0011);
                playing.wait(0.02);
                assert!(playing.heard.iter().all(|sample| *sample == 0.0), "{name}");
                assert_eq!(carried(&playing.picture()), number, "{name}");
            }
        };
        let last = times.len() - 1;
        playing.wait(0.6 / speed);
        let first = carried(&playing.picture());
        assert!(first > 3, "{first}");
        if name == ENDLESS {
            assert_eq!(step(&mut playing, Backward), first);
            assert!(playing.player.is_playing());
            steps(&mut playing, Forward, &mut (first + 1..last + 1));
            assert_eq!(step(&mut playing, Backward), last);
            continue;
        }
        steps(&mut playing, Backward, &mut (0..first).rev());
        steps(&mut playing, Forward, &mut (1..=last));
        steps(&mut playing, Backward, &mut (last - 12..last).rev());
        // From the middle of a picture, in both directions.
        for (direction, by) in [(Forward, 1), (Backward, -1)] {
            playing.player.set_playing(true);
            playing.wait(0.16 / speed);
            assert!(playing.player.is_playing());
            let next = carried(&playing.picture()).strict_add_signed(by);
            steps(&mut playing, direction, &mut std::iter::once(next));
        }
    }

    // The clock has gone on, the picture on the screen has not.
    for (direction, by) in [(Forward, 1), (Backward, -1)] {
        for late in [0.05, 0.15, 0.3] {
            let mut playing = Playing::new(NUMBERED);
            playing.wait(1.0);
            let seen = playing.picture();
            for _ in 0..(late * 100.0) as usize {
                playing.output.play(0.01);
                *playing.time.lock().unwrap() += 0.01;
            }
            playing.player.step(direction, Some(&seen));
            playing.settle();
            let expected = carried(&seen).strict_add_signed(by);
            assert_eq!(carried(&playing.picture()), expected, "{direction:?} after {late}");
        }
    }
}

// Given: files with numbered pictures, stepped back at the first one and forward at the last one, also after the end.
// Expected: the picture stays, and the opposite step moves by one.
#[test]
fn i__steps_stop_at_first_and_last_picture() {
    use Step::{Backward, Forward};
    for (name, last) in [(NUMBERED, 99), (UNEVEN, 79), (ANIMATION, 15)] {
        let mut playing = Playing::new(name);
        for (direction, number) in [(Backward, 0), (Backward, 0), (Forward, 1), (Backward, 0), (Backward, 0)] {
            assert_eq!(step(&mut playing, direction), number, "{name}");
            assert!(!playing.player.is_playing());
        }
        assert_eq!(playing.position(), 0.0);
        playing.player.set_playing(true);
        playing.wait(5.0);
        assert!(playing.player.has_ended());
        for (direction, number) in
            [(Forward, last), (Backward, last - 1), (Forward, last), (Forward, last), (Backward, last - 1)]
        {
            assert_eq!(step(&mut playing, direction), number, "{name}");
            assert!(!playing.player.is_playing());
        }
    }
}

// Given: a video that takes 5 ms to decode a picture; steps that come a hundred times faster than that, as a held key
// makes them.
// Expected: after the last of them the picture moves by one at the most.
#[test]
fn i__steps_do_not_pile_up() {
    let made = Made { cost: Duration::from_millis(5), distance: 50, ..Made::default() };
    for (direction, start) in [(Step::Backward, 5.0), (Step::Forward, 0.4)] {
        let mut playing = Playing::with(made.open(), USUAL);
        playing.player.set_playing(false);
        playing.player.seek(start);
        playing.settle();
        let first = number(&playing.picture());
        for _ in 0..1000 {
            playing.player.step(direction, Some(&playing.picture()));
            thread::sleep(Duration::from_micros(300));
        }
        let released = number(&playing.picture());
        playing.wait(0.1);
        let last = number(&playing.picture());
        assert!(last.abs_diff(released) <= 1, "{direction:?}: {released}, then {last}");
        assert!((3..100).contains(&last.abs_diff(first)), "{direction:?}: from {first} to {last}");
    }
}

// Given: a video with numbered pictures and a tone from its 50th one on, stepped to a picture before that in different
// ways, at three speeds, then played.
// Expected: it goes on from that very picture, and the tone starts together with its picture.
#[test]
fn i__playing_goes_on_from_stepped_picture() {
    use Step::{Backward, Forward};
    let ways = [(1.6, Forward, 4), (1.72, Backward, 1), (2.6, Backward, 22), (0.4, Forward, 34), (3.9, Backward, 60)];
    for (name, speed) in [(NUMBERED, 1.0), (NUMBERED, 0.5), (NUMBERED, 2.0), (ENDLESS, 1.0)] {
        for (seconds, direction, count) in ways {
            if name == ENDLESS && direction == Backward {
                continue;
            }
            let mut playing = Playing::with(open(name), at_speed(speed));
            playing.wait(seconds / speed);
            (0..count).for_each(|_| _ = step(&mut playing, direction));
            playing.wait(0.3);
            let from = carried(&playing.picture());
            assert!((25..50).contains(&from), "{from}");
            playing.heard.clear();
            playing.player.set_playing(true);
            // Not even for a moment does it show an earlier one.
            while !playing.player.is_ready() {
                assert_eq!(carried(&playing.picture()), from);
            }
            let mut shown = vec![carried(&playing.picture())];
            while playing.heard.iter().all(|sample| sample.abs() < 0.1) {
                playing.wait(0.01);
                let number = carried(&playing.picture());
                if number != shown[shown.len() - 1] {
                    shown.push(number);
                }
                assert!(number < 60, "{name} at {speed}: silence after {seconds} and {count} steps");
            }
            let last = shown[shown.len() - 1];
            assert!((48..=52).contains(&last), "{name} at {speed}: the tone is at {last}");
            if speed == 1.0 {
                assert_eq!(shown, (from..=last).collect::<Vec<_>>());
            }
        }
    }
}

// ---- the end

// Given: files played to their end, then left alone; played again; moved to their end and played; with repeat on.
// Expected: the last moment stays; playing starts over from the beginning; with repeat they do that by themselves.
#[test]
fn i__ended_file_starts_over_when_played() {
    for name in [NUMBERED, "video_without_sound.mp4", AUDIO, UNEVEN, ANIMATION, ENDLESS] {
        let mut playing = Playing::new(name);
        playing.wait(5.0);
        assert!(playing.player.has_ended() && !playing.player.is_changing(), "{name}");
        let (position, picture) = (playing.position(), playing.player.picture());
        let duration = playing.player.duration().unwrap_or(4.0);
        assert_near(position, duration, 0.021);
        assert_eq!(playing.loudness(0.5), 0.0);
        assert_eq!(playing.position(), position, "{name}");
        let is_same = playing.player.picture().is_none_or(|now| Arc::ptr_eq(&now, picture.as_ref().unwrap()));
        assert!(is_same, "{name}");

        playing.player.set_playing(true);
        playing.wait(0.5);
        assert_near(playing.position(), 0.5, 0.021);
        if playing.player.has_pictures() {
            assert_near(playing.shown(), 0.45, 0.06);
        }
        if name != ENDLESS {
            playing.player.set_playing(false);
            playing.player.seek(duration);
            playing.settle();
            assert!(!playing.player.has_ended(), "{name}");
            playing.player.set_playing(true);
            playing.wait(0.2);
            assert_near(playing.position(), 0.2, 0.021);
        }

        playing.player.set_repeats(true);
        for round in 1..4 {
            playing.wait(duration);
            assert!(playing.player.is_playing(), "{name}");
            let expected = if name == ENDLESS { 0.5 } else { 0.2 };
            assert_near(playing.position(), expected, 0.02 + 0.03 * f64::from(round));
        }
    }
}

// ---- failures

// Given: files that cannot be read from some moment on, also with repeat on, and one whose reading crashes there.
// Expected: what comes before is played, then the file has ended and tells what has failed.
#[test]
fn i__file_plays_up_to_where_it_fails() {
    for (crashes, repeats) in [(false, false), (false, true), (true, false)] {
        let made = Made { fails_at: Some(50), crashes, ..Made::default() };
        let mut playing = Playing::with(made.open(), Settings { repeats, ..USUAL });
        playing.wait(1.9);
        assert!(playing.player.is_playing() && playing.player.failure().is_none());
        assert_eq!(number(&playing.picture()), 47);
        playing.wait(0.2);
        assert!(playing.player.has_ended());
        let failure = playing.player.failure().unwrap().to_string();
        let expected = if crashes { "crash: it was not made for this" } else { "it is gone" };
        assert!(failure.contains(expected), "{failure}");
    }
}

// Given: a video of which nothing can be decoded, and one whose sound cannot be read while its pictures can.
// Expected: the first fails at once; the second plays on without its sound.
#[test]
fn i__stream_that_fails_does_not_stop_the_other() {
    let made = Made { fails_at: Some(0), ..Made::default() };
    let playing = Playing::with(made.open(), USUAL);
    playing.wait_until(|player| player.failure().is_some());

    let opened = Watched { fails: true, ..Watched::default() }.sound(open(NUMBERED));
    let mut playing = Playing::with(opened, USUAL);
    assert_eq!(playing.loudness(3.0), 0.0);
    assert_near(playing.position(), 3.0, 0.021);
    assert_near(playing.shown(), 2.98, 0.021);
}

// Given: a video on a decoder that fails at some picture, and another decoder that goes on; watched, sought and
// dragged.
// Expected: no picture is missing or comes twice.
#[test]
fn i__failed_decoder_gives_way_without_a_gap() {
    for breaks_at in [0, 1, 2, 7, 249, 250, 251, 300] {
        let made = Made { breaks_at: Some(breaks_at), count: 320, ..Made::default() };
        assert_eq!(all(&mut made.track()).iter().map(number).collect::<Vec<_>>(), (0..320).collect::<Vec<_>>());
        for target in [0, 5, 240, 249, 260, 319] {
            let mut track = made.track();
            track.go(Place::At { time: target as f64 * 0.04, with_first: true });
            let numbers: Vec<_> = all(&mut track).iter().map(number).collect();
            assert_eq!(numbers, (target..320).collect::<Vec<_>>(), "broken at {breaks_at}");
            track.go(Place::Before(target as f64 * 0.04));
            let numbers: Vec<_> = all(&mut track).iter().map(number).collect();
            assert!((0..target).collect::<Vec<_>>().ends_with(&numbers) && numbers.is_empty() == (target == 0));
        }
    }
}

// Given: a slow disk; a video whose sound has ended, so that its next piece is looked for.
// Expected: the player closes and seeks without waiting for that.
#[test]
fn i__search_does_not_hold_up_seek() {
    let slow = Watched { delay: Duration::from_millis(2), ..Watched::default() };
    let opened = slow.pictures(slow.sound(open(SHORT_SOUND)));
    let mut playing = Playing::with(opened, USUAL);
    playing.wait(1.2);
    let asked = Instant::now();
    playing.player.seek(0.0);
    playing.settle();
    assert_eq!(playing.shown(), 0.0);
    assert!(asked.elapsed() < Duration::from_millis(600), "the seek has taken {:?}", asked.elapsed());
    let asked = Instant::now();
    drop(playing);
    assert!(asked.elapsed() < Duration::from_millis(100), "closing has taken {:?}", asked.elapsed());
}

// ---- volume and speed

// Given: a steady tone at several volumes, louder ones that do not fit, and muted.
// Expected: 1 is the loudness of the file, 0 is silence, nothing goes past the loudest there is; muting is silence and
// keeps the volume; the file plays on.
#[test]
fn i__volume_is_loudness() {
    let mut playing = Playing::new(AUDIO);
    let usual = playing.loudness(0.3);
    assert!(usual > 0.1);
    for volume in [2.5, 0.5, 0.0, 1.0, 100.0] {
        playing.player.set_volume(volume);
        assert_near(playing.loudness(0.3).into(), (f64::from(usual) * volume).min(1.0), 0.02 * volume.min(1.0));
    }
    playing.player.set_volume(2.0);
    playing.player.set_muted(true);
    assert_eq!(playing.loudness(0.3), 0.0);
    assert_eq!(playing.player.settings(), Settings { volume: 2.0, is_muted: true, ..USUAL });
    playing.player.set_muted(false);
    assert_near(playing.loudness(0.3).into(), f64::from(usual) * 2.0, 0.02);
    assert_near(playing.position(), 2.4, 0.021);
}

// Given: a steady tone at several speeds, from the start and changed while it plays.
// Expected: the position goes so much faster or slower, and the tone has as many waves a second as before.
#[test]
fn i__speed_keeps_pitch() {
    let mut usual = 0.0;
    for speed in [1.0, 0.25, 0.5, 1.5, 2.5, 3.0] {
        for changes in [false, true] {
            let mut playing = Playing::with(open(AUDIO), at_speed(if changes { 1.0 } else { speed }));
            playing.wait(0.2);
            playing.player.set_speed(speed);
            playing.wait(0.1);
            let position = playing.position();
            playing.heard.clear();
            playing.wait(1.0);
            assert_near(playing.position() - position, speed, 0.03);
            let heard = waves(&playing.heard);
            if speed == 1.0 {
                usual = heard;
                assert!(usual > 100.0);
            }
            assert_near(heard, usual, usual * 0.02);
        }
    }
}

// Given: a tone of 30 kHz and a sound card of 48 kHz, which cannot carry it.
// Expected: silence instead of another tone.
#[test]
fn i__tone_too_high_for_sound_card_is_silent() {
    let output = Output::new(true, Some(SoundFormat { rate: 48000, channels: 2 }));
    let mut playing = Playing::on(output, open("exact/tone_of_30_khz.flac"), USUAL);
    // The first moment, where the tone begins at once, is left out.
    playing.wait(0.05);
    let loudness = playing.loudness(0.1);
    assert!(playing.heard.len() == 9600 && loudness < 0.01, "{loudness}");
}
