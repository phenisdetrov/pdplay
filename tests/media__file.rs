use crate::support::*;
use image::{ImageFormat, Rgb, RgbImage};
use pdplay_engine::{
    file::{self, Held, Stop},
    picture::Picture,
    playback::Player,
    sound::SoundFormat,
    track::Timed,
};
use std::{fs, io::Cursor, os::unix::net::UnixListener, path::Path, process::Command, sync::Arc, time::Instant};

const VIDEO: &str = "video_with_sound.mp4";
const AUDIO: &str = "audio.flac";
const NUMBERED: &str = "numbered_frames.mp4";
const NUMBERED_TS: &str = "numbered/numbered_frames.ts";

fn read(name: &str) -> Vec<u8> {
    fs::read(media(name)).unwrap()
}

#[track_caller]
fn failure(path: &Path) -> String {
    match open_path(path) {
        Ok(_) => panic!("{path:?} opens"),
        Err(error) => error.to_string(),
    }
}

/// The same, but it may open and fail only when its picture is wanted.
fn failure_when_shown(path: &Path) -> String {
    let Ok(opened) = open_path(path) else { return failure(path) };
    let playing = Playing::with(opened, USUAL);
    playing.wait_until(|player| player.failure().is_some());
    playing.player.failure().unwrap().to_string()
}

/// What a file is and what it shows and sounds like: its duration, its streams, its first pictures and sounds.
fn contents(path: &Path) -> String {
    let opened = open_path(path).unwrap();
    let pictures = opened.pictures.map(|mut track| {
        let some = std::iter::from_fn(|| next(&mut *track)).take(5);
        some.map(|picture| (picture.time, [0.2, 0.5, 0.8].map(|x| color(&picture, (x, 0.5))))).collect::<Vec<_>>()
    });
    let sound = opened.sound.and_then(|mut track| next(&mut *track)).map(|sound| sound.samples);
    format!("{:?} {:?} {} {pictures:?} {sound:?}", opened.duration, opened.sound_format, opened.is_still)
}

// Given: a video, a sound, an image, animated images and drawings under names and extensions of something else.
// Expected: each is what its content says, and the player says that it can open it.
#[test]
fn i__content_says_what_file_is() {
    let folder = Folder::new();
    for (file, name) in [
        (VIDEO, "video.png"),
        (VIDEO, "video"),
        (AUDIO, "audio.gif"),
        (AUDIO, "audio.txt"),
        ("image.png", "image.mp4"),
        ("animation.gif", "animation.flac"),
        ("animation.webp", "animation.jpg"),
        ("animation.png", "animation.srt"),
        ("formats/svg.svg", "drawing.txt"),
        ("formats/svgz.svgz", "drawing.png"),
        ("formats/heic.heic", "photo.jpg"),
    ] {
        let renamed = folder.write(name, read(file));
        assert_eq!(contents(&renamed), contents(&media(file)), "{name}");
        assert!(file::can_open(&renamed), "{name}");
    }
    let text = folder.write("text.mp4", "Not a video, whatever its name is.\n".repeat(100));
    assert!(!file::can_open(&text) && open_path(&text).is_err());
}

// Given: files named `12:30.mp4`, `file:a.mp4` and `%03d.png` in the current directory, given by these names alone.
// Expected: they open.
#[test]
fn i__name_has_no_meaning() {
    const NAMES: [&str; 4] = ["12:30.mp4", "file:a.mp4", "%03d.png", "a*[b]?.mp4"];
    // The current directory belongs to the whole program.
    if let Ok(folder) = std::env::var("PDPLAY_TEST_NAMES") {
        std::env::set_current_dir(folder).unwrap();
        NAMES.iter().for_each(|name| drop(contents(Path::new(name))));
        return;
    }
    let folder = Folder::new();
    for name in NAMES {
        folder.write(name, read(if name.ends_with("png") { "image.png" } else { VIDEO }));
    }
    run_alone("i__name_has_no_meaning", "PDPLAY_TEST_NAMES", folder.path("").to_str().unwrap(), &[]).unwrap();
}

// Given: playlists of two kinds that name a file which does open by itself, next to them and by its path.
// Expected: they fail.
#[test]
fn i__playlist_opens_no_other_file() {
    let folder = Folder::new();
    let video = folder.write("video.mp4", read(VIDEO)).display().to_string();
    for name in ["video.mp4", &video] {
        let concat = format!("ffconcat version 1.0\nfile {name}\n");
        let hls = format!("#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\n{name}\n#EXT-X-ENDLIST\n");
        for text in [concat, hls] {
            let path = folder.write("list", text);
            assert!(open_path(&path).is_err() && !file::can_open(&path));
        }
    }
}

// Given: a named pipe that nobody writes to, a socket, a folder and a device that never ends.
// Expected: each fails at once.
#[test]
fn i__only_regular_files_open() {
    let ends = ends_within(10, || {
        let folder = Folder::new();
        assert!(Command::new("mkfifo").arg(folder.path("pipe")).status().unwrap().success());
        let _socket = UnixListener::bind(folder.path("socket")).unwrap();
        for path in [folder.path("pipe"), folder.path("socket"), folder.path(""), "/dev/zero".into()] {
            assert!(failure(&path).contains("It is not a regular file"), "{path:?}");
        }
    });
    assert!(ends);
}

// Given: a video cut off after its beginning, a missing file and a damaged image.
// Expected: the failure starts with the function that failed and has everything it returned.
#[test]
fn i__failure_names_function_and_what_it_returned() {
    let folder = Folder::new();
    let video = failure(&media("video_without_index.mp4"));
    assert!(video.starts_with("avformat_open_input:"), "{video}");
    for part in ["Invalid data found when processing input", "[mov,mp4,m4a,3gp,3g2,mj2]", "moov atom not found"] {
        assert!(video.contains(part), "{video}");
    }
    assert_eq!(failure(&folder.path("missing.mp4")), "File::open:\nNo such file or directory (os error 2)");
    let image = failure(&folder.write("damaged.png", changed("image.png", &[(12, b"HEAD")])));
    assert!(image.starts_with("ImageReader::into_decoder:\nFormat error decoding Png:"), "{image}");
}

