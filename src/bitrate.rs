//! The strip at the top of the window that shows how much data the file takes while it plays, as a graph.
//!
//! Its coordinates are those of mockups/bitrate.svg.

use crate::{
    sheet::{Sheet, Style},
    theme::Colors,
    units::{BitrateUnit, Prefixed},
};
use gpui::*;
use pdplay_engine::bitrate::{LENGTH, Point as Played};
use std::{
    mem,
    time::{Duration, Instant},
};

pub const HEIGHT: f32 = 140.0;

/// Of the graph, from the edges of the strip.
const LEFT: f32 = 40.0;
const RIGHT: f32 = 12.0;
const TOP: f32 = 26.0;
const BOTTOM: f32 = 122.0;

const TEXT: Style = Style::mono(11.0);
const TITLE_Y: f32 = 17.0;
const SECONDS_Y: f32 = 135.0;
/// From a line of the grid down to the baseline of its number, and from the number to the graph.
const NUMBER_DOWN: f32 = 4.0;
const NUMBER_GAP: f32 = 8.0;
const TITLE_GAP: f32 = 24.0;

const LINE: f32 = 1.25;
/// Too little to be seen, but most points of a long line are not needed then.
const TOLERANCE: f32 = 0.2;
const STRIP_OPACITY: f32 = 0.92;
const AREA_OPACITY: f32 = 0.55;

const MOST_LINES: usize = 4;
const SECONDS_STEP: usize = 10;
/// How long the scale takes to change.
const CHANGE: Duration = Duration::from_millis(200);
/// So many seconds of the file are drawn as one piece.
const PIECE: f64 = 5.0;

/// What is between two lines of the grid: 1, 2 or 5 times a power of ten.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    digit: f64,
    power: i32,
}

impl Step {
    /// The smallest one that needs no more lines than there may be.
    fn new(highest: f64) -> Self {
        let lowest = (highest / MOST_LINES as f64).log10().floor() as i32;
        let steps = (lowest..).flat_map(|power| [1.0, 2.0, 5.0].map(|digit| Self { digit, power }));
        steps.into_iter().find(|step| highest <= step.line(MOST_LINES)).unwrap_or(Self { digit: 1.0, power: lowest })
    }

    /// The value of a line, counted from 0.
    fn line(self, number: usize) -> f64 {
        // Powers below zero are not exact, their inverse is.
        let whole = self.digit * number as f64;
        if self.power < 0 { whole / 10f64.powi(-self.power) } else { whole * 10f64.powi(self.power) }
    }

    /// The line at or above everything.
    fn last(self, highest: f64) -> usize {
        (1..MOST_LINES).find(|number| self.line(*number) >= highest).unwrap_or(MOST_LINES)
    }

    fn text(self, number: usize, unit: Prefixed) -> String {
        let step = Self { power: self.power - unit.power, ..self };
        let digits = if number == 0 { 0 } else { (-step.power).max(0) as usize };
        format!("{:.digits$}", step.line(number))
    }
}

/// The top of the graph on its way from one round number to another.
#[derive(Clone, Copy)]
struct Scale {
    from: f64,
    to: f64,
    since: Instant,
}

impl Scale {
    fn top(&self, now: Instant) -> f64 {
        let share = (now - self.since).as_secs_f64() / CHANGE.as_secs_f64();
        self.from + (self.to - self.from) * share.min(1.0)
    }
}

/// The points of a line that it needs to run nowhere further than `TOLERANCE` above or below any of the given ones.
fn simplify(points: impl Iterator<Item = (f32, f32)>) -> Vec<(f32, f32)> {
    let mut kept: Vec<(f32, f32)> = Vec::new();
    let mut last = None;
    // How steep a line from the last kept point may be to pass by all points after it.
    let (mut low, mut high) = (f32::MIN, f32::MAX);
    for (x, y) in points {
        let Some(&from) = kept.last() else {
            kept.push((x, y));
            continue;
        };
        let steepness = |(from_x, from_y): (f32, f32), y: f32| (y - from_y) / (x - from_x).max(f32::EPSILON);
        let mut from = from;
        if let Some(before) = last.filter(|_| !(low..=high).contains(&steepness(from, y))) {
            kept.push(before);
            (from, low, high) = (before, f32::MIN, f32::MAX);
        }
        low = low.max(steepness(from, y - TOLERANCE));
        high = high.min(steepness(from, y + TOLERANCE));
        last = Some((x, y));
    }
    kept.extend(last);
    kept
}

/// What a value and a second are on the screen: the top of the graph in bytes a second, its length, and how many pixels
/// of the screen are in one of ours.
#[derive(Clone, Copy, PartialEq)]
struct Axes {
    top: f64,
    length: f32,
    scale: f32,
}

