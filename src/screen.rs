//! What the window shows instead of a file: that there is none, or why it has failed.
//!
//! Its coordinates begin 32 above and to the left of the frame in mockups/empty.svg and mockups/open-error.svg.

use crate::{
    launch::Launch,
    sheet::{Area, Edge, Sheet, Style, contains},
    theme::{Color, Colors},
};
use gpui::*;
use pdplay_engine::error::Error;
use std::time::Duration;

const HEIGHT: f32 = 392.0;
const PADDING: f32 = 32.0;
/// The side of the drop field, also the height of everything.
const FIELD: f32 = 328.0;
const LOG_Y: f32 = 184.0;
const ROW: f32 = 36.0;
/// Of the whole log.
const LOG_HEIGHT: f32 = 176.0;
/// The line between the names and the values.
const RULE_X: f32 = PADDING + 64.0;
/// From the lines to what is written.
const CELL: f32 = 12.0;
const VALUES_X: f32 = RULE_X + CELL;
const COPY: f32 = 15.0;
const COPY_MARGIN: f32 = 11.0;
const LOG: Style = Style::mono(13.0);
const LOG_LINE: f32 = 20.0;
const LOG_BASELINE: f32 = 22.5;
/// The place of `error`, below its line.
const ERROR_Y: f32 = LOG_Y + 2.0 * ROW + 1.0;
const ERROR_HEIGHT: f32 = 103.0;
const FADE: f32 = 32.0;
/// How long the icon shows that the log is copied.
const COPIED: Duration = Duration::from_millis(1500);

pub struct Screen {
    wd: String,
    /// `None` when no file was given.
    path: Option<String>,
    error: String,
    /// The lines that `error` takes.
    lines: Vec<String>,
    scrolled: f32,
    /// Whether the left button was pressed on the copy icon.
    is_pressed: bool,
    /// Runs while the log has just been copied.
    copied: Option<Task<()>>,
}

impl Screen {
    /// `error` is why the file of this launch has failed, if one was given.
    pub fn new(launch: &Launch, error: Option<&Error>, window: &Window, cx: &App) -> Self {
        let error = error.map_or("no file given\nusage: pdplay play PATH".to_owned(), Error::to_string);
        let path = launch.path.as_ref().map(|path| path.to_string_lossy().into_owned());
        let wd = launch.wd.to_string_lossy().into_owned();
        let mut screen = Self { wd, path, error, lines: Vec::new(), scrolled: 0.0, is_pressed: false, copied: None };
        screen.lines = LOG.wrap(&screen.error, screen.end() - CELL - VALUES_X, window, cx);
        screen
    }

    fn path(&self) -> &str {
        self.path.as_deref().unwrap_or("none")
    }

