//! The contents of the window: the file it holds, what lies in it over what, and who gets the mouse and the keyboard.

use crate::{
    actions::{Action, Binding, Place},
    bitrate::{self, Strip},
    config::{Config, name_of},
    files::Trash,
    folder::{ContentFilter, Found, Known, Neighbours, place_of},
    fonts::Fonts,
    inspector::Inspector,
    keys::Keyboard,
    launch::Launch,
    opening::{Open, Opening, Playing},
    osd::{self, Osd, Told},
    panel::{self, Panel, SPEEDS, Shown, VOLUMES},
    picture::PictureView,
    pipette::{self, Pipette},
    screen::Screen,
    sheet::Sheet,
    subtitles::SubtitlesView,
    theme::Colors,
    tree::{self, Mode, Tree, moved},
};
use futures::{Stream, StreamExt};
use gpui::*;
use gpui_platform_linux::RawKey;
use pdplay_engine::{
    error::Error,
    ffmpeg::{Card, Device, QueueFamily, WORTH_THE_CARD},
    file::Stop,
    picture::Picture,
    playback::{Player, Settings, Step},
    subtitles::{Entry, Subtitles},
};
use std::{
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
    time::Duration,
};
use xkbcommon::xkb::Keycode;

/// How long the cursor is seen after it has moved.
const CURSOR_STAYS: Duration = Duration::from_secs(1);

/// What the window holds.
enum Content {
    /// Only the background is seen.
    Opening {
        stop: Stop,
        _waiting: Task<()>,
    },
    File(Playing),
    /// There is no file, or it has failed.
    Screen(Entity<Screen>),
}

/// What can get the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Picture,
    Inspector,
    Panel,
    Screen,
    Tree,
}

/// What was drawn of the file, to tell whether it has to be drawn again.
#[derive(Default)]
struct Drawn {
    picture: Option<Arc<Picture>>,
    panel: Option<Shown>,
    /// The entries on the screen, for each file with subtitles.
    subtitles: Vec<Vec<Arc<Entry>>>,
    /// Whether there is a picture or one is still to come.
    has_pictures: bool,
    /// Whether they will change without the user.
    is_changing: bool,
}

/// The key that was pressed last, for the panel.
struct Pressed {
    code: Keycode,
    message: panel::Message,
    /// It has been there for its time and stays only while the key is held.
    is_over: bool,
    _ends: Task<()>,
}

pub struct PlayerWindow {
    config: Config,
    trash: Trash,
    open: Open,
    /// The one that draws the window, if it decodes too.
    card: Option<Card>,

    /// What the window was last given.
    launch: Launch,
    content: Content,
    /// How the next file is played. The open one has its own.
    settings: Settings,
    known: Known,
    neighbours: Entity<Neighbours>,
    /// Whether it was a key that last asked for one of them.
    is_asked_by_key: bool,
    drawn: Drawn,

    picture: Entity<PictureView>,
    panel: Entity<Panel>,
    subtitles: SubtitlesView,
    /// While the bitrate is switched on, also when the open file has none.
    strip: Option<Strip>,
    /// For the open file.
    inspector: Option<Entity<Inspector>>,
    tree: Option<Entity<Tree>>,

    /// The numbers of the current ones in the config.
    panel_mode: usize,
    content_filter: usize,
    theme: usize,
    background: usize,
    subtitle_scale: usize,
    subtitle_ground: usize,

    keyboard: Keyboard,
    /// What has the keyboard while a file is open and nothing else is over it.
    over_file: Place,
    /// What had it when the last key was pressed.
    pressed_in: Place,
    /// The held keys whose actions are done again and again, the last pressed one at the end.
    repeating: Vec<(Keycode, Task<()>)>,
    pressed: Option<Pressed>,
    osd: Option<Osd>,

    /// Where the cursor is, if it is in the window.
    cursor: Option<Point<Pixels>>,
    /// The place in the picture that the keys have moved the pipette to, until the cursor moves.
    aim: Option<Point<f64>>,
    /// The mouse buttons that are held, and what they were pressed on.
    held: Vec<(MouseButton, Layer)>,
    /// Whether the cursor has been outside, where a button may have been released.
    was_outside: bool,
    /// Hides the cursor when it has not moved for long enough.
    hiding_cursor: Option<Task<()>>,
}

/// What the player starts with.
pub fn initial_settings(config: &Config) -> Settings {
    Settings { speed: config.speed, volume: config.volume, is_muted: false, repeats: false }
}

impl PlayerWindow {
    /// `opening` is that of the file of `launch`. It may have started before the window.
    pub fn new(
        launch: Launch,
        opening: Option<Result<Opening, Error>>,
        config: Config,
        trash: Trash,
        open: Open,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Only time hides the cursor, not the keys.
        cx.set_cursor_hide_mode(CursorHideMode::Never);
        cx.set_global(Fonts::of(&config));
        let (card, known) = (card(window), Known::default());
        Self {
            content: Self::content(&launch, opening, card.clone(), window, cx),
            settings: initial_settings(&config),
            neighbours: Self::neighbours(&launch, &known, window, cx),
            is_asked_by_key: false,
            known,
            card,
            launch,
            drawn: Drawn::default(),
            picture: cx.new(|_| PictureView::new(config.background[0])),
            panel: cx.new(|_| Panel::new(config.panel_mode_cycle[0], config.panel_active_on_startup)),
            subtitles: SubtitlesView::new(config.has_subtitles, config.subtitle_scale[0], config.subtitle_ground[0]),
            strip: None,
            inspector: None,
            tree: None,
            panel_mode: 0,
            content_filter: 0,
            theme: 0,
            background: 0,
            subtitle_scale: 0,
            subtitle_ground: 0,
            keyboard: Keyboard::new(config.resolve_by),
            over_file: Place::Player,
            pressed_in: Place::Player,
            repeating: Vec::new(),
            pressed: None,
            osd: None,
            cursor: None,
            aim: None,
            held: Vec::new(),
            was_outside: false,
            hiding_cursor: None,
            config,
            trash,
            open,
        }
    }

