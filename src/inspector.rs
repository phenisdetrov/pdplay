//! What the open file consists of and what is written in it, in a box over the right side of the window.
//!
//! Its coordinates are those of mockups/inspector.svg.

use crate::{
    panel::whole_seconds,
    sheet::{Edge, FAR, NEAR, Sheet, Style},
    theme::Colors,
    units::BitrateUnit,
};
use gpui::*;
use pdplay_engine::{
    description::{Description, StreamDescription, StreamKind, Tag, size_text},
    file::Held,
};
use std::{collections::HashMap, sync::Arc};

const WIDTH: f32 = 400.0;
/// From the edges of the window and from what is below.
const MARGIN: f32 = 20.0;
const PADDING: f32 = 20.0;
const VALUES_X: f32 = 164.0;
/// A bit less than there is, so that a name does not touch the value.
const NAMES_WIDTH: f32 = 136.0;
const TEXT: Style = Style::mono(13.0);
/// The name of a group.
const HEAD: f32 = 28.0;
const HEAD_BASELINE: f32 = 18.5;
const ROW: f32 = 24.0;
const BASELINE: f32 = 16.5;
const FADE: f32 = 32.0;

pub struct Group {
    pub name: String,
    /// Names and values.
    pub rows: Vec<Tag>,
}

pub struct Inspector {
    /// Empty until the file is read.
    pub groups: Vec<Group>,
    page: Page,
    scrolled: f32,
    /// Its place in the window.
    bounds: Bounds<Pixels>,
    _reading: Task<()>,
}

impl Inspector {
    /// `name` and `duration` are those of the open file.
    pub fn new(
        held: Arc<Held>,
        name: String,
        duration: Option<f64>,
        unit: BitrateUnit,
        cx: &mut Context<Self>,
    ) -> Self {
        // What cannot be read is not shown.
        let described = cx.background_spawn(async move { held.describe().unwrap_or_default() });
        let reading = cx.spawn(async move |inspector, cx| {
            let description = described.await;
            let _ = inspector.update(cx, |inspector, cx| {
                inspector.groups = groups(name, duration, unit, description);
                cx.notify();
            });
        });
        let (groups, page, bounds) = (Vec::new(), Page::default(), Bounds::default());
        Self { groups, page, scrolled: 0.0, bounds, _reading: reading }
    }

    pub fn covers(&self, position: Point<Pixels>) -> bool {
        self.bounds.contains(&position)
    }

    pub fn turn_wheel(&mut self, delta: ScrollDelta) {
        // `paint` keeps it within the box.
        self.scrolled -= f32::from(delta.pixel_delta(px(ROW)).y);
    }

    /// The highest `above` and the lowest `below` of the window belong to something else.
    pub fn paint(&mut self, (above, below): (f32, f32), colors: Colors, window: &mut Window, cx: &mut App) {
        let place = window.viewport_size();
        let width = WIDTH.min(f32::from(place.width) - 2.0 * MARGIN).max(0.0);
        if self.groups.is_empty() || width == 0.0 {
            return;
        }
        if self.page.width != width {
            self.page = Page::new(&self.groups, width, window, cx);
        }
        let height = self.page.height.min(f32::from(place.height) - above - below - 2.0 * MARGIN).max(0.0);
        let hidden = self.page.height - height;
        self.scrolled = self.scrolled.clamp(0.0, hidden);
        let sheet = Sheet::at(point(place.width - px(MARGIN + width), px(above + MARGIN)));
        let area = (0.0, 0.0, width, height);
        self.bounds = sheet.bounds(area);
        sheet.float(area, &[FAR, NEAR], colors, window, |window| {
            for head in &self.page.heads {
                let top = head - self.scrolled;
                sheet.fill((0.0, top, width, HEAD), 0.0, rgb(colors.line), window);
                sheet.fill((0.0, top + 1.0, width, HEAD - 2.0), 0.0, rgb(colors.raised), window);
            }
            for Line { text, at: (x, y), look } in &self.page.lines {
                let y = y - self.scrolled;
                if (-ROW..height + ROW).contains(&y) {
                    let look = match look {
                        Look::Head => (TEXT.weight(FontWeight::BOLD), colors.text),
                        Look::Name => (TEXT, colors.dim),
                        Look::Value => (TEXT, colors.text),
                    };
                    sheet.text(text, (*x, y), look, window, cx);
                }
            }
            if self.scrolled > 0.0 {
                sheet.fade((0.0, 0.0, width, FADE), Edge::Top, colors.surface, window);
            }
            if self.scrolled < hidden {
                sheet.fade((0.0, height - FADE, width, FADE), Edge::Bottom, colors.surface, window);
            }
        });
    }
}