// Given: a video of which no picture can be decoded.
// Expected: it fails while it plays, after nothing.
#[test]
fn i__video_without_pictures_fails() {
    let mut bytes = read("video_without_sound.mp4");
    let data = bytes.windows(4).position(|name| name == b"mdat").unwrap() + 4;
    let size = u32::from_be_bytes(bytes[data - 8..data - 4].try_into().unwrap()) as usize;
    bytes[data..data - 8 + size].fill(0xff);
    let folder = Folder::new();
    let playing = Playing::with(open_path(&folder.write("a.mp4", bytes)).unwrap(), USUAL);
    playing.wait_until(|player| player.failure().is_some());
}

// Given: an animated WebP whose header says 65536x16385, two damaged numbers, on which its decoder crashes.
// Expected: it fails, and nothing is written about it.
#[test]
fn i__crash_of_decoder_is_a_failure() {
    let error = failure_when_shown(&media("damaged/animation_with_wrong_canvas.webp"));
    assert!(error.contains("crash") || error.contains("4 GB"), "{error}");
}

// Given: files of 35 bytes to 150 KB that ask for gigabytes: a GIF of 65535x65535 and one with a frame of that size, a
// WebP with a large canvas, a PNG of 40000x40000, one of 30000x30000 inside an SVG, a JPEG XL of 20000x20000; for each a program
// of its own that may take 3 GB.
// Expected: the file fails, but not because the memory was refused; the SVG is shown without its picture.
#[test]
fn i__small_file_takes_no_gigabytes() {
    if let Ok(name) = std::env::var("PDPLAY_TEST_LARGE") {
        let path = media(&format!("damaged/{name}"));
        if name.ends_with(".svg") {
            let picture = next(&mut *open_path(&path).unwrap().pictures.unwrap()).unwrap();
            assert_eq!(color(&picture, (0.1, 0.5)), GREEN);
        } else {
            let error = failure_when_shown(&path);
            // Without the limit an image asks for the memory, and a refusal is a crash of its decoder.
            assert!(!error.contains("crash"), "{error}");
        }
        return println!("it goes on");
    }
    std::thread::scope(|scope| {
        for name in [
            "gif_of_65535x65535.gif",
            "gif_with_large_frame.gif",
            "webp_of_large_canvas.webp",
            "png_of_40000x40000.png",
            "jxl_of_20000x20000.jxl",
            "svg_with_large_picture.svg",
        ] {
            scope.spawn(move || {
                let limit = ["prlimit", "--as=3000000000"];
                let written = run_alone("i__small_file_takes_no_gigabytes", "PDPLAY_TEST_LARGE", name, &limit);
                assert!(written.as_ref().is_ok_and(|written| written.contains("it goes on")), "{name}: {written:?}");
            });
        }
    });
}

/// A small file from tests/media with these bytes put over its own, each at its place.
fn changed(name: &str, changes: &[(usize, &[u8])]) -> Vec<u8> {
    let mut file = read(name);
    for (at, bytes) in changes {
        file[*at..at + bytes.len()].copy_from_slice(bytes);
    }
    file
}

fn green_qoi(width: u32, height: u32) -> Vec<u8> {
    let mut file = [b"qoif", &width.to_be_bytes()[..], &height.to_be_bytes(), &[3, 0, 0xfe, 0, 255, 0]].concat();
    // Each says that 62 more pixels are the same.
    file.extend(std::iter::repeat_n(0xfd, ((width * height - 1) / 62) as usize));
    file.push(0xc0 | ((width * height - 1) % 62).saturating_sub(1) as u8);
    file.extend([0, 0, 0, 0, 0, 0, 0, 1]);
    file
}

/// CRC-32, with which a PNG ends each of its parts.
fn png_check(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |check, byte| {
        (0..8).fold(check ^ u32::from(*byte), |check, _| (check >> 1) ^ (0xedb88320 & (check & 1).wrapping_neg()))
    })
}

// Given: images of 32769x32768 pixels in five formats, most without the pixels; animations, a JPEG XL and a picture
// inside an SVG of 16385x16384; an image of 16400x16400, which takes 1.1 GB.
// Expected: the first fail and name the size, only the SVG is shown without its picture; the last is shown.
#[test]
fn i__image_of_more_than_4_gb_fails() {
    let folder = Folder::new();
    let png = |file: &str, (wide, high): (u32, u32)| {
        let size = [wide.to_be_bytes(), high.to_be_bytes()].concat();
        let check = png_check(&[b"IHDR", &size[..], &read(file)[24..29]].concat()).to_be_bytes();
        changed(file, &[(16, &size), (29, &check)])
    };
    let (still, moving) = ((32769u32, 32768u32), (16385u32, 16384u32));
    let sides = [(still.1 as u16).to_be_bytes(), (still.0 as u16).to_be_bytes()].concat();
    let jpeg = read("formats/jpeg.jpg").windows(2).position(|bytes| bytes == b"\xff\xc0").unwrap() + 5;
    let [webp_wide, webp_high] = [moving.0, moving.1].map(|side| (side - 1).to_le_bytes());
    let (wide, high) = (moving.0.to_le_bytes(), moving.1.to_le_bytes());
    let (still_wide, still_high) = (still.0.to_le_bytes(), still.1.to_le_bytes());
    for (what, size, file) in [
        ("PNG", still, png("formats/png.png", still)),
        ("JPEG", still, changed("formats/jpeg.jpg", &[(jpeg, &sides)])),
        ("BMP", still, changed("formats/bmp.bmp", &[(18, &still_wide), (22, &still_high)])),
        ("PNM", still, format!("P6\n{} {}\n255\n", still.0, still.1).into_bytes()),
        ("TIFF", still, {
            let mut file = tiff((4, 4), 1, |_, _| [0; 3]);
            [(18, still_wide), (30, still_high), (114, still_high), (126, (still.0 * still.1 * 3).to_le_bytes())]
                .iter()
                .for_each(|(at, side)| file[*at..at + 4].copy_from_slice(side));
            file
        }),
        ("GIF", moving, changed("formats/gif.gif", &[(6, &wide[..2]), (8, &high[..2])])),
        ("WebP", moving, changed("animation.webp", &[(24, &webp_wide[..3]), (27, &webp_high[..3])])),
        ("JPEG XL", (20000, 20000), read("damaged/jxl_of_20000x20000.jxl")),
    ] {
        let error = failure(&folder.write("image", file));
        let expected = format!("The picture is {}x{}, which takes more than 4 GB", size.0, size.1);
        assert!(error.contains(&expected), "{what}: {error}");
    }
    let picture = next(&mut *open("damaged/svg_with_large_picture.svg").pictures.unwrap()).unwrap();
    assert_eq!(color(&picture, (0.1, 0.5)), GREEN);
    let opened = open_path(&folder.write("image", green_qoi(16400, 16400))).unwrap();
    assert_eq!(color(&next(&mut *opened.pictures.unwrap()).unwrap(), (0.5, 0.5)), GREEN);
}