    /// The whole log, nothing hidden or cut.
    pub fn log(&self) -> String {
        format!("wd: {}\npath: {}\nerror: {}", self.wd, self.path(), self.error)
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.log()));
        self.copied = Some(cx.spawn(async move |screen, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = screen.update(cx, |screen, cx| {
                screen.copied = None;
                cx.notify();
            });
        }));
    }

    // ---- where everything is

    /// The right end of the left column.
    fn end(&self) -> f32 {
        PADDING + if self.path.is_none() { 352.0 } else { 312.0 }
    }

    fn copy_area(&self) -> Area {
        (self.end() - COPY_MARGIN - COPY, LOG_Y + COPY_MARGIN, COPY, COPY)
    }

    fn field_area(&self) -> Area {
        (self.end() + PADDING, PADDING, FIELD, FIELD)
    }

    fn sheet(&self, window: &Window) -> Sheet {
        Sheet::in_the_middle((self.end() + FIELD + 2.0 * PADDING, HEIGHT), window)
    }

    /// Whether a file can be dropped at this point of the window.
    pub fn has_field_at(&self, position: Point<Pixels>, window: &Window) -> bool {
        contains(self.field_area(), self.sheet(window).locate(position))
    }

    fn has_copy_at(&self, position: Point<Pixels>, window: &Window) -> bool {
        contains(self.copy_area(), self.sheet(window).locate(position))
    }

    // ---- the mouse

    pub fn press(&mut self, position: Point<Pixels>, window: &Window) {
        self.is_pressed = self.has_copy_at(position, window);
    }

    pub fn release(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if self.is_pressed && self.has_copy_at(position, window) {
            self.copy(cx);
        }
        self.is_pressed = false;
    }

    pub fn turn_wheel(&mut self, position: Point<Pixels>, delta: ScrollDelta, window: &Window) {
        let sheet = self.sheet(window);
        if contains((PADDING, ERROR_Y, self.end() - PADDING, ERROR_HEIGHT), sheet.locate(position)) {
            let down = -sheet.length(delta.pixel_delta(px(LOG_LINE * sheet.scale)).y);
            self.scrolled = (self.scrolled + down).clamp(0.0, self.hidden());
        }
    }

    /// How much of `error` does not fit in its place.
    fn hidden(&self) -> f32 {
        // As much space above and below as in the other rows.
        let height = ROW - LOG_LINE - 1.0 + self.lines.len() as f32 * LOG_LINE;
        (height - ERROR_HEIGHT).max(0.0)
    }

    // ---- how it looks

    /// The parts of `wd` and `path` that are seen.
    pub fn cut_rows(&self, window: &Window, cx: &App) -> [String; 2] {
        let (left, _, _, _) = self.copy_area();
        [(self.wd.as_str(), left - CELL), (self.path(), self.end() - CELL)]
            .map(|(text, end)| LOG.cut(text, end - VALUES_X, window, cx))
    }

    pub fn paint(&self, colors: Colors, window: &mut Window, cx: &mut App) {
        let Colors { background, surface, line: rule, dim, text, .. } = colors;
        window.paint_quad(fill(Bounds::new(Point::default(), window.viewport_size()), rgb(surface)));
        let (sheet, end, has_path) = (self.sheet(window), self.end(), self.path.is_some());
        let message = if has_path { "screens/open-error.svg" } else { "screens/no-file.svg" };
        // The drawing has a margin of 2, because some letters stick out.
        sheet.icon(message, (PADDING - 2.0, PADDING - 2.0, 244.0, 124.0), text, window, cx);
        sheet.icon("screens/face.svg", (end - 70.0, PADDING, 70.0, 120.0), text, window, cx);

        let log = (PADDING, LOG_Y, end - PADDING, LOG_HEIGHT);
        sheet.fill(log, 0.0, rgb(background), window);
        for (row, name) in ["wd", "path", "error"].into_iter().enumerate() {
            let y = LOG_Y + row as f32 * ROW;
            sheet.fill((PADDING, y, end - PADDING, 1.0), 0.0, rgb(rule), window);
            sheet.text(name, (PADDING + CELL, y + LOG_BASELINE), (LOG, dim), window, cx);
        }
        sheet.fill((RULE_X, LOG_Y, 1.0, LOG_HEIGHT), 0.0, rgb(rule), window);
        let [wd, path] = self.cut_rows(window, cx);
        sheet.text(&wd, (VALUES_X, LOG_Y + LOG_BASELINE), (LOG, text), window, cx);
        let (icon, color) =
            if self.copied.is_some() { ("screens/copied.svg", text) } else { ("screens/copy.svg", dim) };
        sheet.icon(icon, self.copy_area(), color, window, cx);
        let color = if has_path { text } else { dim };
        sheet.text(&path, (VALUES_X, LOG_Y + ROW + LOG_BASELINE), (LOG, color), window, cx);

        let width = end - 1.0 - VALUES_X;
        sheet.inside((VALUES_X, ERROR_Y, width, ERROR_HEIGHT), window, |window| {
            for (index, line) in self.lines.iter().enumerate() {
                let y = ERROR_Y - 1.0 + LOG_BASELINE + index as f32 * LOG_LINE - self.scrolled;
                sheet.text(line, (VALUES_X, y), (LOG, text), window, cx);
            }
        });
        if self.scrolled < self.hidden() {
            let area = (VALUES_X, ERROR_Y + ERROR_HEIGHT - FADE, width, FADE);
            sheet.fade(area, Edge::Bottom, background, window);
        }

        sheet.frame(log, 0.0, 1.0, rule, window);

        let field = self.field_area();
        sheet.fill(field, 0.0, rgb(background), window);
        sheet.frame(field, 0.0, 1.0, rule, window);
        sheet.icon("screens/field.svg", field, text, window, cx);
        let mut centered = |words: &str, y: f32, style: Style, color: Color| {
            let x = field.0 + (FIELD - style.width(words, window, cx)) / 2.0;
            sheet.text(words, (x, PADDING + y), (style, color), window, cx);
        };
        let invitation = if has_path { "Drop another file here" } else { "Drop a file here" };
        centered(invitation, 160.0, Style::sans(24.0).weight(FontWeight::MEDIUM), text);
        centered("or press Tab", 190.0, Style::sans(18.0), dim);
    }
}
