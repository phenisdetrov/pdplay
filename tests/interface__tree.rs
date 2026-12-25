use crate::{app::*, support::*};
use gpui::MouseButton::{Left, Middle, Right};
use pdplay::{
    actions::Place,
    config::Config,
    folder::{ContentFilter, Item},
    launch::Launch,
    panel::Mode,
    rows::Rows,
};
use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::UNIX_EPOCH,
};

const VIDEO: &str = "video_with_sound.mp4";
const SILENT: &str = "video_without_sound.mp4";
const IMAGE: &str = "image.png";
/// In the row of the filter.
const FILTER: (f32, f32) = (800.0, 577.0);
/// The box in a window of the usual size.
const TREE: (std::ops::Range<f32>, std::ops::Range<f32>) = (240.0..1040.0, 116.0..604.0);

/// Whether the open file is marked in a row of the open folder, or of its parent.
fn has_mark(shot: &Shot, number: usize, in_parent: bool) -> bool {
    let x = if in_parent { 241.5 } else { 513.5 };
    let shown = [x, x + 3.0, x + 4.0].map(|x| shot.at((x, row(number).1)) == ACCENT);
    assert!(shown[0] == shown[1] && !shown[2]);
    shown[0]
}

/// The middle of a row of the open folder.
fn row(number: usize) -> (f32, f32) {
    (700.0, 152.0 + 32.0 * number as f32)
}

/// 40 folders with the names `10` to `49`.
fn forty() -> Folder {
    let names: Vec<String> = (10..50).map(|number| format!("{number}/")).collect();
    Folder::with(&names.iter().map(String::as_str).collect::<Vec<_>>())
}

fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

// ---- the folders

// Given: a playing video with the panel, and the error screen, in a large window and in one that the tree fills; the
// tree shown and hidden again; clicks on what lies under it.
// Expected: the box lies over the picture and the panel and takes the mouse there, around it there is a shadow.
#[test]
fn i__tree_opens_above_picture_and_panel() {
    const PLAY: (f32, f32) = (20.0, PANEL + 32.0);
    let mut app = App::open(VIDEO);
    let before = app.shot();
    app.key("tab");
    let shot = app.shot();
    for (inside, outside) in [
        ((240.0, 360.0), (239.0, 360.0)),
        ((1039.0, 360.0), (1040.0, 360.0)),
        ((640.0, 116.0), (640.0, 115.0)),
        ((640.0, 603.0), (640.0, 604.0)),
    ] {
        // The frame, and the shadow around it.
        let is_darker = |(after, before): (u8, u8)| after <= before;
        assert!(shot.at(inside) == FILL && shot.at(outside).into_iter().zip(before.at(outside)).all(is_darker));
        assert_ne!(before.at(inside), FILL);
    }
    app.click(PLAY);
    assert!(!app.is_playing());
    app.key("tab");
    assert!(!app.has_tree() && app.shot().at((241.0, 360.0)) == before.at((241.0, 360.0)));

    let mut app = Setup::of(VIDEO).size(800.0, 488.0).start();
    app.key("tab");
    app.click((20.0, 468.0));
    assert!(app.is_playing());
    app.key("tab");
    app.click((20.0, 468.0));
    assert!(!app.is_playing());

    // The copy icon of the error screen.
    let mut app = App::failed("no");
    app.key("tab");
    let icon = app.screen(|_, _, _| (640.0, 360.0));
    app.click(icon);
    assert_eq!(app.place(), Place::Tree);
}

// Given: a playing video in a folder with 2000 files that the player has to look into.
// Expected: with the tree shown, the position, the picture and the sound go on, and the tree gets its items.
#[test]
fn i__file_keeps_playing_under_tree() {
    let folder = Folder::new();
    (0..2000).for_each(|number| folder.copy(IMAGE, &format!("{number}.png")));
    folder.copy(VIDEO, "a.mp4");
    let mut app = Setup::new(launch_in(&folder.path(""), "a.mp4")).start();
    app.wait(0.5);
    app.key("tab");
    assert!(app.loudness(1.0) > 0.05);
    assert_near(app.position(), 1.5, 0.03);
    app.wait_until(|app| app.names().len() == 2001);
}

// Given: a tree of folders; the tree opened in one of them, then in the root.
// Expected: the right column has the items of the open folder, the left one those of its parent with the open folder
// marked. The root has no parent.
#[test]
fn i__columns_show_open_folder_and_its_parent() {
    let folder = Folder::with(&["a/x", "b/one/", "b/two", "b/z", "c"]);
    let mut app = App::browse(&folder, "b/two");
    assert_eq!((app.folder(), app.names().join(" ")), (folder.path("b"), "one two z".to_owned()));
    assert_eq!(app.tree(|tree| tree.parent_names().collect::<String>()), "abc");
    let shot = app.shot();
    let marks = |x: f32| [0, 1, 2, 3, 4].map(|row| shot.at((x, 138.0 + 32.0 * row as f32)));
    assert_eq!(marks(264.0), [BACKGROUND, RAISED, BACKGROUND, BACKGROUND, BACKGROUND]);
    assert_eq!(marks(528.0), [SURFACE, TEXT, SURFACE, SURFACE, SURFACE]);
    let has_name = |row: f32| shot.has_drawing((272.0..500.0, 138.0 + 32.0 * row..166.0 + 32.0 * row), BACKGROUND);
    assert_eq!([2.0, 3.0].map(has_name), [true, false]);

    let mut app = App::browse(&folder, "/no-such-file");
    for _ in 0..2 {
        assert_eq!(app.folder(), Path::new("/"));
        assert!(app.names().contains(&"usr".to_owned()));
        assert_eq!(app.tree(|tree| tree.parent_names().count()), 0);
        app.key("left");
    }
}

// Given: files given in several ways, some of which play and some do not; other folders opened in the tree; another
// file dropped.
// Expected: each time the tree is shown it is in the folder of the file.
#[test]
fn i__tree_opens_in_folder_of_file() {
    let folder = Folder::with(&["wd/sub/broken.mp4", "videos/clips/", "other/"]);
    folder.copy(SILENT, "videos/a.mp4");
    folder.copy(VIDEO, "other/b.mp4");
    symlink(folder.path("videos"), folder.path("wd/link")).unwrap();
    let absolute = folder.path("videos/a.mp4");
    for (path, open) in [
        (absolute.to_str().unwrap(), "videos"),
        ("../videos/a.mp4", "videos"),
        ("./sub/../../videos/./a.mp4", "videos"),
        ("sub/broken.mp4", "wd/sub"),
        ("sub/missing.mp4", "wd/sub"),
        ("missing.mp4", "wd"),
        ("link/a.mp4", "wd/link"),
    ] {
        let mut app = Setup::new(launch_in(&folder.path("wd"), path)).config(all_items()).start();
        for keys in ["tab", "left left tab tab"] {
            app.go(keys);
            assert_eq!(app.folder(), folder.path(open), "{path}");
        }
        app.key("tab");
        app.drop_files((900.0, 360.0), &[folder.path("other/b.mp4")]);
        app.key("tab");
        assert_eq!(app.folder(), folder.path("other"));
    }
}

// Given: no file; a file in a folder that does not exist.
// Expected: the tree opens in the directory that the log calls `wd`.
#[test]
fn i__tree_opens_in_working_directory_without_folder() {
    let folder = Folder::with(&["wd/a.mp4", "wd/b/"]);
    for path in [None, Some("no/such.mp4".into()), Some("/no/such.mp4".into())] {
        let mut app =
            Setup::new(Launch { wd: folder.path("wd"), path, subtitles: Vec::new() }).config(all_items()).start();
        app.go("tab");
        assert_eq!((app.folder(), app.names().join(" ")), (folder.path("wd"), "b a.mp4".to_owned()));
        let log = app.screen(|screen, _, _| screen.log());
        assert!(log.starts_with(&format!("wd: {}\n", folder.path("wd").display())), "{log}");
    }
}

// Given: `treeInOpen` with both values; `tree.in` on a folder and on a file.
// Expected: a folder opens in the tree. With `true` the file opens and the tree hides, with `false` nothing happens.
#[test]
fn i__in_opens_file_only_if_told() {
    let folder = Folder::with(&["folder/x"]);
    folder.copy(SILENT, "a.mp4");
    for tree_in_open in [false, true] {
        let config = Config { tree_in_open, ..all_items() };
        let mut app = Setup::new(launch_in(&folder.path(""), "none")).config(config).start();
        app.go("tab right");
        assert_eq!(app.folder(), folder.path("folder"));
        app.go("left down right");
        app.settle();
        assert_eq!((app.has_tree(), app.has_file()), (!tree_in_open, tree_in_open));
    }
}

// Given: a folder that is selected in the tree of its parent; `tree.out` up to the root.
// Expected: each time the folder that was open is selected in its parent.
#[test]
fn i__out_selects_folder_it_came_out_of() {
    let folder = Folder::with(&["a/", "b/c/", "b/d/x", "e/"]);
    let mut app = App::browse(&folder, "b/d/x");
    app.go("left");
    assert_eq!((app.folder(), app.selected().unwrap()), (folder.path("b"), "d".to_owned()));
    app.go("up h");
    let mut path = app.folder();
    assert_eq!((folder.path("b").parent(), app.selected().unwrap()), (Some(path.as_path()), "b".to_owned()));
    while let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        app.key("left");
        assert_eq!(app.folder(), parent);
        app.wait_until(|app| app.selected().as_deref() == name.to_str());
        path = parent.to_owned();
    }
}

