//! stdd/specification/media__subtitles.md

use crate::support::*;
use pdplay_engine::{
    file::Held,
    playback::Player,
    subtitles::{Entry, Look, Subtitles},
};
use std::{fs, sync::Arc, thread, time::Duration};

/// `1-2.5 text/second line`, with `*bold*`, `/italic/` as `~italic~` and `_underlined_`.
fn written(entry: &Entry) -> String {
    let piece = |(text, look): &(String, Look)| {
        let marks = [(look.is_bold, "*"), (look.is_italic, "~"), (look.is_underlined, "_")];
        let marks: String = marks.iter().filter(|(is_on, _)| *is_on).map(|(_, mark)| *mark).collect();
        format!("{marks}{text}{}", marks.chars().rev().collect::<String>())
    };
    let lines: Vec<String> = entry.lines.iter().map(|line| line.iter().map(piece).collect()).collect();
    format!("{}-{} {}", entry.start, entry.end, lines.join("/"))
}

fn all_of(subtitles: &Subtitles) -> Vec<String> {
    subtitles.all().iter().map(|entry| written(entry)).collect()
}

fn read(bytes: impl AsRef<[u8]>) -> Result<Vec<String>, String> {
    let folder = Folder::new();
    let read = Subtitles::read(&folder.write("any name", bytes));
    read.map(|subtitles| all_of(&subtitles)).map_err(|error| error.returned)
}

