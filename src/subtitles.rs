//! The subtitles over the picture: how they look, where they stand, and how they are moved.
//!
//! Lengths in `em` are parts of the size of the text. The proportions are those of mockups/subtitles.svg.

use crate::sheet::Style;
use gpui::*;
use pdplay_engine::subtitles::{Entry, Look, Piece, Subtitles};
use std::{collections::HashMap, sync::Arc};

/// The size of the text at the scale 1, as a part of the height of the window.
const SIZE: f32 = 0.045;
/// No line is wider, as a part of the width of the window.
const WIDEST: f32 = 0.8;
/// Below the lowest one, as a part of the height of the window.
const BELOW: f32 = 0.03;
/// The height of a line, in em.
const LINE: f32 = 1.3;
/// How far the background goes on beside the text, in em.
const EDGE: f32 = 0.25;
/// Between the boxes of two files, in em.
const GAP: f32 = 0.25;
/// The thickness of the line under a text, in em.
const UNDERLINE: f32 = 0.06;

/// Reads `RRGGBBAA`.
pub fn parse_ground(text: &str) -> Option<u32> {
    let is_color = text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    u32::from_str_radix(text, 16).ok().filter(|_| is_color)
}

/// What is on the screen of one file.
struct Text {
    lines: Vec<(Bounds<Pixels>, ShapedLine)>,
    /// Around all of them.
    area: Bounds<Pixels>,
}

/// One that is being moved.
struct Grabbed {
    number: usize,
    /// Where the cursor was.
    cursor: Point<Pixels>,
    /// Where the box was.
    place: Point<Pixels>,
}

pub struct SubtitlesView {
    pub is_visible: bool,
    /// 1 is the usual size.
    pub scale: f32,
    /// `RRGGBBAA`.
    pub ground: u32,
    /// Where the boxes were moved to, by the number of the file. A place is the middle of the lower edge, here as a
    /// part of the window.
    moved: Vec<Option<Point<f32>>>,
    grabbed: Option<Grabbed>,
    /// What was drawn last.
    texts: Vec<Option<Text>>,
    /// The boxes that were needed last: for each file, with what they depend on.
    boxes: Vec<(Arc<Subtitles>, (usize, Measures), Size<Pixels>)>,
    /// Those that were needed, in em.
    widths: HashMap<(char, Look), f32>,
}

/// The lengths in a window.
#[derive(Clone, Copy, PartialEq)]
struct Measures {
    window: Size<Pixels>,
    /// Of the text.
    size: Pixels,
    /// Of a line. It fills whole pixels of the screen.
    line: Pixels,
    pixel: Pixels,
}

impl SubtitlesView {
    pub fn new(is_visible: bool, scale: f32, ground: u32) -> Self {
        let (moved, texts, boxes) = (Vec::new(), Vec::new(), Vec::new());
        Self { is_visible, scale, ground, moved, grabbed: None, texts, boxes, widths: HashMap::new() }
    }

    pub fn reset_places(&mut self) {
        (self.moved, self.grabbed) = (Vec::new(), None);
    }

    /// Where the texts are that are on the screen, by the number of the file.
    pub fn areas(&self) -> Vec<Option<Bounds<Pixels>>> {
        self.texts.iter().map(|text| text.as_ref().map(|text| text.area)).collect()
    }

    // ---- the mouse

    /// Takes hold of the text that is there.
    pub fn grab(&mut self, cursor: Point<Pixels>) {
        let is_there = |text: &Option<Text>| text.as_ref().is_some_and(|text| text.area.contains(&cursor));
        self.grabbed = self.texts.iter().rposition(is_there).and_then(|number| {
            let area = self.texts[number].as_ref()?.area;
            Some(Grabbed { number, cursor, place: point(area.center().x, area.bottom()) })
        });
    }

