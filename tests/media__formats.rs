use crate::support::*;
use pdplay_engine::file;
use std::{net::TcpListener, process::Command, thread};

const VIDEOS: [&str; 18] = [
    "h264.mp4",
    "hevc.mov",
    "av1.webm",
    "mpeg1.mpg",
    "mpeg2.ts",
    "mpeg4.avi",
    "mjpeg.mkv",
    "theora.ogg",
    "vc1.mkv",
    "dnxhd.mov",
    "wmv.wmv",
    "flash.flv",
    "vp8.webm",
    "vp9.webm",
    "prores.mov",
    "ffv1.mkv",
    "animation.mov",
    "vp9_opaque.webm",
];
const WITH_SOUND: [&str; 21] = [
    "h264.mp4",
    "mpeg1.mpg",
    "mpeg2.ts",
    "mpeg4.avi",
    "theora.ogg",
    "wmv.wmv",
    "flash.flv",
    "vp9.webm",
    "aac.m4a",
    "mp3.mp3",
    "opus.ogg",
    "vorbis.ogg",
    "flac.flac",
    "alac.m4a",
    "ac3.ac3",
    "eac3.eac3",
    "dts.dts",
    "wma.wma",
    "pcm.wav",
    "pcm.aiff",
    "aac.mkv",
];
const IMAGES: [&str; 17] = [
    "jpeg.jpg",
    "bmp.bmp",
    "pnm.ppm",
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
];
const WITHOUT_TRANSPARENCY: [&str; 16] = [
    "h264.mp4",
    "hevc.mov",
    "av1.webm",
    "mpeg1.mpg",
    "mpeg2.ts",
    "mpeg4.avi",
    "mjpeg.mkv",
    "theora.ogg",
    "vc1.mkv",
    "dnxhd.mov",
    "wmv.wmv",
    "flash.flv",
    "vp9_opaque.webm",
    "jpeg.jpg",
    "bmp.bmp",
    "pnm.ppm",
];

// Given: a real small file of every video, container and image format of the tables under a name without an extension:
// with a red, a green and a blue band, or with a red one, a half transparent green one and one that is transparent and
// has nothing of its own.
// Expected: each opens and shows its bands in all its pictures, over any background. Two of the videos have a single
// picture.
#[test]
fn i__every_listed_picture_format_plays() {
    let folder = Folder::new();
    thread::scope(|scope| {
        for name in VIDEOS.into_iter().chain(IMAGES) {
            let path = folder.write(&name.replace('.', "_"), std::fs::read(media(&format!("formats/{name}"))).unwrap());
            scope.spawn(move || {
                assert!(file::can_open(&path), "{name} would not be in the file tree");
                let pictures = all(&mut *open_path(&path).unwrap().pictures.unwrap());
                let is_single = !VIDEOS.contains(&name) || ["dnxhd.mov", "theora.ogg"].contains(&name);
                assert!(pictures.len() > 1 || is_single, "{name}");
                let has_alpha = !WITHOUT_TRANSPARENCY.contains(&name);
                for picture in &pictures {
                    assert_eq!(picture.has_alpha, has_alpha, "{name}");
                    let (width, height) = picture.own_size();
                    assert_near(width / height, if name == "dnxhd.mov" { 16.0 / 9.0 } else { 1.5 }, 0.002);
                    for background in [[0xff, 0x80, 0x00], [0x20, 0x40, 0x60]] {
                        let [red, middle, last] =
                            [1.0, 3.0, 5.0].map(|sixth| color_over(background, picture, (sixth / 6.0, 0.5)));
                        assert!(is_near(red, RED, 20), "{name}: {red:?}");
                        // A GIF has no half transparent pixels, its green band is as transparent as the last one.
                        let half = std::array::from_fn(|index| match name {
                            "gif.gif" => background[index],
                            _ => ((u32::from(background[index]) * 127 + u32::from(GREEN[index]) * 128) / 255) as u8,
                        });
                        assert!(is_near(middle, if has_alpha { half } else { GREEN }, 20), "{name}: {middle:?}");
                        assert!(is_near(last, if has_alpha { background } else { BLUE }, 20), "{name}: {last:?}");
                    }
                }
            });
        }
    });
}

// Given: a real small file of every audio format and container of the tables with a tone of 440 Hz.
// Expected: each opens under a name without an extension and sounds.
#[test]
fn i__every_listed_sound_format_plays() {
    let folder = Folder::new();
    for name in WITH_SOUND {
        let path = folder.write(&name.replace('.', "_"), std::fs::read(media(&format!("formats/{name}"))).unwrap());
        assert!(file::can_open(&path), "{name} would not be in the file tree");
        let mut playing = Playing::with(open_path(&path).unwrap(), USUAL);
        playing.wait(0.3);
        let loudness = playing.loudness(0.4);
        assert!((0.2..=1.0).contains(&loudness), "{name}: {loudness}");
        let channels = open_path(&path).unwrap().sound_format.unwrap().channels;
        let left: Vec<f32> = playing.heard.iter().step_by(channels.into()).copied().collect();
        let waves = left.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
        assert!((174..=178).contains(&waves), "{name}: {waves} waves in 0.4 s");
    }
}

// Given: a picture in JPEG XL whose color, 200 100 50 and half transparent, is stored multiplied by its transparency; a
// video of one gray, 0x40, whose colors use the whole range of values.
// Expected: over black the first is half as bright, not a quarter; the gray is that gray.
#[test]
fn i__colors_are_exact() {
    let first = |name: &str| next(&mut *open(name).pictures.unwrap()).unwrap();
    let half = color(&first("exact/premultiplied.jxl"), (0.5, 0.5));
    assert!(is_near(half, [100, 50, 25], 3), "{half:?}");
    let gray = color(&first("exact/full_range_gray.mkv"), (0.5, 0.5));
    assert!(is_near(gray, [0x40; 3], 2), "{gray:?}");
}