/// The track of a file from tests/media, read to its end.
fn track(player: &Player) -> Arc<Subtitles> {
    let subtitles = player.subtitles().unwrap().clone();
    for _ in 0..2000 {
        if subtitles.missing(0.0).is_none() {
            return subtitles;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("it is not read");
}

// Given: a tidy SRT, and ones with other line ends, missing numbers and empty lines, points, few digits, spaces, a
// place behind the time, empty entries, ones that end before they begin, and entries out of order.
// Expected: the same entries in the order of time. Text that is a number stays, only the last one before a time goes.
#[test]
fn i__entries_of_srt_are_read() {
    let tidy = "1\n00:00:01,000 --> 00:00:02,500\none\ntwo\n\n2\n01:02:03,004 --> 01:02:04,000\nthree\n";
    let expected = ["1-2.5 one/two", "3723.004-3724 three"].map(str::to_owned).to_vec();
    for text in [
        tidy.to_owned(),
        tidy.replace('\n', "\r\n"),
        tidy.replace('\n', "\r"),
        tidy.trim_end().to_owned(),
        tidy.replace("\n\n", "\n"),
        tidy.replace("\n\n", "\n\n\n \n"),
        tidy.replace("1\n00", "00").replace("2\n01", "01"),
        tidy.replace(',', "."),
        tidy.replace(" --> ", "-->").replace("00:00:01,000", "0:0:1,0").replace("01:02:04,000", " 1:2:4 "),
        tidy.replace(",500", ",500  X1:40 X2:600 Y1:20 Y2:50"),
        format!("\u{feff}{tidy}"),
        format!("; some words before\n\n{tidy}"),
        format!("{tidy}\n3\n00:00:05,000 --> 00:00:06,000\n\n4\n00:00:08,000 --> 00:00:07,000\nbackwards\n"),
        "7\n01:02:03,004 --> 01:02:04,000\nthree\n\n8\n00:00:01,000 --> 00:00:02,500\n one \n\n\ttwo\n".to_owned(),
    ] {
        assert_eq!(read(&text), Ok(expected.clone()), "{text}");
    }
    let numbers = "1\n00:00:01,000 --> 00:00:02,000\n1984\n\n2\n00:00:03,000 --> 00:00:04,000\n42\n";
    assert_eq!(read(numbers).unwrap(), ["1-2 1984", "3-4 42"]);
}

// Given: tags of both cases, over several lines, inside each other, left open; tags without a use; what only looks
// like one.
// Expected: the text has the look of its tags up to the end of the entry, the useless ones are gone, the rest is text.
#[test]
fn i__tags_give_text_its_look() {
    for (text, expected) in [
        ("a <i>b</i> c", "a ~b~ c"),
        ("<B>a</B><u>b</u>", "*a*_b_"),
        ("<i>a\nb</i>\nc", "~a~/~b~/c"),
        ("<b><i>a</i> b</b> c", "*~a~** b* c"),
        ("<i>a", "~a~"),
        ("<font color=\"#ff0000\" size=3>a</font> <s>b</s>", "a b"),
        ("{\\an8}{\\i1}a", "a"),
        ("a <3 b > c {d} <music> <", "a <3 b > c {d} <music> <"),
        ("<i></i>\na", "a"),
        ("\u{1}a\tb\u{7f}", "a b"),
    ] {
        let read = read(format!("1\n00:00:01,000 --> 00:00:02,000\n{text}\n\n2\n00:00:03,000 --> 00:00:04,000\nz\n"));
        assert_eq!(read.unwrap(), [format!("1-2 {expected}"), "3-4 z".to_owned()], "{text}");
    }
}

// Given: the same text in each encoding, with and without a mark where that may be.
// Expected: the same entry.
#[test]
fn i__srt_is_read_in_each_encoding() {
    let text = "1\n00:00:01,000 --> 00:00:02,000\nСъешь ещё — «булок»\n";
    let wide = |bytes: fn(u16) -> [u8; 2]| {
        ['\u{feff}'].into_iter().chain(text.chars()).map(|sign| sign as u16).flat_map(bytes).collect::<Vec<u8>>()
    };
    let old = text.chars().map(|sign| match sign {
        'А'..='я' => (sign as u32 - 'А' as u32 + 0xc0) as u8,
        'ё' => 0xb8,
        '—' => 0x97,
        '«' => 0xab,
        '»' => 0xbb,
        _ => sign as u8,
    });
    let bytes = [text.into(), format!("\u{feff}{text}").into(), wide(u16::to_le_bytes), wide(u16::to_be_bytes)];
    for bytes in bytes.into_iter().chain([old.collect::<Vec<u8>>()]) {
        assert_eq!(read(&bytes).unwrap(), ["1-2 Съешь ещё — «булок»"], "{bytes:?}");
    }
}

// Given: no file, a folder, an empty file, a text, a video, and a file of more than 16777216 bytes.
// Expected: none of them is taken, and each tells why.
#[test]
fn i__what_is_no_srt_is_refused() {
    let folder = Folder::with(&["folder/"]);
    let large = folder.path("large");
    fs::File::create(&large).unwrap().set_len((16 << 20) + 1).unwrap();
    let no_entry = "It is not an SRT, no entry with a time is in it";
    let texts = ["", "words\n", "1\n00:00:01 -> 00:00:02\na\n", "1\n00:01 --> 00:02\na\n", "1\n--> 00:00:02,000\na\n"];
    texts.iter().for_each(|text| assert_eq!(read(text), Err(no_entry.to_owned()), "{text}"));
    for (path, reason) in [
        (folder.path("none"), "No such file"),
        (folder.path("folder"), "It is not a regular file"),
        (media("video_with_sound.mp4"), no_entry),
        (large, "It is larger than 16777216 bytes"),
    ] {
        let error = Subtitles::read(&path).err().unwrap();
        assert!(error.returned.contains(reason), "{path:?}: {error}");
    }
}

// Given: files with several tracks: ASS first, then SRT, one of them marked as the default one or none; one with
// nothing but ASS, one without subtitles, an image.
// Expected: the marked one, else the first SRT, with all of its entries. The others have none.
#[test]
fn i__track_is_default_one_or_first() {
    for name in ["default_is_second.mkv", "no_default.mkv"] {
        let playing = Playing::with(open(&format!("subtitles/{name}")), USUAL);
        let subtitles = track(&playing.player);
        let expected: Vec<String> =
            (0..60).map(|index| 2 * index).map(|start| format!("{start}-{start}.5 chosen {start}")).collect();
        assert_eq!(all_of(&subtitles), expected, "{name}");
    }
    for name in ["subtitles/only_ass.mkv", "video_with_sound.mp4", "image.png"] {
        assert!(!Playing::with(open(name), USUAL).player.has_subtitles(), "{name}");
    }
}

// Given: a text in an MP4 with italic, bold and underlined parts and letters that take several bytes.
// Expected: the same entries as in the SRT it was made of.
#[test]
fn i__text_of_mp4_has_its_look() {
    let playing = Playing::with(open("subtitles/styled.mp4"), USUAL);
    let expected = ["1-2 plain ~slanted~/*heavy* _lined_ ёж", "3-4 second", "118.5-119.5 last"];
    assert_eq!(all_of(&track(&playing.player)), expected);
}

// Given: spans of time that are read, in every order, and the positions around them; a track that is asked for while
// the position is at the end.
// Expected: what is missing is the first moment after the position that is not read, and once there is none, the first
// one of all. Each entry is there once, also when it is read twice. An entry may be on its way only where nothing is
// read yet.
#[test]
fn i__track_is_read_from_position_on() {
    let entry = |start: f64| Entry { start, end: start + 1.0, lines: vec![vec![("a".to_owned(), Look::default())]] };
    let subtitles = Subtitles::default();
    assert_eq!((subtitles.missing(0.0), subtitles.missing(50.0)), (Some(0.0), Some(50.0)));
    subtitles.add(vec![entry(52.0), entry(50.0)], (50.0, 60.0));
    assert_eq!([0.0, 49.0, 50.0, 59.0, 60.0].map(|at| subtitles.missing(at).unwrap()), [0.0, 49.0, 60.0, 60.0, 60.0]);
    assert_eq!([49.0, 50.0, 60.0].map(|at| subtitles.is_coming(at)), [true, false, true]);
    subtitles.add(vec![entry(52.0), entry(62.0)], (60.0, f64::INFINITY));
    assert_eq!([0.0, 20.0, 50.0, 70.0].map(|at| subtitles.missing(at).unwrap()), [0.0, 20.0, 0.0, 0.0]);
    subtitles.add(vec![entry(1.0)], (0.0, 10.0));
    assert_eq!(subtitles.missing(70.0), Some(10.0));
    subtitles.add(vec![entry(50.0)], (10.0, 50.0));
    assert_eq!(([0.0, 30.0, 70.0].map(|at| subtitles.missing(at)), subtitles.count()), ([None; 3], 4));
    assert!((0..4).all(|index| subtitles.all()[index].start == [1.0, 50.0, 52.0, 62.0][index]));
    let shown = |at| subtitles.at(at).len();
    assert_eq!([0.9, 1.0, 1.999, 2.0, 52.5].map(shown), [0, 1, 1, 0, 1]);

    let playing = Playing::with(open("subtitles/default_is_second.mkv"), USUAL);
    playing.player.subtitles().unwrap().at(119.0);
    assert_eq!(track(&playing.player).count(), 60);
}

// Given: a file with a track that breaks off in the middle.
// Expected: the entries up to there, and nothing more is waited for.
#[test]
fn i__damaged_file_has_entries_up_to_damage() {
    let folder = Folder::new();
    let whole = fs::read(media("subtitles/default_is_second.mkv")).unwrap();
    let path = folder.write("half.mkv", &whole[..whole.len() / 2]);
    assert!(Held::new(&path).is_ok());
    let playing = Playing::with(open_path(&path).unwrap(), USUAL);
    let count = track(&playing.player).count();
    assert!((20..40).contains(&count), "{count}");
}