    // ---- the file

    /// Waits for the file, or shows that there is none.
    fn content(
        launch: &Launch,
        opening: Option<Result<Opening, Error>>,
        card: Option<Card>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Content {
        let error = match opening {
            Some(Ok(opening)) => {
                let (stop, opened) = opening.give(card);
                let waiting = cx.spawn_in(window, async move |player, cx| {
                    if let Ok(playing) = opened.await {
                        let _ = player.update_in(cx, |player, window, cx| player.finish_opening(playing, window, cx));
                    }
                });
                return Content::Opening { stop, _waiting: waiting };
            }
            Some(Err(error)) => Some(error),
            None => None,
        };
        Content::Screen(cx.new(|cx| Screen::new(launch, error.as_ref(), window, cx)))
    }

    /// The files around the one of this launch.
    fn neighbours(launch: &Launch, known: &Known, window: &mut Window, cx: &mut Context<Self>) -> Entity<Neighbours> {
        let neighbours = cx.new(|_| Neighbours::new(launch.clone(), known.clone()));
        cx.subscribe_in(&neighbours, window, |player, _, Found(path), window, cx| {
            player.open(path.clone(), window, cx);
            if player.is_asked_by_key {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                player.tell(Told::Text(format!("File: {name}")), cx);
            }
        })
        .detach();
        neighbours
    }

    /// Opens a file in the place of what is in the window.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_launch(Launch { wd: self.launch.wd.clone(), path: Some(path), subtitles: Vec::new() }, window, cx);
    }

    fn open_launch(&mut self, launch: Launch, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_file(cx);
        let opening = Opening::start(&launch, self.settings, &self.open);
        self.content = Self::content(&launch, opening, self.card.clone(), window, cx);
        self.neighbours = Self::neighbours(&launch, &self.known, window, cx);
        self.launch = launch;
        if let Some(tree) = &self.tree {
            tree.update(cx, |tree, cx| tree.reset_filter(cx));
        }
        cx.notify();
    }

    /// Lets go of the open file but keeps how it was played.
    fn leave_file(&mut self, cx: &mut Context<Self>) {
        match &self.content {
            Content::Opening { stop, .. } => stop.stop(),
            Content::File(Playing { player, .. }) => self.settings = player.settings(),
            Content::Screen(_) => {}
        }
        self.panel.update(cx, |panel, cx| panel.let_go(None, cx));
        self.picture.update(cx, |picture, _| picture.start_anew());
        self.subtitles.let_go();
        self.strip = self.strip.take().map(|_| Strip::new(self.config.bitrate_unit));
        (self.inspector, self.aim) = (None, None);
        self.drawn = Drawn::default();
    }

    fn finish_opening(&mut self, playing: Result<Playing, Error>, window: &mut Window, cx: &mut Context<Self>) {
        match playing {
            Ok(playing) => {
                if let Some(path) = place_of(&self.launch) {
                    self.known.remember(&path);
                }
                // It may have been switched since the file started opening.
                playing.player.set_muted(self.settings.is_muted);
                self.content = Content::File(playing);
                self.neighbours.update(cx, |neighbours, cx| neighbours.look(cx));
            }
            Err(error) => self.fail(&error, window, cx),
        }
        cx.notify();
    }

    /// The file does not open, or it cannot be played any further.
    fn fail(&mut self, error: &Error, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_file(cx);
        self.close_pipette();
        self.content = Self::content(&self.launch, Some(Err(error.clone())), None, window, cx);
    }

    /// Opens the files of later launches.
    pub fn follow(&self, launches: impl Stream<Item = Launch> + 'static, window: &Window, cx: &mut Context<Self>) {
        self.take_each(launches, Self::open_launch, window, cx);
    }

    /// Does what the keys mean.
    pub fn follow_keys(&self, keys: impl Stream<Item = RawKey> + 'static, window: &Window, cx: &mut Context<Self>) {
        self.take_each(keys, Self::key, window, cx);
    }

