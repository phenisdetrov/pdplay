# About

- What it is: a viewer for video, audio and images that replaces a separate program for each. Its purpose is to take the mental load off: nothing to switch, nothing to relearn when the file type changes
- How to run it: once, build ffmpeg with `third_party/ffmpeg/build.sh` (a few minutes; needs gcc, make, python3 and ninja, downloads the pinned sources). Then `cargo build --release` and `target/release/pdplay play path/to/file`; without `play` it opens a window without a file. All commands are in stdd/specification/interface__terminal.md
- To quit: `q` while a file is open. `all.quit` works everywhere except while typing into the filter or a name, but has no key until one is given in the settings
- Zoom: a video or image fills its place in the window. The wheel zooms around the cursor, the held middle button moves the picture, a click of the middle button fits it into its place again
- The panel: `o` shows and hides it, `p` switches to the next one of its modes. `panelModeCycle` in the settings lists the modes, the first one is used at start: in `toggle` only `o` shows and hides the panel, in `always` it stays, in `hover` it appears under the cursor
- The time: the position and the duration are on the panel after the buttons, the time under the cursor is above the timeline
- The mouse cursor hides when it has not moved for 1 second
- The sliders of the panel: a click with the right button on the volume or the speed sets it to `defaultVolume` or `defaultSpeed` of the settings
- Other files of the folder: the previous and next buttons of the panel, `shift+,` and `shift+.`. They go through the files that the player can open, in the order of the file tree, whatever that shows
- Frame by frame: `.` shows the next frame and `,` the previous one, both pause; held, they go on
- The pipette: `c` shows a box with the pixels under the cursor and their color, a click copies the color as `RRGGBB`, of a file with an alpha channel as `RRGGBBAA` without the background, and closes the pipette, `c` or `escape` closes it without copying
- The inspector: `i` shows a box with what the file consists of, its EXIF and its tags, the wheel over it scrolls it, `i` or `escape` hides it
- The bitrate: `g` shows and hides a strip at the top of the window with the bitrate of the 60 seconds before the current position, where they were played, all streams of the file together, as one graph; `bitrateUnit` in the settings tells whether bitrates are in bits or in bytes
- The file tree: `tab` shows and hides it, `escape` hides it too, the arrows or `h` `j` `k` `l` move through it, `enter` opens the selected file, `f` types into the filter, `enter` or `escape` stops typing, `x` resets the filter. `s` switches what the tree shows: everything, everything but the hidden items, or only folders and what the player can open; `treeContentFilter` in the settings lists these, the first one is used at start. `g` opens the home folder, or goes through the folders of `gotoPath` in the settings. `r` or a click with the right button renames the selected item (`enter` applies, `escape` cancels), `d` moves it to the trash of the system, from where a file manager can restore it. The tree asks before that and before a name that is taken replaces another item, which goes to the trash then: `y` or `enter`, `n` or `escape`. Nothing is overwritten. A line that is typed into works like a text field in Chrome: `ctrl` and the arrows move by words, `alt` and the arrows by words between spaces, `ctrl+q` and `ctrl+e` to the beginning and the end, `shift` selects, `shift+backspace` deletes forward, `ctrl+x` only deletes and leaves the clipboard as it was. Its keys are the actions of `line` in the settings, how it behaves is in stdd/specification/interface__line.md. What changes in the shown folders changes in the tree by itself. The wheel moves the selection too; a click selects an item, a click on the selected one opens it. `treeInOpen` in the settings tells whether going into a file opens it. How it behaves is in stdd/specification/interface__tree.md
- Transparent parts of a video or image: `b` switches the background under them. `background` in the settings lists the backgrounds, the first one is used at start
- The formats that are sure to play are in stdd/specification/media__formats.md. Text in an SVG is drawn with the fonts of the system
- Themes: `t` switches to the next one. They are listed in the settings, `dark` and `light` by default, eight colors each, the first one is used at start
- Settings: `config.json`, read at start: `behaviour` holds the settings, `bind` the key bindings, `theme` the colors; every setting and binding may be left out. A binding is an action and its keys: `{ "player.quit": "q" }`, `{ "player.seekForward": ["l", "right"] }`, or `null` for none; these keys replace the default ones of the action. The actions are in stdd/specification/interface__actions.md, the names of the keys in stdd/specification/interface__keys.md. The places it is looked for in are in stdd/specification/base__config.md; `-c path/to/config.json` gives another file. `pdplay config print` shows every setting with its default and every default binding, each with a description, `pdplay config write path/to/config.json` writes the same to a file
- How to run the tests: `cargo test`. They open no windows and play no sound, but need a GPU. With `PDPLAY_TEST_CARD=off` videos are decoded on the processor instead of the graphics card

## How it is built

- `engine/` opens files and plays them, and knows nothing about windows. A file is opened (`file.rs`) as a track of pictures and a track of sound (`track.rs`), and everything that ffmpeg plays reaches any place in the same way (`stream.rs`). `playback/` reads the tracks into a film and a line around the position, and one clock tells which part of both is due
- `src/` is the window. `window.rs` holds what is open and what lies over what, and gives each key and each movement of the mouse to the part it is for; every other part draws itself on a sheet with the coordinates of its mockup (`sheet.rs`)
- Each file begins with what it is for, and a file of tests has the name of its part of the specification. The names in the specification, the code and the tests are the same

## Principles

- Same enough, but clean: more alike than separate programs, cleaner than one player that shows everything for every file
- A viewer, not a library: it does not manage or present collections
- No stored state: the player remembers nothing between launches
- No imposed cleverness: it does not guess for the user; where two behaviors are both reasonable, the config chooses
