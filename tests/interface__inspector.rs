use crate::{app::*, support::*};
use pdplay::actions::Place;
use std::fs;

const VIDEO: &str = "video_with_sound.mp4";
const IMAGE: &str = "image.png";
const LONG_AUDIO: &str = "audio_of_90_seconds.opus";

/// Everything that the inspector tells, once it is there.
#[track_caller]
fn text(app: &mut App) -> String {
    let read = |app: &mut App| {
        app.read(|player, cx| {
            let groups = &player.inspector()?.read(cx).groups;
            let of_group = |group: &pdplay::inspector::Group| {
                let rows = group.rows.iter().map(|tag| format!("{}: {}\n", tag.0, tag.1));
                format!("[{}]\n{}", group.name, rows.collect::<String>())
            };
            (!groups.is_empty()).then(|| groups.iter().map(of_group).collect::<String>())
        })
    };
    app.wait_until(|app| read(app).is_some());
    read(app).unwrap()
}

/// What it tells of a file from tests/media.
#[track_caller]
fn inspect(name: &str) -> String {
    let mut app = App::open(name);
    app.key("i");
    text(&mut app)
}

/// Whether there is at most a shadow on this color.
fn is_darker(shown: [u8; 3], before: [u8; 3]) -> bool {
    shown != FILL && shown.into_iter().zip(before).all(|(shown, before)| shown <= before)
}

/// A photo of `text` and EXIF.
const PHOTO: &str = "described/photo.png";

// Given: a video, an image and a sound file; the keys that show and hide the inspector.
// Expected: a box with a shadow 20 from the right and the top edge of the window, 400 wide, without a change to the
// rest of the window; each key hides it. A click on it does nothing, the panel works.
#[test]
fn i__inspector_shows_and_hides() {
    for name in [VIDEO, IMAGE, "audio.flac"] {
        let mut app = App::open(name);
        app.click((20.0, PANEL + 32.0));
        app.wait(0.1);
        let before = app.shot();
        for hide in ["i", "escape"] {
            app.key("i");
            text(&mut app);
            for _ in 0..2 {
                let shot = app.shot();
                assert!([(861.0, 100.0), (1258.0, 100.0)].iter().all(|at| shot.at(*at) == SURFACE), "{name}");
                assert!([(860.0, 100.0), (1259.0, 100.0), (1060.0, 20.0)].iter().all(|at| shot.at(*at) == FILL));
                // Around it there is only its shadow. Its corners are round.
                let outside = [(859.0, 100.0), (1260.0, 100.0), (1060.0, 19.0), (860.0, 20.0), (1259.5, 20.0)];
                assert!(outside.iter().all(|at| is_darker(shot.at(*at), before.at(*at))), "{name}");
                assert!(shot.is_same(&before, (0.0..760.0, 0.0..PANEL)));
                app.click((1060.0, 100.0));
            }
            app.key(hide);
            assert!(app.shot().is_same(&before, (0.0..WIDTH, 0.0..PANEL)), "{name}, {hide}");
        }
    }
    let mut app = App::open(VIDEO);
    app.key("i");
    app.click((20.0, PANEL + 32.0));
    assert!(!app.is_playing());
}

// Given: windows of different sizes, down to very small ones, and both modes of the panel.
// Expected: the box is 400 wide, or less so that 20 stay on both sides, and ends 20 above the place of the panel, also
// when the panel is not visible.
#[test]
fn i__box_fits_its_place() {
    for config in [always(), behaviour("")] {
        let open = |name: &str, width: f32, height: f32| {
            let mut app = Setup::of(name).config(config.clone()).size(width, height).start();
            app.key("space");
            app.wait(0.1);
            let before = app.shot();
            app.key("i");
            text(&mut app);
            (before, app.shot())
        };
        for (width, height) in [(1280.0, 720.0), (440.0, 500.0), (300.0, 400.0), (80.0, 160.0)] {
            let (before, shot) = open("described/film_with_all_streams.mkv", width, height);
            let left = f32::max(width - 420.0, 20.0);
            // Whether its frame is there.
            let is_box = |x: f32, y: f32| {
                let is_box = shot.at((x, y)) == FILL;
                assert!(is_box || is_darker(shot.at((x, y)), before.at((x, y))));
                is_box
            };
            // Beside the text.
            let (along, middle) = (left + 19.0, height / 2.0 - 10.0);
            for (inside, outside) in [
                ((left, middle), (left - 1.0, middle)),
                ((width - 21.0, middle), (width - 20.0, middle)),
                ((along, height - 73.0), (along, height - 72.0)),
                ((along, 20.0), (along, 19.0)),
            ] {
                assert!(is_box(inside.0, inside.1) && !is_box(outside.0, outside.1), "{width}x{height} at {inside:?}");
            }
        }
        for (width, height) in [(40.0, 300.0), (30.0, 300.0), (300.0, 80.0), (300.0, 60.0)] {
            let (before, shot) = open(PHOTO, width, height);
            assert!(shot.is_same(&before, shot.whole()), "there is no place in {width}x{height}");
        }
    }
}