    /// As they come.
    fn take_each<T: 'static>(
        &self,
        stream: impl Stream<Item = T> + 'static,
        take: fn(&mut Self, T, &mut Window, &mut Context<Self>),
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |player, cx| {
            let mut stream = pin!(stream);
            while let Some(item) = stream.next().await {
                if player.update_in(cx, |player, window, cx| take(player, item, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// While a file is open it can be dropped anywhere, on the screens only on the field.
    fn drop_file(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let position = window.mouse_position();
        let is_taken = match &self.content {
            Content::Screen(screen) => {
                self.layer_at(position, window, cx) == Layer::Screen && screen.read(cx).has_field_at(position, window)
            }
            Content::Opening { .. } | Content::File(_) => true,
        };
        if let ([path], true) = (paths.paths(), is_taken) {
            self.open(path.clone(), window, cx);
        }
    }

    /// Leaves a card that has failed: what is on it cannot be drawn any more.
    fn check_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = &self.card else { return };
        if window.video_device().is_some_and(|device| device.device == card.device()) {
            return;
        }
        card.lose();
        self.card = self::card(window);
        match &self.content {
            Content::Opening { .. } => self.open_launch(self.launch.clone(), window, cx),
            Content::File(Playing { player, .. }) => player.seek(player.position()),
            Content::Screen(_) => {}
        }
    }

    // ---- what is there

    /// The path of the file that the window was last given.
    pub fn path(&self) -> Option<&PathBuf> {
        self.launch.path.as_ref()
    }

    pub fn colors(&self) -> Colors {
        self.config.theme[self.theme].colors
    }

    pub fn player(&self) -> Option<&Player> {
        match &self.content {
            Content::File(playing) => Some(&playing.player),
            Content::Opening { .. } | Content::Screen(_) => None,
        }
    }

    pub fn screen(&self) -> Option<&Entity<Screen>> {
        match &self.content {
            Content::Screen(screen) => Some(screen),
            Content::Opening { .. } | Content::File(_) => None,
        }
    }

    pub fn panel(&self) -> &Entity<Panel> {
        &self.panel
    }

    /// The pressed key that the panel shows.
    pub fn message(&self) -> Option<&panel::Message> {
        self.pressed.as_ref().map(|pressed| &pressed.message)
    }

    pub fn osd(&self) -> Option<&Osd> {
        self.osd.as_ref()
    }

    /// The bitrate as it was drawn last.
    pub fn strip(&self) -> Option<&Strip> {
        self.strip.as_ref().filter(|_| self.has_timeline())
    }

    pub fn inspector(&self) -> Option<&Entity<Inspector>> {
        self.inspector.as_ref()
    }

    pub fn tree(&self) -> Option<&Entity<Tree>> {
        self.tree.as_ref()
    }

    pub fn subtitles(&self) -> &SubtitlesView {
        &self.subtitles
    }

    /// The files whose subtitles are shown.
    fn files_with_subtitles(&self) -> Vec<Arc<Subtitles>> {
        match &self.content {
            Content::File(Playing { player, subtitles, .. }) if self.has_subtitles() && self.subtitles.is_visible => {
                if subtitles.is_empty() {
                    player.subtitles().into_iter().cloned().collect()
                } else {
                    subtitles.clone()
                }
            }
            _ => Vec::new(),
        }
    }

    fn has_subtitles(&self) -> bool {
        let Content::File(Playing { player, subtitles, .. }) = &self.content else { return false };
        !player.is_still() && (player.has_subtitles() || !subtitles.is_empty())
    }

    fn has_timeline(&self) -> bool {
        self.player().is_some_and(|player| !player.is_still())
    }

    /// The part of the window that the picture has for itself, in pixels of the screen.
    fn place(&self, window: &Window, cx: &App) -> Bounds<f64> {
        let Size { width, height } = window.viewport_size();
        let panel = self.panel.read(cx);
        let has_own_space = self.player().is_some() && panel.mode() == panel::Mode::Always;
        let own_space = px(if has_own_space { panel.height() } else { 0.0 });
        let place = Bounds::new(Point::default(), size(width, (height - own_space).max(px(0.0))));
        place.map(|length| (f64::from(length) * f64::from(window.scale_factor())).round())
    }

    /// What the pipette shows now.
    pub fn pipette(&self, window: &Window, cx: &App) -> Option<Pipette> {
        if self.place_of_keyboard(cx) != Place::Pipette {
            return None;
        }
        let (at, picture) = (self.cursor?, self.picture.read(cx));
        let at = match self.aim {
            Some(aim) => picture.on_screen(aim)?,
            // In the middle of a pixel of the screen.
            None => on_screen(at, window).map(|at| at.floor() + 0.5),
        };
        let in_window = if self.aim.is_some() { in_window(at, window) } else { self.cursor? };
        if self.layer_at(in_window, window, cx) != Layer::Picture {
            return None;
        }
        let (pixels, in_file) = picture.look_at(at, pipette::SIDE, window)?;
        Some(Pipette { at: in_window, is_moved: self.aim.is_some(), pixels, in_file })
    }

    /// Moves the pipette by so many pixels of the picture, as far as that is seen.
    fn move_pipette(&mut self, way: (i32, i32), window: &Window, cx: &mut Context<Self>) {
        if self.pipette(window, cx).is_none() {
            return;
        }
        let picture = self.picture.read(cx);
        let aim = self.aim.or_else(|| picture.locate(on_screen(self.cursor?, window).map(|at| at.floor() + 0.5)));
        let before = self.aim;
        self.aim = aim.and_then(|aim| picture.step(aim, way));
        let is_seen =
            |at: Point<f64>| Bounds::new(Point::default(), window.viewport_size()).contains(&in_window(at, window));
        let is_there = self.aim.and_then(|aim| picture.on_screen(aim)).is_some_and(is_seen);
        if !is_there || self.pipette(window, cx).is_none() {
            self.aim = before;
        }
        if self.aim.is_some() {
            cx.hide_cursor_until_mouse_moves();
        }
    }

    /// Copies the color and closes the pipette.
    fn copy_color(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Told> {
        let text = self.pipette(window, cx)?.text();
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.close_pipette();
        Some(Told::Text(format!("Copied {text}")))
    }

    fn close_pipette(&mut self) {
        if self.over_file == Place::Pipette {
            (self.over_file, self.aim) = (Place::Player, None);
        }
    }

    // ---- the mouse

    /// The topmost of what is at this point of the window.
    fn layer_at(&self, position: Point<Pixels>, window: &Window, cx: &App) -> Layer {
        let panel = self.panel.read(cx);
        let is_on_panel = position.y >= window.viewport_size().height - px(panel.height());
        match &self.content {
            _ if self.tree.is_some() && Tree::covers(position, window) => Layer::Tree,
            Content::Screen(_) => Layer::Screen,
            Content::File(_) if is_on_panel && panel.is_visible() => Layer::Panel,
            _ if self.inspector.as_ref().is_some_and(|inspector| inspector.read(cx).covers(position)) => {
                Layer::Inspector
            }
            // The bitrate has no use for the mouse and lets it through.
            Content::Opening { .. } | Content::File(_) => Layer::Picture,
        }
    }

    /// Whether the button is held that was pressed on this.
    fn holds(&self, button: MouseButton, layer: Layer) -> bool {
        self.held.contains(&(button, layer))
    }

    fn move_cursor(&mut self, cursor: Option<Point<Pixels>>, window: &Window, cx: &mut Context<Self>) {
        if cursor != self.cursor {
            self.aim = None;
        }
        self.cursor = cursor;
        let has_panel = self.held.iter().any(|(_, layer)| *layer == Layer::Panel);
        let is_covered = |at| matches!(self.layer_at(at, window, cx), Layer::Tree | Layer::Screen);
        let cursor = cursor.filter(|at| has_panel || !is_covered(*at));
        let cursor = cursor.map(|at| self.panel_sheet(window).locate(at));
        self.panel.update(cx, |panel, cx| panel.move_cursor(cursor, self.player(), cx));
    }

    fn panel_sheet(&self, window: &Window) -> Sheet {
        Sheet::at(point(px(0.0), window.viewport_size().height - px(panel::HEIGHT)))
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.hiding_cursor = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(CURSOR_STAYS).await;
            cx.update(|cx| cx.hide_cursor_until_mouse_moves());
        }));
        if self.was_outside && event.pressed_button.is_none() {
            self.let_go(cx);
        }
        self.was_outside = false;
        if self.holds(MouseButton::Middle, Layer::Picture) {
            self.picture.update(cx, |picture, _| picture.drag(on_screen(event.position, window)));
        }
        if let Some(tree) = &self.tree {
            tree.update(cx, |tree, cx| tree.drag(event.position, window, cx));
        }
        let moves_subtitles = self.subtitles.drag(event.position, &self.files_with_subtitles(), window, cx);
        self.move_cursor(Some(event.position), window, cx);
        let moves_picture = self.holds(MouseButton::Middle, Layer::Picture);
        let is_followed = moves_picture || moves_subtitles || self.tree.is_some() || self.over_file == Place::Pipette;
        if is_followed || self.look(window, cx).panel != self.drawn.panel {
            cx.notify();
        }
    }

    /// The held buttons were released where the window could not see it.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.held.clear();
        self.panel.update(cx, |panel, cx| panel.let_go(self.player(), cx));
        self.picture.update(cx, |picture, _| picture.let_go());
        self.subtitles.let_go();
        cx.notify();
        if let Some(tree) = &self.tree {
            tree.update(cx, |tree, _| tree.let_go());
        }
    }

