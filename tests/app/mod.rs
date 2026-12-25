//! A window that is drawn by the graphics card and read back. What the user does and the time are simulated, sound goes
//! into a buffer.
//!
//! Nothing here asks the window to draw: what changes in it has to be seen without that.

mod keys;
mod shot;
mod typing;

pub use keys::{code, keymap};
pub use shot::*;

use crate::support::{Folder, Output, media};
use gpui::*;
use gpui_platform_linux::RawKey;
use pdplay::{
    actions::Place,
    config::Config,
    files::Trash,
    launch::Launch,
    opening::{Open, Opening},
    panel::Mode,
    screen::Screen,
    sheet::Assets,
    tree::Tree,
    window::{PlayerWindow, initial_settings},
};
use pdplay_engine::{
    error::Error,
    ffmpeg::{Card, WORTH_THE_CARD},
    file::{self, Opened},
    playback::{Player, Settings},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use xkbcommon::xkb::State;

pub const WIDTH: f32 = 1280.0;
pub const HEIGHT: f32 = 720.0;
/// Where the panel begins in a window of that size.
pub const PANEL: f32 = HEIGHT - 52.0;
/// The same for a file without a timeline.
pub const PANEL_OF_IMAGE: f32 = HEIGHT - 40.0;

/// How high the panel is.
pub fn panel_of(player: &Player) -> f32 {
    if player.is_still() { 40.0 } else { 52.0 }
}

/// Reads a config where only the home folder is known, which is this one.
pub fn parse_at(home: &Path, text: &str) -> Result<Config, String> {
    Config::parse(text, |name| (name == "HOME").then(|| home.into()))
}

/// The same with a home folder that nothing depends on.
pub fn parse(text: &str) -> Result<Config, String> {
    parse_at(&media(""), text)
}

/// What the player starts with when there is no config.
pub fn usual() -> Config {
    parse("{}").unwrap()
}

/// A config with these entries of `behaviour`.
pub fn behaviour(entries: &str) -> Config {
    parse(&format!(r#"{{ "behaviour": [{entries}] }}"#)).unwrap()
}

/// The same config, but nothing lies over the picture that a test has not asked for: neither a panel at start nor
/// anything that tells of the pressed keys.
pub fn bare(config: Config) -> Config {
    let nothing = Duration::ZERO;
    Config { panel_active_on_startup: false, message_timeout: nothing, osd_timeout: nothing, ..config }
}

/// The panel is always there, until its mode is switched.
const ALWAYS: &str = r#"{ "panelModeCycle": ["always", "toggle", "hover"] }"#;

/// The panel is always there.
pub fn always() -> Config {
    bare(behaviour(ALWAYS))
}

/// The panel appears under the cursor, until its mode is switched.
pub fn hover() -> Config {
    bare(behaviour(r#"{ "panelModeCycle": ["hover", "always", "toggle"] }"#))
}

/// With the panel always there, `resolveBy`, and the rest of `bind`.
pub fn bound(by: &str, bind: &str) -> Config {
    bare(parse(&format!(r#"{{ "bind": {{ "resolveBy": "{by}", {bind} }}, "behaviour": [{ALWAYS}] }}"#)).unwrap())
}

/// The file tree shows everything.
pub fn all_items() -> Config {
    bare(behaviour(r#"{ "treeContentFilter": ["all"] }"#))
}

/// What the player gets when it is launched in this folder with this path.
pub fn launch_in(folder: &Path, path: &str) -> Launch {
    Launch { wd: folder.to_owned(), path: Some(path.into()), subtitles: Vec::new() }
}

/// Without the graphics card, everything goes as on a computer whose card does not decode.
pub fn has_card() -> bool {
    std::env::var_os("PDPLAY_TEST_CARD").is_none_or(|value| value != "off")
}

/// What pictures are decoded on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Videos of any size.
    Card,
    Processor,
    /// As the player chooses.
    Either,
}

type Change = Arc<dyn Fn(&Path) -> Result<Box<dyn FnOnce(Opened) -> Opened>, Error> + Send + Sync>;

/// How a window is made.
pub struct Setup {
    launch: Launch,
    config: Config,
    size: (f32, f32),
    output: Output,
    on: On,
    /// How long it takes to ask the file for anything, in seconds.
    asking: f64,
    /// Gets the path before it is opened and changes what comes out.
    change: Change,
    /// The file of the launch has failed with this.
    error: Option<Error>,
}

impl Setup {
    pub fn new(launch: Launch) -> Self {
        let (output, change) = (Output::new(true, None), Arc::new(|_: &Path| Ok(Box::new(|opened| opened) as Box<_>)));
        Self { launch, config: always(), size: (WIDTH, HEIGHT), output, on: On::Card, asking: 0.0, change, error: None }
    }

    /// Of a file from tests/media.
    pub fn of(name: &str) -> Self {
        Self::new(Launch { wd: media(""), path: Some(media(name)), subtitles: Vec::new() })
    }

    pub fn config(self, config: Config) -> Self {
        Self { config, ..self }
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        Self { size: (width, height), ..self }
    }

    pub fn on(self, on: On) -> Self {
        Self { on, ..self }
    }

    pub fn asking(self, asking: f64) -> Self {
        Self { asking, ..self }
    }

    pub fn change(self, change: impl Fn(Opened) -> Opened + Clone + Send + Sync + 'static) -> Self {
        Self { change: Arc::new(move |_| Ok(Box::new(change.clone()))), ..self }
    }

    /// Does this before a file is opened, which fails when this does.
    pub fn before(self, before: impl Fn(&Path) -> Result<(), Error> + Send + Sync + 'static) -> Self {
        Self { change: Arc::new(move |path| before(path).map(|()| Box::new(|opened| opened) as Box<_>)), ..self }
    }

    /// Waits until the file is open.
    pub fn start(self) -> App {
        let mut app = self.start_at_once();
        app.settle();
        app
    }

    pub fn start_at_once(self) -> App {
        let Self { launch, config, size: (width, height), output, on, asking, change, error } = self;
        let (time, card) = (Arc::new(Mutex::new(0.0)), Arc::new(Mutex::new(None)));
        let (now, sound, offered) = (time.clone(), Arc::new(output.clone()), card.clone());
        let open: Open = Arc::new(move |held, settings, card, stop| {
            let path = std::fs::read_link(held.path()).unwrap();
            let change = change(&path)?;
            let card = || {
                let mut card = card().filter(|_| has_card() && on != On::Processor)?;
                card.smallest = if on == On::Either { WORTH_THE_CARD } else { 0 };
                offered.lock().unwrap().insert(card).clone().into()
            };
            let (opened, now) = (change(file::open(held, &card, stop)?), now.clone());
            let time = move || {
                let mut now = now.lock().unwrap();
                *now += asking;
                *now
            };
            Player::start(opened, settings, sound.clone(), Arc::new(time), stop)
        });
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("monospace")),
            Arc::new(Assets),
            gpui_platform::current_headless_renderer,
        );
        let own = Folder::new();
        let trash = Trash(Some(own.path("data/Trash")));
        let opening = match error {
            Some(error) => Some(Err(error)),
            None => Opening::start(&launch, initial_settings(&config), &open),
        };
        let window = cx.open_window(size(px(width), px(height)), |window, cx| {
            cx.new(|cx| PlayerWindow::new(launch, opening, config, trash, open, window, cx))
        });
        let mut app = App {
            cx,
            window: window.unwrap(),
            card,
            time,
            output,
            size: (width, height),
            cursor: point(px(-1.0), px(-1.0)),
            held: None,
            signs: State::new(&keymap("us", "")),
            own,
            heard: Vec::new(),
        };
        app.raw_key_at_once(RawKey::Keymap(keymap("us", "")));
        app.raw_key_at_once(RawKey::Focused(Vec::new()));
        app
    }
}

pub struct App {
    cx: HeadlessAppContext,
    window: WindowHandle<PlayerWindow>,
    /// The one that was offered for the file that was opened last.
    card: Arc<Mutex<Option<Card>>>,
    time: Arc<Mutex<f64>>,
    pub output: Output,
    size: (f32, f32),
    cursor: Point<Pixels>,
    /// The button that GPUI believes to be held.
    held: Option<MouseButton>,
    /// What the keys give now.
    signs: State,
    /// Has `data/Trash`, the trash.
    pub own: Folder,
    /// Everything that the sound card has got.
    pub heard: Vec<f32>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.output.disappear();
        // GPUI does not let go of what is in an open window.
        let _ = self.cx.update_window(self.window.into(), |_, window, _| window.remove_window());
        self.cx.run_until_parked();
    }
}

impl App {
    /// Opens a file from tests/media in a window of 1280x720 with the panel always there.
    pub fn open(name: &str) -> Self {
        Setup::of(name).start()
    }

    /// The same with this config.
    pub fn open_with(name: &str, config: Config) -> Self {
        Setup::of(name).config(config).start()
    }

    pub fn without_file() -> Self {
        Setup::new(Launch { wd: "/home/user".into(), path: None, subtitles: Vec::new() }).start()
    }

    /// The error screen, as if `function` had returned this.
    pub fn failed(returned: &str) -> Self {
        Self::failed_at(Launch { wd: "/home/user".into(), path: Some("a.mp4".into()), subtitles: Vec::new() }, returned)
    }

    pub fn failed_at(launch: Launch, returned: &str) -> Self {
        Setup { error: Some(Error::new("function", returned)), ..Setup::new(launch) }.start()
    }

    // ---- the window

    /// Whether it is gone. The player ends with it.
    pub fn has_quit(&mut self) -> bool {
        self.cx.update_window(self.window.into(), |_, _, _| ()).is_err()
    }

    /// Waits until the file is open and enough of it is decoded, then draws. Simulated time stands still.
    #[track_caller]
    pub fn settle(&mut self) {
        let start = Instant::now();
        while !self.is_settled() {
            assert!(start.elapsed() < Duration::from_secs(20), "the file does not get ready");
            thread::sleep(Duration::from_micros(500));
            self.draw();
        }
    }

    fn is_settled(&mut self) -> bool {
        self.draw();
        self.read(|player, _| match player.player() {
            Some(player) => player.is_ready() || player.has_ended(),
            None => player.screen().is_some(),
        })
    }

    /// A frame of the screen passes.
    pub fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx.update_window(self.window.into(), |_, window, cx| window.simulate_next_frame(cx)).unwrap();
        self.cx.run_until_parked();
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        self.size = (width, height);
        let resize = |_: AnyView, window: &mut Window, cx: &mut gpui::App| {
            window.resize(size(px(width), px(height)));
            window.bounds_changed(cx);
        };
        self.cx.update_window(self.window.into(), resize).unwrap();
        self.settle();
    }

    /// Lets the given number of seconds pass, by a hundredth after the other.
    #[track_caller]
    pub fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 100.0).round() as usize {
            self.settle();
            self.pass();
            self.cx.advance_clock(Duration::from_millis(10));
        }
        self.settle();
    }

    /// A hundredth of a second passes for the file, but the window does not draw.
    pub fn pass(&mut self) {
        *self.time.lock().unwrap() += 0.01;
        self.heard.extend(self.output.play(0.01));
    }

    /// Lets time pass until this is so, for what depends on other threads.
    #[track_caller]
    pub fn wait_until(&mut self, mut is_so: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !is_so(self) {
            assert!(start.elapsed() < Duration::from_secs(10), "it has not come to this");
            thread::sleep(Duration::from_millis(2));
            self.wait(0.01);
        }
    }

    /// How often the window finds that it has to be drawn again while this is done.
    #[track_caller]
    pub fn draws(&mut self, act: impl FnOnce(&mut Self)) -> usize {
        let count = Arc::new(AtomicUsize::new(0));
        let (counted, window) = (count.clone(), self.window);
        let counting = self.cx.update(|cx| {
            let count = move |_, _: &mut gpui::App| _ = counted.fetch_add(1, Ordering::Relaxed);
            cx.observe(&window.entity(cx).unwrap(), count)
        });
        act(self);
        drop(counting);
        count.load(Ordering::Relaxed)
    }

    /// The loudest that is heard in the next seconds.
    #[track_caller]
    pub fn loudness(&mut self, seconds: f64) -> f32 {
        self.heard.clear();
        self.wait(seconds);
        self.heard.iter().fold(0.0, |loudest, sample| loudest.max(sample.abs()))
    }

    // ---- what is in it

    pub fn window<R>(
        &mut self,
        change: impl FnOnce(&mut PlayerWindow, &mut Window, &mut Context<PlayerWindow>) -> R,
    ) -> R {
        self.cx
            .update_window(self.window.into(), |view, window, cx| {
                view.downcast::<PlayerWindow>().unwrap().update(cx, |player, cx| change(player, window, cx))
            })
            .unwrap()
    }

    pub fn read<R>(&mut self, read: impl FnOnce(&PlayerWindow, &gpui::App) -> R) -> R {
        self.window(|player, _, cx| read(player, cx))
    }

    #[track_caller]
    pub fn player<R>(&mut self, read: impl FnOnce(&Player) -> R) -> R {
        self.read(|player, _| read(player.player().expect("no file is open")))
    }

    #[track_caller]
    pub fn seek(&mut self, seconds: f64) {
        self.window(|player, _, cx| {
            player.player().expect("no file is open").seek(seconds);
            cx.notify();
        });
    }

    #[track_caller]
    pub fn screen<R>(&mut self, read: impl FnOnce(&Screen, &Window, &gpui::App) -> R) -> R {
        self.window(|player, window, cx| read(player.screen().expect("a file is open").read(cx), window, cx))
    }

    #[track_caller]
    pub fn tree<R>(&mut self, read: impl FnOnce(&Tree) -> R) -> R {
        self.read(|player, cx| read(player.tree().expect("there is no tree").read(cx)))
    }

    /// The names in the right column of the file tree.
    #[track_caller]
    pub fn names(&mut self) -> Vec<String> {
        self.tree(|tree| tree.names().map(str::to_owned).collect())
    }

    /// Waits until these are there and no others: folders are read by another thread.
    #[track_caller]
    pub fn expect_names(&mut self, names: &[&str]) {
        let start = Instant::now();
        while self.names() != names {
            assert!(start.elapsed() < Duration::from_secs(10), "{:?} instead of {names:?}", self.names());
            thread::sleep(Duration::from_millis(1));
            // The watch gathers changes for a while.
            self.cx.advance_clock(Duration::from_millis(10));
            self.settle();
        }
    }

    /// Shows the tree, which shows everything here, and waits until it has read both folders.
    #[track_caller]
    pub fn browse(folder: &Folder, path: &str) -> Self {
        let mut app = Setup::new(launch_in(&folder.path(""), path)).config(all_items()).start();
        app.go("tab");
        app
    }

    /// Presses these keys. After each both columns get everything that is on the disk, so there must be no filter.
    #[track_caller]
    pub fn go(&mut self, keys: &str) {
        let count = |path: &Path| std::fs::read_dir(path).map_or(0, Iterator::count);
        for key in keys.split(' ') {
            self.key(key);
            let is_read = |tree: &Tree| {
                let above = tree.path().parent().map_or(0, count);
                tree.names().count() == count(tree.path()) && tree.parent_names().count() == above
            };
            self.wait_until(|app| !app.has_tree() || app.tree(is_read));
        }
    }

    /// Long enough for the tree to be told of what has changed on the disk.
    pub fn wait_for_changes(&mut self) {
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(5));
            self.wait(0.01);
        }
    }

    /// The question of the tree, or why something failed.
    #[track_caller]
    pub fn told(&mut self) -> Option<String> {
        self.tree(|tree| tree.told().map(|parts| parts.concat()))
    }

    /// The path of the open folder.
    #[track_caller]
    pub fn folder(&mut self) -> PathBuf {
        self.tree(|tree| tree.path().to_owned())
    }

    /// The name of the selected item there.
    #[track_caller]
    pub fn selected(&mut self) -> Option<String> {
        self.tree(|tree| tree.selected().map(|item| item.label.clone()))
    }

    /// Goes with the keys to the item with this name.
    #[track_caller]
    pub fn select(&mut self, name: &str) {
        self.wait_until(|app| app.names().iter().any(|item| item == name));
        let names = self.names();
        let place = |name: &str| names.iter().position(|item| item == name).unwrap();
        let (from, to) = (place(&self.selected().unwrap()), place(name));
        (to..from).for_each(|_| self.key("up"));
        (from..to).for_each(|_| self.key("down"));
        assert_eq!(self.selected().unwrap(), name);
    }

    pub fn has_file(&mut self) -> bool {
        self.read(|player, _| player.player().is_some())
    }

    pub fn has_tree(&mut self) -> bool {
        self.read(|player, _| player.tree().is_some())
    }

    /// Who has the keyboard.
    pub fn place(&mut self) -> Place {
        self.read(PlayerWindow::place_of_keyboard)
    }

    /// What the OSD says.
    pub fn osd(&mut self) -> Option<String> {
        self.read(|player, _| player.osd().map(|osd| osd.text.clone()))
    }

    /// The pressed key as the panel shows it, if there is a panel.
    pub fn message(&mut self) -> Option<String> {
        self.read(|player, _| player.message().map(|(key, action)| format!("{key}: {action}")))
    }

    pub fn panel_mode(&mut self) -> Mode {
        self.read(|player, cx| player.panel().read(cx).mode())
    }

    /// The name of the file that the window was given last.
    pub fn file(&mut self) -> String {
        self.read(|player, _| player.path().unwrap().file_name().unwrap().to_str().unwrap().to_owned())
    }

    pub fn position(&mut self) -> f64 {
        self.player(Player::position)
    }

    pub fn is_playing(&mut self) -> bool {
        self.player(Player::is_playing)
    }

    #[track_caller]
    pub fn settings(&mut self) -> Settings {
        self.player(Player::settings)
    }

    /// In percent.
    pub fn volume(&mut self) -> f64 {
        (self.settings().volume * 100.0).round()
    }

    pub fn speed(&mut self) -> f64 {
        self.settings().speed
    }

    /// What the picture that is shown was decoded on.
    pub fn decoded_on(&mut self) -> On {
        let is_on_card = self.player(|player| player.picture().unwrap().pixels().unwrap().card.is_some());
        if is_on_card { On::Card } else { On::Processor }
    }

    /// The card that was offered for the file.
    pub fn card(&self) -> Card {
        self.card.lock().unwrap().clone().expect("there is no card")
    }

    /// From now on the card decodes nothing.
    pub fn lose_card(&self) {
        self.card().lose();
    }

    // ---- what is seen

    /// When everything for this moment is there.
    #[track_caller]
    pub fn shot(&mut self) -> Shot {
        self.settle();
        self.shot_at_once()
    }

    pub fn shot_at_once(&mut self) -> Shot {
        self.draw();
        let image = self.cx.capture_screenshot(self.window.into()).unwrap();
        Shot::new(image, self.size)
    }

    fn debug_state(&mut self) -> serde_json::Value {
        self.cx.update(|cx| cx.debug_state())
    }

    /// What the cursor looks like.
    pub fn cursor(&mut self) -> String {
        self.debug_state()["windows"][0]["cursor_style"].as_str().unwrap_or("Arrow").to_owned()
    }

    pub fn has_cross(&mut self) -> bool {
        self.cursor() == "Crosshair"
    }

    /// Whether the cursor is seen.
    pub fn has_cursor(&mut self) -> bool {
        self.debug_state()["cursor_visible"] == true
    }

    // ---- the clipboard and other programs

    pub fn set_clipboard(&mut self, text: &str) {
        self.cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
    }

    pub fn clipboard(&mut self) -> Option<String> {
        self.cx.update(|cx| cx.read_from_clipboard()).and_then(|item| item.text())
    }

    /// Drags files from outside to a point of the window and drops them there. Does not wait until one is open.
    pub fn drop_at_once(&mut self, (x, y): (f32, f32), files: &[PathBuf]) {
        let position = point(px(x), px(y));
        self.send_at_once(FileDropEvent::Entered { position, paths: ExternalPaths(files.iter().cloned().collect()) });
        self.send_at_once(FileDropEvent::Pending { position });
        self.send_at_once(FileDropEvent::Submit { position });
        self.draw();
    }

    pub fn drop_files(&mut self, at: (f32, f32), files: &[PathBuf]) {
        self.drop_at_once(at, files);
        self.settle();
    }

    // ---- the mouse

    pub fn send_at_once(&mut self, event: impl InputEvent) {
        let event = event.to_platform_input();
        if matches!(event, PlatformInput::MouseMove(_)) {
            self.cx.simulate_cursor_restoration();
        }
        self.cx.update_window(self.window.into(), |_, window, cx| window.dispatch_event(event, cx)).unwrap();
    }

    #[track_caller]
    fn send(&mut self, event: impl InputEvent) {
        self.send_at_once(event);
        self.settle();
    }

    pub fn move_at_once(&mut self, (x, y): (f32, f32)) {
        self.cursor = point(px(x), px(y));
        let (position, pressed_button) = (self.cursor, self.held);
        self.send_at_once(MouseMoveEvent { position, pressed_button, modifiers: Modifiers::default() });
    }

    #[track_caller]
    pub fn move_to(&mut self, at: (f32, f32)) {
        self.move_at_once(at);
        self.settle();
    }

    /// The press with this number in a row of quick ones, perhaps while shift is held. As with GPUI on Wayland, it is
    /// from then on the only button that moves tell of.
    pub fn press_at_once(&mut self, button: MouseButton, click_count: usize, shift: bool) {
        self.held = Some(button);
        let modifiers = Modifiers { shift, ..Modifiers::default() };
        self.send_at_once(MouseDownEvent { button, position: self.cursor, modifiers, click_count, first_mouse: false });
    }

    #[track_caller]
    pub fn press(&mut self, button: MouseButton) {
        self.press_at_once(button, 1, false);
        self.settle();
    }

    pub fn release_at_once(&mut self, button: MouseButton) {
        self.held = None;
        let modifiers = Modifiers::default();
        self.send_at_once(MouseUpEvent { button, position: self.cursor, modifiers, click_count: 1 });
    }

    #[track_caller]
    pub fn release(&mut self, button: MouseButton) {
        self.release_at_once(button);
        self.settle();
    }

    #[track_caller]
    pub fn click_with(&mut self, button: MouseButton, at: (f32, f32)) {
        self.move_to(at);
        self.press(button);
        self.release(button);
    }

    #[track_caller]
    pub fn click(&mut self, at: (f32, f32)) {
        self.click_with(MouseButton::Left, at);
    }

    /// Clicks quickly so many times.
    #[track_caller]
    pub fn click_times(&mut self, at: (f32, f32), times: usize) {
        self.move_to(at);
        for count in 1..=times {
            self.press_at_once(MouseButton::Left, count, false);
            self.release(MouseButton::Left);
        }
    }

    /// Presses the left button at one point and moves on to the other.
    #[track_caller]
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.move_to(from);
        self.press(MouseButton::Left);
        self.move_to(to);
    }

    /// The cursor leaves the window. A held button may be released there without the window being told.
    #[track_caller]
    pub fn leave_window(&mut self, is_released: bool) {
        let (position, pressed_button) = (self.cursor, self.held);
        self.send(MouseExitEvent { position, pressed_button, modifiers: Modifiers::default() });
        if is_released {
            self.held = None;
        }
    }

    /// Turns the wheel by this many notches.
    #[track_caller]
    pub fn turn_wheel(&mut self, up: f32) {
        // Three lines each.
        self.scroll(ScrollDelta::Lines(point(0.0, up * 3.0)));
    }

    /// Moves two fingers over a touchpad so that what is under the cursor moves up by this much.
    #[track_caller]
    pub fn scroll_down(&mut self, pixels: f32) {
        self.scroll(ScrollDelta::Pixels(point(px(0.0), px(-pixels))));
    }

    #[track_caller]
    fn scroll(&mut self, delta: ScrollDelta) {
        self.send(ScrollEvent { position: self.cursor, delta, ..Default::default() });
    }
}