// Given: files with and without a duration, containers and images, one of less than a second.
// Expected: the first group has the name, the size, the container or the image format, and the duration and the bitrate
// only when there are any.
#[test]
fn i__file_is_named_and_measured() {
    let first_rows = |name: &str, count: usize| inspect(name).lines().take(count + 1).collect::<Vec<_>>().join("\n");
    assert_eq!(
        first_rows("formats/dnxhd.mov", 5),
        "[file]\nname: dnxhd.mov\nsize: 189 KB\ncontainer: QuickTime\nduration: 00:00:00\nbitrate: 37.9 Mbit/s"
    );
    assert_eq!(
        first_rows(LONG_AUDIO, 4),
        "[file]\nname: audio_of_90_seconds.opus\nsize: 66 KB\ncontainer: Ogg\nduration: 00:01:30"
    );
    assert_eq!(
        first_rows("formats/gif.gif", 6),
        "[file]\nname: gif.gif\nsize: 1.8 KB\nformat: GIF\nduration: 00:00:01\nbitrate: 14 Kbit/s\n[image]"
    );
    assert_eq!(first_rows("formats/bmp.bmp", 4), "[file]\nname: bmp.bmp\nsize: 18 KB\nformat: BMP\n[image]");
    assert_eq!(first_rows("formats/qoi.qoi", 4), "[file]\nname: qoi.qoi\nsize: 410 B\nformat: QOI\n[image]");
    let endless = first_rows("video_without_duration.mkv", 20);
    assert!(!endless.contains("duration: 0") && !endless.contains("bitrate"), "{endless}");
    for (name, format) in [
        ("h264.mp4", "container: MP4"),
        ("av1.webm", "container: WebM"),
        ("ffv1.mkv", "container: Matroska"),
        ("mpeg4.avi", "container: AVI"),
        ("mpeg2.ts", "container: MPEG-TS"),
        ("mp3.mp3", "container: MP3"),
        ("flac.flac", "container: FLAC"),
        ("pcm.wav", "container: WAV"),
        ("avif.avif", "format: AVIF"),
        ("heic.heic", "format: HEIC"),
        ("jpeg.jpg", "format: JPEG"),
        ("jpegxl.jxl", "format: JPEG XL"),
        ("png.png", "format: PNG"),
        ("webp.webp", "format: WebP"),
        ("tiff.tiff", "format: TIFF"),
        ("svg.svg", "format: SVG"),
        ("ico.ico", "format: ICO"),
    ] {
        assert_eq!(first_rows(&format!("formats/{name}"), 3).lines().last(), Some(format));
    }
}