    fn mouse_left(&mut self, _: &MouseExitEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.was_outside = true;
        // While a button is held, the cursor belongs to the window wherever it is.
        if self.held.is_empty() {
            self.move_cursor(None, window, cx);
            cx.notify();
        }
    }

    fn mouse_pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (button, position) = (event.button, event.position);
        let layer = self.layer_at(position, window, cx);
        self.held.retain(|(held, _)| *held != button);
        self.held.push((button, layer));
        self.move_cursor(Some(position), window, cx);
        if let Some(tree) = &self.tree {
            tree.update(cx, |tree, cx| {
                tree.forget_failure();
                if layer == Layer::Tree { tree.press(event, window, cx) } else { tree.press_elsewhere() }
            });
        }
        match (layer, button, &self.content) {
            (Layer::Picture, MouseButton::Middle, _) => {
                self.picture.update(cx, |picture, _| picture.press(on_screen(position, window)));
            }
            (Layer::Picture, MouseButton::Left, _) => match self.copy_color(window, cx) {
                Some(told) => self.tell(told, cx),
                None => self.subtitles.grab(position),
            },
            (Layer::Panel, _, Content::File(Playing { player, .. })) => {
                self.panel.update(cx, |panel, _| panel.press(button, player));
            }
            (Layer::Screen, MouseButton::Left, Content::Screen(screen)) => {
                screen.update(cx, |screen, _| screen.press(position, window));
            }
            _ => {}
        }
        cx.notify();
    }

    fn mouse_released(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (button, position) = (event.button, event.position);
        let Some(index) = self.held.iter().position(|(held, _)| *held == button) else { return };
        let (_, layer) = self.held.remove(index);
        match (layer, &self.content) {
            (Layer::Tree, _) => {
                if let Some(tree) = &self.tree {
                    tree.update(cx, |tree, cx| tree.release(button, position, window, cx));
                }
            }
            (Layer::Picture, _) if button == MouseButton::Middle => {
                self.picture.update(cx, |picture, _| picture.release(on_screen(position, window)));
            }
            (Layer::Picture, _) if button == MouseButton::Left => self.subtitles.let_go(),
            (Layer::Panel, Content::File(Playing { player, .. })) => {
                let initial = initial_settings(&self.config);
                let asked = self.panel.update(cx, |panel, cx| panel.release(button, player, initial, cx));
                if let Some(action) = asked {
                    if matches!(action, Action::Previous | Action::Next) {
                        self.is_asked_by_key = false;
                    }
                    self.act(action, window, cx);
                }
            }
            (Layer::Screen, Content::Screen(screen)) => {
                screen.update(cx, |screen, cx| screen.release(position, window, cx));
            }
            _ => {}
        }
        self.move_cursor(Some(position), window, cx);
        cx.notify();
    }

    fn wheel_turned(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ScrollEvent { position, delta, .. } = *event;
        // A step of a usual wheel is 3 lines, a touchpad tells pixels.
        let up = match delta {
            ScrollDelta::Lines(lines) => lines.y / 3.0,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / 45.0,
        };
        match (self.layer_at(position, window, cx), &self.content, &self.inspector, &self.tree) {
            (Layer::Tree, _, _, Some(tree)) => tree.update(cx, |tree, _| tree.turn_wheel(-up)),
            (Layer::Screen, Content::Screen(screen), ..) => {
                screen.update(cx, |screen, _| screen.turn_wheel(position, delta, window));
            }
            (Layer::Inspector, _, Some(inspector), _) => {
                inspector.update(cx, |inspector, _| inspector.turn_wheel(delta));
            }
            (Layer::Picture, ..) => {
                self.picture.update(cx, |picture, _| picture.turn_wheel(up, on_screen(position, window)));
            }
            _ => {}
        }
        cx.notify();
    }

    // ---- the keyboard

    /// Who has the keyboard now.
    pub fn place_of_keyboard(&self, cx: &App) -> Place {
        match (&self.tree, &self.content) {
            (Some(tree), _) => match tree.read(cx).mode() {
                Mode::Browsing => Place::Tree,
                Mode::Filtering => Place::Filter,
                Mode::Renaming(..) => Place::Rename,
                Mode::Trashing(_) | Mode::Replacing(..) => Place::Question,
            },
            (None, Content::Screen(_)) => Place::Error,
            (None, Content::Opening { .. } | Content::File(_)) => self.over_file,
        }
    }

    pub fn key(&mut self, key: RawKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.keyboard.follow(key) else {
            self.repeating.retain(|(code, _)| self.keyboard.holds(*code));
            return self.end_message(cx);
        };
        let (code, place) = (press.code, self.place_of_keyboard(cx));
        if !press.is_repeated {
            self.pressed_in = place;
            if let Some(tree) = &self.tree {
                tree.update(cx, |tree, _| tree.forget_failure());
            }
        } else if self.pressed_in != place {
            // A key that is still held from before is not meant for the one that has the keyboard now.
            return;
        }
        cx.notify();
        let binding = self.config.bindings.find(&press, place);
        match (binding, press.is_repeated) {
            (Some(binding), false) => {
                if binding.action.repeats() {
                    self.repeat(code, place, window, cx);
                }
                self.show_message(code, binding, cx);
                self.act_by_key(binding.action, true, window, cx);
            }
            // The system repeats only the last key, so the player does that itself.
            (Some(binding), true) if binding.action.repeats() => {}
            (Some(binding), true) => self.show_message(code, binding, cx),
            (None, _) => {
                if let Some(tree) = self.tree.as_ref().filter(|_| place.types())
                    && let Some(text) = self.keyboard.text(press)
                {
                    tree.update(cx, |tree, cx| tree.type_text(&text, cx));
                }
            }
        }
    }

    fn act_by_key(&mut self, action: Action, is_told: bool, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(action, Action::Previous | Action::Next) {
            self.is_asked_by_key = true;
        }
        if let Some(told) = self.act(action, window, cx).filter(|_| is_told) {
            self.tell(told, cx);
        }
    }

    /// Does what the key means again and again while it is held and the same has the keyboard.
    fn repeat(&mut self, code: Keycode, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let Some(delay) = self.keyboard.delay else { return };
        let step = Duration::from_secs(1) / self.config.repeat_rate;
        let task = cx.spawn_in(window, async move |player, cx| {
            let executor = cx.background_executor().clone();
            let mut next = executor.now() + delay;
            loop {
                executor.timer(next.saturating_duration_since(executor.now())).await;
                let goes_on = player.update_in(cx, |player, window, cx| {
                    let goes_on = player.act_again(code, place, window, cx);
                    if !goes_on {
                        player.repeating.retain(|(repeating, _)| *repeating != code);
                    }
                    goes_on
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
                // One that comes late does not put off the others, but they do not pile up either.
                next = (next + step).max(executor.now());
            }
        });
        self.repeating.push((code, task));
    }

    /// Tells whether it is to be done once more.
    fn act_again(&mut self, code: Keycode, place: Place, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.place_of_keyboard(cx) != place {
            return false;
        }
        let press = self.keyboard.repeat(code);
        let binding = press.and_then(|press| self.config.bindings.find(&press, place));
        let Some(binding) = binding.filter(|binding| binding.action.repeats()) else { return false };
        // Of several held keys only the last one is told of, or they would take turns.
        let is_last = self.repeating.last().is_some_and(|(last, _)| *last == code);
        if is_last {
            self.show_message(code, binding, cx);
        }
        self.act_by_key(binding.action, is_last, window, cx);
        true
    }

    // ---- what is told of the keys

    fn show_message(&mut self, code: Keycode, binding: Binding, cx: &mut Context<Self>) {
        let timeout = self.config.message_timeout;
        if timeout.is_zero() {
            return;
        }
        let ends = cx.spawn(async move |player, cx| {
            cx.background_executor().timer(timeout).await;
            let _ = player.update(cx, |player, cx| {
                if let Some(pressed) = &mut player.pressed {
                    pressed.is_over = true;
                }
                player.end_message(cx);
            });
        });
        let message = (binding.keys.to_string(), binding.name());
        self.pressed = Some(Pressed { code, message, is_over: false, _ends: ends });
    }

    /// Takes the pressed key off the panel if it is time and it is not held any more.
    fn end_message(&mut self, cx: &mut Context<Self>) {
        if self.pressed.as_ref().is_some_and(|pressed| pressed.is_over && !self.keyboard.holds(pressed.code)) {
            self.pressed = None;
            cx.notify();
        }
    }

    /// Shows the OSD.
    fn tell(&mut self, told: Told, cx: &mut Context<Self>) {
        let timeout = self.config.osd_timeout;
        if timeout.is_zero() {
            return;
        }
        let (text, is_waiting) = match told {
            Told::Text(text) => (text, false),
            Told::Position => self.position_told().unwrap_or_default(),
        };
        let ends = cx.spawn(async move |player, cx| {
            let flash = osd::FLASH.min(timeout);
            cx.background_executor().timer(flash).await;
            let _ = player.update(cx, |player, cx| {
                if let Some(osd) = &mut player.osd {
                    osd.is_lit = false;
                }
                cx.notify();
            });
            cx.background_executor().timer(timeout - flash).await;
            let _ = player.update(cx, |player, cx| {
                player.osd = None;
                cx.notify();
            });
        });
        self.osd = Some(Osd { text, is_waiting, is_lit: true, _ends: ends });
        cx.notify();
    }

    /// The position for the OSD, and whether it is about to change by a step.
    fn position_told(&self) -> Option<(String, bool)> {
        self.player().map(|player| {
            // Asked first: a step that is done after this is looked at once more.
            let is_stepping = player.is_stepping();
            (panel::exact_time(player.position(), player.duration()), is_stepping)
        })
    }

    // ---- what can be done

    /// Tells what the OSD says when a key has asked for this, nothing if it has done nothing.
    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) -> Option<Told> {
        cx.notify();
        let mut told = None;
        match action {
            Action::PanelModeCycle => {
                let mode = *next(&self.config.panel_mode_cycle, &mut self.panel_mode)?;
                self.panel.update(cx, |panel, _| panel.set_mode(mode));
                told = Some(format!("Panel: {}", name_of(&mode, &panel::Mode::NAMES)));
            }
            Action::PanelToggle => self.panel.update(cx, |panel, _| panel.toggle()),
            Action::ThemeCycle => {
                told = Some(format!("Theme: {}", next(&self.config.theme, &mut self.theme)?.name));
            }
            Action::BackgroundCycle => {
                let background = *next(&self.config.background, &mut self.background)?;
                self.picture.update(cx, |picture, _| picture.background = background);
                told = Some(format!("Background: {}", background.name()));
            }
            Action::PixelateToggle => {
                let is_pixelated = self.picture.update(cx, |picture, _| {
                    picture.is_pixelated = !picture.is_pixelated;
                    picture.is_pixelated
                });
                told = Some(format!("Pixelate is {}", if is_pixelated { "ON" } else { "OFF" }));
            }
            Action::ContentFilterCycle => {
                let filter = *next(&self.config.tree_content_filter, &mut self.content_filter)?;
                if let Some(tree) = &self.tree {
                    tree.update(cx, |tree, cx| tree.set_content_filter(filter, cx));
                }
                told = Some(format!("Filter: {}", name_of(&filter, &ContentFilter::NAMES)));
            }
            Action::VolumeMute => {
                let is_muted = !self.player().map_or(self.settings, Player::settings).is_muted;
                match self.player() {
                    Some(player) => player.set_muted(is_muted),
                    None => self.settings.is_muted = is_muted,
                }
                told = Some(if is_muted { "Muted" } else { "Unmuted" }.to_owned());
            }
            Action::PipetteShow if self.player().is_some_and(Player::has_pictures) => self.over_file = Place::Pipette,
            Action::PipetteMove(right, down) => self.move_pipette((right, down), window, cx),
            Action::PipetteCopy => return self.copy_color(window, cx),
            Action::PipetteHide => self.close_pipette(),
            Action::InspectorShow => self.over_file = Place::Inspector,
            Action::InspectorHide => (self.over_file, self.inspector) = (Place::Player, None),
            Action::BitrateGraphToggle if self.has_timeline() => {
                self.strip = if self.strip.is_some() { None } else { Some(Strip::new(self.config.bitrate_unit)) };
            }
            Action::SubtitleToggle if self.has_subtitles() => {
                self.subtitles.is_visible = !self.subtitles.is_visible;
                told = Some(format!("Subtitles are {}", if self.subtitles.is_visible { "ON" } else { "OFF" }));
            }
            Action::SubtitleScaleCycle if self.has_subtitles() => {
                self.subtitles.scale = *next(&self.config.subtitle_scale, &mut self.subtitle_scale)?;
                told = Some(format!("Subtitle scale: {:.0}", self.subtitles.scale * 100.0));
            }
            Action::SubtitleGroundCycle if self.has_subtitles() => {
                self.subtitles.ground = *next(&self.config.subtitle_ground, &mut self.subtitle_ground)?;
                told = Some(format!("Subtitle background: {:08X}", self.subtitles.ground));
            }
            Action::SubtitlePlaceReset if self.has_subtitles() => self.subtitles.reset_places(),
            Action::Previous => self.neighbours.update(cx, |neighbours, cx| neighbours.go(-1, cx)),
            Action::Next => self.neighbours.update(cx, |neighbours, cx| neighbours.go(1, cx)),
            // The player ends with its window.
            Action::Quit => window.remove_window(),
            Action::CopyReport => {
                if let Some(screen) = self.screen() {
                    screen.update(cx, |screen, cx| screen.copy(cx));
                }
            }
            Action::TreeShow => self.show_tree(window, cx),
            Action::TreeHide => self.tree = None,
            _ => {
                // The rest is either for the one or for the other. The buttons of the panel work under the tree too.
                if let Some(tree) = &self.tree {
                    let opens_file = self.config.tree_in_open;
                    tree.update(cx, |tree, cx| act_on_tree(action, tree, opens_file, cx));
                }
                let player = self.player().filter(|player| !player.is_still())?;
                return self.act_on_player(action, player);
            }
        }
        told.map(Told::Text)
    }

    fn act_on_player(&self, action: Action, player: &Player) -> Option<Told> {
        let seek = |by: f64| {
            if by == 0.0 {
                return None;
            }
            let Some(duration) = player.duration() else { return Some("Can’t seek".to_owned()) };
            let position = player.position();
            let target = (position + by).clamp(0.0, duration);
            // A file that has ended stays ended.
            if target != position {
                player.seek(target);
            }
            Some(format!("{} {by:+}s", panel::exact_time(target, Some(duration))))
        };
        let change_volume = |by: f64| {
            // Without the rounding, small errors would keep it from ever being exactly 0.
            let volume = ((player.settings().volume + by) * 1e8).round() / 1e8;
            let volume = volume.clamp(*VOLUMES.start(), *VOLUMES.end());
            player.set_volume(volume);
            format!("Volume {:.0} {:+.0}", volume * 100.0, by * 100.0)
        };
        let change_speed = |by: f64| {
            let speed = (player.settings().speed + by).clamp(*SPEEDS.start(), *SPEEDS.end());
            player.set_speed(speed);
            format!("x{speed:.2} {by:+.2}")
        };
        let step = |step: Step| {
            // While the file plays, others may have become due since the one that is seen.
            let seen = if player.is_playing() { self.drawn.picture.clone() } else { player.picture() };
            player.step(step, seen.as_ref());
            player.can_step(step).then_some(Told::Position)
        };
        let told = match action {
            Action::PlayToggle => {
                player.set_playing(!player.is_playing());
                return Some(Told::Position);
            }
            Action::FrameForward => return step(Step::Forward),
            Action::FrameBackward => return step(Step::Backward),
            Action::RepeatToggle => {
                let repeats = !player.settings().repeats;
                player.set_repeats(repeats);
                format!("Repeat is {}", if repeats { "ON" } else { "OFF" })
            }
            Action::SeekForward => seek(self.config.seek_step)?,
            Action::SeekBackward => seek(-self.config.seek_step)?,
            Action::SeekForwardSecond => seek(self.config.seek_second_step)?,
            Action::SeekBackwardSecond => seek(-self.config.seek_second_step)?,
            Action::SpeedIncrease => change_speed(self.config.speed_step),
            Action::SpeedDecrease => change_speed(-self.config.speed_step),
            Action::VolumeIncrease if player.has_sound() => change_volume(self.config.volume_step),
            Action::VolumeDecrease if player.has_sound() => change_volume(-self.config.volume_step),
            Action::VolumeReset if player.has_sound() => {
                player.set_volume(self.config.volume);
                format!("Volume {:.0}", self.config.volume * 100.0)
            }
            _ => return None,
        };
        Some(Told::Text(told))
    }

    fn show_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = [Action::QuestionYes, Action::QuestionNo].map(|action| self.config.bindings.keys_of(action));
        let items = (self.config.tree_content_filter[self.content_filter], self.known.clone());
        let (trash, goto_path) = (self.trash.clone(), self.config.goto_path.clone());
        let tree = cx.new(|cx| Tree::new(self.launch.clone(), items, trash, goto_path, keys, cx));
        cx.subscribe_in(&tree, window, |player, _, event, window, cx| match event {
            tree::Event::Open(path) => {
                player.tree = None;
                player.open(path.clone(), window, cx);
            }
            tree::Event::Renamed { from, to } => player.follow_renaming(from, to, window, cx),
        })
        .detach();
        self.tree = Some(tree);
    }

    /// The open file stays the open one under another name.
    fn follow_renaming(&mut self, from: &Path, to: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = place_of(&self.launch).and_then(|open| moved(&open, from, to)) {
            self.launch.path = Some(path);
            self.neighbours = Self::neighbours(&self.launch, &self.known, window, cx);
            if self.player().is_some() {
                self.neighbours.update(cx, |neighbours, cx| neighbours.look(cx));
            }
        }
    }

    // ---- drawing

    /// The picture for this moment and the panel as it is now.
    fn look(&self, window: &Window, cx: &App) -> Drawn {
        let Some(player) = self.player() else { return Drawn::default() };
        // Asked first: what changes for the last time after this is looked at once more.
        let (is_changing, files, position) = (player.is_changing(), self.files_with_subtitles(), player.position());
        let is_changing = is_changing || files.iter().any(|file| file.is_coming(position));
        let subtitles = files.iter().map(|file| file.at(position)).collect();
        let neighbours = self.neighbours.read(cx).are_there;
        let panel = self.panel.read(cx).shown(player, neighbours, self.message(), window);
        let (picture, has_pictures) = (player.picture(), player.has_pictures());
        Drawn { picture, panel, subtitles, has_pictures, is_changing }
    }

    /// Draws the window again only if something in it has changed by itself.
    fn follow_file(&self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if !self.drawn.is_changing && !self.strip().is_some_and(|strip| strip.is_changing(now)) {
            return;
        }
        cx.on_next_frame(window, |player, window, cx| {
            let now = player.look(window, cx);
            let is_same = match (&now.picture, &player.drawn.picture) {
                (Some(now), Some(drawn)) => Arc::ptr_eq(now, drawn),
                (now, drawn) => now.is_none() && drawn.is_none(),
            };
            let is_same = is_same && now.has_pictures == player.drawn.has_pictures;
            let is_same = is_same && now.subtitles == player.drawn.subtitles;
            // The bitrate moves all the time.
            if !is_same || now.panel != player.drawn.panel || player.strip().is_some() || !now.is_changing {
                cx.notify();
            } else {
                player.follow_file(window, cx);
            }
        });
    }

    /// Gets everything ready that is to be painted.
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.check_card(window, cx);
        let width = window.viewport_size().width.into();
        self.panel.update(cx, |panel, cx| panel.fit(width, self.player(), cx));
        self.drawn = self.look(window, cx);
        if self.player().is_some() && !self.drawn.has_pictures {
            self.close_pipette();
        }
        if let Some(error) = self.player().and_then(Player::failure) {
            self.fail(&error, window, cx);
        }
        if let Some(picture) = &self.drawn.picture {
            let place = self.place(window, cx);
            self.picture.update(cx, |view, cx| view.show(picture, place, window, cx));
        }
        let panel = self.panel.read(cx);
        let below = px(if panel.is_visible() { panel.height() } else { 0.0 });
        let files = self.files_with_subtitles();
        self.subtitles.show(&files, &self.drawn.subtitles, below, window, cx);
        if let Content::File(Playing { player, held, .. }) = &self.content {
            if self.over_file == Place::Inspector && self.inspector.is_none() {
                let path = self.launch.path.as_deref().and_then(|path| path.file_name());
                let (name, duration) = (path.unwrap_or_default().to_string_lossy().into_owned(), player.duration());
                let unit = self.config.bitrate_unit;
                self.inspector = Some(cx.new(|cx| Inspector::new(held.clone(), name, duration, unit, cx)));
            }
            if let Some(strip) = self.strip.as_mut().filter(|_| !player.is_still()) {
                strip.update(player.bitrate(), cx.background_executor().now());
            }
        }
        if self.osd.as_ref().is_some_and(|osd| osd.is_waiting) {
            let told = self.position_told();
            if let (Some(osd), Some((text, is_waiting))) = (&mut self.osd, told) {
                (osd.text, osd.is_waiting) = (text, is_waiting);
            }
        }
        self.follow_file(window, cx);
    }

    /// Paints everything there is, from the bottom to the top.
    fn paint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (colors, sheet) = (self.colors(), self.panel_sheet(window));
        self.picture.read(cx).paint(window);
        let mut above = 0.0;
        if self.has_timeline()
            && let Some(strip) = &mut self.strip
        {
            strip.paint(colors, window, cx);
            above = bitrate::HEIGHT;
        }
        self.subtitles.paint(colors.accent, window, cx);
        if let Some(inspector) = &self.inspector {
            let below = self.panel.read(cx).height();
            inspector.update(cx, |inspector, cx| inspector.paint((above, below), colors, window, cx));
        }
        if let Some(panel) = &self.drawn.panel {
            panel.paint(&sheet, colors, window, cx);
        }
        if let Some(screen) = self.screen() {
            screen.update(cx, |screen, cx| screen.paint(colors, window, cx));
        }
        if let Some(tree) = &self.tree {
            let file = self.player().and_then(|_| place_of(&self.launch));
            tree.update(cx, |tree, cx| tree.paint(file.as_deref(), self.cursor, colors, window, cx));
            if self.cursor.is_some_and(|at| tree.read(cx).has_line_at(at, window)) {
                window.set_window_cursor_style(CursorStyle::IBeam);
            }
        }
        if let Some(pipette) = self.pipette(window, cx) {
            window.set_window_cursor_style(CursorStyle::Crosshair);
            pipette.paint(colors, window, cx);
        }
        if let Some(osd) = &self.osd {
            osd.paint(above, colors, window, cx);
        }
    }
}

