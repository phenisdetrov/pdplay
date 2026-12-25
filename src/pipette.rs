//! The box that shows the pixels of the picture around the chosen one and the color of that one.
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
/// From the chosen pixel to the box.
const DISTANCE: f32 = 20.0;
/// Where the arms of the cross begin and end, from its middle.
const ARM: (f32, f32) = (4.0, 11.0);
const EDGE: f32 = 8.0;
/// Between the pixels.
const GRID_OPACITY: f32 = 0.22;
const RULE_Y: f32 = 169.0;
const SAMPLE: Area = (8.0, 178.0, 20.0, 20.0);

pub struct Pipette {
    /// Where the chosen pixel is in the window.
    pub at: Point<Pixels>,
    /// Whether the keys have moved it there, away from the cursor.
    pub is_moved: bool,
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

    /// In the place of the cursor, and like it.
    fn paint_cross(&self, window: &mut Window) {
        let sheet = Sheet::at(self.at);
        // Black and white can be told from any picture.
        for (width, color) in [(4.0, 0x000000), (2.0, 0xffffff)] {
            for start in [-ARM.1, ARM.0] {
                let (length, side) = (ARM.1 - ARM.0, -width / 2.0);
                sheet.fill((side, start, width, length), 0.0, rgb(color), window);
                sheet.fill((start, side, length, width), 0.0, rgb(color), window);
            }
        }
    }

    pub fn paint(&self, colors: Colors, window: &mut Window, cx: &mut App) {
        let sheet = Sheet::at(place(self.at, window.viewport_size()));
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
        // Over the shadow of the box.
        if self.is_moved {
            self.paint_cross(window);
        }
    }
}

fn number([red, green, blue, _]: [u8; 4]) -> Color {
    u32::from_be_bytes([0, red, green, blue])
}

/// Right of the chosen pixel and below it, or on its other side where the box does not fit.
fn place(at: Point<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let along = |at: Pixels, length: f32, whole: Pixels| {
        let (after, last) = (at + px(DISTANCE), whole - px(length));
        let start = if after <= last { after } else { at - px(DISTANCE + length) };
        start.min(last).max(px(0.0))
    };
    point(along(at.x, SIZE.0, window.width), along(at.y, SIZE.1, window.height))
}