// Given: lists of one folder and of three; `tree.goTo` pressed in another folder, with a filter, in the folders of the
// list and in one inside of them.
// Expected: from a folder that is not in the list the first one opens, from one of the list the one after it, from the
// last the first. Both columns show it with what was selected there last, and the filter is reset. When the list has
// nothing else than the open folder, nothing changes.
#[test]
fn i__go_to_goes_through_folders() {
    let folder = Folder::with(&["wd/a", "wd/b", "home/1/x", "home/2/", "home/3", "beside/", "films/f"]);
    let to = |names: &[&str]| {
        let goto_path = names.iter().map(|name| folder.path(name)).collect();
        let config = Config { goto_path, ..all_items() };
        let mut app = Setup::new(launch_in(&folder.path(""), "wd/none")).config(config).start();
        app.go("tab");
        app
    };
    let home = folder.path("home");
    let mut app = to(&["home"]);
    app.keys("f b escape");
    app.go("g");
    assert_eq!((app.folder(), app.names().join(" "), app.selected()), (home.clone(), "1 2 3".into(), Some("1".into())));
    assert_eq!(app.tree(|tree| tree.parent_names().collect::<Vec<_>>().join(" ")), "beside films home wd");
    app.keys("down f 2 escape g");
    assert_eq!((app.folder(), app.names().join(" ")), (home.clone(), "2".to_owned()));
    app.go("lctrl+f up right");
    assert_eq!(app.folder(), home.join("1"));
    app.go("g");
    assert_eq!((app.folder(), app.selected().as_deref()), (home.clone(), Some("1")));
    app.go("down left g");
    assert_eq!((app.folder(), app.selected().as_deref()), (home, Some("2")));

    let mut app = to(&["films", "home", "wd"]);
    // It opens in the last one.
    for name in ["films", "home", "wd", "films", "home"] {
        app.go("g");
        assert_eq!(app.folder(), folder.path(name));
    }
    app.keys("f 1 escape");
    app.go("g g g");
    assert_eq!((app.folder(), app.names().join(" ")), (folder.path("home"), "1 2 3".to_owned()));
    app.go("right g");
    assert_eq!(app.folder(), folder.path("films"));

    // The same folder twice in a row is no reason to stay.
    let mut app = to(&["home", "home", "films"]);
    for name in ["home", "films", "home"] {
        app.go("g");
        assert_eq!(app.folder(), folder.path(name));
    }
}

// Given: a playing file; another file, a file that does not open and a folder selected in the tree.
// Expected: the file plays from its beginning in the same window or shows its error, and the tree is gone. A folder is
// not a file to open.
#[test]
fn i__open_plays_selected_file_and_hides_tree() {
    let folder = Folder::with(&["broken.mp4", "folder/x"]);
    folder.copy(VIDEO, "a.mp4");
    folder.copy(SILENT, "folder/b.mp4");
    for key in ["enter", "space"] {
        let mut app = Setup::new(launch_in(&folder.path(""), "a.mp4")).config(all_items()).start();
        app.wait(0.6);
        app.go("tab up");
        assert_eq!(app.selected().as_deref(), Some("folder"));
        app.go(&format!("{key} right"));
        assert_eq!(app.folder(), folder.path("folder"));
        app.key(key);
        assert!(!app.has_tree());
        assert_color(app.shot().at((640.0, 334.0)), RED);
        app.wait(0.5);
        assert_near(app.position(), 0.5, 0.03);

        app.go("tab left");
        app.select("broken.mp4");
        app.key(key);
        assert!(!app.has_tree() && !app.has_file());
        let log = app.screen(|screen, _, _| screen.log());
        assert!(log.contains(&format!("path: {}\n", folder.path("broken.mp4").display())), "{log}");
    }
}

// ---- the content filter

/// Tells the content filter of the tree and what is in the right column.
fn filtered(app: &mut App) -> (ContentFilter, String) {
    app.wait_for_changes();
    (app.tree(|tree| tree.content_filter()), app.names().join(" "))
}

// Given: a folder with a hidden file, a text and a sound in it, and beside it a hidden folder; lists of one, two and
// three content filters, also with something typed into the filter; the tree hidden and another file opened between.
// Expected: the tree starts with the first one of the list, the key goes through it and around, in both columns. The
// open folder and the filter stay, and the next tree has the content filter of the last one.
#[test]
fn i__content_filter_goes_through_list() {
    use ContentFilter::{All, OnlyCapable, OnlyVisible};
    let folder = Folder::with(&["wd/.hidden", "wd/sub/", "wd/a.txt", ".beside/"]);
    folder.copy("audio.flac", "wd/b.flac");
    folder.copy(SILENT, "wd/c.mp4");
    let items = |filter| match filter {
        All => ("sub .hidden a.txt b.flac c.mp4", ".beside wd"),
        OnlyVisible => ("sub a.txt b.flac c.mp4", "wd"),
        OnlyCapable => ("sub b.flac c.mp4", "wd"),
    };
    for list in [&[OnlyVisible][..], &[OnlyCapable, All], &[All, OnlyVisible, OnlyCapable]] {
        let config = Config { tree_content_filter: list.to_vec(), ..always() };
        let mut app = Setup::new(launch_in(&folder.path("wd"), "b.flac")).config(config).start();
        app.key("tab");
        for filter in list.iter().chain(list).chain(&list[..1]) {
            let (names, above) = items(*filter);
            assert_eq!(filtered(&mut app), (*filter, names.to_owned()));
            assert_eq!(app.tree(|tree| tree.parent_names().collect::<Vec<_>>().join(" ")), above);
            assert_eq!((app.folder(), app.selected().as_deref()), (folder.path("wd"), Some("b.flac")));
            app.key("lshift+f");
        }

        let second = list[1 % list.len()];
        app.keys("tab tab");
        assert_eq!(filtered(&mut app), (list[1 % list.len()], items(second).0.to_owned()));
        app.select("c.mp4");
        app.key("enter");
        app.settle();
        app.key("tab");
        assert_eq!(filtered(&mut app), (second, items(second).0.to_owned()));
    }

    let mut app = App::browse(&folder, "wd/none");
    app.key("escape");
    let config = Config { tree_content_filter: vec![All, OnlyCapable], ..always() };
    let mut app = Setup::new(launch_in(&folder.path("wd"), "none")).config(config).start();
    app.keys("tab f a escape");
    for names in ["a.txt b.flac", "b.flac", "a.txt b.flac"] {
        assert_eq!(filtered(&mut app).1, names);
        app.key("lshift+f");
    }
    app.key("lctrl+f");
    assert_eq!(filtered(&mut app).1, items(OnlyCapable).0);
}

// ---- the selected item

// Given: a file that plays, a file that does not open, and files that are not in the list; items
// that are found one after another, among them the file, and one that turns up later.
// Expected: the tree is shown with the file selected, or the first item.
#[test]
fn i__current_file_is_selected_at_first() {
    let folder = Folder::with(&["broken.mp4", ".hidden.mp4", "folder/"]);
    folder.copy(SILENT, "video.mp4");
    folder.copy(IMAGE, "image.png");
    for (filter, path, selected, count) in [
        (ContentFilter::OnlyCapable, "video.mp4", "video.mp4", 3),
        (ContentFilter::OnlyCapable, "broken.mp4", "folder", 3),
        (ContentFilter::OnlyVisible, "broken.mp4", "broken.mp4", 4),
        (ContentFilter::OnlyVisible, ".hidden.mp4", "folder", 4),
        (ContentFilter::All, ".hidden.mp4", ".hidden.mp4", 5),
        (ContentFilter::All, "missing.mp4", "folder", 5),
    ] {
        let config = Config { tree_content_filter: vec![filter], ..always() };
        let mut app = Setup::new(launch_in(&folder.path(""), path)).config(config).start();
        for _ in 0..2 {
            app.key("tab");
            app.wait_until(|app| app.names().len() == count);
            assert_eq!(app.selected().as_deref(), Some(selected), "{path}");
            app.keys("down down tab");
        }
    }

    // The items of a large folder are found one after another.
    let item = |name: &str| Arc::new(Item::new(name.into(), false));
    for (wanted, finds) in [
        ("c", &[("", None), ("b", Some("b")), ("b d", Some("b")), ("a b c d", Some("c")), ("a b d", Some("d"))][..]),
        ("c", &[("b", Some("b")), ("b c", Some("c")), ("a b c d", Some("c"))]),
        ("x", &[("b", Some("b")), ("a b", Some("a")), ("a b c d", Some("a")), ("0 a b x", Some("a"))]),
    ] {
        let mut rows = Rows::new(Some(item(wanted)));
        for (names, selected) in finds {
            let items: Vec<_> = names.split_whitespace().map(item).collect();
            rows.follow(&items, items.len() >= 3, &[], "");
            assert_eq!(rows.selected().map(|item| item.label.as_str()), *selected, "{wanted} in {names}");
        }
    }
}

// Given: a folder with three items, and an empty one.
// Expected: the selection moves by one item, stays at the ends, and is drawn where it is. In the empty one nothing
// happens.
#[test]
fn i__previous_and_next_move_selection() {
    let folder = Folder::with(&["a", "b", "c"]);
    let mut app = App::browse(&folder, "none");
    for (key, name, at) in [
        ("up", "a", 0),
        ("down", "b", 1),
        ("j", "c", 2),
        ("down", "c", 2),
        ("k", "b", 1),
        ("up", "a", 0),
        ("up", "a", 0),
    ] {
        app.key(key);
        assert_eq!(app.selected().as_deref(), Some(name));
        let shot = app.shot();
        let marks = [0, 1, 2].map(|other| shot.at((1000.0, row(other).1)) == TEXT);
        assert_eq!(marks, [0, 1, 2].map(|other| other == at), "{name}");
    }
    let folder = Folder::with(&["empty/"]);
    let mut app = App::browse(&folder, "empty/none");
    app.keys("up down right enter");
    assert_eq!((app.selected(), app.place()), (None, Place::Tree));
}