/// Goes on to the next one of the list, after the last one to the first. `None` when there is no other one.
fn next<'a, T>(list: &'a [T], current: &mut usize) -> Option<&'a T> {
    *current = (*current + 1) % list.len();
    list.get(*current).filter(|_| list.len() > 1)
}

fn act_on_tree(action: Action, tree: &mut Tree, in_opens_file: bool, cx: &mut Context<Tree>) {
    match action {
        Action::TreePrevious => tree.select_further(-1),
        Action::TreeNext => tree.select_further(1),
        Action::TreeIn => {
            if in_opens_file {
                tree.open(cx);
            }
            tree.go_in(cx);
        }
        Action::TreeOut => tree.go_out(cx),
        Action::TreeGoTo => tree.go_to_next(cx),
        Action::TreeOpen => tree.open(cx),
        Action::TreeTrash => tree.trash(),
        Action::TreeRename => tree.rename(),
        Action::FilterShow => tree.show_filter(),
        Action::FilterReset => tree.reset_filter(cx),
        Action::FilterHide | Action::RenameCancel => tree.stop_typing(),
        Action::RenameApply => tree.apply_name(cx),
        Action::QuestionYes => tree.answer(true, cx),
        Action::QuestionNo => tree.answer(false, cx),
        Action::Line(edit) => tree.edit(edit, cx),
        _ => {}
    }
}