    /// Tells whether it moves anything.
    pub fn drag(&mut self, cursor: Point<Pixels>, files: &[Arc<Subtitles>], window: &Window, cx: &App) -> bool {
        let Some(Grabbed { number, cursor: from, place }) = self.grabbed else { return false };
        let Some(file) = files.get(number).filter(|_| cursor != from || self.moved(number).is_some()) else {
            return false;
        };
        let measures = self.measures(window);
        let place = inside(place + cursor - from, self.size_of_box(file, measures, window, cx), measures.window);
        self.moved.resize(self.moved.len().max(number + 1), None);
        self.moved[number] = Some(point(place.x / measures.window.width, place.y / measures.window.height));
        true
    }

    pub fn let_go(&mut self) {
        self.grabbed = None;
    }

    fn moved(&self, number: usize) -> Option<Point<f32>> {
        self.moved.get(number).copied().flatten()
    }

    // ---- drawing

    fn measures(&self, window: &Window) -> Measures {
        let place = window.viewport_size();
        let (size, pixel) = (place.height * SIZE * self.scale, px(1.0 / window.scale_factor()));
        Measures { window: place, size, line: whole(size * LINE, pixel), pixel }
    }

    /// Puts together what is on the screen. `below` is the height of what they stand above.
    pub fn show(
        &mut self,
        files: &[Arc<Subtitles>],
        shown: &[Vec<Arc<Entry>>],
        below: Pixels,
        window: &Window,
        cx: &App,
    ) {
        let measures = self.measures(window);
        let Measures { window: place, size, line, pixel } = measures;
        let middle = place.width / 2.0;
        let mut bottom = place.height - below - place.height * BELOW;
        self.texts.clear();
        self.boxes.retain(|(known, ..)| files.iter().any(|file| Arc::ptr_eq(file, known)));
        for (number, (file, entries)) in files.iter().zip(shown).enumerate() {
            let moved = self.moved(number);
            // The largest entry matters only here: going through all of them takes a while.
            let has_box = moved.is_some() || files.len() > 1;
            let needed = has_box.then(|| self.size_of_box(file, measures, window, cx)).unwrap_or_default();
            let usual = point(middle, bottom);
            let at = moved.map_or(usual, |moved| point(place.width * moved.x, place.height * moved.y));
            let at = if has_box { inside(at, needed, place) } else { at };
            bottom -= needed.height + size * GAP;

            let lines = entries.iter().flat_map(|entry| &entry.lines);
            let lines: Vec<_> = lines.flat_map(|line| self.wrap(line, measures, window, cx)).collect();
            let top = whole(at.y, pixel) - line * lines.len() as f32;
            let lines = lines.iter().enumerate().map(|(index, (pieces, _))| {
                let text = shape(pieces, size, window, cx);
                let width = whole(text.width + size * EDGE * 2.0, pixel);
                let origin = point(whole(at.x - width / 2.0, pixel), top + line * index as f32);
                (Bounds::new(origin, gpui::size(width, line)), text)
            });
            let lines: Vec<_> = lines.collect();
            let area = lines.iter().map(|(area, _)| *area).reduce(|all, area| all.union(&area));
            self.texts.push(area.map(|area| Text { lines, area }));
        }
    }

    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        for (area, text) in self.texts.iter().flatten().flat_map(|text| &text.lines) {
            window.paint_quad(fill(*area, rgba(self.ground)));
            let origin = point(area.center().x - text.width / 2.0, area.origin.y);
            let painted = text.paint(origin, area.size.height, TextAlign::Left, None, window, cx);
            debug_assert!(painted.is_ok(), "{painted:?}");
        }
    }

    /// What the largest entry of a file needs.
    fn size_of_box(&mut self, file: &Arc<Subtitles>, measures: Measures, window: &Window, cx: &App) -> Size<Pixels> {
        let depends_on = (file.count(), measures);
        let known = self.boxes.iter().position(|(known, ..)| Arc::ptr_eq(file, known));
        match known.map(|index| &self.boxes[index]) {
            Some((_, before, size)) if *before == depends_on => return *size,
            _ => _ = known.map(|index| self.boxes.swap_remove(index)),
        }
        let (mut widest, mut most) = (0.0, 0);
        for entry in file.all() {
            let mut count = 0;
            for line in &entry.lines {
                for (_, width) in self.wrap(line, measures, window, cx) {
                    (widest, count) = (f32::max(widest, width), count + 1);
                }
            }
            most = most.max(count);
        }
        let needed = size(measures.size * (widest + EDGE * 2.0), measures.line * most as f32);
        self.boxes.push((file.clone(), depends_on, needed));
        needed
    }

    /// The lines that a line takes in the window, and how wide each of them is in em.
    fn wrap(&mut self, line: &[Piece], measures: Measures, window: &Window, cx: &App) -> Vec<(Vec<Piece>, f32)> {
        let widest = (measures.window.width * WIDEST / measures.size - EDGE * 2.0).max(1.0);
        let signs = line.iter().flat_map(|(text, look)| text.chars().map(|sign| (sign, *look)));
        let signs: Vec<(char, Look, f32)> =
            signs.map(|(sign, look)| (sign, look, self.width(sign, look, window, cx))).collect();
        let mut lines = Vec::new();
        let mut rest = &signs[..];
        while !rest.is_empty() {
            let mut width = 0.0;
            let fitting = rest.iter().position(|sign| {
                width += sign.2;
                width > widest
            });
            let end = fitting.map_or(rest.len(), |end| {
                // Between two words, or anywhere in one that is longer than a line.
                rest[..=end].iter().rposition(|(sign, ..)| *sign == ' ').filter(|end| *end > 0).unwrap_or(end.max(1))
            });
            let mut pieces: Vec<Piece> = Vec::new();
            for (sign, look, _) in &rest[..end] {
                match pieces.last_mut() {
                    Some((text, before)) if before == look => text.push(*sign),
                    _ => pieces.push((sign.to_string(), *look)),
                }
            }
            lines.push((pieces, rest[..end].iter().map(|(.., width)| width).sum()));
            let next = rest[end..].iter().position(|(sign, ..)| *sign != ' ');
            rest = &rest[next.map_or(rest.len(), |next| end + next)..];
        }
        lines
    }

    fn width(&mut self, sign: char, look: Look, window: &Window, cx: &App) -> f32 {
        *self.widths.entry((sign, look)).or_insert_with(|| {
            // The size hardly matters, but in a small one the pixels do.
            const MEASURED: Pixels = px(100.0);
            let system = window.text_system();
            system.layout_width(system.resolve_font(&font(look, cx)), MEASURED, sign) / MEASURED
        })
    }
}