// Given: a film and an image, with each unit in the config.
// Expected: the bitrates of the file and of its streams are in that unit, the sizes and binary data always in bytes.
#[test]
fn i__bitrates_are_in_unit_of_config() {
    let inspect = |name: &str, unit: &str| {
        let mut app = App::open_with(name, behaviour(&format!(r#"{{ "bitrateUnit": "{unit}" }}"#)));
        app.key("i");
        let text = text(&mut app);
        let is_told = |line: &&str| ["size", "bitrate", "MakerNote"].contains(&line.split(':').next().unwrap());
        text.lines().filter(is_told).collect::<Vec<_>>().join(", ")
    };
    const FILM: &str = "described/film_with_all_streams.mkv";
    assert_eq!(inspect(FILM, "bit"), "size: 45 KB, bitrate: 354 Kbit/s, size: 64x48, bitrate: 224 Kbit/s");
    assert_eq!(inspect(FILM, "byte"), "size: 45 KB, bitrate: 44 KB/s, size: 64x48, bitrate: 28 KB/s");
    assert_eq!(inspect(PHOTO, "byte"), inspect(PHOTO, "bit"));
}

// Given: files of 0.04 s, 1.6 s, 4 s, 90.0065 s and of 1 s in ten pieces, whose sum is a little less.
// Expected: the inspector writes their duration without parts of a second, and it is the time on the panel.
#[test]
fn i__duration_is_that_of_panel() {
    let mut panels = Vec::new();
    for (name, duration) in [
        ("numbered_frames.gif", "00:00:01"),
        ("formats/gif.gif", "00:00:01"),
        ("animation.gif", "00:00:02"),
        ("formats/dnxhd.mov", "00:00:00"),
        (VIDEO, "00:00:04"),
        (LONG_AUDIO, "00:01:30"),
    ] {
        let mut app = App::open(name);
        panels.push(app.shot());
        app.key("i");
        let text = text(&mut app);
        assert_eq!(text.lines().find_map(|line| line.strip_prefix("duration: ")), Some(duration), "{name}");
    }
    let is_same = |other: usize| panels[0].is_same(&panels[other], (165.0..300.0, PANEL + 14.0..HEIGHT));
    assert_eq!([1, 2, 3, 4, 5].map(is_same), [true, false, false, false, false]);
}

// Given: a film with a video, two sound tracks of which one is played, subtitles and an attachment; a sound file with a
// cover; images of every kind.
// Expected: a group for each stream with its type, its number and what is known of it, its tags among the rest.
#[test]
fn i__every_stream_is_described() {
    let groups = |name: &str| {
        let text = inspect(name);
        text[text.find("\n[").unwrap() + 1..].to_owned()
    };
    assert_eq!(
        groups("described/film_with_all_streams.mkv"),
        "[video]\ncodec: HEVC, Main 10\nsize: 64x48\nframe rate: 23.976\npixels: yuv420p10, bt709\n\
         ENCODER: Lavc63.24.100 libx265\nDURATION: 00:00:01.001000000\n\
         [audio 1]\ncodec: AAC, LC\nsound: 48000 Hz, stereo\nlanguage: eng\n\
         ENCODER: Lavc63.24.100 aac\nDURATION: 00:00:01.021000000\n\
         [audio 2]\ncodec: AC-3\nsound: 48000 Hz, 5.1\nbitrate: 224 Kbit/s\nlanguage: rus\ntitle: Director's commentary\n\
         ENCODER: Lavc63.24.100 ac3\nDURATION: 00:00:01.005000000\n\
         [subtitles 1]\ncodec: SubRip\nlanguage: eng\nENCODER: Lavc63.24.100 srt\nDURATION: 00:00:00.900000000\n\
         [attachment 1]\nfilename: notes.txt\nmimetype: text/plain\n"
    );
    assert_eq!(
        groups("described/sound_with_cover.mp3"),
        "[audio 1]\ncodec: MP3\nsound: 44100 Hz, mono\nbitrate: 64 Kbit/s\n\
         [image]\ncodec: PNG\nsize: 16x16\npixels: rgb24\ncomment: Other\n"
    );
    assert_eq!(
        groups("formats/heic_of_tiles.heic"),
        "[image 1]\ncodec: HEVC, Rext\nsize: 1000x600\npixels: yuvj420p, smpte170m\n\
         [image 2]\ncodec: HEVC, Rext\nsize: 1000x600\npixels: gray, smpte170m\n"
    );
    assert_eq!(
        groups("formats/avif.avif"),
        "[image 1]\ncodec: AV1, High\nsize: 96x64\npixels: yuv444p, smpte170m\ntitle: Color\n\
         [image 2]\ncodec: AV1, Main\nsize: 96x64\npixels: gray\ntitle: Alpha\n"
    );
    for (name, pixels) in [
        ("jpeg.jpg", "\npixels: yuvj444p, bt470bg"),
        ("png.png", "\npixels: rgba"),
        ("gif.gif", "\npixels: pal8"),
        ("webp.webp", "\npixels: argb"),
        ("bmp.bmp", "\npixels: bgr24"),
        ("jpegxl.jxl", "\npixels: rgba, bt709/iec61966-2-1"),
        ("svg.svg", ""),
    ] {
        assert_eq!(groups(&format!("formats/{name}")), format!("[image]\nsize: 96x64{pixels}\n"), "{name}");
    }
    // The profile in the file has a name. The photo lies on its side in the file.
    assert!(groups(PHOTO).starts_with("[image]\nsize: 64x96\npixels: rgba, Display P3\n[exif]"));
}

const EXIF: &str = "[exif]\nMake: Apple\nModel: iPhone 15 Pro\nOrientation: 6\nXResolution: 72\nSoftware: 17.5.1\n\
    ExposureTime: 1/120\nFNumber: 1.78\nISO: 80\nExifVersion: 0232\nDateTimeOriginal: 2024:08:16 19:42:08\n\
    ComponentsConfiguration: 1, 2, 3, 0\nExposureBiasValue: -0.3333\nFlash: 16\nFocalLength: 6.765 mm\n\
    MakerNote: 1.4 KB\nUserComment: Озеро\nLensSpecification: 24, 24, 1.78, 0/0\nLensModel: 6.765mm f/1.78\n\
    GPSVersionID: 2, 3, 0, 0\nGPSLatitudeRef: N\nGPSLatitude: 46.5405 N\nGPSLongitudeRef: E\nGPSLongitude: 8.1262 E\n\
    GPSTimeStamp: 17:42:08\n0xC4A5: 300 B\nCompression: 6\nJPEGInterchangeFormat: 3.1 KB\n\
    JPEGInterchangeFormatLength: 3104\n";

// Given: the same EXIF in an image of every format that can have it, in both byte orders.
// Expected: every field in the order of the file under its standard name, with a value that can be read, one that is
// not in the standard under its number, only the size of binary data.
#[test]
fn i__exif_is_shown() {
    for name in ["photo.jpg", "photo.heic", "photo.avif", "photo.png", "photo.webp", "photo.jxl"] {
        let text = inspect(&format!("described/{name}"));
        assert_eq!(&text[text.find("[exif]").expect(name)..], EXIF, "{name}");
    }
    // In TIFF the fields of the image itself are among them.
    let text = inspect("described/photo.tiff");
    for row in ["ImageWidth: 16", "Make: Apple", "ExposureTime: 1/120", "MakerNote: 1.4 KB", "GPSLatitude: 46.5405 N"] {
        assert!(text.contains(&format!("\n{row}\n")), "{row} in {text}");
    }
}

// Given: a photo whose EXIF ends early, at every length, and whose bytes are wrong in many ways.
// Expected: the photo opens, and what can still be read is shown.
#[test]
fn i__damaged_exif_shows_what_is_left() {
    let folder = Folder::new();
    let photo = fs::read(media("described/photo.jpg")).unwrap();
    let start = photo.windows(6).position(|bytes| bytes == b"Exif\0\0").unwrap() + 6;
    let length = usize::from(u16::from_be_bytes([photo[start - 8], photo[start - 7]])) - 8;
    let read = |exif: &[u8]| {
        let mut file = photo[..start - 8].to_vec();
        file.extend((exif.len() as u16 + 8).to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(exif);
        file.extend(&photo[start + length..]);
        let path = folder.write("photo.jpg", file);
        pdplay_engine::file::Held::new(&path).unwrap().describe().unwrap().exif
    };
    let exif = &photo[start..start + length];
    let whole = read(exif);
    assert_eq!(whole.len(), 28);

    let mut random = Random(1);
    for _ in 0..3000 {
        let mut wrong = exif.to_vec();
        (0..4).for_each(|_| wrong[random.below(700) as usize] = random.below(256) as u8);
        read(&wrong);
    }
    let mut least = 0;
    for end in 0..exif.len().min(1200) {
        let fields = read(&exif[..end]);
        assert!(fields.iter().all(|field| whole.contains(field)), "{end}: {fields:?}");
        least = least.max(fields.len());
    }
    assert!(least >= 5, "{least}");
    // The fields that are lost are not in the way of the others.
    let mut app = Setup::new(launch_in(&folder.path(""), "photo.jpg")).start();
    app.key("i");
    let text = text(&mut app);
    assert!(text.contains("[image]\nsize: 64x96\n") && text.contains("\nMake: Apple\n"), "{text}");
    assert!(!text.contains("MakerNote"));
}

/// A chunk of a PNG.
fn chunk(name_and_data: &[u8]) -> Vec<u8> {
    let check = !name_and_data.iter().fold(!0u32, |check, byte| {
        (0..8).fold(check ^ u32::from(*byte), |check, _| check >> 1 ^ if check & 1 == 1 { 0xEDB8_8320 } else { 0 })
    });
    let length = (name_and_data.len() - 4) as u32;
    [&length.to_be_bytes(), name_and_data, &check.to_be_bytes()].concat()
}

// Given: named texts in a PNG, before the picture and after it, one of them without a place to break it, and in a
// container.
// Expected: every tag under its own name, without control characters. Long values take more lines and keep off the
// edge.
#[test]
fn i__tags_are_shown() {
    let tags = "format: PNG\nAuthor: Somebody\nComment: Written by hand\n";
    assert!(inspect(PHOTO).contains(&format!("{tags}[image]")));
    let mut photo = fs::read(media(PHOTO)).unwrap();
    let at = |photo: &[u8], name: &[u8]| photo.windows(name.len()).position(|bytes| bytes == name).unwrap() - 4;
    let start = at(&photo, b"tEXtComment");
    let length = u32::from_be_bytes(photo[start..start + 4].try_into().unwrap()) as usize + 12;
    let mut texts: Vec<u8> = photo.drain(start..start + length).collect();
    texts.extend(chunk(&[&b"tEXtLong\0"[..], &[b'#'; 400]].concat()));
    let end = at(&photo, b"IEND");
    photo.splice(end..end, texts);
    let folder = Folder::new();
    folder.write("photo.png", photo);
    let mut app = Setup::new(launch_in(&folder.path(""), "photo.png")).start();
    app.key("i");
    let text = text(&mut app);
    assert!(text.contains(&format!("{tags}Long: {}\n[image]", "#".repeat(400))), "{text}");
    let shot = app.shot();
    assert!(
        !shot.has_drawing((1240.0..1256.0, 60.0..500.0), SURFACE)
            && shot.has_drawing((1225.0..1240.0, 60.0..500.0), SURFACE)
    );

    let film = inspect("described/film_with_all_streams.mkv");
    let tags = "title: Trip to the mountains\nCOMMENT: line one line two with a tab [31m and reversed\n\
        creation_time: 2024-08-16T19:42:08.000000Z\nENCODER: Lavf63.16.100\n[video]";
    assert!(film.contains(tags), "{film}");
}

// Given: files that say little: an image without EXIF, a video without a language, streams whose bitrate and profile
// are not known.
// Expected: no group and no row for what is missing, none is empty.
#[test]
fn i__what_file_does_not_say_is_left_out() {
    let names = |text: &str| {
        assert!(!text.contains(": \n"), "{text}");
        text.lines().map(|line| line.split(':').next().unwrap()).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&inspect("formats/png.png")), "[file] name size format [image] size pixels");
    assert_eq!(names(&inspect("formats/svg.svg")), "[file] name size format [image] size");
    assert_eq!(
        names(&inspect("formats/theora.ogg")),
        "[file] name size container duration bitrate \
         [video] codec size frame rate pixels encoder [audio 1] codec sound bitrate encoder"
    );
    // It has a field for the language, which says that it is not known.
    assert!(!inspect("formats/h264.mp4").contains("language"));
    // Here the number for the bitrate means that it varies.
    let mpeg = inspect("formats/mpeg1.mpg");
    let video = &mpeg[mpeg.find("[video]").unwrap()..mpeg.find("[audio 1]").unwrap()];
    assert_eq!(names(video), "[video] codec size frame rate pixels");
}

// Given: an inspector higher than its place and one that is not; the wheel over it and beside it.
// Expected: over it the rows move by lines and stop at both ends, beside it they stay. A cut edge fades out.
#[test]
fn i__wheel_scrolls_inspector() {
    let mut app = App::open(PHOTO);
    app.key("i");
    text(&mut app);
    app.move_to((1060.0, 300.0));
    let start = app.shot();
    let has_rows_of = |app: &mut App, other: &Shot| app.shot().is_same(other, (880.0..1240.0, 52.0..616.0));
    let brightest = |app: &mut App, y: f32| app.shot().brightest((880.0..1240.0, y..y + 6.0));
    app.turn_wheel(1.0);
    assert!(has_rows_of(&mut app, &start), "it is at its start");
    app.turn_wheel(-1.0);
    // Three lines of 24: the line at 52 + 72 is now at 52.
    let moved = app.shot();
    assert!(!has_rows_of(&mut app, &start));
    for y in [80.0, 200.0, 400.0, 500.0] {
        let row = (0..350).map(|x| 884.0 + x as f32);
        assert!(row.clone().all(|x| moved.at((x, y)) == start.at((x, y + 72.0))), "{y}");
    }
    app.turn_wheel(1.0);
    assert!(has_rows_of(&mut app, &start));

    app.turn_wheel(-100.0);
    let end = app.shot();
    app.turn_wheel(-1.0);
    assert!(has_rows_of(&mut app, &end), "it is at its end");
    assert!(end.is_same(&start, (0.0..855.0, 0.0..HEIGHT)), "the picture is zoomed");
    app.scroll_down(-24.0);
    assert!(!has_rows_of(&mut app, &end), "nothing is left over from turning on at the end");
    app.scroll_down(24.0);
    // The last two rows, the baseline of the last one is 7.5 above the end of the box.
    assert!(brightest(&mut app, 621.0) > 130 && brightest(&mut app, 645.0) > 130);
    app.scroll_down(-4.0);
    let dimmed = brightest(&mut app, 650.0);
    assert!((60..120).contains(&dimmed), "{dimmed}");

    app.move_to((600.0, 300.0));
    let before = app.shot();
    app.turn_wheel(3.0);
    assert!(!app.shot().is_same(&before, (0.0..855.0, 0.0..600.0)) && has_rows_of(&mut app, &before));

    let mut app = App::open("formats/png.png");
    app.key("i");
    text(&mut app);
    app.move_to((1060.0, 50.0));
    let before = app.shot();
    app.turn_wheel(-3.0);
    assert!(app.shot().is_same(&before, before.whole()));
    // It is only as high as its rows: 5 of them and two names. Below it the picture gets the wheel.
    assert!(before.at((1060.0, 194.0)) == SURFACE && before.at((1060.0, 195.0)) == FILL);
    assert!(is_darker(before.at((1060.0, 196.0)), before.at((1060.0, 660.0))));
    app.move_to((1060.0, 300.0));
    app.turn_wheel(3.0);
    assert!(!app.shot().is_same(&before, (0.0..855.0, 0.0..600.0)));
}

// Given: the inspector scrolled to its end; another file dropped, one that does not open, one that fails while it
// plays, and one after it opened from the file tree.
// Expected: it shows the new file from the start; there is none on the error screen, where the keys of `error` work; it
// is there again for the file after it.
#[test]
fn i__inspector_stays_for_next_file() {
    let folder = Folder::new();
    for name in ["photo.png", "sound_with_cover.mp3"] {
        folder.copy(&format!("described/{name}"), name);
    }
    folder.write("broken.mp4", "no");
    let drop = |app: &mut App, name: &str| app.drop_files((300.0, 300.0), &[folder.path(name)]);
    let start = |name: &str| Setup::new(launch_in(&folder.path(""), name)).start();
    let mut app = start("photo.png");
    app.key("i");
    text(&mut app);
    app.move_to((1060.0, 300.0));
    app.turn_wheel(-100.0);

    drop(&mut app, "sound_with_cover.mp3");
    assert_eq!(app.place(), Place::Inspector);
    let told = text(&mut app);
    assert!(told.starts_with("[file]\nname: sound_with_cover.mp3\n") && !told.contains("exif"), "{told}");
    let mut other = start("sound_with_cover.mp3");
    other.key("i");
    text(&mut other);
    let (shown, other) = (app.shot(), other.shot());
    assert!(shown.is_same(&other, (860.0..1260.0, 20.0..600.0)));

    drop(&mut app, "broken.mp4");
    assert_eq!(app.place(), Place::Error);
    app.wait(0.1);
    // Right of the box in the middle.
    assert!(!app.shot().has_drawing((1010.0..WIDTH, 0.0..HEIGHT), SURFACE));
    app.move_to((1060.0, 300.0));
    app.turn_wheel(-3.0);
    app.key("tab");
    app.select("photo.png");
    app.key("enter");
    app.settle();
    assert_eq!(app.place(), Place::Inspector);
    assert!(text(&mut app).contains("name: photo.png\n"));
    app.key("escape");
    assert_eq!(app.place(), Place::Player);

    let made = Made { fails_at: Some(25), ..Made::default() };
    let mut app = Setup::of(VIDEO).change(move |_| made.open()).start();
    app.key("i");
    app.wait_until(|app| !app.has_file());
    app.wait(0.1);
    assert!(!app.shot().has_drawing((1010.0..WIDTH, 0.0..HEIGHT), SURFACE));
}
