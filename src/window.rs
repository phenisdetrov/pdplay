//! The contents of the window: the file it holds, what lies in it over what, and who gets the mouse and the keyboard.

use crate::{
    actions::{Action, Place},
    bitrate::{self, Strip},
    config::Config,
    files::Trash,
    folder::{Found, Known, Neighbours, place_of},
    inspector::Inspector,
    keys::Keyboard,
    launch::Launch,
    opening::{Open, Opening, Playing},
    panel::{self, Panel, SPEEDS, Shown, VOLUMES},
    picture::{PictureView, too_large},
    pipette::{self, Pipette},
    screen::Screen,
    sheet::Sheet,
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
};
use std::{
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
    time::Duration,
};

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
    /// Whether they will change without the user.
    is_changing: bool,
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
    drawn: Drawn,

    picture: Entity<PictureView>,
    panel: Entity<Panel>,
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

    keyboard: Keyboard,
    /// What has the keyboard while a file is open and nothing else is over it.
    over_file: Place,
    /// What had it when the last key was pressed.
    pressed_in: Place,

    /// Where the cursor is, if it is in the window.
    cursor: Option<Point<Pixels>>,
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
        let (card, known) = (card(window), Known::default());
        Self {
            content: Self::content(&launch, opening, card.clone(), window, cx),
            settings: initial_settings(&config),
            neighbours: Self::neighbours(&launch, &known, window, cx),
            known,
            card,
            launch,
            drawn: Drawn::default(),
            picture: cx.new(|_| PictureView::new(config.background[0])),
            panel: cx.new(|_| Panel::new(config.panel_mode_cycle[0])),
            strip: None,
            inspector: None,
            tree: None,
            panel_mode: 0,
            content_filter: 0,
            theme: 0,
            background: 0,
            keyboard: Keyboard::new(config.resolve_by),
            over_file: Place::Player,
            pressed_in: Place::Player,
            cursor: None,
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
            player.open(path.clone(), window, cx)
        })
        .detach();
        neighbours
    }

    /// Opens a file in the place of what is in the window.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_launch(Launch { wd: self.launch.wd.clone(), path: Some(path) }, window, cx);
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
        self.strip = self.strip.take().map(|_| Strip::new(self.config.bitrate_unit));
        self.inspector = None;
        self.drawn = Drawn::default();
    }

    fn finish_opening(&mut self, playing: Result<Playing, Error>, window: &mut Window, cx: &mut Context<Self>) {
        match playing {
            Ok(playing) => {
                if !playing.player.has_pictures() {
                    self.close_pipette();
                }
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
        let cursor = self.cursor.filter(|_| self.place_of_keyboard(cx) == Place::Pipette)?;
        if self.layer_at(cursor, window, cx) != Layer::Picture {
            return None;
        }
        let (pixels, in_file) = self.picture.read(cx).look_at(on_screen(cursor, window), pipette::SIDE, window)?;
        Some(Pipette { pixels, in_file })
    }

    fn close_pipette(&mut self) {
        if self.over_file == Place::Pipette {
            self.over_file = Place::Player;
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
        self.move_cursor(Some(event.position), window, cx);
        let moves_picture = self.holds(MouseButton::Middle, Layer::Picture);
        let is_followed = moves_picture || self.tree.is_some() || self.over_file == Place::Pipette;
        if is_followed || self.look(window, cx).panel != self.drawn.panel {
            cx.notify();
        }
    }

    /// The held buttons were released where the window could not see it.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.held.clear();
        self.panel.update(cx, |panel, cx| panel.let_go(self.player(), cx));
        self.picture.update(cx, |picture, _| picture.let_go());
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
            (Layer::Picture, MouseButton::Left, _) => {
                if let Some(pipette) = self.pipette(window, cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(pipette.text()));
                    self.close_pipette();
                }
            }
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
            (Layer::Panel, Content::File(Playing { player, .. })) => {
                let initial = initial_settings(&self.config);
                let asked = self.panel.update(cx, |panel, cx| panel.release(button, player, initial, cx));
                if let Some(action) = asked {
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
        let Some(press) = self.keyboard.follow(key) else { return };
        let place = self.place_of_keyboard(cx);
        if !press.is_repeated {
            self.pressed_in = place;
            if let Some(tree) = &self.tree {
                tree.update(cx, |tree, _| tree.forget_failure());
            }
        } else if self.pressed_in != place {
            // A key that is still held from before is not meant for the one that has the keyboard now.
            return;
        }
        match (self.config.bindings.action(&press, place), &self.tree) {
            (Some(action), _) if press.is_repeated && !action.repeats() => {}
            (Some(action), _) => self.act(action, window, cx),
            (None, Some(tree)) if place.types() => {
                if let Some(text) = self.keyboard.text(press) {
                    tree.update(cx, |tree, cx| tree.type_text(&text, cx));
                }
            }
            (None, _) => {}
        }
        cx.notify();
    }

    // ---- what can be done

    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::PanelModeCycle => {
                let mode = *next(&self.config.panel_mode_cycle, &mut self.panel_mode);
                self.panel.update(cx, |panel, _| panel.set_mode(mode));
            }
            Action::PanelToggle => self.panel.update(cx, |panel, _| panel.toggle()),
            Action::ThemeCycle => _ = next(&self.config.theme, &mut self.theme),
            Action::BackgroundCycle => {
                let background = *next(&self.config.background, &mut self.background);
                self.picture.update(cx, |picture, _| picture.background = background);
            }
            Action::ContentFilterCycle => {
                let filter = *next(&self.config.tree_content_filter, &mut self.content_filter);
                if let Some(tree) = &self.tree {
                    tree.update(cx, |tree, cx| tree.set_content_filter(filter, cx));
                }
            }
            Action::VolumeMute => match self.player() {
                Some(player) => player.set_muted(!player.settings().is_muted),
                None => self.settings.is_muted = !self.settings.is_muted,
            },
            Action::PipetteShow if self.player().is_some_and(Player::has_pictures) => self.over_file = Place::Pipette,
            Action::PipetteHide => self.close_pipette(),
            Action::InspectorShow => self.over_file = Place::Inspector,
            Action::InspectorHide => (self.over_file, self.inspector) = (Place::Player, None),
            Action::BitrateGraphToggle if self.has_timeline() => {
                self.strip = if self.strip.is_some() { None } else { Some(Strip::new(self.config.bitrate_unit)) };
            }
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
                if let Some(player) = self.player().filter(|player| !player.is_still()) {
                    self.act_on_player(action, player);
                }
                if let Some(tree) = &self.tree {
                    let opens_file = self.config.tree_in_open;
                    tree.update(cx, |tree, cx| act_on_tree(action, tree, opens_file, cx));
                }
            }
        }
        cx.notify();
    }

    fn act_on_player(&self, action: Action, player: &Player) {
        let seek = |by: f64| {
            let position = player.position();
            let target = (position + by).clamp(0.0, player.duration().unwrap_or(position));
            // A file that has ended stays ended.
            if target != position {
                player.seek(target);
            }
        };
        let change_volume = |by: f64| {
            // Without the rounding, small errors would keep it from ever being exactly 0.
            let volume = ((player.settings().volume + by) * 1e8).round() / 1e8;
            player.set_volume(volume.clamp(*VOLUMES.start(), *VOLUMES.end()));
        };
        let change_speed = |by: f64| {
            player.set_speed((player.settings().speed + by).clamp(*SPEEDS.start(), *SPEEDS.end()));
        };
        match action {
            Action::PlayToggle => player.set_playing(!player.is_playing()),
            Action::FrameForward => player.step(Step::Forward, self.drawn.picture.as_ref()),
            Action::FrameBackward => player.step(Step::Backward, self.drawn.picture.as_ref()),
            Action::RepeatToggle => player.set_repeats(!player.settings().repeats),
            Action::SeekForward => seek(self.config.seek_step),
            Action::SeekBackward => seek(-self.config.seek_step),
            Action::SeekForwardSecond => seek(self.config.seek_second_step),
            Action::SeekBackwardSecond => seek(-self.config.seek_second_step),
            Action::SpeedIncrease => change_speed(self.config.speed_step),
            Action::SpeedDecrease => change_speed(-self.config.speed_step),
            Action::VolumeIncrease if player.has_sound() => change_volume(self.config.volume_step),
            Action::VolumeDecrease if player.has_sound() => change_volume(-self.config.volume_step),
            _ => {}
        }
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
        let is_changing = player.is_changing();
        let neighbours = self.neighbours.read(cx).are_there;
        Drawn { picture: player.picture(), panel: self.panel.read(cx).shown(player, neighbours, window), is_changing }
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
        let too_large = self.drawn.picture.as_ref().and_then(|picture| too_large(picture, window));
        if let Some(error) = self.player().and_then(Player::failure).or(too_large) {
            self.fail(&error, window, cx);
        }
        if let Some(picture) = &self.drawn.picture {
            let place = self.place(window, cx);
            self.picture.update(cx, |view, cx| view.show(picture, place, window, cx));
        }
        if let Content::File(Playing { player, held }) = &self.content {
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
        if let Some((pipette, cursor)) = self.pipette(window, cx).zip(self.cursor) {
            window.set_window_cursor_style(CursorStyle::Crosshair);
            pipette.paint(cursor, colors, window, cx);
        }
    }
}

/// Goes on to the next one of the list, after the last one to the first.
fn next<'a, T>(list: &'a [T], current: &mut usize) -> &'a T {
    *current = (*current + 1) % list.len();
    &list[*current]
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