/// Where everything is when the box has this width and all the height it needs.
#[derive(Default)]
struct Page {
    width: f32,
    height: f32,
    lines: Vec<Line>,
    /// The upper edges of the names of the groups.
    heads: Vec<f32>,
}

struct Line {
    text: String,
    /// The left end of the baseline.
    at: (f32, f32),
    look: Look,
}

#[derive(Clone, Copy)]
enum Look {
    Head,
    Name,
    Value,
}

impl Page {
    fn new(groups: &[Group], width: f32, window: &Window, cx: &App) -> Self {
        let (mut lines, mut heads, mut y) = (Vec::new(), Vec::new(), 0.0);
        for group in groups {
            heads.push(y);
            lines.push(Line { text: group.name.clone(), at: (PADDING, y + HEAD_BASELINE), look: Look::Head });
            y += HEAD;
            for (name, value) in &group.rows {
                let names = (TEXT.wrap(name, NAMES_WIDTH, window, cx), PADDING, Look::Name);
                let values = (TEXT.wrap(value, width - PADDING - VALUES_X, window, cx), VALUES_X, Look::Value);
                let rows = names.0.len().max(values.0.len()).max(1);
                for (texts, x, look) in [names, values] {
                    let ys = (0..).map(|row| y + row as f32 * ROW + BASELINE);
                    lines.extend(texts.into_iter().zip(ys).map(|(text, y)| Line { text, at: (x, y), look }));
                }
                y += rows as f32 * ROW;
            }
        }
        Self { width, height: y, lines, heads }
    }
}

fn groups(name: String, duration: Option<f64>, unit: BitrateUnit, file: Description) -> Vec<Group> {
    let row = |name: &str, value: Option<String>| Some((name.to_owned(), value?));
    let size = Some(file.size).filter(|size| *size > 0);
    let format = Some(file.format).filter(|format| !format.is_empty());
    let bitrate = size.zip(duration).map(|(size, duration)| unit.text(size as f64 / duration));
    let rows = [
        row("name", Some(name)),
        row("size", size.map(size_text)),
        row(if file.is_image { "format" } else { "container" }, format),
        row("duration", duration.map(duration_text)),
        row("bitrate", bitrate),
    ];
    let rows = rows.into_iter().flatten().chain(file.tags).collect();
    let mut groups = vec![Group { name: "file".to_owned(), rows }];

    let mut numbers = HashMap::new();
    let count = |kind| file.streams.iter().filter(|stream| stream.kind == kind).count();
    for stream in &file.streams {
        let number = numbers.entry(stream.kind).or_insert(0);
        *number += 1;
        let (name, is_often_alone) = match stream.kind {
            StreamKind::Video => ("video", true),
            StreamKind::Audio => ("audio", false),
            StreamKind::Subtitles => ("subtitles", false),
            StreamKind::Attachment => ("attachment", false),
            StreamKind::Data => ("data", false),
            StreamKind::Image => ("image", true),
        };
        let is_alone = is_often_alone && count(stream.kind) == 1;
        let name = if is_alone { name.to_owned() } else { format!("{name} {number}") };
        groups.push(Group { name, rows: stream_rows(stream, unit) });
    }
    if !file.exif.is_empty() {
        groups.push(Group { name: "exif".to_owned(), rows: file.exif });
    }
    for (name, value) in groups.iter_mut().flat_map(|group| &mut group.rows) {
        (*name, *value) = (one_line(name), one_line(value));
    }
    groups
}

fn stream_rows(stream: &StreamDescription, unit: BitrateUnit) -> Vec<Tag> {
    let join = |parts: [Option<String>; 2]| {
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    };
    let rows = [
        ("codec", join([stream.codec.clone(), stream.profile.clone()])),
        ("size", stream.size.map(|(width, height)| format!("{width}x{height}"))),
        ("frame rate", stream.frame_rate.map(|rate| without_zeros(format!("{rate:.3}")))),
        ("pixels", join([stream.pixel_format.clone(), stream.color_space.clone()])),
        ("sound", join([stream.sample_rate.map(|rate| format!("{rate} Hz")), stream.channels.clone()])),
        ("bitrate", stream.bitrate.map(|bits| unit.text(bits / 8.0))),
        ("language", stream.language.clone()),
    ];
    let rows = rows.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?)));
    rows.chain(stream.tags.iter().cloned()).collect()
}

/// A text from a file may hold anything, but takes one line and goes from left to right.
fn one_line(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    text.chars().filter(|c| !turns(*c)).map(|c| if breaks(c) { ' ' } else { c }).collect()
}

fn without_zeros(number: String) -> String {
    number.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `01:42:17`
fn duration_text(duration: f64) -> String {
    let seconds = whole_seconds(duration);
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}