// Given: a folder of 40 items; the wheel turned over both columns and over the filter, by whole steps and by parts of
// them, also while the filter is typed and past both ends.
// Expected: each step selects the next item, or the previous one, as the keys do.
#[test]
fn i__wheel_moves_selection() {
    let folder = forty();
    let mut app = App::browse(&folder, "none");
    let selected = |app: &mut App| app.selected().unwrap().parse::<i32>().unwrap() - 10;
    let mut expected = 0;
    for place in [(800.0, 300.0), (400.0, 300.0), (800.0, 580.0), (532.0, 120.0)] {
        app.move_to(place);
        for down in [1.0, 1.0, 3.0, -1.0, 1.0, -2.0] {
            app.turn_wheel(-down);
            expected += down as i32;
            assert_eq!(selected(&mut app), expected, "{place:?}");
        }
    }
    // Four quarters are a step; a turn back counts from its own beginning.
    for (quarters, moved) in [(1, 0), (3, 1), (2, 0), (-4, -1), (-3, 0), (4, 1)] {
        (0..i32::abs(quarters)).for_each(|_| app.turn_wheel(-0.25 * quarters.signum() as f32));
        expected += moved;
        assert_eq!(selected(&mut app), expected, "{quarters}");
    }
    // A finger that moves as far as a notch of a wheel does, in small parts.
    for parts in [3, 7, 45, 50, 450] {
        (0..parts).for_each(|_| app.scroll_down(45.0 / parts as f32));
        expected += 1;
        assert_eq!(selected(&mut app), expected, "{parts}");
    }
    for (up, expected) in [(-100.0, 39), (-1.0, 39), (1.0, 38), (100.0, 0)] {
        app.turn_wheel(up);
        assert_eq!(selected(&mut app), expected);
    }
    app.keys("f 3");
    app.turn_wheel(-1.0);
    assert_eq!((app.selected().as_deref(), app.place()), (Some("23"), Place::Filter));
    // Outside the tree.
    app.move_to((100.0, 100.0));
    app.turn_wheel(-1.0);
    assert_eq!(app.selected().as_deref(), Some("23"));
}

// Given: folders opened for the first time, again, and after the tree was hidden; `tree.in` on a file.
// Expected: the item selected there last is selected, and the first one where the tree has not been since it was shown.
// A file stays closed.
#[test]
fn i__in_selects_what_was_selected_last() {
    let folder = Folder::with(&["a/1", "a/2", "a/3", "b/1", "b/2", "b/deep/1", "b/deep/2", "start"]);
    let mut app = App::browse(&folder, "start");
    for (keys, open, selected) in [
        ("up up", "", "a"),
        ("right", "a", "1"),
        ("down down left down l", "b", "deep"),
        ("l down left down down left up right", "a", "3"),
        ("right", "a", "3"),
        ("left down right", "b", "2"),
        ("up up right", "b/deep", "2"),
        ("tab tab", "", "start"),
        ("up up right", "a", "1"),
    ] {
        app.go(keys);
        let path: PathBuf = folder.path(open).components().collect();
        assert_eq!((app.folder(), app.selected().as_deref()), (path, Some(selected)), "{keys}");
    }
}

// Given: an item to select that was deleted or that the filter hides.
// Expected: the first item in the list is selected.
#[test]
fn i__first_item_is_selected_instead_of_missing_one() {
    let folder = Folder::with(&["wd/ab", "wd/bb", "wd/bc", "wd/cc"]);
    let mut app = App::browse(&folder, "wd/cc");
    app.go("left");
    fs::remove_file(folder.path("wd/cc")).unwrap();
    app.go("right");
    assert_eq!(app.selected().as_deref(), Some("ab"));
    app.keys("down down f b");
    assert_eq!((app.names().join(" "), app.selected().as_deref()), ("ab bb bc".to_owned(), Some("bc")));
    app.key("b");
    assert_eq!(app.selected().as_deref(), Some("bb"));
    app.key("x");
    assert_eq!(app.selected(), None);

    app.keys("backspace escape left");
    fs::rename(folder.path("wd"), folder.path("other")).unwrap();
    app.go("tab tab");
    assert_eq!(app.selected().as_deref(), Some("other"));
}

// Given: the tree with an item selected; items around it that appear and disappear, also several at once; the selected
// item renamed and deleted, in the middle, at the end, in a filtered list, and the only one.
// Expected: the same item stays selected, under its new name too. When it is gone, the item that takes its place is
// selected, or the last one.
#[test]
fn i__selection_stays_on_its_item() {
    let folder = Folder::with(&["b/", "d/", "f/", "h/", "j/"]);
    let make = |name: &str| fs::create_dir(folder.path(name)).unwrap();
    let delete = |name: &str| fs::remove_dir(folder.path(name)).unwrap();
    let rename = |old: &str, new: &str| fs::rename(folder.path(old), folder.path(new)).unwrap();
    #[track_caller]
    fn becomes(app: &mut App, names: &str, selected: &str) {
        app.expect_names(&names.split(' ').collect::<Vec<_>>());
        assert_eq!(app.selected().as_deref(), Some(selected));
    }
    let mut app = App::browse(&folder, "none");
    // The first item is selected because nothing else is.
    make("a");
    becomes(&mut app, "a b d f h j", "b");
    app.select("f");
    make("c");
    delete("b");
    make("g");
    becomes(&mut app, "a c d f g h j", "f");
    rename("f", "i");
    becomes(&mut app, "a c d g h i j", "i");
    rename("i", "e");
    rename("e", "b");
    becomes(&mut app, "a b c d g h j", "b");
    delete("b");
    becomes(&mut app, "a c d g h j", "c");
    // The next ones go with it.
    delete("d");
    delete("c");
    becomes(&mut app, "a g h j", "g");
    app.select("j");
    delete("j");
    becomes(&mut app, "a g h", "h");
    delete("g");
    delete("h");
    becomes(&mut app, "a", "a");

    ["ab", "b", "bb"].into_iter().for_each(make);
    becomes(&mut app, "a ab b bb", "a");
    app.keys("f b");
    app.expect_names(&["ab", "b", "bb"]);
    app.key("escape");
    app.select("b");
    // It no longer has what the filter wants.
    rename("b", "x");
    becomes(&mut app, "ab bb", "bb");
    make("aab");
    becomes(&mut app, "aab ab bb", "bb");
    app.key("lctrl+f");
    ["a", "x", "aab", "ab", "bb"].into_iter().for_each(delete);
    app.expect_names(&[]);
    assert_eq!(app.selected(), None);
    make("a");
    becomes(&mut app, "a", "a");
}

// Given: folders, sounds, texts and a hidden file, each selected in turn; the content filter switched through all three.
// Expected: the selection stays on its item for as long as that is shown. In the place of one that goes the one after it
// is selected, or the last one, and stays so when the other is back.
#[test]
fn i__selection_stays_when_content_filter_changes() {
    let folder = Folder::with(&["d/", "e/", ".a", "b.txt", "z.txt"]);
    ["c.flac", "f.flac"].iter().for_each(|name| folder.copy("audio.flac", name));
    // The items: d e .a b.txt c.flac f.flac z.txt
    for (name, visible, capable) in [
        ("d", "d", "d"),
        ("e", "e", "e"),
        (".a", "b.txt", "c.flac"),
        ("b.txt", "b.txt", "c.flac"),
        ("f.flac", "f.flac", "f.flac"),
        ("z.txt", "z.txt", "f.flac"),
    ] {
        let config = Config { tree_content_filter: usual().tree_content_filter, ..always() };
        let mut app = Setup::new(launch_in(&folder.path(""), "none")).config(config).start();
        app.key("tab");
        app.select(name);
        for (selected, count) in [(visible, 6), (capable, 4), (capable, 7)] {
            app.key("lshift+f");
            app.wait_until(|app| app.names().len() == count);
            app.wait_for_changes();
            assert_eq!(app.selected().as_deref(), Some(selected), "{name}, {count}");
        }
        // Once everything is there, what the filter hides leaves the first one selected as always.
        app.keys("f . t escape");
        assert_eq!(app.selected().as_deref(), Some("b.txt"));
    }
}

// Given: an open folder of 40 items in a folder of 40 items.
// Expected: in both columns the marked item is always drawn whole, edges with more behind them fade out.
#[test]
fn i__long_column_scrolls_to_selected_item() {
    const ROWS: usize = 13;
    let folder = forty();
    (10..50).for_each(|number| _ = folder.write(&format!("40/{number}"), ""));
    let mut app = App::browse(&folder, "40/10");
    let marked = |shot: &Shot, x: f32, rows: usize, color: [u8; 3]| -> Vec<usize> {
        (0..rows).filter(|number| shot.at((x, row(*number).1)) == color).collect()
    };
    let brightness =
        |shot: &Shot, x: f32, number: usize| shot.brightest((x..x + 60.0, row(number).1 - 8.0..row(number).1 + 6.0));
    let shot = app.shot();
    assert_eq!(marked(&shot, 495.0, ROWS + 1, RAISED).len(), 1);
    let edges = [0, ROWS / 2, ROWS].map(|row| brightness(&shot, 300.0, row));
    assert!(edges[0] < edges[1] && edges[2] < edges[1], "{edges:?}");

    for index in 0..40 {
        assert_eq!(app.selected(), Some((index + 10).to_string()));
        let shot = app.shot();
        // At the end the last row is the last item.
        let expected = if index == 39 { ROWS - 1 } else { index.min(ROWS - 2) };
        assert_eq!(marked(&shot, 1000.0, ROWS, TEXT), [expected]);
        let has_more = |row: usize| brightness(&shot, 564.0, row) < 0xd0;
        assert_eq!((has_more(0), has_more(ROWS - 1)), (index > 11, index < 38), "{index}");
        app.key("down");
    }
    // On the way back the rows stay until the selection comes to the upper edge.
    for index in (0..39usize).rev() {
        app.key("up");
        assert_eq!(app.selected(), Some((index + 10).to_string()));
        let expected = if index == 0 { 0 } else { index.saturating_sub(27).max(1) };
        assert_eq!(marked(&app.shot(), 1000.0, ROWS, TEXT), [expected]);
    }
}