/// A green picture of 1000x1000 with this filter over it and this around it.
fn drawing(filter: &str, before: &str, after: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1000"><filter id="f">{filter}</filter>
        {before}<rect width="1000" height="1000" fill="#0f0" filter="url(#f)"/>{after}</svg>"##
    )
}

// Given: SVG files whose filters would be drawn for minutes up to years: noise of a billion octaves, a shape grown by
// half of the picture, a matrix of 100x100, the growth in a group that is scaled, the noise in a mask and in an SVG
// inside the SVG; files with the same filters as drawings have them.
// Expected: the first fail at once, the others are drawn.
#[test]
fn i__svg_with_endless_filter_fails() {
    let noise = |octaves: u32| format!(r#"<feTurbulence numOctaves="{octaves}" baseFrequency="0.1"/>"#);
    let growth = |radius: u32| format!(r#"<feMorphology operator="dilate" radius="{radius}"/>"#);
    // The mean of all values, which leaves a plain picture as it is.
    let mean = |side: usize| {
        let numbers = "1 ".repeat(side * side);
        format!(r#"<feConvolveMatrix edgeMode="duplicate" order="{side}" kernelMatrix="{numbers}"/>"#)
    };
    let folder = Folder::new();
    let endless = noise(1_000_000_000);
    let inside: String = drawing(&endless, "", "").bytes().map(|byte| format!("%{byte:02x}")).collect();
    let image = format!(r#"<image width="1000" height="1000" href="data:image/svg+xml,{inside}"/>"#);
    let mask = (r#"<mask id="m">"#, r#"</mask><rect width="1000" height="1000" mask="url(#m)"/>"#);
    for (what, text) in [
        ("noise", drawing(&endless, "", "")),
        ("growth", drawing(&growth(500), "", "")),
        ("matrix", drawing(&mean(100), "", "")),
        ("mask", drawing(&endless, mask.0, mask.1)),
        ("scaled", drawing(&growth(50), r#"<g transform="scale(10)">"#, "</g>")),
        ("image", drawing("", "", &image)),
    ] {
        let start = Instant::now();
        let error = failure(&folder.write("a.svg", text));
        assert!(error.contains("Its filters would be drawn for"), "{what}: {error}");
        assert!(start.elapsed().as_secs() < 5, "{what}");
    }
    for (what, text) in [
        ("noise", drawing(&format!("{}<feFlood flood-color=\"#0f0\"/>", noise(3)), "", "")),
        ("growth", drawing(&growth(2), "", "")),
        ("matrix", drawing(&mean(3), "", "")),
    ] {
        let mut pictures = open_path(&folder.write("a.svg", text)).unwrap().pictures.unwrap();
        assert_eq!(color(&next(&mut *pictures).unwrap(), (0.5, 0.5)), GREEN, "{what}");
    }
}

// Given: a video of 100 numbered pictures with a tone from 2 s on, in six containers, and sound in FLAC; in the middle
// of each a part is overwritten with zeros or noise, and in an MPEG-TS 300 KB of zeros are put between, as a bad
// reception leaves.
// Expected: each plays to its end: its pictures before the damage and some of its last ten are shown, its last sound is
// heard.
#[test]
fn i__damaged_part_is_skipped() {
    const FILES: [&str; 8] = [
        NUMBERED,
        "numbered_frames_without_duration.mkv",
        "numbered/numbered_frames.mkv",
        NUMBERED_TS,
        "numbered/numbered_frames.avi",
        "numbered/numbered_frames.flv",
        "numbered/numbered_frames.mpg",
        AUDIO,
    ];
    let folder = Folder::new();
    let mut random = Random(1);
    for (name, has_noise) in FILES.into_iter().zip([true, false].into_iter().cycle()) {
        let file = read(name);
        let mut damaged = vec![file.clone()];
        let middle = file.len() * 45 / 100..file.len() / 2;
        damaged[0][middle].fill_with(|| if has_noise { random.below(256) as u8 } else { 0 });
        if name == NUMBERED_TS {
            let middle = file.len() / 188 / 2 * 188;
            damaged.push([&file[..middle], &vec![0; 300_000], &file[middle..]].concat());
        }
        for file in damaged {
            let mut playing = Playing::with(open_path(&folder.write("damaged", file)).unwrap(), USUAL);
            let (mut seen, mut last) = (Vec::new(), 0.0);
            while playing.player.is_playing() && seen.len() < 500 {
                seen.extend(playing.player.picture().map(|picture| carried(&picture)));
                let loudness = playing.loudness(0.04);
                last = if loudness > 0.05 { playing.position() } else { last };
            }
            let what = format!("{name}: {seen:?}, sound to {last}, {:?}", playing.player.failure());
            assert!(playing.player.failure().is_none() && last > 3.6, "{what}");
            if name != AUDIO {
                // After the damage pictures come again with the next keyframe.
                assert!((0..30).all(|number| seen.contains(&number)), "{what}");
                assert!((90..100).any(|number| seen.contains(&number)), "{what}");
            }
        }
    }
}

// Given: WAV files whose headers say from 1 to 2 billion samples a second; one damaged byte is enough for the wrong
// ones.
// Expected: those that real files have play to their end; the others play or fail, but do not stop anything.
#[test]
fn i__sound_of_any_rate_ends() {
    // A tone of 50 Hz at half of the full loudness.
    let wav = |rate: u32, count: u32| {
        let sample =
            |number: u32| ((f64::from(number) / f64::from(rate) * 50.0 * std::f64::consts::TAU).sin() * 16000.0) as i16;
        let samples: Vec<u8> = (0..count).flat_map(|number| sample(number).to_le_bytes()).collect();
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        file.extend([rate, rate.wrapping_mul(2), 0x0010_0002].into_iter().flat_map(u32::to_le_bytes));
        file.extend(b"data");
        file.extend((samples.len() as u32).to_le_bytes());
        file.extend(samples);
        file
    };
    for rate in [0, 1, 10, 49, 50, 999, 2_000_000_000] {
        let ends = ends_within(10, move || {
            let folder = Folder::new();
            let opened = open_path(&folder.write("sound.wav", wav(rate, 20_000)));
            assert!(opened.is_err(), "{rate}");
        });
        assert!(ends, "it does not end at {rate}");
    }
    let folder = Folder::new();
    for rate in [1000, 4000, 8000, 11025, 48000, 192_000, 384_000, 768_000, 2_822_400] {
        let opened = open_path(&folder.write("sound.wav", wav(rate, rate))).unwrap();
        assert_eq!(opened.sound_format, Some(SoundFormat { rate, channels: 1 }));
        // A real sound card asks for sound at a rate of its own.
        for output in [None, Some(SoundFormat { rate: 48000, channels: 2 })] {
            let opened = open_path(&folder.path("sound.wav")).unwrap();
            let mut playing = Playing::on(Output::new(true, output), opened, USUAL);
            let loudness = playing.loudness(0.5);
            assert!((0.45..0.52).contains(&loudness), "{loudness} at {rate}");
            assert_near(playing.position(), 0.5, 0.03);
            playing.wait(0.7);
            assert!(playing.player.has_ended(), "{rate}");
        }
    }
}

// Given: videos and sound of 3 s whose times start at 5 s, as pieces cut out of longer ones, in six formats; a video of
// 3 s with subtitles up to 9 s; a video whose duration the file does not tell.
// Expected: each lasts 3 s and plays from 0 to its end without a jump; a seek to its middle leads there. The last has
// none.
#[test]
fn i__duration_is_that_of_what_plays() {
    for name in ["late.mkv", "late.wmv", "late.mpg", "late.mp4", "late.opus", "late.wma", "subtitles.mkv"] {
        let mut playing = Playing::new(&format!("late/{name}"));
        assert_near(playing.player.duration().unwrap(), 3.0, 0.1);
        for step in 0..29 {
            assert_near(playing.position(), f64::from(step) * 0.1, 0.03);
            if playing.player.has_pictures() {
                assert_near(playing.shown(), playing.position(), 0.09);
            }
            playing.wait(0.1);
        }
        playing.wait(0.3);
        assert!(playing.player.has_ended(), "{name}");
        playing.player.seek(1.5);
        playing.settle();
        assert_near(playing.position(), 1.5, 1e-6);
        if playing.player.has_pictures() {
            assert_near(playing.shown(), 1.45, 0.051);
        }
    }
    assert_eq!(open("video_without_duration.mkv").duration, None);
    assert_eq!(open("video_without_timestamps.h264").duration, None);
}

// Given: a video with sound, without it, a sound; animated images; an image, a video and an animated image of one
// picture.
// Expected: only the last three are stills, in which nothing plays.
#[test]
fn i__one_picture_without_sound_is_a_still() {
    let is_still = |name: &str| open(name).is_still;
    for name in [VIDEO, "video_without_sound.mp4", AUDIO, "animation.gif", "animation.webp", "animation.png"] {
        assert!(!is_still(name), "{name}");
    }
    for name in ["image.png", "video_of_one_frame.mp4", "image_of_one_frame.gif", "formats/svg.svg"] {
        assert!(is_still(name), "{name}");
    }
}

// Given: animations of a red, a green and a blue picture in GIF, APNG and WebP that give no durations; a GIF and a JPEG
// XL that give one only to the green one, 0.2 s.
// Expected: a picture without a duration is shown for 0.1 s, one with a duration as long as it says.
#[test]
fn i__picture_without_duration_is_shown_for_100_ms() {
    const NONE: &[([u8; 3], f64)] = &[(RED, 0.1), (GREEN, 0.1), (BLUE, 0.1)];
    for (name, expected) in [
        ("none.gif", NONE),
        ("none.png", NONE),
        ("none.webp", NONE),
        ("one.gif", &[(RED, 0.1), (GREEN, 0.2), (BLUE, 0.1)]),
        // A picture of 0 s is a layer of the next one there, but the last one is a picture.
        ("one.jxl", &[(GREEN, 0.2), (BLUE, 0.1)]),
    ] {
        let opened = open(&format!("undelayed/{name}"));
        assert_near(opened.duration.unwrap(), expected.iter().map(|(_, length)| length).sum(), 1e-9);
        let pictures = all(&mut *opened.pictures.unwrap());
        assert_eq!(pictures.len(), expected.len(), "{name}");
        let mut time = 0.0;
        for (picture, (expected, length)) in pictures.iter().zip(expected) {
            assert_color(color(picture, (0.5, 0.5)), *expected);
            assert_near(picture.time(), time, 1e-6);
            time += length;
            assert_near(picture.end(), time, 1e-6);
        }
    }
}

// ---- time that starts over

/// The packets of an MPEG-TS, each with something before and after it.
fn packets(file: &[u8], before: &[u8], after: &[u8]) -> Vec<u8> {
    file.chunks(188).flat_map(|packet| [before, packet, after].concat()).collect()
}

/// An FLV with something that is not played between its tags, so that it takes so many bytes.
fn large_flash(file: &[u8], bytes: usize) -> Vec<u8> {
    // The header and the size before the first tag, then tags with the size of their data and their own size at the end.
    let (mut large, mut left) = (file[..13].to_vec(), &file[13..]);
    let size = |tag: &[u8]| 15 + tag[1..4].iter().fold(0, |size, byte| size << 8 | *byte as usize);
    let count =
        std::iter::successors(Some(left), |left| Some(&left[size(left)..]).filter(|left| !left.is_empty())).count();
    let length = bytes / count;
    while !left.is_empty() {
        let (tag, rest) = left.split_at(size(left));
        large.extend(tag);
        large.push(15);
        large.extend(&(length as u32).to_be_bytes()[1..]);
        large.extend(&tag[4..11]);
        large.resize(large.len() + length, 0);
        large.extend((length as u32 + 11).to_be_bytes());
        left = rest;
    }
    large
}

/// Changes the clock and all times of an MPEG-TS.
fn later(mut file: Vec<u8>, by: u64) -> Vec<u8> {
    for (number, packet) in file.chunks_mut(188).enumerate() {
        let has_field = packet[3] & 0x20 != 0;
        if has_field && packet[4] > 0 && packet[5] & 0x10 != 0 {
            let clock = packet[6..11].iter().fold(0, |clock, byte| clock << 8 | u64::from(*byte)) >> 7;
            let clock = ((clock + by) % (1 << 33)) << 7 | u64::from(packet[10] & 0x7f);
            packet[6..11].copy_from_slice(&clock.to_be_bytes()[3..]);
        }
        let header = 4 + if has_field { 1 + packet[4] as usize } else { 0 };
        if packet[1] & 0x40 != 0 && packet[header..].starts_with(&[0, 0, 1]) && number > 0 {
            for time in 0..(packet[header + 7] >> 6).saturating_sub(1) as usize {
                let field = &mut packet[header + 9 + time * 5..][..5];
                let [a, b, c, d, e] = [field[0], field[1], field[2], field[3], field[4]].map(u64::from);
                let old = (a >> 1 & 7) << 30 | b << 22 | c >> 1 << 15 | d << 7 | e >> 1;
                let new = (old + by) % (1 << 33);
                field[0] = field[0] & 0xf1 | ((new >> 30) << 1) as u8;
                field[1] = (new >> 22) as u8;
                field[2] = (new >> 14) as u8 | 1;
                field[3] = (new >> 7) as u8;
                field[4] = (new << 1) as u8 | 1;
            }
        }
    }
    file
}

/// The first packet with a clock from this one on.
fn with_clock(file: &[u8], from: usize) -> usize {
    let mut packets = file.chunks(188).enumerate().skip(from);
    packets.find(|(_, packet)| packet[3] & 0x20 != 0 && packet[4] > 0 && packet[5] & 0x10 != 0).unwrap().0
}

/// The file has so many parts of 100 numbered pictures with a tone in their second half.
fn has_parts(path: &Path, what: &str, count: usize) {
    let mut playing = Playing::with(open_path(path).unwrap(), USUAL);
    let length = playing.player.duration().unwrap();
    assert_near(length, count as f64 * 4.0, 0.1 * count as f64);
    // For each moment the number of the picture, and all times at which there is sound.
    let (mut shown, mut sound) = (Vec::new(), Vec::new());
    while playing.player.is_playing() {
        let before = playing.position();
        shown.push(carried(&playing.picture()));
        if playing.loudness(0.04) > 0.05 {
            sound.push(before);
        }
        if playing.position() < length - 0.1 {
            assert_near(playing.position() - before, 0.04, 0.005);
        }
        assert!(shown.len() < 1000, "{what} does not end: {shown:?}");
    }
    let whole = length / count as f64;
    for part in 0..count {
        let at = |time: f64| ((part as f64 * whole + time) / 0.04) as usize;
        let of_part = &shown[at(0.1)..at(3.9).min(shown.len())];
        let different: std::collections::BTreeSet<_> = of_part.iter().collect();
        assert!(different.len() >= 93 && of_part.is_sorted(), "{what}, part {part}: {shown:?}");
        let heard = |from: f64, to: f64| {
            let times = part as f64 * whole + from..part as f64 * whole + to;
            sound.iter().filter(|time| times.contains(time)).count()
        };
        assert!(heard(0.2, 1.8) == 0 && heard(2.2, 3.8) >= 39, "{what}, part {part}: {sound:?}");
    }
    let bitrate = |part: usize| {
        let times = part as f64 * whole + 1.0..part as f64 * whole + 3.5;
        let points = playing.player.bitrate().1.into_iter().filter(|point| times.contains(&point.at));
        points.map(|point| point.bytes_per_second).sum::<f64>()
    };
    let [first, last] = [0, count - 1].map(bitrate);
    assert!(what.contains("MB") || last > first * 0.8 && last < first * 1.2, "{what}: {first}, {last}");
    for part in [count - 1, 0, count - 1] {
        playing.player.seek(part as f64 * whole + 3.0);
        playing.player.set_playing(true);
        playing.wait(0.1);
        let number = carried(&playing.picture());
        assert!((74..80).contains(&number), "{what}, part {part}: {number}");
        assert!(playing.loudness(0.2) > 0.05, "{what}, part {part}");
    }
}

// Given: files joined from two or three recordings, each with times from its own start on: 100 numbered pictures with a
// tone from 2 s on in an MPEG-TS, one with packets of 192 bytes, one of 9 MB, one with parts of other sizes between,
// an MPEG-PS and FLVs of several sizes; Opus and Vorbis in an Ogg; an MPEG-TS whose clock comes to its end and one with a wrong time.
// Expected: all pictures and the sound of every part play one after the other, evenly from the start to the end; a seek
// leads into each part and back; the clock and the wrong time make no new part.
#[test]
fn i__time_that_starts_over_plays_as_one_file() {
    let folder = Folder::new();
    let numbers = read(NUMBERED_TS);
    let mut empty = [0xff; 188];
    empty[..4].copy_from_slice(&[0x47, 0x1f, 0xff, 0x10]);
    let of_size = |bytes: usize| packets(&numbers, &[], &empty.repeat(bytes / numbers.len() - 1));
    let large = of_size(4_500_000);
    let mut without_clock = numbers.clone();
    without_clock[with_clock(&numbers, 0) * 188 + 5] &= !0x10;
    let mut wrong_time = numbers.clone();
    wrong_time[with_clock(&numbers, 150) * 188 + 6..][..4].fill(0);
    let with_arrival = packets(&numbers, &[0; 4], &[]);
    let program = read("numbered/numbered_frames.mpg");
    let flash = read("numbered/numbered_frames.flv");
    let large_flash = large_flash(&flash, 4_500_000);
    let files = [
        ("MPEG-TS", numbers.repeat(2), 2),
        ("three parts", numbers.repeat(3), 3),
        ("192 bytes", with_arrival.repeat(2), 2),
        ("9 MB", large.repeat(2), 2),
        ("0.05 MB after 4.5 MB", [&large[..], &numbers].concat(), 2),
        ("4.5 MB after 0.05 MB", [&numbers[..], &large].concat(), 2),
        ("5.3, 1 and 5.3 MB", [of_size(5_300_000), of_size(1_050_000), of_size(5_300_000)].concat(), 3),
        ("a clock that comes late", [&numbers[..], &without_clock].concat(), 2),
        ("MPEG-PS", program.repeat(2), 2),
        ("FLV", flash.repeat(2), 2),
        ("three parts of an FLV", flash.repeat(3), 3),
        ("9 MB of FLV", large_flash.repeat(2), 2),
        ("0.03 MB after 4.5 MB of FLV", [&large_flash[..], &flash].concat(), 2),
        ("one FLV", flash.clone(), 1),
        ("one", numbers.clone(), 1),
        ("the end of the clock", later(numbers.clone(), (1 << 33) - 90_000 * 3), 1),
        ("a wrong time", wrong_time, 1),
    ];
    std::thread::scope(|scope| {
        for (what, file, count) in &files {
            let path = folder.write(what, file);
            scope.spawn(move || has_parts(&path, what, *count));
        }
    });

    // Sound alone, with another decoder for each part.
    let path = folder.write("joined", [read("formats/opus.ogg"), read("formats/vorbis.ogg")].concat());
    let mut playing = Playing::with(open_path(&path).unwrap(), USUAL);
    assert_near(playing.player.duration().unwrap(), 2.0, 0.02);
    let mut heard = 0;
    while playing.player.is_playing() {
        heard += usize::from(playing.loudness(0.05) > 0.05);
    }
    assert!(heard >= 38, "{heard}");
}

// Given: recordings of 4 s in an MPEG-TS, joined in several orders: some have numbered pictures with a tone from 2 s on,
// some only the pictures, some only the sound; the same in an Ogg.
// Expected: they play evenly to the end. Where there are no pictures the last one stays, or the first one is there
// already; where there is no sound it is silent. A seek into each part leads to the same.
#[test]
fn i__parts_need_not_have_the_same() {
    let folder = Folder::new();
    let file = |kind: char| match kind {
        'b' => read(NUMBERED_TS),
        'p' => read("numbered/only_pictures.ts"),
        _ => read("numbered/only_sound.ts"),
    };
    for order in ["bs", "bp", "ps", "sp", "sb", "bspb"] {
        let path = folder.write(order, order.chars().flat_map(file).collect::<Vec<u8>>());
        let mut playing = Playing::with(open_path(&path).unwrap(), USUAL);
        let length = playing.player.duration().unwrap();
        assert_near(length, order.len() as f64 * 4.0, 0.15 * order.len() as f64);
        let whole = length / order.len() as f64;
        let mut check = |part: usize| {
            let kind = order.as_bytes()[part];
            let what = format!("{order}, part {part}");
            let mut last = None;
            for time in [0.5, 1.5, 2.5, 3.5] {
                let at = part as f64 * whole + time;
                playing.player.seek(at);
                playing.player.set_playing(true);
                playing.settle();
                let number = carried(&playing.picture()) as f64;
                let is_loud = playing.loudness(0.2) > 0.05;
                assert_near(playing.position(), at + 0.2, 0.02);
                assert_eq!(is_loud, kind != b'p' && time > 2.0, "{what}, {time}");
                if kind != b's' {
                    assert!((number - time * 25.0).abs() < 5.0, "{what}, {time}: {number}");
                } else {
                    let expected = if order[..part].contains(['b', 'p']) { 99.0 } else { 0.0 };
                    assert_eq!((number, *last.get_or_insert(number)), (expected, number), "{what}, {time}");
                }
            }
        };
        (0..order.len()).for_each(&mut check);
        (0..order.len()).rev().for_each(&mut check);

        let (mut playing, mut numbers, mut heard) = (Playing::with(open_path(&path).unwrap(), USUAL), Vec::new(), 0);
        while playing.player.is_playing() {
            let before = playing.position();
            numbers.push(carried(&playing.picture()));
            heard += usize::from(playing.loudness(0.04) > 0.05);
            if before < length - 0.1 {
                assert_near(playing.position() - before, 0.04, 0.005);
            }
            assert!(numbers.len() < 1000, "{order} does not end");
        }
        numbers.dedup();
        let (pictures, sounds) = (order.replace('s', "").len(), order.replace('p', "").len());
        assert!((93 * pictures..=100 * pictures).contains(&numbers.len()), "{order}: {numbers:?}");
        assert!((45 * sounds..=52 * sounds).contains(&heard), "{order}: {heard}");
    }

    let [both, sound] = ["formats/theora.ogg", "formats/opus.ogg"].map(read);
    for (name, file) in [("both first", [&both[..], &sound].concat()), ("sound first", [&sound[..], &both].concat())] {
        let mut playing = Playing::with(open_path(&folder.write(name, file)).unwrap(), USUAL);
        let length = playing.player.duration().unwrap();
        playing.wait(length - 0.1);
        assert!(playing.player.is_playing() && playing.player.picture().is_some(), "{name}");
        playing.wait(0.2);
        assert!(!playing.player.is_playing(), "{name}");
    }
}

// ---- covers

/// What a sound file shows, `None` when it has no cover that can be shown.
fn cover(path: &Path) -> Option<Picture> {
    let opened = open_path(path).unwrap();
    assert!(opened.pictures.is_none() && opened.sound.is_some() && !opened.is_still, "{path:?}");
    opened.cover.and_then(|decode| decode())
}

fn color_of_cover(path: &Path) -> Option<[u8; 3]> {
    cover(path).map(|picture| color(&picture, (0.5, 0.5)))
}

fn png(color: [u8; 3]) -> Vec<u8> {
    let mut png = Vec::new();
    RgbImage::from_pixel(24, 16, Rgb(color)).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
    png
}

// Given: sounds with covers in MP3, FLAC, WMA, WavPack, Ogg, M4A and Matroska; an MP3 with a cover in each of seven
// formats of images, with one that is turned by its EXIF and with an animated one; sounds without a cover.
// Expected: the cover is there with its size and its colors, turned as it says, of the animated one the first picture.
// The others have none.
#[test]
fn i__cover_is_picture_of_sound() {
    for name in [
        "front_is_second.mp3",
        "front_is_second.flac",
        "front_is_second.wma",
        "front_is_second.wv",
        "one.ogg",
        "no_marks.m4a",
        "no_marks.mka",
    ] {
        let picture = cover(&media(&format!("covers/{name}"))).unwrap();
        assert_eq!((picture.width, picture.height), (24, 16), "{name}");
    }
    let folder = Folder::new();
    for name in ["png.png", "jpeg.jpg", "gif.gif", "webp.webp", "bmp.bmp", "tiff.tiff", "jpegxl.jxl"] {
        let image = format!("formats/{name}");
        let expected = next(&mut *open(&image).pictures.unwrap()).unwrap();
        let picture = cover(&folder.write("a.mp3", sound_with_covers(&[(3, &read(&image))]))).unwrap();
        assert_eq!((mark(&picture), picture.has_alpha), (mark(&expected), expected.has_alpha), "{name}");
    }
    let turned = cover(&folder.write("a.mp3", sound_with_covers(&[(3, &read("turned/6.jpg"))]))).unwrap();
    assert_eq!(turned.own_size(), (64.0, 96.0));
    assert_color(color(&turned, (0.2, 0.2)), BLUE);
    let animated = cover(&folder.write("a.mp3", sound_with_covers(&[(3, &read("numbered_frames.gif"))]))).unwrap();
    assert_eq!(carried(&animated), 0);
    for path in [media(AUDIO), folder.write("a.mp3", sound_with_covers(&[]))] {
        assert!(open_path(&path).unwrap().cover.is_none());
    }
}

// Given: sounds with a blue cover and after it a red one, which is marked as the front cover in the formats that have
// such marks; sounds with covers of several kinds in every order.
// Expected: the front cover is shown wherever it is, and the first one when there is none.
#[test]
fn i__front_cover_is_shown() {
    for (name, expected) in [
        ("front_is_second.mp3", RED),
        ("front_is_second.flac", RED),
        ("front_is_second.wma", RED),
        ("front_is_second.wv", RED),
        ("no_marks.m4a", BLUE),
        ("no_marks.mka", BLUE),
    ] {
        assert_eq!(color_of_cover(&media(&format!("covers/{name}"))), Some(expected), "{name}");
    }
    let folder = Folder::new();
    let (red, green, blue) = (png(RED), png(GREEN), png(BLUE));
    // 0 is another kind, 4 the back.
    for (kinds, expected) in [
        ([3, 4, 0], RED),
        ([4, 3, 0], GREEN),
        ([0, 4, 3], BLUE),
        ([4, 3, 3], GREEN),
        ([4, 0, 0], RED),
        ([0, 0, 4], RED),
    ] {
        let covers = [(kinds[0], &red[..]), (kinds[1], &green), (kinds[2], &blue)];
        let path = folder.write("a.mp3", sound_with_covers(&covers));
        assert_eq!(color_of_cover(&path), Some(expected), "{kinds:?}");
    }
}

// Given: sounds whose cover is no image, is cut off, crashes its decoder, or is a PNG of 40000x40000; one whose front
// cover is damaged and whose other one is not.
// Expected: nothing is shown, and the sound plays to its end.
#[test]
fn i__unusable_cover_is_left_out() {
    let folder = Folder::new();
    let (image, usable) = (read("image.png"), png(RED));
    let (large, crashing) = (read("damaged/png_of_40000x40000.png"), read("damaged/animation_with_wrong_canvas.webp"));
    for covers in [
        &[(3, &b"This is not an image"[..])][..],
        &[(3, &image[..60])],
        &[(3, &image[..image.len() / 2])],
        &[(3, &crashing)],
        &[(3, &large)],
        &[(0, &usable), (3, &image[..60])],
    ] {
        let path = folder.write("a.mp3", sound_with_covers(covers));
        let mut playing = Playing::with(open_path(&path).unwrap(), USUAL);
        playing.wait_until(|player| !player.has_pictures());
        assert!(playing.player.picture().is_none());
        assert!(playing.loudness(0.5) > 0.05);
        playing.wait(1.0);
        assert!(playing.player.has_ended() && playing.player.failure().is_none());
    }
}

// Given: green videos with sound and a red cover, in MP4 and in Matroska.
// Expected: the video is shown up to the end.
#[test]
fn i__video_is_shown_instead_of_cover() {
    for name in ["video.mp4", "video.mkv"] {
        let opened = open(&format!("covers/{name}"));
        assert!(opened.cover.is_none());
        let mut playing = Playing::with(opened, USUAL);
        for _ in 0..12 {
            assert_color(color(&playing.picture(), (0.5, 0.5)), GREEN);
            playing.wait(0.1);
        }
        assert!(playing.player.has_ended());
    }
}

// ---- turned pictures

/// The file with another number for its orientation in EXIF, which is 6 there.
fn with_orientation(name: &str, number: u8) -> Vec<u8> {
    let mut file = read(&format!("turned/{name}"));
    let fields = [b"\x01\x12\0\x03\0\0\0\x01\0\x06", b"\x12\x01\x03\0\x01\0\0\0\x06\0"];
    let at = fields.map(|field| file.windows(field.len()).position(|bytes| bytes == field));
    match at {
        [Some(at), None] => file[at + 9] = number,
        [None, Some(at)] => file[at + 8] = number,
        _ => panic!("{name}: {at:?}"),
    }
    file
}

/// Which quarter stands where, from left to right and from the top down, after each of the eight ways of EXIF.
const TURNED: [[usize; 4]; 8] =
    [[0, 1, 2, 3], [1, 0, 3, 2], [3, 2, 1, 0], [2, 3, 0, 1], [0, 2, 1, 3], [2, 0, 3, 1], [3, 1, 2, 0], [1, 3, 0, 2]];

// Given: a picture of 96x64 with a red, a green, a blue and a yellow quarter in every format that can say how to turn
// it, in all eight ways: by EXIF, by the container and by the image itself, HEIC, AVIF and JPEG XL by EXIF once more;
// also animated, of tiles and as a video.
// Expected: it is shown turned and mirrored once, each picture of a video as well.
#[test]
fn i__picture_is_turned_as_file_says() {
    let check = |path: &Path, number: usize| {
        for picture in all(&mut *open_path(path).unwrap().pictures.unwrap()) {
            let (width, height) = picture.own_size();
            assert_eq!(width / height, if number < 5 { 1.5 } else { 1.0 / 1.5 }, "{path:?}");
            for (place, quarter) in TURNED[number - 1].into_iter().enumerate() {
                let place = (if place % 2 == 0 { 0.2 } else { 0.8 }, if place < 2 { 0.2 } else { 0.8 });
                assert_color(color(&picture, place), [RED, GREEN, BLUE, YELLOW][quarter]);
            }
        }
    };
    let folder = Folder::new();
    for name in ["6.jpg", "6.png", "6_animated.png", "6.webp", "6_animated.webp", "6.tiff"] {
        for number in 1..=8 {
            check(&folder.write(name, with_orientation(name, number)), number.into());
        }
        // What the standard does not have changes nothing.
        check(&folder.write(name, with_orientation(name, 9)), 1);
    }
    for kind in ["heic", "avif", "jxl"] {
        (1..=8).for_each(|number| check(&media(&format!("turned/{number}.{kind}")), number));
    }
    for name in
        ["tiles_5.heic", "6_animated.avif", "2.mp4", "3.mp4", "4.mp4", "5.mp4", "6.mp4", "7.mp4", "8.mov", "6.mkv"]
    {
        let number = name.chars().find_map(|character| character.to_digit(10)).unwrap();
        check(&media(&format!("turned/{name}")), number as usize);
    }
}

// Given: files that are deleted right after they are opened, or another file is put in their place.
// Expected: they play on to their end, and seek.
#[test]
fn i__open_file_does_not_need_its_name() {
    for name in [NUMBERED, "numbered_frames.gif", AUDIO] {
        for is_replaced in [false, true] {
            let folder = Folder::new();
            let path = folder.write("file", read(name));
            let held = Arc::new(Held::new(&path).unwrap());
            fs::remove_file(&path).unwrap();
            if is_replaced {
                folder.write("file", "something else");
            }
            let mut playing = Playing::with(file::open(&held, &|| None, &Stop::default()).unwrap(), USUAL);
            drop(held);
            playing.wait(1.0);
            playing.player.seek(0.2);
            playing.wait(1.0);
            assert_near(playing.position(), 1.2, 0.021);
            playing.wait(4.0);
            assert!(playing.player.has_ended() && playing.player.failure().is_none());
        }
    }
}

// Given: an FLV and an MKV of which only the beginning has been downloaded: the rest of the 8 GB is zeros, through
// which the next piece is looked for. Their opening and their playing are stopped.
// Expected: both end soon.
#[test]
fn i__stopped_file_is_read_no_more() {
    let is_read = |path: &Path| {
        let files = fs::read_dir("/proc/self/fd").unwrap().flatten();
        files.filter_map(|file| fs::read_link(file.path()).ok()).any(|target| target == path)
    };
    for name in ["part_of_download.flv", "part_of_download.mkv"] {
        let folder = Folder::new();
        let path = folder.write(name, read(&format!("damaged/{name}")));
        fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(8 << 30).unwrap();
        let ends = |what: &str| {
            let start = Instant::now();
            while is_read(&path) {
                assert!(start.elapsed().as_secs() < 3, "{name} is still read after {what}");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        let stop = Stop::default();
        std::thread::scope(|scope| {
            let opening = scope.spawn(|| {
                let held = Arc::new(Held::new(&path)?);
                Player::open(&held, USUAL, Arc::new(Output::new(false, None)), &|| None, &stop)
            });
            std::thread::sleep(std::time::Duration::from_millis(300));
            stop.stop();
            drop(opening.join().unwrap());
        });
        ends("its opening");
    }
}