/// A point of the window in pixels of the screen.
fn on_screen(position: Point<Pixels>, window: &Window) -> Point<f64> {
    position.map(|length| f64::from(length) * f64::from(window.scale_factor()))
}

/// The same point in the units of the window.
fn in_window(at: Point<f64>, window: &Window) -> Point<Pixels> {
    at.map(|length| px((length / f64::from(window.scale_factor())) as f32))
}

/// The card that draws the window, for decoding on it.
pub fn card(window: &Window) -> Option<Card> {
    let device = window.video_device()?;
    let families = device.queue_families.iter().map(|&[index, count, flags]| QueueFamily { index, count, flags });
    let device = Device {
        get_instance_proc_addr: device.get_instance_proc_addr,
        instance: device.instance,
        physical_device: device.physical_device,
        device: device.device,
        families: families.collect(),
        extensions: device.extensions.clone(),
        lock: device.lock_queues,
        unlock: device.unlock_queues,
        owner: device.owner.clone(),
    };
    // SAFETY: GPUI describes its own device, and `owner` keeps it.
    Some(unsafe { Card::new(device, WORTH_THE_CARD) })
}

impl Render for PlayerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let player = cx.entity();
        let paint = move |_, _, window: &mut Window, cx: &mut App| {
            player.update(cx, |player, cx| player.paint(window, cx));
            // A drag goes on outside of what it began on and even outside the window, so the whole window listens.
            macro_rules! listen {
                ($event:ty, $handler:ident) => {
                    let player = player.clone();
                    window.on_mouse_event(move |event: &$event, phase, window, cx| {
                        if phase == DispatchPhase::Bubble {
                            player.update(cx, |player, cx| player.$handler(event, window, cx));
                        }
                    });
                };
            }
            listen!(MouseMoveEvent, mouse_moved);
            listen!(MouseExitEvent, mouse_left);
            listen!(MouseDownEvent, mouse_pressed);
            listen!(MouseUpEvent, mouse_released);
            listen!(ScrollEvent, wheel_turned);
        };
        div()
            .id("window")
            .size_full()
            .bg(rgb(self.colors().background))
            .on_drop(cx.listener(|player, paths: &ExternalPaths, window, cx| player.drop_file(paths, window, cx)))
            .child(canvas(|_, _, _| (), paint).size_full())
    }
}