// Given: the tree of a folder with more items than rows; clicks on items, also in a scrolled list, in a filtered one,
// while the filter is typed and in a small window; clicks beside the items, on the parent folder and with other
// buttons.
// Expected: a click selects the item under the cursor and does nothing else; the other clicks select nothing.
#[test]
fn i__click_selects_item() {
    let folder = forty();
    let mut app = App::browse(&folder, "none");
    let open = app.folder();
    for (at, name) in [(3, "13"), (0, "10"), (11, "21"), (5, "15")] {
        app.click(row(at));
        assert_eq!((app.selected().as_deref(), app.folder()), (Some(name), open.clone()));
    }
    let y = row(2).1;
    for at in [(400.0, y), (700.0, 580.0), (511.0, y), (1041.0, y), (700.0, 130.0), (700.0, 554.0), (100.0, y)] {
        app.click(at);
        assert_eq!(app.selected().as_deref(), Some("15"), "{at:?}");
    }
    app.click_with(Middle, row(2));
    // Pressed on one item and released on another.
    app.drag(row(2), row(4));
    app.release(Left);
    assert_eq!(app.selected().as_deref(), Some("15"));

    // The last row shows the last item.
    app.turn_wheel(-100.0);
    app.click(row(10));
    assert_eq!(app.selected().as_deref(), Some("47"));

    app.keys("f 3");
    app.click(row(1));
    assert_eq!((app.selected().as_deref(), app.place()), (Some("23"), Place::Tree));
    // Below the only filtered item.
    app.keys("f 0");
    app.expect_names(&["30"]);
    app.click(row(3));
    assert_eq!(app.folder(), open);

    let mut app = Setup::new(launch_in(&folder.path(""), "none")).config(all_items()).size(400.0, 600.0).start();
    app.go("tab");
    app.click((230.0, 178.0 + (20.0 + 32.0 * 4.5) / 2.0));
    assert_eq!(app.selected().as_deref(), Some("14"));
}

// Given: the tree with a folder and a video, over a sound file and over the error screen; a click on an item that is
// selected already, soon after the one that selected it or much later.
// Expected: the video plays in place of what was there and the tree hides, also with `treeInOpen` off; the folder
// is opened in the tree.
#[test]
fn i__click_on_selected_item_opens_it() {
    let folder = Folder::with(&["wd/folder/inside/", "wd/other/", "wd/broken.mp4"]);
    folder.copy(VIDEO, "wd/video.mp4");
    folder.copy("audio.flac", "wd/audio.flac");
    // folder, other, audio.flac, broken.mp4, video.mp4
    for (given, pause) in [("audio.flac", 0.0), ("audio.flac", 3.0), ("broken.mp4", 0.0)] {
        let mut app = Setup::new(launch_in(&folder.path("wd"), given)).config(all_items()).start();
        app.go("tab");
        app.click(row(0));
        app.wait(pause);
        assert_eq!((app.selected().as_deref(), app.folder()), (Some("folder"), folder.path("wd")));
        app.click(row(0));
        app.expect_names(&["inside"]);
        assert_eq!(app.folder(), folder.path("wd/folder"));
        app.go("left");

        app.click(row(4));
        app.wait(pause);
        assert!(app.has_tree());
        app.click(row(4));
        assert!(!app.has_tree() && app.has_file() && app.file() == "video.mp4");
        app.wait(0.2);
        assert_near(app.position(), 0.2, 0.03);
    }
}

// ---- the filter

// Given: the tree; `tree.filterShow`, `filter.filterHide` and clicks on the row of the filter, on other places of the
// box, on the picture and on the panel.
// Expected: the key or a click on the row starts typing, also when repeated; the other key or a click anywhere else
// stops it. The caret is there only while the keys type.
#[test]
fn i__click_on_filter_row_starts_typing() {
    let mut app = App::open(VIDEO);
    app.key("tab");
    #[track_caller]
    fn assert_types(app: &mut App, types: bool) {
        assert_eq!(app.place(), if types { Place::Filter } else { Place::Tree });
        // Before the word that stands there without a filter.
        assert_eq!(app.shot().at((562.0, 577.0)) == TEXT, types);
    }
    assert_types(&mut app, false);
    for row in [(525.0, 553.0), (1019.0, 603.0), FILTER] {
        for elsewhere in [(800.0, 126.0), (400.0, 577.0), (1045.0, 577.0), (100.0, 100.0), (640.0, 700.0)] {
            for (at, types) in [(row, true), (row, true), (elsewhere, false), (elsewhere, false)] {
                app.click(at);
                assert_types(&mut app, types);
            }
        }
    }
    for (key, types) in [("f", true), ("escape", false)] {
        app.key(key);
        assert_types(&mut app, types);
    }
    app.keys("f v");
    assert_eq!(app.line(), "v|");
}

// Given: a folder; a filter typed key by key in two layouts, with shift, a space and a dead key, then erased with
// `backspace` pressed and held; changed in its middle, pasted, cut and undone.
// Expected: after each key the list has only the names with the typed text, and the row shows the text.
#[test]
fn i__filter_works_as_it_is_typed() {
    use gpui_platform_linux::RawKey;
    let folder =
        Folder::with(&["wd/my film.mp4", "wd/film.mkv", "wd/fig.png", "wd/Фильм.avi", "wd/café", "wd/sub.film/"]);
    let mut app = App::browse(&folder, "wd/none");
    app.key("f");
    let idle = app.shot();
    for (key, line, count) in [("f", "f|", 5), ("i", "fi|", 4), ("l", "fil|", 3), ("m", "film|", 3), (".", "film.|", 2)]
    {
        app.key(key);
        assert_eq!((app.line().as_str(), app.names().len()), (line, count));
    }
    assert_eq!(app.names(), ["film.mkv", "my film.mp4"]);
    assert!(!app.shot().is_same(&idle, (560.0..700.0, 555.0..600.0)));
    assert_eq!(app.tree(|tree| tree.parent_names().count()), 1);
    app.key("backspace");
    app.hold_long("backspace");
    app.wait(0.06);
    app.let_go("backspace");
    assert_eq!((app.line().as_str(), app.names().len()), ("f|", 5));

    app.keys("backspace y space f");
    assert_eq!(app.names(), ["my film.mp4"]);
    app.keys("backspace backspace backspace f g left i");
    assert_eq!((app.line().as_str(), app.names().len()), ("fi|g", 1));
    app.keys("lctrl+a lctrl+x");
    assert_eq!(app.names().len(), 6);
    app.set_clipboard("film.m\n");
    app.key("lctrl+v");
    assert_eq!(app.names(), ["film.mkv", "my film.mp4"]);
    app.key("lctrl+z");
    assert_eq!(app.names().len(), 6);

    app.raw_key(RawKey::Keymap(keymap("us,ru", "")));
    app.switch_layout(1);
    app.keys("b k m v");
    assert_eq!(app.names(), ["Фильм.avi"]);
    app.keys("lctrl+a backspace");
    app.raw_key(RawKey::Keymap(keymap("fr", "")));
    app.keys("c q f 2");
    assert_eq!(app.names(), ["café"]);
    app.keys("backspace [ e");
    assert_eq!(app.line(), "cafê|");
}

// Given: names that differ in the case of letters, Latin and Cyrillic.
// Expected: a filter in lower case finds all of them, one with a capital letter only those written the same.
#[test]
fn i__capital_letter_in_filter_matches_case() {
    let folder = Folder::with(&["wd/IMG", "wd/img", "wd/Img", "wd/Кот", "wd/кот"]);
    let mut app = App::browse(&folder, "wd/none");
    app.key("f");
    for (text, names) in [
        ("img", &["IMG", "Img", "img"][..]),
        ("Img", &["Img"]),
        ("IM", &["IMG"]),
        ("к", &["Кот", "кот"]),
        ("К", &["Кот"]),
    ] {
        app.set_clipboard(text);
        app.keys("lctrl+a lctrl+v");
        assert_eq!(app.names(), names, "{text}");
    }
}

// Given: a filter that hides items, with its last character deleted.
// Expected: the folder shows all its items, and the row looks as it did before anything was typed.
#[test]
fn i__erased_filter_shows_all_items() {
    let folder = Folder::with(&["wd/a", "wd/b", "wd/c"]);
    let mut app = App::browse(&folder, "wd/none");
    app.key("f");
    let before = app.shot();
    for (key, names) in
        [("b", &["b"][..]), ("backspace", &["a", "b", "c"]), ("backspace", &["a", "b", "c"]), ("c", &["c"])]
    {
        app.key(key);
        assert_eq!(app.names(), names);
        assert_eq!(app.shot().is_same(&before, (524.0..1020.0, 552.0..604.0)), names.len() == 3);
    }
}

// Given: a typed filter, typing stopped with each default key and with a click.
// Expected: the filter and its list stay, and the selection moves through that list and opens from it.
#[test]
fn i__filter_stays_after_typing() {
    let folder = Folder::with(&["a", "b1", "c", "b2/x", "d", "b3"]);
    for key in ["escape", "enter", ""] {
        let mut app = App::browse(&folder, "none");
        app.keys("f b");
        let typing = app.shot();
        if key.is_empty() {
            app.click((700.0, 400.0))
        } else {
            app.key(key)
        }
        assert_eq!((app.place(), app.names().join(" ")), (Place::Tree, "b2 b1 b3".to_owned()));
        // Only the caret is gone.
        let after = app.shot();
        assert!(after.is_same(&typing, (530.0..572.0, 552.0..604.0)));
        assert!(!after.is_same(&typing, (572.0..580.0, 552.0..604.0)));
        app.keys("down down");
        assert_eq!(app.selected().as_deref(), Some("b3"));
        app.keys("up up right");
        assert_eq!(app.folder(), folder.path("b2"));
    }
}

