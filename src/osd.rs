//! A box over the picture that tells for a moment what a key has done.
//!
//! Its coordinates are those of mockups/osd.svg.

use crate::{
    sheet::{FAR, NEAR, Sheet, Style},
    theme::Colors,
};
use gpui::*;
use std::time::Duration;

/// How long it is lit after each press.
pub const FLASH: Duration = Duration::from_millis(30);

/// From the edges of the window, or from the bitrate above it.
const PLACE: f32 = 20.0;
const HEIGHT: f32 = 44.0;
const EDGE: f32 = 14.0;
const BASELINE: f32 = 29.0;
const TEXT: Style = Style::mono(20.0).weight(FontWeight::SEMIBOLD);

/// What it can say.
pub enum Told {
    /// The position of the open file, once a step that waits for its picture is done.
    Position,
    Text(String),
}

pub struct Osd {
    pub text: String,
    /// The text is the position before a step that is not done yet.
    pub is_waiting: bool,
    pub is_lit: bool,
    /// Ends the light and then all of it.
    pub _ends: Task<()>,
}

impl Osd {
    /// `above` is the height of what lies along the upper edge of the window.
    pub fn paint(&self, above: f32, colors: Colors, window: &mut Window, cx: &mut App) {
        let sheet = Sheet::at(point(px(PLACE), px(above + PLACE)));
        let space = f32::from(window.viewport_size().width) - 2.0 * PLACE;
        let text = TEXT.cut(&self.text, space - 2.0 * EDGE, window, cx);
        let width = (TEXT.width(&text, window, cx) + 2.0 * EDGE).ceil().min(space);
        let ground = if self.is_lit { colors.raised } else { colors.surface };
        let colors = Colors { surface: ground, ..colors };
        sheet.float((0.0, 0.0, width, HEIGHT), &[FAR, NEAR], colors, window, |window| {
            sheet.text(&text, (EDGE, BASELINE), (TEXT, colors.text), window, cx);
        });
    }
}
