//! The controls of the open file at the bottom of the window, and when they are visible.
//!
//! Its coordinates are those of mockups/panel.svg.

use crate::{
    actions::Action,
    sheet::{Area, NEAR, Sheet, Style, contains},
    theme::{Color, Colors},
};
use gpui::*;
use pdplay_engine::playback::{Player, Settings};
use std::{ops::RangeInclusive, time::Duration};

/// With a timeline.
pub const HEIGHT: f32 = 52.0;
/// How long the cursor has to be over the place of the panel or away from it.
const HOVER: Duration = Duration::from_millis(300);

const TIMELINE: f32 = 12.0;
/// The marks on it stand this far apart, in seconds: as close as leaves `MARKS_GAP` between them. Those of the next two
/// steps are higher.
const MARKS: [u32; 9] = [1, 5, 15, 60, 5 * 60, 15 * 60, 3600, 4 * 3600, 24 * 3600];
const MARKS_GAP: f64 = 8.0;
const MARKS_HEIGHTS: [f32; 3] = [3.0, 5.0, 9.0];
/// The lines on a timeline that does not work: their width and how far apart they are.
const HATCH: (f32, f32) = (2.5, 8.0);
/// From the edge of the window to the numbers.
const EDGE: f32 = 12.0;
/// The buttons are squares, as high as the panel below the timeline.
const BUTTON: f32 = 40.0;
const ICON: f32 = 20.0;
const ICON_Y: f32 = 22.0;
const TRACK_Y: f32 = 26.0;
const TRACK: f32 = 13.0;
/// Its left, top, width and height; the left one is from where the slider stands.
const HANDLE: Area = (-1.0, 24.0, 2.0, 17.0);
/// A slider can be pressed so far beside its ends.
const REACH: f32 = 6.0;
const TEXT: Style = Style::mono(14.0).weight(FontWeight::SEMIBOLD);
const REST: Style = Style::mono(14.0);
const BASELINE: f32 = 37.0;
/// In a narrower window the sliders have no numbers.
const NUMBERS_FROM: f32 = 488.0;
/// From the buttons to the time.
const TIME_X: f32 = 16.0;
/// The least space between the time and the next control.
const TIME_GAP: f32 = 24.0;
/// The box with the time at the cursor.
const BOX_Y: f32 = -36.0;
const BOX: f32 = 28.0;
const BOX_EDGE: f32 = 8.0;
const BOX_BASELINE: f32 = -17.0;

pub const VOLUMES: RangeInclusive<f64> = 0.0..=2.5;
pub const SPEEDS: RangeInclusive<f64> = 0.25..=3.0;
/// Of the slider. The keys have a step of their own.
const SPEED_STEP: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// It lies over the picture while the cursor is there.
    Hover,
    /// It takes a space of its own.
    Always,
    /// It lies over the picture and only a key shows and hides it.
    Toggle,
}

impl Mode {
    /// As the config calls them.
    pub const NAMES: [(&str, Self); 3] = [("toggle", Self::Toggle), ("always", Self::Always), ("hover", Self::Hover)];
}

