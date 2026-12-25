use crate::support::*;
use pdplay_engine::{
    bitrate::Point,
    playback::{Settings, Step},
};

const NUMBERED: &str = "numbered_frames.mp4";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";

fn bitrate(playing: &Playing) -> Vec<Point> {
    let (position, points) = playing.player.bitrate();
    if let Some(last) = points.last() {
        assert!(last.at <= position && points.windows(2).all(|pair| pair[0].at < pair[1].at));
    }
    points
}

fn values(points: &[Point]) -> Vec<(f64, f64)> {
    points.iter().map(|point| (point.at, point.bytes_per_second)).collect()
}

/// The points between these times of the file.
fn between(points: &[Point], from: f64, to: f64) -> Vec<(f64, f64)> {
    values(points).into_iter().filter(|(at, _)| (from..to).contains(at)).collect()
}

fn play_to_end(name: &str, speed: f64) -> Playing {
    let mut playing = Playing::with(open(name), Settings { speed, ..USUAL });
    while !playing.player.has_ended() {
        playing.wait(0.05);
    }
    playing
}

// Given: files whose packets are known from ffprobe, one with streams that are not played and one with late sound,
// played to their end at two speeds; a sound with a cover; animated images; a video whose sound goes on without it.
// Expected: a point for each picture, or for each piece of the sound where there are no pictures, at its place in the
// file. Each is what all streams together have in the second before it.
#[test]
fn i__points_are_seconds_of_file() {
    // The number of points when the file has ended, and the bytes a second at some of them.
    let check = |name: &str, count: usize, expected: &[(usize, f64, f64)]| {
        for speed in [1.0, 1.75] {
            // The last one is at the end of the last picture.
            let points = bitrate(&play_to_end(name, speed));
            assert_eq!(points.len(), count + 1, "{name}");
            for (index, time, bytes) in expected {
                assert_near(points[*index].at, *time, 0.002);
                assert_eq!(points[*index].bytes_per_second, *bytes, "{name}, {index}");
            }
        }
    };
    // Two sounds and subtitles: those that are not played are counted too.
    let film = [(0, 0.0, 1890.0), (5, 0.209, 8412.0), (11, 0.459, 18645.0), (23, 0.959, 39103.0)];
    // In both files two pieces of the sound come after the last picture.
    check("described/film_with_all_streams.mkv", 26, &film);
    let numbered = [(0, 0.0, 765.0), (10, 0.4, 1153.0), (24, 0.96, 1721.0), (50, 2.0, 1559.0), (99, 3.96, 8841.0)];
    check(NUMBERED, 102, &numbered);
    // Here the sound comes later in the file than the pictures that it is heard with.
    let late_sound = [(0, 0.01, 1553.0), (10, 0.41, 22043.0), (50, 2.05, 51074.0), (90, 3.65, 51196.0)];
    check("numbered/numbered_frames.mpg", 100, &late_sound);
    check("audio.flac", 173, &[(0, 0.0, 354.0), (3, 0.06966, 1432.0), (20, 0.4644, 7492.0)]);
    // A cover is not a part of what is played.
    let points = bitrate(&play_to_end("described/sound_with_cover.mp3", 1.0));
    assert_near(points.last().unwrap().bytes_per_second, 64000.0 / 8.0, 300.0);

    // What a picture takes in the file, not in memory.
    let png = [(0.0, 770.0), (0.5, 836.0), (1.0, 841.0), (1.5, 841.0)];
    for (name, expected) in [
        ("animation.gif", &[(0.0, 425.0), (1.0, 412.0)][..]),
        ("animation.png", &png),
        ("animation.webp", &[(0.0, 58.0), (1.0, 58.0)]),
    ] {
        let playing = play_to_end(name, 1.0);
        let points = values(&bitrate(&playing));
        assert_eq!(points[..expected.len()], *expected, "{name}");
        assert_eq!(points[expected.len()..], [(playing.position(), expected.last().unwrap().1)], "{name}");
    }

    // One second of 25 pictures, then the sound goes on alone.
    let mut playing = Playing::new("sound_with_short_video.mp4");
    playing.wait(3.0);
    let points = bitrate(&playing);
    assert_near(points.last().unwrap().at, playing.position(), 1e-6);
    assert!(points.len() > 25 + 80, "{}", points.len());
    assert!(points[..25].windows(2).all(|pair| (pair[1].at - pair[0].at - 0.04).abs() < 1e-6));
}

/// Whether the file was played so many seconds before the position.
fn was_played(playing: &Playing, ago: f64) -> bool {
    let time = playing.position() - ago;
    bitrate(playing).windows(2).any(|pair| pair[1].is_joined && pair[0].at <= time && time <= pair[1].at)
}