// Given: a HEIC of 1000x600 that is made of four tiles of 512x512 with a transparency of its own, as phones and tablets
// write large pictures.
// Expected: it has its proportions, every tile is in its place, and there are no seams.
#[test]
fn i__large_heic_is_put_together() {
    let picture = next(&mut *open("formats/heic_of_tiles.heic").pictures.unwrap()).unwrap();
    assert_eq!(picture.own_size(), (1000.0, 600.0));
    let at = |x: u32, y: u32| {
        color_over([0xff, 0x80, 0], &picture, ((f64::from(x) + 0.5) / 1000.0, (f64::from(y) + 0.5) / 600.0))
    };
    for (x, y, expected) in [
        (20, 20, RED),
        (440, 280, RED),
        (560, 20, GREEN),
        (880, 280, GREEN),
        (20, 580, BLUE),
        (440, 320, BLUE),
        (560, 580, WHITE),
        (880, 320, WHITE),
        (500, 100, BLACK),
        (500, 511, BLACK),
        (500, 513, BLACK),
        (950, 100, [0xff, 0x80, 0]),
        (950, 511, [0xff, 0x80, 0]),
        (950, 590, [0xff, 0x80, 0]),
    ] {
        assert_color(at(x, y), expected);
    }
    (505..519).for_each(|x| assert_color(at(x, 300), BLACK));
}

fn base64(folder: &Folder, data: &[u8]) -> String {
    let coded = Command::new("base64").args(["-w", "0"]).arg(folder.write("plain", data)).output().unwrap();
    String::from_utf8(coded.stdout).unwrap()
}

fn svg(width: u32, height: u32, inside: &str) -> String {
    let names = r#"xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#;
    format!(r#"<svg {names} width="{width}" height="{height}">{inside}</svg>"#)
}

// Given: a drawing with pictures from a file next to it, from an address on this computer, and from its own text, also
// in a drawing inside the drawing.
// Expected: only the pictures from its own text are shown, and nobody comes to the address.
#[test]
fn i__svg_loads_nothing_from_outside() {
    let folder = Folder::new();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let port = server.local_addr().unwrap().port();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 255, 255])).save(folder.path("blue.png")).unwrap();
    let blue = base64(&folder, &std::fs::read(folder.path("blue.png")).unwrap());
    let picture = |x: u32, width: u32, from: &str| {
        let size = format!(r#"width="{width}" height="100" preserveAspectRatio="none""#);
        format!(r#"<image x="{x}" {size} xlink:href="{from}"/>"#)
    };
    let file = folder.path("blue.png").to_str().unwrap().to_owned();
    let inner = [picture(0, 20, &file), picture(50, 20, &format!("data:image/png;base64,{blue}"))].concat();
    let inner = base64(&folder, svg(100, 100, &inner).as_bytes());
    let inside = [
        r##"<path fill="#f00" d="M0 0H100V100H0z"/>"##.to_owned(),
        picture(0, 20, "blue.png"),
        picture(10, 20, &file),
        picture(20, 20, &format!("file://{file}")),
        picture(30, 20, &format!("http://127.0.0.1:{port}/blue.png")),
        format!("<style>@import url(http://127.0.0.1:{port}/a.css);</style>"),
        picture(50, 50, &format!("data:image/svg+xml;base64,{inner}")),
    ];
    let path = folder.write("drawing.svg", svg(100, 100, &inside.concat()));
    let drawing = next(&mut *open_path(&path).unwrap().pictures.unwrap()).unwrap();
    for x in [5, 15, 25, 35, 45, 55, 70, 95] {
        assert_eq!(color(&drawing, (f64::from(x) / 100.0, 0.5)), RED, "{x}");
    }
    assert_eq!(color(&drawing, (0.8, 0.5)), BLUE);
    assert!(server.accept().is_err());
}

// Given: drawings with text only: in no font at all, in a font the system does not have, in each kind of font, and in
// letters of several scripts.
// Expected: the text is there.
#[test]
fn i__svg_shows_text() {
    let folder = Folder::new();
    let kinds = ["serif", "sans-serif", "monospace", "cursive", "fantasy"];
    let fonts = [None, Some("No Such Font"), Some("No Such Font, monospace")].into_iter().chain(kinds.map(Some));
    for font in fonts {
        for text in ["Hello", "Привет"] {
            let font = font.map(|font| format!(r#"font-family="{font}""#)).unwrap_or_default();
            let text = format!(r##"<text x="10" y="70" font-size="60" fill="#fff" {font}>{text}</text>"##);
            let path = folder.write("text.svg", svg(400, 100, &text));
            let picture = next(&mut *open_path(&path).unwrap().pictures.unwrap()).unwrap();
            let pdplay_engine::picture::Content::Drawing(drawing) = &picture.content else { panic!("it has pixels") };
            let drawn = drawing.draw((400.0, 100.0), (0.0, 0.0), (400, 100));
            let alpha = &drawn.pixels().unwrap().alpha.as_ref().unwrap().plane;
            let bytes = (*alpha.data).as_ref();
            let column = |x: usize| (0..100).any(|y| bytes[y * alpha.bytes_per_row as usize + x] > 128);
            let columns: Vec<usize> = (0..400).filter(|x| column(*x)).collect();
            let width = columns.last().unwrap_or(&0) - columns.first().unwrap_or(&0);
            assert!((70..300).contains(&width) && columns.len() > 50, "{font:?} {text}: {width}");
        }
    }
}