/// A pressed key and what it asks for, as the config calls them.
pub type Message = (String, &'static str);

/// Without the parts of a second. Times are sums, and what those miss by must not cost a second.
pub fn whole_seconds(seconds: f64) -> u64 {
    (seconds * 1e6).round() as u64 / 1_000_000
}

/// `0:45:00`, as long as `longest` is written: with no more digits before the minutes than that needs.
fn time_text(seconds: f64, longest: f64) -> String {
    let whole = |seconds: f64| {
        let seconds = whole_seconds(seconds);
        format!("{:06}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    };
    let length = whole(longest).trim_start_matches(['0', ':']).len().max("0:00".len());
    let text = whole(seconds);
    text[text.len() - length..].to_owned()
}

/// The same to a thousandth of a second.
pub fn exact_time(seconds: f64, duration: Option<f64>) -> String {
    let thousandths = (seconds * 1e6).round() as u64 / 1000 % 1000;
    format!("{}.{thousandths:03}", time_text(seconds, duration.unwrap_or(seconds)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Timeline,
    Volume,
    Speed,
    Button(Action),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Slider {
    start: f32,
    length: f32,
    icon: f32,
    /// The line between it and what is on its left.
    line: f32,
    /// Where the number ends, when there is room for it.
    number: Option<f32>,
}

/// The controls that a file has a use for, placed in a window of some width.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    width: f32,
    /// Whether the duration is known, so that the timeline works.
    can_seek: bool,
    volume: Option<Slider>,
    /// `None` for an image, which has nothing but the buttons for other files.
    speed: Option<Slider>,
}

impl Layout {
    fn new(width: f32, player: &Player) -> Self {
        let length = ((width - 368.0) / 2.0).clamp(60.0, 120.0);
        let has_numbers = width >= NUMBERS_FROM;
        let place = |edge: f32, number: f32| {
            let start = edge - if has_numbers { number } else { 0.0 } - length;
            Slider { start, length, icon: start - 32.0, line: start - 44.0, number: has_numbers.then_some(edge) }
        };
        let speed = place(width - EDGE, 58.0);
        let volume = place(speed.line - if has_numbers { 8.0 } else { 12.0 }, 42.0);
        Self {
            width,
            can_seek: player.duration().is_some() && !player.is_still(),
            volume: player.has_sound().then_some(volume),
            speed: (!player.is_still()).then_some(speed),
        }
    }

    /// The buttons there are, from the left.
    fn buttons(&self) -> &'static [Action] {
        let all = &[Action::PlayToggle, Action::Previous, Action::Next, Action::RepeatToggle];
        if self.speed.is_some() { all } else { &all[1..3] }
    }

    /// Where the last button ends.
    fn buttons_end(&self) -> f32 {
        self.buttons().len() as f32 * BUTTON
    }

    /// The upper edge of the panel. Without a timeline everything else stays where it is.
    fn top(&self) -> f32 {
        if self.speed.is_some() { 0.0 } else { TIMELINE }
    }

    /// What there is at this point. The edges count too.
    fn control_at(&self, (x, y): (f32, f32)) -> Option<Control> {
        if self.can_seek && (0.0..=self.width).contains(&x) && (0.0..=TIMELINE).contains(&y) {
            return Some(Control::Timeline);
        }
        let is_on = |slider: Option<Slider>| {
            let along = |slider: Slider| (slider.start - REACH..=slider.start + slider.length + REACH).contains(&x);
            slider.is_some_and(along) && (HANDLE.1..=HANDLE.1 + HANDLE.3).contains(&y)
        };
        if is_on(self.volume) {
            return Some(Control::Volume);
        }
        if is_on(self.speed) {
            return Some(Control::Speed);
        }
        let is_on = |place: usize| contains((place as f32 * BUTTON, TIMELINE, BUTTON, BUTTON), (x, y));
        let mut buttons = self.buttons().iter().enumerate();
        buttons.find(|(place, _)| is_on(*place)).map(|(_, action)| Control::Button(*action))
    }

    /// The share of a slider's length that `x` stands for.
    fn share(&self, control: Control, x: f32) -> f64 {
        let (start, length) = match control {
            Control::Volume => self.volume.map_or((0.0, 1.0), |slider| (slider.start, slider.length)),
            Control::Speed => self.speed.map_or((0.0, 1.0), |slider| (slider.start, slider.length)),
            // The cursor gets no further than the last pixel, which must stand for the very end.
            _ if x >= self.width - 1.0 => return 1.0,
            _ => (0.0, self.width),
        };
        f64::from((x - start) / length).clamp(0.0, 1.0)
    }
}

/// Everything that the panel shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    layout: Layout,
    /// Where the position is on the timeline, and the duration. `None` when that is unknown.
    timeline: Option<(f32, f64)>,
    /// The position and the duration.
    time: (String, Option<String>),
    /// Takes the place of the time.
    message: Option<Message>,
    /// Where the cursor is on the timeline and the time there.
    at_cursor: Option<(f32, String)>,
    /// The button under the cursor.
    hovered: Option<Action>,
    is_playing: bool,
    repeats: bool,
    volume: f64,
    is_muted: bool,
    speed: f64,
    /// Whether there is a previous and a next file.
    neighbours: [bool; 2],
}

pub struct Panel {
    mode: Mode,
    /// Of the window.
    width: f32,
    /// The upper edge, for the file that was open last.
    top: f32,
    /// In the `hover` mode: whether the cursor has brought it up. In the `toggle` mode: whether the key has.
    is_raised: bool,
    /// Runs while the cursor is over the place of the hidden panel or away from the visible one.
    turning: Option<Task<()>>,
    /// Where the cursor is, `None` when something else is there.
    cursor: Option<(f32, f32)>,
    /// What a mouse button was pressed on.
    pressed: Option<(MouseButton, Control)>,
    /// The share of a slider that was set last while it is dragged.
    set: Option<f64>,
}

impl Panel {
    /// `is_active` tells whether it is there from the start in the `toggle` mode.
    pub fn new(mode: Mode, is_active: bool) -> Self {
        let is_raised = mode == Mode::Toggle && is_active;
        Self { mode, width: 0.0, top: 0.0, is_raised, turning: None, cursor: None, pressed: None, set: None }
    }

    // ---- its place

    /// Takes the width of the window and what plays the open file, if there is one.
    pub fn fit(&mut self, width: f32, player: Option<&Player>, cx: &mut Context<Self>) {
        self.width = width;
        let top = player.map_or(self.top, |player| Layout::new(width, player).top());
        if top != self.top {
            self.top = top;
            self.turn(cx);
        }
    }

    pub fn height(&self) -> f32 {
        HEIGHT - self.top
    }

    // ---- when it is visible

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn is_visible(&self) -> bool {
        self.mode == Mode::Always || self.is_raised
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if mode != self.mode {
            let is_raised = match mode {
                Mode::Toggle => self.is_visible(),
                Mode::Hover => self.is_wanted(),
                Mode::Always => false,
            };
            (self.mode, self.turning, self.is_raised) = (mode, None, is_raised);
        }
    }

    /// Shows or hides it in the `toggle` mode.
    pub fn toggle(&mut self) {
        if self.mode == Mode::Toggle {
            self.is_raised = !self.is_raised;
        }
    }

    fn is_wanted(&self) -> bool {
        self.set.is_some()
            || self.cursor.is_some_and(|cursor| contains((0.0, self.top, self.width, self.height()), cursor))
    }

    /// Shows or hides it in the `hover` mode when the cursor has been there long enough.
    fn turn(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Hover || self.is_wanted() == self.is_raised {
            self.turning = None;
        } else if self.turning.is_none() {
            self.turning = Some(cx.spawn(async move |panel, cx| {
                cx.background_executor().timer(HOVER).await;
                let _ = panel.update(cx, |panel, cx| {
                    (panel.turning, panel.is_raised) = (None, !panel.is_raised);
                    cx.notify();
                });
            }));
        }
    }

    // ---- the mouse

    /// `player` is what plays the open file, if there is one.
    pub fn move_cursor(&mut self, cursor: Option<(f32, f32)>, player: Option<&Player>, cx: &mut Context<Self>) {
        self.cursor = cursor;
        if let (Some(cursor), Some(player), Some(_)) = (cursor, player, self.set) {
            self.drag(cursor, player);
        }
        self.turn(cx);
    }

    fn control_at_cursor(&self, player: &Player) -> Option<Control> {
        Layout::new(self.width, player).control_at(self.cursor.filter(|_| self.is_visible())?)
    }

    /// A press while another button is held is not one.
    pub fn press(&mut self, button: MouseButton, player: &Player) {
        if self.pressed.is_some() {
            return;
        }
        self.pressed = self.control_at_cursor(player).map(|control| (button, control));
        if let (Some((MouseButton::Left, control)), Some(cursor)) = (self.pressed, self.cursor)
            && !matches!(control, Control::Button(_))
        {
            player.set_held(control == Control::Timeline);
            self.drag(cursor, player);
        }
    }

    /// Moves the handle of the pressed slider there. Setting the same place again would seek for nothing.
    fn drag(&mut self, (x, _): (f32, f32), player: &Player) {
        let Some((_, control)) = self.pressed else { return };
        let share = Layout::new(self.width, player).share(control, x);
        let last = self.set.replace(share);
        if last == Some(share) {
            return;
        }
        let of = |range: RangeInclusive<f64>| range.start() + share * (range.end() - range.start());
        match control {
            Control::Timeline => {
                let position = share * player.duration().unwrap_or(0.0);
                if last.is_some() { player.drag(position) } else { player.seek(position) }
            }
            Control::Volume => player.set_volume((of(VOLUMES) * 100.0).round() / 100.0),
            Control::Speed => player.set_speed((of(SPEEDS) / SPEED_STEP).round() * SPEED_STEP),
            Control::Button(_) => {}
        }
    }

    /// Tells what was asked for with a button. A click with the right one gives a slider what the player starts with.
    pub fn release(
        &mut self,
        button: MouseButton,
        player: &Player,
        initial: Settings,
        cx: &mut Context<Self>,
    ) -> Option<Action> {
        let (_, control) = self.pressed.filter(|(pressed, _)| *pressed == button)?;
        self.let_go(Some(player), cx);
        match (button, control) {
            _ if self.control_at_cursor(player) != Some(control) => {}
            (MouseButton::Left, Control::Button(action)) => return Some(action),
            (MouseButton::Right, Control::Volume) => player.set_volume(initial.volume),
            (MouseButton::Right, Control::Speed) => player.set_speed(initial.speed),
            _ => {}
        }
        None
    }

    /// Ends a press that leads to nothing any more.
    pub fn let_go(&mut self, player: Option<&Player>, cx: &mut Context<Self>) {
        (self.pressed, self.set) = (None, None);
        if let Some(player) = player {
            player.set_held(false);
        }
        self.turn(cx);
    }

    // ---- how it looks

    /// `None` while it is hidden.
    pub fn shown(
        &self,
        player: &Player,
        neighbours: [bool; 2],
        message: Option<&Message>,
        window: &Window,
    ) -> Option<Shown> {
        let layout = Layout::new(self.width, player);
        let (settings, position, duration) = (player.settings(), player.position(), player.duration());
        let duration = duration.filter(|_| layout.can_seek);
        let longest = duration.unwrap_or(position);
        let is_on_timeline = match self.pressed.filter(|_| self.set.is_some()) {
            Some((_, control)) => control == Control::Timeline,
            None => self.control_at_cursor(player) == Some(Control::Timeline),
        };
        let is_pressed_only = |control: &Control| self.pressed.is_none_or(|(_, pressed)| pressed == *control);
        let hovered = self.control_at_cursor(player).filter(is_pressed_only).and_then(|control| match control {
            Control::Button(Action::Previous) if !neighbours[0] => None,
            Control::Button(Action::Next) if !neighbours[1] => None,
            Control::Button(action) => Some(action),
            _ => None,
        });
        let at_cursor = duration.zip(self.cursor).filter(|_| is_on_timeline);
        self.is_visible().then(|| Shown {
            layout,
            timeline: duration
                .map(|duration| (window.pixel_snap(px(self.width * (position / duration) as f32)).into(), duration)),
            time: (time_text(position, longest), duration.map(|duration| time_text(duration, longest))),
            message: message.cloned(),
            at_cursor: at_cursor
                .map(|(duration, (x, _))| (x, time_text(layout.share(Control::Timeline, x) * duration, duration))),
            hovered,
            is_playing: player.is_playing(),
            repeats: settings.repeats,
            volume: settings.volume,
            is_muted: settings.is_muted,
            speed: settings.speed,
            neighbours,
        })
    }
}

/// The marks of a timeline: where they are and how high.
fn marks(duration: f64, width: f32) -> impl Iterator<Item = (f32, f32)> {
    let second = f64::from(width) / duration;
    let first = MARKS.iter().position(|step| f64::from(*step) * second >= MARKS_GAP).unwrap_or(MARKS.len());
    let steps = &MARKS[first..];
    let times = steps.first().into_iter().flat_map(|step| (1..).map(move |number| number * step));
    times.take_while(move |time| f64::from(*time) < duration).map(move |time| {
        let is_of = |step: &&u32| time % **step == 0;
        let mut steps = steps.iter().zip(MARKS_HEIGHTS).filter(|(step, _)| is_of(step));
        let height = steps.next_back().map_or(0.0, |(_, height)| height);
        ((f64::from(time) * second).floor() as f32, height)
    })
}

impl Shown {
    pub fn paint(&self, sheet: &Sheet, colors: Colors, window: &mut Window, cx: &mut App) {
        let layout = &self.layout;
        let (width, top) = (layout.width, layout.top());
        sheet.fill((0.0, top, width, HEIGHT - top), 0.0, rgb(colors.surface), window);
        sheet.fill((0.0, TIMELINE, width, 1.0), 0.0, rgb(colors.line), window);
        if layout.speed.is_some() {
            self.paint_timeline(sheet, colors, window, cx);
        }
        let line_at = |x: f32, window: &mut Window| {
            sheet.fill((x, TIMELINE + 1.0, 1.0, BUTTON - 1.0), 0.0, rgb(colors.line), window);
        };
        for (place, button) in layout.buttons().iter().enumerate() {
            let x = place as f32 * BUTTON;
            let (icon, color, ground) = self.button(*button, colors);
            if let Some(ground) = ground {
                sheet.fill((x, TIMELINE + 1.0, BUTTON, BUTTON - 1.0), 0.0, rgb(ground), window);
            }
            sheet.icon(icon, (x + (BUTTON - ICON) / 2.0, ICON_Y, ICON, ICON), color, window, cx);
            line_at(x + BUTTON, window);
        }
        let next = layout.volume.or(layout.speed).map_or(width, |slider| slider.icon);
        let has_message = self.paint_message(next, sheet, colors, window, cx);
        let Some(speed) = layout.speed else { return };
        // Right after the buttons there is a line already.
        let buttons = layout.buttons_end() + 8.0;
        for slider in [layout.volume, layout.speed].into_iter().flatten().filter(|slider| slider.line > buttons) {
            line_at(slider.line, window);
        }
        if !has_message {
            self.paint_time(next, sheet, colors, window, cx);
        }

        let share =
            |value: f64, range: RangeInclusive<f64>| ((value - range.start()) / (range.end() - range.start())) as f32;
        if let Some(slider) = layout.volume {
            let icon = if self.is_muted || self.volume == 0.0 { "icons/muted.svg" } else { "icons/volume.svg" };
            let number = format!("{:.0}", self.volume * 100.0);
            slider.paint(share(self.volume, VOLUMES), icon, &number, sheet, colors, window, cx);
        }
        let number = format!("x{:.2}", self.speed);
        speed.paint(share(self.speed, SPEEDS), "icons/speed.svg", &number, sheet, colors, window, cx);
        if let Some((x, time)) = &self.at_cursor {
            self.paint_time_at_cursor(*x, time, sheet, colors, window, cx);
        }
    }

    fn paint_timeline(&self, sheet: &Sheet, colors: Colors, window: &mut Window, cx: &mut App) {
        let Colors { background, line, fill, dim, text, accent, .. } = colors;
        let (whole, edge) = ((0.0, 0.0, self.layout.width, TIMELINE), (0.0, 0.0, self.layout.width, 1.0));
        sheet.fill(whole, 0.0, rgb(background), window);
        let Some((played, duration)) = self.timeline else {
            sheet.hatch(whole, HATCH, fill, window);
            return sheet.fill(edge, 0.0, rgb(line), window);
        };
        sheet.fill((0.0, 0.0, played, TIMELINE), 0.0, rgb(fill), window);
        for (x, height) in marks(duration, self.layout.width) {
            let color = match (x < played, height == MARKS_HEIGHTS[2]) {
                (true, true) => text,
                (true, false) | (false, true) => dim,
                (false, false) => fill,
            };
            sheet.fill((x, TIMELINE - height, 1.0, height), 0.0, rgb(color), window);
        }
        sheet.fill(edge, 0.0, rgb(line), window);
        sheet.fill((played - 1.0, 0.0, 2.0, TIMELINE + 1.0), 0.0, rgb(accent), window);
        sheet.icon("icons/position.svg", (played - 6.0, 0.0, 12.0, 10.0), accent, window, cx);
    }

    /// The icon, its color and what is under it.
    fn button(&self, action: Action, colors: Colors) -> (&'static str, Color, Option<Color>) {
        let Colors { raised, line, fill, dim, text, .. } = colors;
        let (icon, color, is_on) = match action {
            Action::Previous => ("icons/previous.svg", if self.neighbours[0] { text } else { line }, false),
            Action::Next => ("icons/next.svg", if self.neighbours[1] { text } else { line }, false),
            Action::RepeatToggle => ("icons/repeat.svg", dim, self.repeats),
            _ if self.is_playing => ("icons/pause.svg", text, false),
            _ => ("icons/play.svg", text, true),
        };
        match self.hovered == Some(action) {
            _ if is_on => (icon, text, Some(fill)),
            true => (icon, text, Some(raised)),
            false => (icon, color, None),
        }
    }

    /// The pressed key, if there is one and it fits. `next` is where the next control begins.
    fn paint_message(&self, next: f32, sheet: &Sheet, colors: Colors, window: &mut Window, cx: &mut App) -> bool {
        let Some((key, action)) = &self.message else { return false };
        let (key, action) = (format!("{key}:"), format!(" {action}"));
        let start = self.layout.buttons_end() + TIME_X;
        let end = start + TEXT.width(&key, window, cx);
        let fits = end + REST.width(&action, window, cx) + TIME_GAP <= next;
        if fits {
            sheet.text(&key, (start, BASELINE), (TEXT, colors.accent), window, cx);
            sheet.text(&action, (end, BASELINE), (REST, colors.accent), window, cx);
        }
        fits
    }

    /// The position and after it the duration or, when that is unknown, a note. `next` is where the next control
    /// begins.
    fn paint_time(&self, next: f32, sheet: &Sheet, colors: Colors, window: &mut Window, cx: &mut App) {
        let (position, duration) = &self.time;
        let rest = format!(" {}", duration.as_deref().unwrap_or("can’t seek"));
        let start = self.layout.buttons_end() + TIME_X;
        let end = start + TEXT.width(position, window, cx);
        let has_rest = end + REST.width(&rest, window, cx) + TIME_GAP <= next;
        if has_rest || duration.is_none() && end + TIME_GAP <= next {
            sheet.text(position, (start, BASELINE), (TEXT, colors.text), window, cx);
            if has_rest {
                sheet.text(&rest, (end, BASELINE), (REST, colors.dim), window, cx);
            }
        }
    }

    fn paint_time_at_cursor(
        &self,
        x: f32,
        time: &str,
        sheet: &Sheet,
        colors: Colors,
        window: &mut Window,
        cx: &mut App,
    ) {
        let x = x.floor().clamp(0.0, self.layout.width - 1.0);
        let width = (TEXT.width(time, window, cx) + 2.0 * BOX_EDGE).ceil();
        let left = (x - (width / 2.0).floor()).min(self.layout.width - width).max(0.0);
        sheet.float((left, BOX_Y, width, BOX), &[NEAR], colors, window, |window| {
            sheet.text(time, (left + BOX_EDGE, BOX_BASELINE), (TEXT, colors.text), window, cx);
        });
        sheet.fill((x, BOX_Y + BOX, 1.0, TIMELINE - BOX_Y - BOX), 0.0, rgb(colors.text), window);
    }
}

impl Slider {
    fn paint(
        &self,
        share: f32,
        icon: &'static str,
        number: &str,
        sheet: &Sheet,
        colors: Colors,
        window: &mut Window,
        cx: &mut App,
    ) {
        let filled = (self.length * share).round();
        let (left, top, width, height) = HANDLE;
        let handle = (filled + left).clamp(0.0, self.length - width);
        sheet.icon(icon, (self.icon, ICON_Y, ICON, ICON), colors.dim, window, cx);
        sheet.fill((self.start, TRACK_Y, self.length, TRACK), 0.0, rgb(colors.background), window);
        sheet.fill((self.start, TRACK_Y, filled, TRACK), 0.0, rgb(colors.fill), window);
        sheet.fill((self.start + handle, top, width, height), 0.0, rgb(colors.text), window);
        if let Some(end) = self.number {
            let start = end - TEXT.width(number, window, cx);
            sheet.text(number, (start, BASELINE), (TEXT, colors.text), window, cx);
        }
    }
}