// Given: a video and a sound; a pause, seeks forward and back while paused, drags, playing over what was not played.
// Expected: the last point is at the position. Points are only where the file was played, also when the position comes
// back there; what was only looked at leaves none. After a seek the bitrate is known exactly.
#[test]
fn i__points_are_where_file_was_played() {
    for name in [NUMBERED, LONG_AUDIO] {
        // What each point has to be.
        let mut whole = Playing::new(name);
        whole.wait(3.9);
        let whole = bitrate(&whole);

        let mut playing = Playing::new(name);
        playing.wait(1.5);
        playing.player.set_playing(false);
        let points = bitrate(&playing);
        assert_near(points.last().unwrap().at, playing.position(), 1e-6);
        playing.wait(0.5);
        assert_eq!(bitrate(&playing), points);

        // Forward: what was played stays where it was in the file.
        playing.player.seek(3.0);
        playing.wait(0.3);
        assert!(was_played(&playing, 1.8) && was_played(&playing, 2.8) && !was_played(&playing, 3.2), "{name}");
        assert!(!was_played(&playing, 0.2) && !was_played(&playing, 1.2), "{name}");
        // The current bitrate is that of the picture that is there, or of the sound that comes next.
        playing.wait_until(|player| player.bitrate().1.last().is_some_and(|last| last.at == 3.0));
        let now = bitrate(&playing).last().unwrap().bytes_per_second;
        let expected = whole.iter().rev().find(|point| point.at <= 3.0).unwrap().bytes_per_second;
        assert_eq!(now, expected, "{name}");
        playing.player.set_playing(true);
        playing.wait(0.5);
        playing.player.set_playing(false);
        assert!(was_played(&playing, 0.2) && !was_played(&playing, 1.0) && was_played(&playing, 2.4), "{name}");
        let after = bitrate(&playing);
        assert_eq!(between(&after, 0.0, 1.4), between(&whole, 0.0, 1.4), "{name}");
        assert_eq!(between(&after, 3.05, 3.4), between(&whole, 3.05, 3.4), "{name}");
        assert!(between(&after, 1.6, 2.9).is_empty());

        // Back: only what was played before that place is there.
        playing.player.seek(1.0);
        playing.wait_until(|player| player.bitrate().1.last().is_some_and(|last| last.at == 1.0));
        let points = bitrate(&playing);
        assert_eq!(between(&points, 0.0, 0.95), between(&whole, 0.0, 0.95), "{name}");
        assert!(was_played(&playing, 0.1) && !was_played(&playing, 1.2));

        // Nothing is played while the position is held.
        for place in [0.78, 0.62, 0.86] {
            playing.player.set_held(true);
            playing.player.drag(playing.player.duration().unwrap() * place);
            playing.wait(0.2);
            playing.player.set_held(false);
            playing.wait(0.2);
        }
        let position = playing.position();
        assert!(between(&bitrate(&playing), 3.6, position - 0.03).is_empty(), "{name}: {position}");

        // From before the first gap over it.
        playing.player.seek(1.0);
        playing.player.set_playing(true);
        playing.wait(2.8);
        playing.player.set_playing(false);
        assert!((1..37).all(|ago| was_played(&playing, ago as f64 / 10.0)), "{name}");
        assert_eq!(between(&bitrate(&playing), 0.0, 3.6), between(&whole, 0.0, 3.6), "{name}");
    }
}

// Given: a video that is stepped forward and back, one with times that are not round, and one that is repeated.
// Expected: steps forward go on with the points, steps back only move the place that they are seen from; a file that
// starts over has none before its beginning.
#[test]
fn i__steps_and_repeats_leave_right_points() {
    let step = |playing: &mut Playing, direction: Step| {
        playing.player.step(direction, playing.player.picture().as_ref());
        playing.settle();
    };
    let mut playing = Playing::new(NUMBERED);
    playing.wait(1.01);
    playing.player.set_playing(false);
    let played = bitrate(&playing);
    (0..2).for_each(|_| step(&mut playing, Step::Forward));
    let stepped = bitrate(&playing);
    assert_near(stepped.last().unwrap().at, playing.position(), 1e-6);
    assert_eq!(stepped.len(), 28);
    (0..10).for_each(|_| step(&mut playing, Step::Backward));
    let back = bitrate(&playing);
    assert_eq!(back.last().unwrap().at, playing.position());
    assert_eq!(between(&back, 0.0, 0.6), between(&played, 0.0, 0.6));
    // Between a picture that was only looked at and those before it.
    playing.player.seek(3.03);
    playing.wait(0.1);
    assert!(!was_played(&playing, 0.01));
    (0..2).for_each(|_| step(&mut playing, Step::Backward));
    playing.player.set_playing(true);
    playing.wait(0.3);
    assert!((1..25).all(|ago| was_played(&playing, f64::from(ago) / 100.0)));

    let mut film = Playing::new("described/film_with_all_streams.mkv");
    film.wait(0.8);
    (0..3).for_each(|_| step(&mut film, Step::Backward));
    assert_eq!(bitrate(&film).last().unwrap().at, film.position());

    let mut playing = Playing::with(open(NUMBERED), Settings { repeats: true, ..USUAL });
    playing.wait(5.0);
    let (position, points) = (playing.position(), bitrate(&playing));
    assert!(position < 1.1 && points[0].at == 0.0);
    assert_near(points.last().unwrap().at, position, 1e-6);
    assert!(was_played(&playing, position - 0.1) && !was_played(&playing, position + 0.2));
}

// Given: a sound of 90 seconds, 70 of which were played.
// Expected: the points of the last 60.
#[test]
fn i__points_reach_60_seconds_back() {
    let mut playing = Playing::with(open(LONG_AUDIO), Settings { speed: 2.5, ..USUAL });
    playing.wait(28.0);
    let points = bitrate(&playing);
    let (first, last) = (points[0], points.last().unwrap());
    assert_near(last.at, 70.0, 0.1);
    assert_near(last.at - first.at, 60.0, 0.03);
    assert_near(points.len() as f64, 3002.0, 2.0);
}