// Given: a filter; `tree.filterReset`, a file opened in each way, a folder opened in both directions, the tree hidden
// and shown.
// Expected: after each the filter is gone and the folder shows all its items.
#[test]
fn i__filter_is_reset_by_what_leaves_the_list() {
    let folder = Folder::with(&["b/b/x", "b/a"]);
    folder.copy(SILENT, "b/b.mp4");
    let drop = folder.path("b/b.mp4");
    let doings: [(&dyn Fn(&mut App), &[&str]); 6] = [
        (&|app| app.go("lctrl+f"), &["b", "a", "b.mp4"]),
        (&|app| app.keys("down enter tab"), &["b", "a", "b.mp4"]),
        (&|app| app.drop_files((640.0, 360.0), std::slice::from_ref(&drop)), &["b", "a", "b.mp4"]),
        (&|app| app.go("right"), &["x"]),
        (&|app| app.go("left"), &["b"]),
        (&|app| app.keys("tab tab"), &["b", "a", "b.mp4"]),
    ];
    for (number, (act, names)) in doings.into_iter().enumerate() {
        let mut app = App::browse(&folder, "b/b.mp4");
        app.keys("f b escape");
        assert_eq!(app.names(), ["b", "b.mp4"], "{number}");
        app.key("up");
        act(&mut app);
        if !app.has_tree() {
            app.key("tab");
        }
        app.expect_names(names);
        app.key("f");
        assert_eq!(app.line(), "|", "{number}");
    }
}

// ---- changing items

// Given: files, folders and a link with names of many kinds; each renamed with the key, some typed anew, some changed
// in part, one not changed; a filter that the new name does not match; the wheel turned meanwhile.
// Expected: the name becomes a line with everything selected but the extension of a file. The item gets the typed name
// with `rename.apply`, stays selected and keeps its content; `rename.cancel` leaves the name.
#[test]
fn i__rename_gives_typed_name() {
    let names = [
        ("folder.d", "[folder.d]"),
        (".hidden", "[.hidden]"),
        ("a.tar.gz", "[a.tar].gz"),
        ("film.mp4", "[film].mp4"),
        ("none", "[none]"),
        ("Ёж 🦔.png", "[Ёж 🦔].png"),
    ];
    let folder = Folder::with(&["folder.d/x", ".hidden", "a.tar.gz", "film.mp4", "none", "Ёж 🦔.png"]);
    symlink("nowhere", folder.path("link.l")).unwrap();
    let mut app = App::browse(&folder, "nothing");
    let before = app.names();
    for (name, line) in names.into_iter().chain([("link.l", "[link].l")]) {
        app.select(name);
        for keys in ["escape", "enter", "lctrl+f escape"] {
            app.key("r");
            assert_eq!((app.place(), app.line().as_str()), (Place::Rename, line));
            app.keys(keys);
            assert_eq!((app.place(), app.told()), (Place::Tree, None));
        }
    }
    app.wait_for_changes();
    assert_eq!(app.names(), before);

    folder.write("film.mp4", "film");
    app.select("film.mp4");
    app.keys("r z z enter");
    for _ in 0..2 {
        assert_eq!((app.selected().as_deref(), app.place()), (Some("zz.mp4"), Place::Tree));
        app.wait_for_changes();
    }
    assert!(!folder.path("film.mp4").exists());
    assert_eq!(fs::read_to_string(folder.path("zz.mp4")).unwrap(), "film");
    app.keys("r right lctrl+a z enter");
    assert_eq!(app.selected().as_deref(), Some("z"));

    // What was selected in a folder is still known under its new name.
    folder.write("folder.d/y", "");
    app.select("folder.d");
    app.go("right down left");
    app.keys("r n enter");
    assert!(folder.path("n/x").exists());
    app.go("right");
    assert_eq!((app.folder(), app.selected().as_deref()), (folder.path("n"), Some("y")));
    app.go("left");

    app.select("link.l");
    app.keys("r m enter");
    assert!(folder.path("m.l").is_symlink());

    app.keys("lctrl+f f a . t escape");
    assert_eq!(app.names(), ["a.tar.gz"]);
    app.keys("r b enter");
    assert_eq!((app.names().len(), app.selected()), (0, None));
    assert!(folder.path("b.gz").exists());
    app.key("r");
    assert_eq!(app.place(), Place::Tree);
    app.key("lctrl+f");

    app.select("none");
    app.move_to((700.0, 300.0));
    app.keys("r u");
    app.turn_wheel(-1.0);
    assert_eq!((app.line().as_str(), app.selected().as_deref()), ("u|", Some("none")));
    app.key("enter");
    assert_eq!(app.selected().as_deref(), Some("u"));
}