impl Axes {
    /// How long so many seconds are.
    fn x(self, seconds: f64) -> f32 {
        (seconds / LENGTH) as f32 * self.length
    }

    fn y(self, bytes_per_second: f64) -> f32 {
        BOTTOM - (bytes_per_second / self.top) as f32 * (BOTTOM - TOP)
    }
}

/// A part of the line of the graph and the area below it. Making it takes long, moving it does not, and most of them only
/// move from frame to frame.
struct Piece {
    points: Vec<Played>,
    axes: Axes,
    /// The area and the line.
    paths: [Option<PreparedPath>; 2],
}

impl Piece {
    /// With `is_continued` the first point is of the piece before. The line overlaps that one, so that there is no gap.
    fn new((points, is_continued): (&[Played], bool), axes: Axes, window: &Window) -> Self {
        let at = |point: &Played| (axes.x(point.at - points[0].at), axes.y(point.bytes_per_second));
        let own = simplify(points[usize::from(is_continued)..].iter().map(at));
        let to_point = |(x, y): (f32, f32)| point(px(x), px(y));
        let draw = |mut path: PathBuilder, corners: Vec<(f32, f32)>, is_closed: bool| {
            path.move_to(to_point(corners[0]));
            corners[1..].iter().for_each(|corner| path.line_to(to_point(*corner)));
            if is_closed {
                path.close();
            }
            Some(window.prepare_path(&path.build().ok()?))
        };
        let (first, last) = (own[0].0, own[own.len() - 1].0);
        let area = [(first, BOTTOM)].into_iter().chain(own.iter().copied()).chain([(last, BOTTOM)]).collect();
        let line = is_continued.then(|| at(&points[0])).into_iter().chain(own).collect();
        // On a line this thin a bevel cannot be told from a round join, and it is made much faster.
        let options = StrokeOptions { line_width: LINE, line_join: LineJoin::Bevel, ..Default::default() };
        let stroke = PathBuilder::stroke(px(LINE)).with_style(PathStyle::Stroke(options));
        let paths = [draw(PathBuilder::fill(), area, true), draw(stroke, line, false)];
        Self { points: points.to_vec(), axes, paths }
    }
}

/// The points of each piece of a line, and whether the first one is of the piece before. The last one is of the piece
/// after.
fn pieces(line: &[Played]) -> impl Iterator<Item = (&[Played], bool)> {
    let mut start = 0;
    line.chunk_by(|point, next| (point.at / PIECE).floor() == (next.at / PIECE).floor()).filter_map(move |own| {
        let (from, to) = (start, start + own.len());
        start = to;
        let points = &line[from.saturating_sub(1)..line.len().min(to + 1)];
        (from + 1 < line.len()).then_some((points, from > 0))
    })
}

/// What the graph is about, in bytes a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Values {
    /// The last one that was known.
    pub now: f64,
    /// Of all the time that was played.
    pub average: f64,
    pub highest: f64,
}

pub struct Strip {
    unit: BitrateUnit,
    points: Vec<Played>,
    /// The right edge of the graph.
    position: f64,
    pub values: Values,
    /// In units a second, without a prefix. `None` until there is something to draw.
    scale: Option<Scale>,
    /// What was drawn last.
    drawn: Vec<Piece>,
}

impl Strip {
    pub fn new(unit: BitrateUnit) -> Self {
        let values = Values::default();
        Self { unit, points: Vec::new(), position: 0.0, values, scale: None, drawn: Vec::new() }
    }

    /// Takes the points before this position.
    pub fn update(&mut self, (position, points): (f64, Vec<Played>), now: Instant) {
        let here = points.last().filter(|last| last.at == position).map(|last| last.bytes_per_second);
        let highest = points.iter().map(|point| point.bytes_per_second).fold(0.0, f64::max);
        let joined = points.array_windows().filter(|[_, next]| next.is_joined);
        let (sum, time) = joined.fold((0.0, 0.0), |(sum, time), [point, next]| {
            let length = next.at - point.at;
            (sum + next.bytes_per_second * length, time + length)
        });
        let known = here.unwrap_or(self.values.now);
        self.values = Values { now: known, average: if time > 0.0 { sum / time } else { known }, highest };
        (self.points, self.position) = (points, position);
        self.scale = (highest > 0.0).then(|| {
            let highest = self.unit.count(highest);
            let step = Step::new(highest);
            let to = step.line(step.last(highest));
            match self.scale {
                Some(scale) if scale.to == to => scale,
                scale => Scale { from: scale.map_or(to, |scale| scale.top(now)), to, since: now },
            }
        });
    }

    /// Whether the scale changes without any new points.
    pub fn is_changing(&self, now: Instant) -> bool {
        self.scale.is_some_and(|scale| scale.from != scale.to && now - scale.since < CHANGE)
    }