fn font(look: Look, cx: &App) -> Font {
    let weight = if look.is_bold { FontWeight::BOLD } else { FontWeight::NORMAL };
    let style = if look.is_italic { FontStyle::Italic } else { FontStyle::Normal };
    Font { style, ..Style::sans(0.0).weight(weight).font(cx) }
}

fn shape(pieces: &[Piece], size: Pixels, window: &Window, cx: &App) -> ShapedLine {
    let run = |(text, look): &Piece| TextRun {
        len: text.len(),
        font: font(*look, cx),
        color: white(),
        background_color: None,
        underline: look.is_underlined.then(|| UnderlineStyle {
            thickness: size * UNDERLINE,
            color: Some(white()),
            wavy: false,
        }),
        strikethrough: None,
    };
    let runs: Vec<TextRun> = pieces.iter().map(run).collect();
    let text: String = pieces.iter().map(|(text, _)| text.as_str()).collect();
    window.text_system().shape_line(text.into(), size, &runs, None)
}

/// To whole pixels of the screen.
fn whole(length: Pixels, pixel: Pixels) -> Pixels {
    pixel * (length / pixel).round()
}

/// The nearest place where a box of this size is inside of the window. One that is too large stands at the bottom in
/// the middle.
fn inside(place: Point<Pixels>, needed: Size<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let side = (needed.width / 2.0).min(window.width / 2.0);
    let height = needed.height.min(window.height);
    point(place.x.clamp(side, window.width - side), place.y.clamp(height, window.height))
}