// Given: an item being renamed, in the middle and in a scrolled list, in a large and in a small window.
// Expected: its row has a frame instead of the mark, the icon and the line in the place of the name; a click in the row
// puts the cursor there. The other rows are as before.
#[test]
fn i__renamed_item_is_line_in_frame() {
    let names: Vec<String> = (10..40).map(|number| format!("{number}.txt")).collect();
    let folder = Folder::with(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut app = App::browse(&folder, "none");
    app.select("14.txt");
    let marked = app.shot();
    app.key("r");
    let shot = app.shot();
    // The fifth row of the column.
    let (left, top) = (524.0, 136.0 + 4.0 * 32.0);
    assert!(shot.is_same(&marked, (TREE.0, TREE.1.start..top)));
    assert!(shot.is_same(&marked, (TREE.0, top + 32.0..TREE.1.end)));
    for (color, places) in [
        (TEXT, [(-10.5, 16.0), (514.5, 16.0), (200.0, 0.5), (200.0, 31.5), (40.5, 7.5)]),
        (BACKGROUND, [(-9.5, 16.0), (513.5, 16.0), (200.0, 16.0), (200.0, 1.5), (40.5, 6.5)]),
    ] {
        places.iter().for_each(|(x, y)| assert_eq!(shot.at((left + x, top + y)), color, "{x} {y}"));
    }
    for (x, line) in [(40.0 + 9.272 * 3.0, "14.|txt"), (480.0, "14.txt|")] {
        app.click((left + x, top + 5.0));
        assert_eq!(app.line(), line);
    }
    app.key("escape");
    assert!(app.shot().is_same(&marked, TREE));

    app.select("30.txt");
    app.key("r");
    app.resize(400.0, 244.0);
    let shot = app.shot();
    let frame = (0..13).map(|row| 10.0 + row as f32 * 16.0).find(|top| shot.at((162.0, top + 4.5)) == TEXT);
    app.click((162.0 + 4.0 * 9.272 / 2.0, frame.unwrap() + 8.0));
    assert_eq!(app.line(), "30.t|xt");
}

// Given: the right button pressed and released on items of the open folder: on one that is not selected, on the
// selected one, on two different ones, beside them, in the left column; while a name is typed and a filter.
// Expected: a click on an item selects it and makes a line of its name, as the key does. The others do nothing.
#[test]
fn i__right_click_renames_item() {
    let folder = Folder::with(&["wd/a.a", "wd/b.b", "wd/c.c", "other/"]);
    let mut app = App::browse(&folder, "wd/none");
    let click = |app: &mut App, from: (f32, f32), to: (f32, f32)| {
        app.move_to(from);
        app.press(Right);
        app.move_to(to);
        app.release(Right);
    };
    for (number, line) in [(1, "[b].b"), (0, "[a].a"), (0, "[a].a"), (2, "[c].c")] {
        click(&mut app, row(number), row(number));
        assert_eq!((app.place(), app.line().as_str()), (Place::Rename, line));
        app.key("escape");
        assert_eq!(app.selected().as_deref(), Some(["a.a", "b.b", "c.c"][number]));
    }
    for (from, to) in [(row(0), row(1)), (row(5), row(5)), ((400.0, 152.0), (400.0, 152.0)), (FILTER, FILTER)] {
        click(&mut app, from, to);
        assert_eq!((app.place(), app.selected().as_deref()), (Place::Tree, Some("c.c")), "{from:?} {to:?}");
    }
    app.move_to(row(0));
    app.press(Right);
    app.click(row(1));
    assert_eq!((app.place(), app.selected().as_deref()), (Place::Tree, Some("b.b")));

    // On another item it leaves the name of the first, on the line itself it does nothing.
    click(&mut app, row(1), row(1));
    app.key("x");
    click(&mut app, row(1), row(1));
    assert_eq!(app.line(), "x|.b");
    click(&mut app, row(2), row(2));
    assert_eq!((app.line().as_str(), app.names().join(" ")), ("[c].c", "a.a b.b c.c".to_owned()));
    app.keys("z enter f z");
    click(&mut app, row(0), row(0));
    assert_eq!((app.line().as_str(), app.names().join(" ")), ("[z].c", "z.c".to_owned()));
}

/// The path in the description of an item in the trash.
fn described(trash: &Path, name: &str) -> String {
    let text = fs::read_to_string(trash.join(format!("info/{name}.trashinfo"))).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let ["[Trash Info]", path, date] = lines[..] else { panic!("{text}") };
    let told = Command::new("date").args(["+%s", "-d", date.strip_prefix("DeletionDate=").unwrap()]).output().unwrap();
    let told: u64 = String::from_utf8(told.stdout).unwrap().trim().parse().unwrap();
    assert!((0..60).contains(&(UNIX_EPOCH.elapsed().unwrap().as_secs() - told)), "{date}");
    path.strip_prefix("Path=").unwrap().to_owned()
}

// Given: files with difficult names, folders, links, items with one name twice; a trash that is not there yet and one
// that has something with that name; each moved to the trash with the key and `question.yes`.
// Expected: the tree asks about the selected item and does nothing until then. The item is in the trash of the user
// with a description that a file manager restores it by, and gone from the folder; the one that takes its place is
// selected.
#[test]
fn i__trash_takes_selected_item() {
    let long = "ы".repeat(127);
    let folder =
        Folder::with(&["wd/a/b/c", "wd/it's 100% ё.mp4", "wd/one", "wd/three", "wd/two", "aim", &format!("wd/{long}")]);
    symlink(folder.path("aim"), folder.path("wd/link")).unwrap();
    let mut app = App::browse(&folder, "wd/none");
    let (trash, wd) = (app.own.path("data/Trash"), folder.path("wd").to_str().unwrap().to_owned());

    app.select("one");
    app.key("d");
    assert_eq!((app.place(), app.told().as_deref()), (Place::Question, Some("move one to trash?")));
    app.wait_for_changes();
    assert!(!trash.exists() && folder.path("wd/one").exists());
    app.key("y");
    assert_eq!((app.place(), app.told()), (Place::Tree, None));
    assert_eq!(app.selected().as_deref(), Some("three"));
    assert!(!folder.path("wd/one").exists() && trash.join("files/one").is_file());
    assert_eq!(described(&trash, "one"), format!("{wd}/one"));
    for part in ["", "files", "info"] {
        assert_eq!(fs::metadata(trash.join(part)).unwrap().permissions().mode() & 0o777, 0o700, "{part}");
    }

    for (name, encoded) in [("a", "a"), ("it's 100% ё.mp4", "it%27s%20100%25%20%D1%91.mp4"), ("link", "link")] {
        app.select(name);
        app.keys("d enter");
        assert!(!app.names().contains(&name.to_owned()) && !is_there(&folder.path("wd").join(name)), "{name}");
        assert_eq!(described(&trash, name), format!("{wd}/{encoded}"));
    }
    assert!(trash.join("files/a/b/c").exists() && trash.join("files/link").is_symlink() && folder.path("aim").exists());

    // Another one with this name, then one that nothing describes.
    folder.write("wd/one", "second");
    fs::write(trash.join("files/two"), "not described").unwrap();
    for name in ["one", "two"] {
        app.select(name);
        app.keys("d y");
        assert_eq!(app.told(), None);
    }
    for (name, text) in [("one", ""), ("one.2", "second"), ("two", "not described")] {
        assert_eq!(fs::read_to_string(trash.join("files").join(name)).unwrap(), text);
    }
    assert_eq!(described(&trash, "one.2"), format!("{wd}/one"));
    assert_eq!(described(&trash, "two.2"), format!("{wd}/two"));
    assert!(!trash.join("info/two.trashinfo").exists());

    app.select(&long);
    app.keys("d y");
    assert_eq!(app.told(), None);
    let short = "ы".repeat(122);
    assert!(described(&trash, &short).ends_with(&"%D1%8B".repeat(127)) && trash.join("files").join(short).exists());

    assert_eq!(app.names(), ["three"]);
    app.keys("d y");
    assert_eq!((app.names().len(), app.selected()), (0, None));
    app.key("d");
    assert_eq!(app.place(), Place::Tree);
}

/// Runs this test again as the owner of a file system that is made for it alone by the script.
#[track_caller]
fn run_on_volume(test: &str, script: &str) {
    let folder = Folder::with(&["volume/"]);
    let script = format!(r#"{script} && exec "$0" "$@""#);
    let before = ["unshare", "--map-root-user", "--mount", "sh", "-c", &script];
    let written = run_alone(test, "PDPLAY_TEST_VOLUME", folder.path("volume").to_str().unwrap(), &before);
    assert!(written.as_ref().is_ok_and(|written| written.contains("1 passed")), "{written:?}");
}

fn volume() -> Option<PathBuf> {
    env::var_os("PDPLAY_TEST_VOLUME").map(PathBuf::from)
}

// Given: a folder on a file system of its own, mounted for this test only; at its top no trash, one for all users that
// is right, that has no sticky bit and that is a link, and one for this user that is a link.
// Expected: the item is in the trash of that file system, described by its path from the top. A trash that somebody
// could have put there is not used. An item of the first file system still goes to the trash of the user.
#[test]
fn i__trash_of_other_file_system_is_used() {
    let Some(volume) = volume() else {
        let script = r#"mount -t tmpfs none "$PDPLAY_TEST_VOLUME""#;
        return run_on_volume("i__trash_of_other_file_system_is_used", script);
    };
    let here = Folder::with(&["here"]);
    let (own, shared) = (volume.join(".Trash-0"), volume.join(".Trash"));
    fs::create_dir_all(volume.join("films/old")).unwrap();
    symlink(volume.join("films"), here.path("films")).unwrap();
    let mut app = App::browse(&here, "films/none");
    let mut put = |name: &str, trash: PathBuf, path: &str| {
        fs::write(volume.join("films/old").join(name), name).unwrap();
        app.go("right");
        assert_eq!(app.names(), [name]);
        app.keys("d y");
        assert_eq!(app.told(), None);
        assert_eq!(fs::read_to_string(trash.join("files").join(name)).unwrap(), name);
        assert_eq!(described(&trash, name), path);
        assert!(!app.own.path("data/Trash/info").join(format!("{name}.trashinfo")).exists());
        app.go("left");
    };
    let set_mode = |mode| fs::set_permissions(&shared, fs::Permissions::from_mode(mode)).unwrap();
    put("a b", own.clone(), "films/old/a%20b");
    assert_eq!(fs::metadata(&own).unwrap().permissions().mode() & 0o777, 0o700);
    fs::create_dir(&shared).unwrap();
    set_mode(0o777);
    put("not sticky", own.clone(), "films/old/not%20sticky");
    set_mode(0o1777);
    put("shared", shared.join("0"), "films/old/shared");
    fs::rename(&shared, volume.join("elsewhere")).unwrap();
    symlink(volume.join("elsewhere"), &shared).unwrap();
    put("link", own.clone(), "films/old/link");

    fs::rename(&own, volume.join("own")).unwrap();
    symlink(volume.join("own"), &own).unwrap();
    fs::write(volume.join("films/old/kept"), "").unwrap();
    app.go("right");
    app.keys("d y");
    assert_eq!(app.told().as_deref(), Some("Permission denied"));
    assert!(volume.join("films/old/kept").exists());

    let mut app = App::browse(&here, "none");
    app.select("here");
    app.keys("d y");
    assert!(app.own.path("data/Trash/files/here").exists());
}

// Given: an item renamed to the name of another: of a file, a folder with something in it, one that the filter hides, a
// link to nowhere, a second name of the same file; `question.yes` each time.
// Expected: the tree asks first and nothing is changed until then. The other item goes to the trash, this one gets the
// name. Nothing is ever overwritten.
#[test]
fn i__taken_name_is_asked_about() {
    let folder = Folder::with(&["full/inside", "file", "z hidden"]);
    symlink("nowhere", folder.path("link")).unwrap();
    for (count, taken) in ["file", "full", "link", "z hidden"].into_iter().enumerate() {
        folder.write("new", taken);
        let mut app = App::browse(&folder, "none");
        app.keys("f n escape");
        app.select("new");
        app.set_clipboard(taken);
        app.keys("r lctrl+v enter");
        assert_eq!((app.place(), app.told()), (Place::Question, Some(format!("{taken} exists, replace it?"))));
        app.wait_for_changes();
        assert_eq!(fs::read_to_string(folder.path("new")).unwrap(), taken);
        assert!(!app.own.path("data").exists());
        app.key(["y", "enter"][count % 2]);
        assert_eq!((app.place(), app.told()), (Place::Tree, None));
        assert!(!folder.path("new").exists());
        assert_eq!(fs::read_to_string(folder.path(taken)).unwrap(), taken);
        let trashed = app.own.path("data/Trash/files").join(taken);
        assert!(is_there(&trashed) && (taken != "full" || trashed.join("inside").exists()), "{taken}");
        app.key("lctrl+f");
        app.wait_for_changes();
        assert_eq!(app.names().iter().filter(|name| *name == taken).count(), 1);
    }

    fs::hard_link(folder.path("file"), folder.path("second")).unwrap();
    let mut app = App::browse(&folder, "none");
    app.select("file");
    app.set_clipboard("second");
    app.keys("r lctrl+v enter");
    assert_eq!(app.told().as_deref(), Some("second exists, replace it?"));
    app.key("y");
    assert!(app.own.path("data/Trash/files/second").exists() && folder.path("second").exists());
    assert!(!folder.path("file").exists());
}

// Given: a folder of a file system that does not tell the cases of letters apart, as on many USB sticks, mounted for
// this test only; items whose names are changed only in the case of their letters, and one whose name is taken there.
// Expected: they get the names without a question. The question is there only for the name of another item.
#[test]
fn i__case_of_letters_changes_everywhere() {
    let Some(volume) = volume() else {
        let script =
            r#"cd "$PDPLAY_TEST_VOLUME" && mount -t tmpfs -o casefold none . && cd "$PWD" && mkdir wd && chattr +F wd"#;
        return run_on_volume("i__case_of_letters_changes_everywhere", script);
    };
    let folder = volume.join("wd");
    ["film", "other"].iter().for_each(|name| fs::write(folder.join(name), name).unwrap());
    fs::create_dir(folder.join("some")).unwrap();
    assert!(folder.join("FILM").exists());
    let mut app = Setup::new(launch_in(&folder, "none")).config(all_items()).start();
    app.go("tab");
    for (name, new) in [("film", "Film"), ("some", "SOME")] {
        app.select(name);
        app.set_clipboard(new);
        app.keys("r lctrl+v enter");
        assert_eq!((app.told(), app.selected().as_deref()), (None, Some(new)));
    }
    let mut names: Vec<_> = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["Film", "SOME", "other"]);
    app.select("Film");
    app.set_clipboard("OTHER");
    app.keys("r lctrl+v enter");
    assert_eq!(app.told().as_deref(), Some("OTHER exists, replace it?"));
}

// Given: playing files of several kinds, also some that are read by parts or again from the beginning: a video, a file
// of joined parts, animated images; renamed, a folder above them renamed, moved to the trash, replaced by another.
// Expected: they play on, seek and repeat. Under the new name the file is still the current one: the tree selects it,
// the inspector names it and the next file is the one after it.
#[test]
fn i__file_plays_on_under_new_name() {
    for name in
        ["numbered_frames.mp4", "formats/mpeg2.ts", "animation.gif", "animation.webp", "formats/jpegxl_animated.jxl"]
    {
        let ending = name.rsplit('.').next().unwrap();
        let folder = Folder::with(&["wd/folder/", "wd/b"]);
        // The second one after itself, so that its time starts over.
        let content = fs::read(media(name)).unwrap().repeat(if ending == "ts" { 2 } else { 1 });
        folder.write(&format!("wd/folder/film.{ending}"), content);
        folder.copy(IMAGE, "wd/folder/p.png");
        let path = format!("folder/film.{ending}");
        let mut app = Setup::new(launch_in(&folder.path("wd"), &path)).config(all_items()).start();
        let plays_on = |app: &mut App| {
            let duration = app.player(|player| player.duration().unwrap());
            app.player(|player| player.set_repeats(true));
            for target in [duration * 0.8, 0.0, duration * 0.6] {
                app.seek(target);
                app.settle();
            }
            app.wait(duration * 0.6);
            assert!(app.has_file() && app.is_playing() && app.position() < duration * 0.5, "{name}");
        };
        let current = format!("new.{ending}");
        app.wait(0.1);
        let position = app.position();
        app.key("tab");
        app.expect_names(&[&format!("film.{ending}"), "p.png"]);
        app.keys("r n e w enter");
        assert!(position > 0.0 && app.position() >= position);
        for keys in ["", "tab tab"] {
            keys.split_whitespace().for_each(|key| app.go(key));
            assert_eq!(app.selected().as_deref(), Some(current.as_str()));
        }
        plays_on(&mut app);
        app.keys("tab i");
        app.wait_until(|app| {
            let named = |player: &pdplay::window::PlayerWindow, cx: &gpui::App| {
                let groups = &player.inspector().unwrap().read(cx).groups;
                groups.first().is_some_and(|group| group.rows[0].1 == current)
            };
            app.read(named)
        });

        app.keys("i tab");
        app.go("left");
        app.keys("r x enter tab");
        app.go("tab");
        assert_eq!((app.folder(), app.selected().as_deref()), (folder.path("wd/x"), Some(current.as_str())));
        plays_on(&mut app);

        app.keys("d y");
        assert!(app.own.path("data/Trash/files").join(&current).exists());
        plays_on(&mut app);
        folder.write(&format!("wd/x/{current}"), "");
        plays_on(&mut app);
        app.key("escape");
        app.key("lshift+.");
        app.wait_until(|app| app.file() == "p.png");
    }
}

// Given: both questions answered with each default key of `question.no`; other keys pressed while they stand.
// Expected: nothing has changed on the disk and in the tree. After the one about a name the line is there again with
// the typed text, its cursor and what can be undone. The other keys do nothing.
#[test]
fn i__no_leaves_everything_as_it_was() {
    let folder = Folder::with(&["a", "b", "c"]);
    let mut app = App::browse(&folder, "none");
    app.key("down");
    let before = app.shot();
    let is_same = |app: &mut App, other: &Shot| app.shot().is_same(other, other.whole());
    for no in ["n", "escape"] {
        app.key("d");
        let asked = app.shot();
        app.keys("lctrl+f up down left right space f r d tab lctrl+f backspace");
        assert!(is_same(&mut app, &asked));
        assert_eq!(app.told().as_deref(), Some("move b to trash?"));
        app.key(no);
        assert_eq!((app.place(), app.told()), (Place::Tree, None));
        assert!(is_same(&mut app, &before));

        app.keys("r x backspace c left");
        let typed = app.shot();
        app.key("enter");
        assert_eq!(app.told().as_deref(), Some("c exists, replace it?"));
        assert_eq!(app.selected().as_deref(), Some("b"));
        app.key(no);
        assert_eq!((app.place(), app.line().as_str()), (Place::Rename, "|c"));
        assert!(is_same(&mut app, &typed));
        app.key("lctrl+z");
        assert_eq!(app.line(), "x|");
        app.key("escape");
        assert!(is_same(&mut app, &before));
    }
    assert_eq!(app.names(), ["a", "b", "c"]);
    assert!(["a", "b", "c"].iter().all(|name| folder.path(name).exists()) && !app.own.path("data").exists());
}

// Given: a name being typed, a question about the trash and one about a taken name; clicks with both buttons on another
// item, the same item, the filter row, the left column, the picture and the panel.
// Expected: the name is left as it was and the question is answered with no, then the click does what it always does.
#[test]
fn i__click_elsewhere_is_no() {
    let folder = Folder::with(&["wd/a", "wd/b", "wd/c", "wd/d"]);
    folder.copy("audio_of_90_seconds.opus", "wd/z.opus");
    let config = Config { panel_mode_cycle: vec![Mode::Always], ..all_items() };
    let mut app = Setup::new(launch_in(&folder.path(""), "wd/z.opus")).config(config).start();
    let show_and = |app: &mut App, keys: &str| {
        while app.has_tree() {
            app.key("escape");
        }
        app.go("tab");
        app.select("b");
        app.keys(keys);
    };
    for start in ["r x", "d", "r c enter"] {
        for (at, place, selected) in [
            (row(2), Place::Tree, "c"),
            (FILTER, Place::Filter, "b"),
            ((400.0, 152.0), Place::Tree, "b"),
            ((100.0, 100.0), Place::Tree, "b"),
            (row(8), Place::Tree, "b"),
        ] {
            show_and(&mut app, start);
            app.click(at);
            assert_eq!((app.place(), app.told()), (place, None), "{start} {at:?}");
            assert_eq!(app.selected().as_deref(), Some(selected), "{start} {at:?}");
        }
        // The button of the panel that pauses.
        show_and(&mut app, start);
        let is_playing = app.is_playing();
        app.click((28.0, 700.0));
        assert_eq!((app.is_playing(), app.place()), (!is_playing, Place::Tree), "{start}");
        // On the line itself it stays, the question about the taken name goes before.
        app.keys(start);
        app.click_with(Right, row(1));
        let line = if start == "d" {
            "[b]"
        } else if start == "r x" {
            "x|"
        } else {
            "c|"
        };
        assert_eq!((app.place(), app.line().as_str()), (Place::Rename, line));
        app.click_with(Right, row(1));
        app.click_with(Right, row(3));
        assert_eq!((app.line().as_str(), app.names().len()), ("[d]", 5), "{start}");
        app.key("escape");
    }
    let names = ["a", "b", "c", "d", "z.opus"];
    assert!(app.names() == names && names.iter().all(|name| folder.path("wd").join(name).exists()));
    assert!(!app.own.path("data").exists());
}

// Given: an item that is renamed by others, then deleted by others, while its name is typed and while it is asked
// about.
// Expected: the line and the question stay with the item under its new name, and go when it does.
#[test]
fn i__what_is_asked_goes_with_its_item() {
    for start in ["r x", "d", "r z enter"] {
        let folder = Folder::with(&["m", "n", "z"]);
        let mut app = App::browse(&folder, "none");
        app.key("down");
        app.keys(start);
        let place = app.place();
        folder.write("a", "");
        fs::rename(folder.path("n"), folder.path("p")).unwrap();
        app.expect_names(&["a", "m", "p", "z"]);
        assert_eq!((app.place(), app.selected().as_deref()), (place, Some("p")), "{start}");
        if place == Place::Rename {
            assert_eq!(app.line(), "x|");
        } else {
            let told = if start == "d" { "move p to trash?" } else { "z exists, replace it?" };
            assert_eq!(app.told().as_deref(), Some(told));
        }
        fs::remove_file(folder.path("p")).unwrap();
        app.expect_names(&["a", "m", "z"]);
        assert_eq!((app.place(), app.selected().as_deref()), (Place::Tree, Some("z")), "{start}");

        // The first item is selected as long as nothing else was, but not when it is asked about.
        let mut app = App::browse(&folder, "none");
        app.keys(start);
        folder.write("0", "");
        app.expect_names(&["0", "a", "m", "z"]);
        assert_eq!((app.place(), app.selected().as_deref()), (place, Some("a")), "{start}");
    }
}

// Given: a folder that cannot be written to, names that cannot be, a trash that cannot be made, a very long reason;
// after each a key, a click or the wheel.
// Expected: the reason stands where the question does, cut in the middle when it does not fit. The next key or click
// takes it away and does what it always does; after a failed renaming the line is there again with the typed text.
#[test]
fn i__failure_is_told_in_place_of_question() {
    let folder = Folder::with(&["wd/a", "wd/b", "wd/c"]);
    let mut app = App::browse(&folder, "wd/none");
    let before = app.shot();
    let allow = |mode| fs::set_permissions(folder.path("wd"), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    let denied = Some("Permission denied");
    app.keys("d y");
    assert_eq!((app.told().as_deref(), app.place()), (denied, Place::Tree));
    assert!(fs::read_dir(app.own.path("data/Trash/info")).unwrap().next().is_none());
    let told = app.shot();
    assert!(told.is_same(&before, (TREE.0, TREE.1.start..551.0)));
    // From 12 on, where the question starts.
    let place = told.extent((514.0..1038.0, 554.0..602.0), BACKGROUND).unwrap();
    assert!((536.0..540.0).contains(&place[0]), "{place:?}");
    app.turn_wheel(-1.0);
    app.wait(3.0);
    assert_eq!(app.told().as_deref(), denied);
    app.key("up");
    assert_eq!((app.told(), app.selected().as_deref()), (None, Some("a")));

    app.keys("d y f");
    assert_eq!((app.told(), app.place()), (None, Place::Filter));
    app.keys("escape d");
    // The held key does not take it away.
    (0..2).for_each(|_| app.hold("y"));
    app.let_go("y");
    assert_eq!(app.told().as_deref(), denied);
    app.click(row(1));
    assert_eq!((app.told(), app.selected().as_deref()), (None, Some("b")));
    app.keys("d y");
    app.click(FILTER);
    assert_eq!((app.told(), app.place()), (None, Place::Filter));
    app.keys("escape d y");
    app.click_with(Middle, row(0));
    assert_eq!(app.told(), None);

    // The name it has already.
    app.keys("r enter");
    assert_eq!((app.told(), app.place()), (None, Place::Tree));
    app.keys("r x left enter");
    assert_eq!((app.told().as_deref(), app.line().as_str()), (denied, "|x"));
    app.key("y");
    assert_eq!((app.told(), app.line().as_str()), (None, "y|x"));
    allow(0o755);

    for (name, reason) in [
        ("a/b", r#""a/b" cannot be a name"#),
        ("a/", r#""a/" cannot be a name"#),
        ("..", r#"".." cannot be a name"#),
        (".", r#""." cannot be a name"#),
        ("", r#""" cannot be a name"#),
        (&"a".repeat(256), "File name too long"),
    ] {
        app.set_clipboard(name);
        app.key("lctrl+a");
        app.keys(if name.is_empty() { "backspace enter" } else { "lctrl+v enter" });
        assert_eq!((app.told().as_deref(), app.line()), (Some(reason), format!("{name}|")));
        app.wait_for_changes();
        assert_eq!(app.names(), ["a", "b", "c"]);
    }
    app.set_clipboard(&format!("{}/end", "a".repeat(200)));
    app.keys("lctrl+a lctrl+v enter");
    let shot = app.shot();
    let has_drawing = |x| shot.has_drawing((x, 554.0..600.0), BACKGROUND);
    assert!(has_drawing(985.0..1008.0) && !has_drawing(1008.5..1020.0));
    app.key("escape");
    assert_eq!((app.told(), app.place(), app.names().len()), (None, Place::Tree, 3));

    // The item with the taken name cannot be moved away.
    fs::remove_dir_all(app.own.path("data")).unwrap();
    app.own.write("data", "");
    app.select("a");
    app.keys("r b enter y");
    assert_eq!((app.told().as_deref(), app.line().as_str()), (Some("Not a directory"), "b|"));
    app.wait_for_changes();
    assert_eq!(app.names(), ["a", "b", "c"]);
}

// ---- how it looks

// Given: questions about a short and a very long name; the keys of the answers by default, others and none.
// Expected: the question stands in the place of the filter, the answers at the right with the first key of each
// before it, brighter. A long name is cut in the middle and ends 24 before them.
#[test]
fn i__question_shows_keys_and_cuts_name() {
    const LETTER: f32 = 9.272;
    let long = "abcdefghij".repeat(12);
    let folder = Folder::with(&["short", &long]);
    for (bind, answers) in [
        ("", ["y ", "n "]),
        (r#"{ "question.yes": ["ctrl+j", "f1"] }, { "question.no": "lshift+alt+k" }"#, ["ctrl+j ", "alt+lshift+k "]),
        (r#"{ "question.yes": null }, { "question.no": "0" }"#, ["", "0 "]),
    ] {
        let config =
            Config { tree_content_filter: vec![ContentFilter::All], ..bound("xkb", &format!(r#""list": [{bind}]"#)) };
        let mut app = Setup::new(launch_in(&folder.path(""), "none")).config(config).start();
        app.go("tab");
        // All of it counted from the left end of the row.
        let start = 484.0 - (answers.concat().len() + "yes   no".len()) as f32 * LETTER;
        for (name, is_cut) in [("short", false), (&long, true)] {
            app.select(name);
            app.key("d");
            let shot = app.shot();
            let part = |from: f32, to: f32| (524.0 + from..524.0 + to, 560.0..600.0);
            let [from, _, to, _] = shot.extent(part(0.0, start - 4.0), BACKGROUND).unwrap().map(|edge| edge - 524.0);
            assert_near(from.into(), 12.0, 2.0);
            let end = if is_cut { start - 24.0 } else { 12.0 + "move short to trash?".len() as f32 * LETTER };
            assert!((end - 1.2 * LETTER..=end + 0.5).contains(&to), "{to} {end}");
            let [from, _, to, _] = shot.extent(part(start - 4.0, 496.0), BACKGROUND).unwrap().map(|edge| edge - 524.0);
            assert_near(from.into(), start.into(), 2.0);
            assert_near(to.into(), 484.0, 2.0);
            let yes = start + answers[0].len() as f32 * LETTER;
            let no = yes + 6.0 * LETTER;
            assert!((0x60..=DIM[1]).contains(&shot.brightest(part(yes, yes + 3.0 * LETTER))));
            assert_eq!(shot.brightest(part(no, no + (answers[1].len() - 1) as f32 * LETTER)), TEXT[1]);
            assert!(answers[0].is_empty() || shot.brightest(part(start, yes - LETTER)) == TEXT[1]);
            app.click((400.0, 300.0));
        }
    }
}

// Given: a sound file in a folder with others, open; the selection moved off it and back, the file renamed, the tree
// opened in a folder beside it and in the one above; an error screen over a file that is there.
// Expected: the mark is at the file and nowhere else, in both columns, also when it is selected; a file that did not
// open has none.
#[test]
fn i__open_file_is_marked() {
    let folder = Folder::with(&["b/", "broken.mp4"]);
    ["a.flac", "c.flac"].iter().for_each(|name| folder.copy("audio.flac", name));
    let mut app = App::browse(&folder, "c.flac");
    let marks = |app: &mut App, in_parent: bool| -> Vec<usize> {
        let shot = app.shot();
        (0..8).filter(|number| has_mark(&shot, *number, in_parent)).collect()
    };
    // b, a.flac, broken.mp4, c.flac
    for name in ["c.flac", "a.flac"] {
        app.select(name);
        assert_eq!((marks(&mut app, false), marks(&mut app, true)), (vec![3], vec![]), "{name}");
    }
    app.select("b");
    app.go("right");
    assert_eq!((marks(&mut app, false), marks(&mut app, true)), (vec![], vec![3]));
    app.go("left");
    app.select("c.flac");
    app.keys("r lctrl+a 0 . f l a c enter");
    app.wait_until(|app| app.names().contains(&"0.flac".to_owned()));
    app.wait_for_changes();
    let place = app.names().iter().position(|name| name == "0.flac").unwrap();
    assert_eq!(marks(&mut app, false), [place]);

    let mut app = App::browse(&folder, "broken.mp4");
    assert!(marks(&mut app, false).is_empty());
}

// Given: the cursor over the items of both columns, over the selected one, below them all, and moved with the tree
// hidden.
// Expected: only an item of the open folder that is not selected is highlighted, along its whole row.
#[test]
fn i__item_under_cursor_is_highlighted() {
    let folder = Folder::with(&["wd/a", "wd/b", "wd/c", "x"]);
    let mut app = App::browse(&folder, "wd/none");
    let lit = |app: &mut App, x: [f32; 2]| -> Vec<usize> {
        let shot = app.shot();
        let is_lit = |number: &usize| {
            let ends = x.map(|x| shot.at((x, row(*number).1 + 14.0)) == RAISED);
            assert_eq!(ends[0], ends[1]);
            ends[0]
        };
        (0..5).filter(is_lit).collect()
    };
    let (parent, open) = ([242.0, 511.0], [514.0, 1038.0]);
    for (at, expected) in
        [(row(1), vec![1]), (row(2), vec![2]), (row(0), vec![]), (row(3), vec![]), ((300.0, 184.0), vec![])]
    {
        app.move_to(at);
        // The open folder is always highlighted in the left column.
        assert_eq!((lit(&mut app, open), lit(&mut app, parent)), (expected, vec![0]), "{at:?}");
    }
}

// Given: names that fit exactly, are longer by one character and are much longer, in both columns.
// Expected: the long ones keep their beginning and end around "…" and take no more place than those that fit.
#[test]
fn i__long_name_is_cut_in_middle() {
    // The rows of the right column fit 47 characters, those of the left one 20.
    for (start, end, fits) in [(564.0, 1008.0, 47), (300.0, 488.0, 20)] {
        let shot = |name: &str| {
            let path = if fits == 20 { format!("{name}/a") } else { format!("a/{name}") };
            App::browse(&Folder::with(&[&path]), &path).shot()
        };
        let (first, last) = ("b".repeat(fits / 2), "e".repeat((fits - 1) / 2));
        let cut = shot(&format!("{first}…{last}"));
        let mark = cut.at((end + 5.0, 152.0));
        assert!(!cut.has_drawing((end..end + 6.0, 140.0..164.0), mark), "the name goes on to the edge");
        for (middle, is_cut) in [("xx", true), (&*"x".repeat(50), true), ("x", false)] {
            let is_same = shot(&format!("{first}{middle}{last}")).is_same(&cut, (start..end, 137.0..167.0));
            assert_eq!(is_same, is_cut, "{middle}");
        }
    }
}

// Given: windows lower, narrower and larger than the tree.
// Expected: the box is in the middle and keeps its proportions; everything in it, and the place of the filter, gets
// smaller with it. It never gets larger than in the mockup.
#[test]
fn i__tree_gets_smaller_in_small_window() {
    // In a folder of its own, or the left column shows what other tests have made.
    let folder = Folder::with(&["in/b"]);
    folder.copy("audio.flac", "in/a");
    for (width, height, scale) in
        [(1000.0, 244.0, 0.5), (400.0, 600.0, 0.5), (600.0, 366.0, 0.75), (1600.0, 1000.0, 1.0)]
    {
        let mut app = Setup::new(launch_in(&folder.path("in"), "a")).config(all_items()).size(width, height).start();
        app.go("tab");
        let shot = app.shot();
        let (left, top) = ((width - 800.0 * scale) / 2.0, (height - 488.0 * scale) / 2.0);
        let at = |x: f32, y: f32| (left + x * scale, top + y * scale);
        // Its edges, then the mark of the first row and what lies around it.
        for (x, y, color) in [
            (4.0, 244.0, BACKGROUND),
            (796.0, 244.0, SURFACE),
            (400.0, 4.0, SURFACE),
            (400.0, 482.0, BACKGROUND),
            (770.0, 36.0, TEXT),
            (796.0, 36.0, TEXT),
            (770.0, 57.0, SURFACE),
        ] {
            assert_color(shot.at(at(x, y)), color);
        }
        // The window is darker there because of the shadow.
        assert!(left < 4.0 || shot.at(at(-4.0, 244.0))[1] < BACKGROUND[1]);
        assert!(top < 4.0 || shot.at(at(400.0, -4.0))[1] < BACKGROUND[1]);
        for (y, place) in [(440.0, Place::Filter), (432.0, Place::Tree)] {
            app.click(at(700.0, y));
            assert_eq!(app.place(), place);
        }
    }
}
