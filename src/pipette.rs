//! The box that shows the pixels of the picture around the cursor and the color of the one under it.
//!
//! Its coordinates are those of mockups/pipette.svg.

use crate::{
    sheet::{Area, FAR, NEAR, Sheet, Style},
    theme::{Color, Colors},
};
use gpui::*;

/// Pixels of the picture in each direction.
pub const SIDE: i32 = 11;
const CELL: f32 = 14.0;
const SIZE: (f32, f32) = (170.0, 206.0);
/// From the cursor to the box.
const DISTANCE: f32 = 20.0;
const EDGE: f32 = 8.0;
/// Between the pixels.
const GRID_OPACITY: f32 = 0.22;
const RULE_Y: f32 = 169.0;
const SAMPLE: Area = (8.0, 178.0, 20.0, 20.0);

pub struct Pipette {
    /// As they are shown, row by row.
    pub pixels: Vec<[u8; 4]>,
    /// The color and alpha of the pixel in the middle as the file has it, if it has an alpha channel.
    pub in_file: Option<[u8; 4]>,
}

impl Pipette {
    fn middle(&self) -> Color {
        number(self.pixels[self.pixels.len() / 2])
    }

    /// The color of the pixel in the middle.
    pub fn text(&self) -> String {
        match self.in_file {
            Some(color) => format!("{:08X}", u32::from_be_bytes(color)),
            None => format!("{:06X}", self.middle()),
        }
    }

    pub fn paint(&self, cursor: Point<Pixels>, colors: Colors, window: &mut Window, cx: &mut App) {
        let sheet = Sheet::at(place(cursor, window.viewport_size()));
        sheet.float((0.0, 0.0, SIZE.0, SIZE.1), &[FAR, NEAR], colors, window, |window| {
            for (index, color) in self.pixels.iter().enumerate() {
                let (column, row) = (index % SIDE as usize, index / SIDE as usize);
                let corner = |place: usize| EDGE + place as f32 * CELL;
                sheet.fill((corner(column), corner(row), CELL, CELL), 0.0, rgb(number(*color)), window);
            }
            let (whole, grid) = (SIDE as f32 * CELL, black().opacity(GRID_OPACITY));
            for place in 0..=SIDE {
                // The last line is inside too.
                let at = EDGE + (place as f32 * CELL).min(whole - 1.0);
                sheet.fill((at, EDGE, 1.0, whole), 0.0, grid, window);
                sheet.fill((EDGE, at, whole, 1.0), 0.0, grid, window);
            }
            // Black and white can be told from any picture.
            sheet.frame((76.0, 76.0, 18.0, 18.0), 0.0, 3.0, 0x000000, window);
            sheet.frame((77.0, 77.0, 16.0, 16.0), 0.0, 1.0, 0xffffff, window);
            sheet.fill((0.0, RULE_Y, SIZE.0, 1.0), 0.0, rgb(colors.line), window);
            sheet.fill(SAMPLE, 0.0, rgb(self.middle()), window);
            sheet.frame(SAMPLE, 0.0, 1.0, colors.fill, window);
            let style = Style::mono(15.0).weight(FontWeight::SEMIBOLD);
            sheet.text(&self.text(), (38.0, 193.3), (style, colors.text), window, cx);
        });
    }
}

fn number([red, green, blue, _]: [u8; 4]) -> Color {
    u32::from_be_bytes([0, red, green, blue])
}

/// Right of the cursor and below it, or on its other side where the box does not fit.
fn place(cursor: Point<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let along = |cursor: Pixels, length: f32, whole: Pixels| {
        let (after, last) = (cursor + px(DISTANCE), whole - px(length));
        let start = if after <= last { after } else { cursor - px(DISTANCE + length) };
        start.min(last).max(px(0.0))
    };
    point(along(cursor.x, SIZE.0, window.width), along(cursor.y, SIZE.1, window.height))
}