    /// What is at the top of the graph, in units without a prefix. No point is above it, however it moves.
    pub fn top(&self, now: Instant) -> Option<f64> {
        Some(self.scale?.top(now).max(self.unit.count(self.values.highest)))
    }

    /// The unit of all numbers. It suits the top line, so it does not change more often than that.
    pub fn prefixed(&self) -> Prefixed {
        self.unit.prefixed(self.scale.map_or(0.0, |scale| scale.to))
    }

    /// Paints the strip as wide as the window.
    pub fn paint(&mut self, colors: Colors, window: &mut Window, cx: &mut App) {
        let sheet = Sheet::at(Point::default());
        let width = f32::from(window.viewport_size().width);
        let background = Hsla::from(rgb(colors.background)).opacity(STRIP_OPACITY);
        sheet.fill((0.0, 0.0, width, HEIGHT), 0.0, background, window);
        sheet.fill((0.0, HEIGHT - 1.0, width, 1.0), 0.0, rgb(colors.line), window);
        let (top, length) = (self.top(cx.background_executor().now()), width - LEFT - RIGHT);
        self.paint_titles(&sheet, colors, window, cx);
        self.paint_grid(top, length, &sheet, colors, window, cx);
        if let Some(top) = top {
            self.paint_line(top, length, &sheet, colors, window);
        }
        sheet.fill((LEFT + length - 1.0, TOP, 2.0, BOTTOM - TOP + 1.0), 0.0, rgb(colors.accent), window);
    }

    fn paint_titles(&self, sheet: &Sheet, colors: Colors, window: &mut Window, cx: &mut App) {
        let (unit, Values { now, average, highest }) = (self.prefixed(), self.values);
        let look = |weight| (TEXT.weight(weight), colors.text);
        let mut x = sheet.text(unit.name, (LEFT, TITLE_Y), look(FontWeight::BOLD), window, cx);
        for (name, bytes) in [("now", now), ("avg", average), ("max", highest)] {
            x = sheet.text(name, (x + TITLE_GAP, TITLE_Y), (TEXT, colors.dim), window, cx);
            let number = format!(" {}", unit.number(self.unit.count(bytes)));
            x = sheet.text(&number, (x, TITLE_Y), look(FontWeight::SEMIBOLD), window, cx);
        }
    }

    fn paint_grid(
        &self,
        top: Option<f64>,
        length: f32,
        sheet: &Sheet,
        colors: Colors,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (highest, unit) = (self.unit.count(self.values.highest), self.prefixed());
        let step = if top.is_some() { Step::new(highest) } else { Step { digit: 1.0, power: 0 } };
        for number in 0..=if top.is_some() { step.last(highest) } else { 0 } {
            let y = BOTTOM - (step.line(number) / top.unwrap_or(1.0)) as f32 * (BOTTOM - TOP);
            // While the scale changes, the upper lines may be still above it.
            if y >= TOP - 0.01 {
                sheet.fill((LEFT, y, length, 1.0), 0.0, rgb(colors.line), window);
                let text = step.text(number, unit);
                let x = LEFT - NUMBER_GAP - TEXT.width(&text, window, cx);
                sheet.text(&text, (x, y + NUMBER_DOWN), (TEXT, colors.dim), window, cx);
            }
        }
        let seconds = LENGTH as usize;
        for ago in (SECONDS_STEP..=seconds).step_by(SECONDS_STEP) {
            let x = LEFT + (length * (seconds - ago) as f32 / seconds as f32).round();
            sheet.fill((x, TOP, 1.0, BOTTOM - TOP), 0.0, rgb(colors.line), window);
            if ago < seconds {
                let text = format!("-{ago} s");
                let start = x - TEXT.width(&text, window, cx) / 2.0;
                sheet.text(&text, (start, SECONDS_Y), (TEXT, colors.dim), window, cx);
            }
        }
    }

    fn paint_line(&mut self, top: f64, length: f32, sheet: &Sheet, colors: Colors, window: &mut Window) {
        let axes = Axes { top: top / self.unit.count(1.0), length, scale: window.scale_factor() };
        let mut old = mem::take(&mut self.drawn);
        for piece in self.points.chunk_by(|_, next| next.is_joined).flat_map(pieces) {
            let same = old.iter().position(|old| old.axes == axes && old.points == piece.0);
            self.drawn.push(same.map_or_else(|| Piece::new(piece, axes, window), |same| old.swap_remove(same)));
        }
        let area = Hsla::from(rgb(colors.fill)).opacity(AREA_OPACITY);
        for (path, color) in [(0, area), (1, rgb(colors.text).into())] {
            for piece in &self.drawn {
                if let Some(path) = &piece.paths[path] {
                    let start = LEFT + length - axes.x(self.position - piece.points[0].at);
                    window.paint_prepared_path(path, sheet.point((start, 0.0)), color);
                }
            }
        }
    }
}
