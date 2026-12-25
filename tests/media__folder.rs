use crate::{app::*, support::*};
use pdplay::{config::Config, folder::ContentFilter};
use std::{fs, io::Write, os::unix::fs::symlink, process::Command};

const VIDEO: &str = "video_with_sound.mp4";
const IMAGE: &str = "image.png";

fn showing(filters: &[ContentFilter]) -> Config {
    Config { tree_content_filter: filters.to_vec(), ..always() }
}

// Given: a folder with hidden items, a file of every kind that the player opens, also under wrong names, and what it
// does not open: broken and empty files, text, a page with a drawing in it, a program and its source, a broken link, a
// pipe.
// Expected: each value of `treeContentFilter` shows in both columns what it promises; what the player can open is told by the
// content.
#[test]
fn i__items_are_those_of_content_filter() {
    let folder = Folder::with(&["wd/.hidden/", "wd/folder/", "wd/empty.mp4", "wd/.empty"]);
    for name in [
        VIDEO,
        "video_without_sound.mp4",
        "video_without_duration.mkv",
        "video_without_timestamps.h264",
        "audio.flac",
        "audio_of_90_seconds.opus",
        IMAGE,
        "animation.gif",
        "animation.png",
        "formats/svg.svg",
        "formats/svgz.svgz",
        "formats/avif.avif",
        "formats/heic_of_tiles.heic",
        "formats/jpegxl.jxl",
        "formats/av1.webm",
    ] {
        folder.copy(name, &format!("wd/good {}", name.rsplit('/').next().unwrap()));
    }
    folder.copy(VIDEO, "wd/good video.txt");
    folder.copy(IMAGE, "wd/good image");
    folder.copy(IMAGE, "wd/.image.png");
    // Chance bytes in a program look like frames of sound to ffmpeg.
    let mut program = b"\x7fELF\x02\x01\x01\0".repeat(200);
    program.extend(&fs::read(media("formats/mp3.mp3")).unwrap()[621..1666]);
    folder.write("wd/program", [&program[..], &[0; 7000]].concat());
    folder.write("wd/version.h", "#define VERSION 5\n#define NAME \"pdplay\"\n");
    folder.write("wd/page.svg", "<html><svg xmlns='http://www.w3.org/2000/svg'/></html>");
    folder.write("wd/numbers.jxl", b"\xff\n some words that are no picture");
    folder.write("wd/broken.mp4", &fs::read(media(VIDEO)).unwrap()[..100]);
    folder.write("wd/text.mp4", "Just some words.\n".repeat(100));
    folder.write("wd/notes.md", "# Notes\n");
    symlink("/no/such/file", folder.path("wd/link.mp4")).unwrap();
    assert!(Command::new("mkfifo").arg(folder.path("wd/pipe.mp4")).status().unwrap().success());

    let names = fs::read_dir(folder.path("wd")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut all: Vec<String> = names.collect();
    all.sort();
    let visible: Vec<_> = all.iter().filter(|name| !name.starts_with('.')).cloned().collect();
    let capable: Vec<_> =
        visible.iter().filter(|name| name.starts_with("good") || *name == "folder").cloned().collect();
    for (filter, expected) in
        [(ContentFilter::All, all), (ContentFilter::OnlyVisible, visible), (ContentFilter::OnlyCapable, capable)]
    {
        for path in ["none", "folder/none"] {
            let mut app = Setup::new(launch_in(&folder.path("wd"), path)).config(showing(&[filter])).start();
            app.key("tab");
            let items = |app: &mut App| {
                let read = |tree: &pdplay::tree::Tree| -> Vec<String> {
                    let (own, above) = (tree.names().map(str::to_owned), tree.parent_names().map(str::to_owned));
                    if path == "none" { own.collect() } else { above.collect() }
                };
                let mut names = app.tree(read);
                names.sort();
                names
            };
            app.wait_until(|app| items(app).len() >= expected.len());
            app.wait_for_changes();
            assert_eq!(items(&mut app), expected, "{filter:?} {path}");
        }
    }
}

// Given: folders and files with names in both cases, with numbers and in Russian; a link to a folder.
// Expected: folders first, each part by the alphabet with no regard to case, digits one by one.
#[test]
fn i__folders_come_first_in_alphabetical_order() {
    let folder = Folder::with(&[
        "wd/b.mp4",
        "wd/A.mp4",
        "wd/C.mp4",
        "wd/2.mp4",
        "wd/10.mp4",
        "wd/1.mp4",
        "wd/zoo/",
        "wd/Yes/",
        "wd/x/",
        "wd/9/",
        "wd/10/",
        "wd/Яма",
        "wd/ёлка",
        "wd/жук",
        "wd/Ель",
    ]);
    symlink(folder.path("wd/x"), folder.path("wd/y")).unwrap();
    let mut app = App::browse(&folder, "wd/none");
    let folders = ["10", "9", "x", "y", "Yes", "zoo"];
    let files = ["1.mp4", "10.mp4", "2.mp4", "A.mp4", "b.mp4", "C.mp4", "ёлка", "Ель", "жук", "Яма"];
    assert_eq!(app.names(), [&folders[..], &files].concat());
}

// Given: the tree over a playing video; items that are made, deleted, renamed and moved in the open folder and in its
// parent, also with a filter, after going into another folder, a file that is written bit by bit, and 3000 files at
// once.
// Expected: both columns become what the folders are, without a key pressed. A file appears when the player can open
// it, and goes when it is no longer one that it can.
#[test]
fn i__items_follow_changes_in_folder() {
    let folder = Folder::with(&["wd/b/", "wd/d/", "x/"]);
    folder.copy(VIDEO, "wd/c.mp4");
    let at = |name: &str| folder.path(name);
    let rename = |old: &str, new: &str| fs::rename(at(old), at(new)).unwrap();
    let above = |app: &mut App, name: &str| app.tree(|tree| tree.parent_names().any(|item| item == name));
    let config = showing(&[ContentFilter::OnlyCapable]);
    let mut app = Setup::new(launch_in(&at("wd"), "c.mp4")).config(config).start();
    app.key("tab");
    app.expect_names(&["b", "d", "c.mp4"]);
    fs::create_dir(at("wd/a")).unwrap();
    folder.copy(IMAGE, "wd/a.png");
    app.expect_names(&["a", "b", "d", "a.png", "c.mp4"]);
    fs::remove_dir(at("wd/b")).unwrap();
    rename("wd/a.png", "wd/z.png");
    rename("wd/d", "d");
    app.expect_names(&["a", "c.mp4", "z.png"]);
    rename("d", "wd/a/d");
    folder.copy(IMAGE, "wd/.hidden.png");
    folder.write("wd/text", "text");
    rename("x", "y");
    app.wait_until(|app| above(app, "y") && !above(app, "x"));
    app.expect_names(&["a", "c.mp4", "z.png"]);

    // The last bytes of an image come later, and another file takes its place.
    let image = fs::read(media(IMAGE)).unwrap();
    let mut file = fs::File::create(at("wd/slow.png")).unwrap();
    file.write_all(&image[..4]).unwrap();
    app.wait_for_changes();
    assert_eq!(app.names(), ["a", "c.mp4", "z.png"]);
    file.write_all(&image[4..]).unwrap();
    app.expect_names(&["a", "c.mp4", "slow.png", "z.png"]);
    folder.write("wd/slow.png", vec![b'a'; image.len()]);
    app.expect_names(&["a", "c.mp4", "z.png"]);
    // The same with a file that keeps its size and time.
    let time = fs::metadata(at("wd/z.png")).unwrap().modified().unwrap();
    let mut file = fs::OpenOptions::new().write(true).open(at("wd/z.png")).unwrap();
    file.write_all(&vec![b'a'; image.len()]).unwrap();
    file.set_modified(time).unwrap();
    app.expect_names(&["a", "c.mp4"]);
    drop(file);
    folder.copy(IMAGE, "wd/z.png");
    app.expect_names(&["a", "c.mp4", "z.png"]);

    app.keys("f z");
    folder.copy(IMAGE, "wd/y.png");
    folder.copy(IMAGE, "wd/az.png");
    app.expect_names(&["az.png", "z.png"]);
    app.keys("escape lctrl+f");
    app.expect_names(&["a", "az.png", "c.mp4", "y.png", "z.png"]);

    // Another folder, and back.
    app.select("a");
    app.key("right");
    app.expect_names(&["d"]);
    fs::create_dir(at("wd/a/e")).unwrap();
    fs::create_dir(at("wd/w")).unwrap();
    app.expect_names(&["d", "e"]);
    app.wait_until(|app| above(app, "w"));
    app.key("left");
    fs::remove_dir(at("wd/w")).unwrap();
    app.expect_names(&["a", "az.png", "c.mp4", "y.png", "z.png"]);

    let many: Vec<_> = (0..3000).map(|number| at(&format!("wd/many {number:04}"))).collect();
    many.iter().for_each(|path| fs::create_dir(path).unwrap());
    app.wait_until(|app| app.names().len() == 3005);
    assert!(app.names()[..3001].is_sorted());
    many.iter().for_each(|path| fs::remove_dir(path).unwrap());
    app.expect_names(&["a", "az.png", "c.mp4", "y.png", "z.png"]);
    assert!(app.has_file());
}

// Given: a folder with folders, hidden files, files that the player cannot open and names in both cases, with each
// content filter of the tree, also after it was switched; the open file is one of the files that the player opens, a
// hidden one or a text.
// Expected: always the same: going on with the next file visits the files that the player can open and that are not
// hidden, in the order of the tree, going back does the same backwards, and the panel knows at which end there are none.
#[test]
fn i__neighbours_are_files_that_player_can_open() {
    use ContentFilter::{All, OnlyCapable, OnlyVisible};
    let folder = Folder::with(&["b folder/", "z/", ".folder/"]);
    let files = ["10.png", "2.png", "a.png", "B.png", "c.png", "Ёж.png", "ель.png", "я.png"];
    files.iter().chain(&[".hidden.png"]).for_each(|name| folder.copy(IMAGE, name));
    ["1.txt", "bb.txt", "яя.txt"].iter().for_each(|name| _ = folder.write(name, "text"));
    let goes = |app: &mut App, key: &str, to: &str| {
        app.key(key);
        app.wait_until(|app| app.file() == to && app.has_file());
    };
    for (filters, keys) in
        [(&[OnlyCapable][..], ""), (&[OnlyVisible], ""), (&[All], ""), (&[All, OnlyVisible], "lshift+f")]
    {
        let start = |path: &str| Setup::new(launch_in(&folder.path(""), path)).config(showing(filters)).start();
        let mut app = start(files[0]);
        app.key("tab");
        keys.split_whitespace().for_each(|key| app.key(key));
        app.wait_for_changes();
        let shown = app.names();
        assert!(files.iter().all(|name| shown.iter().any(|shown| shown == name)));
        assert_eq!(shown.iter().any(|name| name == "1.txt"), filters != [OnlyCapable]);
        app.key("tab");
        files[1..].iter().for_each(|name| goes(&mut app, "lshift+.", name));
        app.key("lshift+.");
        app.wait_for_changes();
        assert_eq!(app.file(), files[7]);
        files[..7].iter().rev().for_each(|name| goes(&mut app, "lshift+,", name));
        app.key("lshift+,");
        app.wait_for_changes();
        assert_eq!(app.file(), files[0]);

        let mut app = start(".hidden.png");
        app.key("lshift+,");
        app.wait_for_changes();
        assert_eq!(app.file(), ".hidden.png");
        goes(&mut app, "lshift+.", "10.png");
    }
    // What does not open ends on the error screen, where these keys do nothing.
    let mut app = Setup::new(launch_in(&folder.path(""), "bb.txt")).start();
    app.key("lshift+.");
    app.wait_for_changes();
    assert_eq!(app.file(), "bb.txt");
}

// Given: a folder of ten images; the key of the next file pressed several times at once, then that of the previous one;
// files that were added and deleted since the folder was read, the open one too.
// Expected: it goes that many files on, but not further than the last one. When the open file is gone, it goes on from
// its place.
#[test]
fn i__neighbours_are_those_of_place() {
    let folder = Folder::new();
    (0..10).for_each(|number| folder.copy(IMAGE, &format!("{number}.png")));
    let mut app = Setup::new(launch_in(&folder.path(""), "0.png")).start();
    #[track_caller]
    fn expect(app: &mut App, keys: &str, name: &str) {
        keys.split(' ').for_each(|key| app.key_at_once(key));
        app.wait_until(|app| app.file() == name && app.has_file());
    }
    expect(&mut app, "lshift+. lshift+. lshift+. lshift+.", "4.png");
    expect(&mut app, "lshift+. lshift+. lshift+, lshift+, lshift+,", "3.png");
    expect(&mut app, "lshift+. lshift+. lshift+. lshift+. lshift+. lshift+. lshift+. lshift+.", "9.png");
    expect(&mut app, "lshift+, lshift+,", "7.png");
    fs::remove_file(folder.path("7.png")).unwrap();
    fs::remove_file(folder.path("8.png")).unwrap();
    folder.copy(IMAGE, "7a.png");
    expect(&mut app, "lshift+.", "7a.png");
    fs::remove_file(folder.path("7a.png")).unwrap();
    expect(&mut app, "lshift+,", "6.png");
}
