//! A sheet to draw on: something from the mockups that lies in the window.
//!
//! Its coordinates are those of the mockup, logical pixels from its top left corner, whatever size it is drawn at.

use crate::theme::{Color, Colors};
use gpui::*;
use std::{
    borrow::Cow,
    f32::consts::SQRT_2,
    sync::{Arc, OnceLock},
};

/// The files of the icons and drawings, built into the executable.
pub struct Assets;

macro_rules! files {
    ($($name:literal),*) => { &[$(($name, include_bytes!(concat!("../assets/", $name)))),*] };
}

const FILES: &[(&str, &[u8])] = files![
    "icons/pause.svg",
    "icons/play.svg",
    "icons/previous.svg",
    "icons/next.svg",
    "icons/repeat.svg",
    "icons/volume.svg",
    "icons/muted.svg",
    "icons/speed.svg",
    "icons/position.svg",
    "icons/folder.svg",
    "icons/file.svg",
    "icons/filter.svg",
    "screens/no-file.svg",
    "screens/open-error.svg",
    "screens/face.svg",
    "screens/field.svg",
    "screens/copy.svg",
    "screens/copied.svg"
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES.iter().find(|(name, _)| *name == path).map(|(_, data)| Cow::Borrowed(*data)))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(FILES.iter().map(|(name, _)| SharedString::from(*name)).collect())
    }
}

/// How a text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub family: Family,
    pub weight: FontWeight,
    pub size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Family {
    Sans,
    Mono,
}

impl Style {
    pub const fn mono(size: f32) -> Self {
        Self { family: Family::Mono, weight: FontWeight::NORMAL, size }
    }

    pub const fn sans(size: f32) -> Self {
        Self { family: Family::Sans, weight: FontWeight::NORMAL, size }
    }

    pub const fn weight(self, weight: FontWeight) -> Self {
        Self { weight, ..self }
    }

    /// The font from the mockups. When it is not installed, GPUI takes one of its own choice.
    pub fn font(self, cx: &App) -> Font {
        static FOUND: OnceLock<[SharedString; 2]> = OnceLock::new();
        let found = FOUND.get_or_init(|| {
            let installed = cx.text_system().all_font_names();
            [["SFProNFPNL", "SF Pro Text"], ["SFMonoNFPNL", "SF Mono"]].map(|names| {
                let first = names.iter().find(|name| installed.iter().any(|font| font == *name));
                SharedString::from(*first.unwrap_or(&names[0]))
            })
        });
        Font {
            family: found[self.family as usize].clone(),
            // Digits of equal width.
            features: FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)])),
            fallbacks: None,
            weight: self.weight,
            style: FontStyle::Normal,
        }
    }

    /// As it is on a sheet that has its own size.
    pub fn width(self, text: &str, window: &Window, cx: &App) -> f32 {
        shape(text, self, 1.0, black(), window, cx).width.into()
    }

    /// Takes as much out of the middle as it takes to fit in the width.
    pub fn cut(self, text: &str, width: f32, window: &Window, cx: &App) -> String {
        let fits = |text: &str| self.width(text, window, cx) <= width;
        if fits(text) {
            return text.to_owned();
        }
        let characters: Vec<char> = text.chars().collect();
        let keep = |count: usize| {
            let (start, end) = (&characters[..count.div_ceil(2)], &characters[characters.len() - count / 2..]);
            start.iter().chain(&['…']).chain(end).collect::<String>()
        };
        let (mut fitting, mut too_long) = (0, characters.len());
        while too_long - fitting > 1 {
            let middle = (fitting + too_long) / 2;
            *(if fits(&keep(middle)) { &mut fitting } else { &mut too_long }) = middle;
        }
        keep(fitting)
    }

    /// The lines that a text takes in this width.
    pub fn wrap(self, text: &str, width: f32, window: &Window, cx: &App) -> Vec<String> {
        let mut wrapper = window.text_system().line_wrapper(self.font(cx), px(self.size));
        // In less than a character it would never end.
        let width = px(width.max(self.size));
        let mut lines = Vec::new();
        for line in text.lines() {
            let fragments = [LineFragment::text(line)];
            let ends = wrapper.wrap_line(&fragments, width, IndentAdjustment::NoIndent).map(|boundary| boundary.ix);
            let ends: Vec<usize> = ends.chain([line.len()]).collect();
            let starts = [0].into_iter().chain(ends.iter().copied());
            lines.extend(starts.zip(&ends).map(|(start, end)| line[start..*end].to_owned()));
        }
        lines
    }
}

fn shape(text: &str, style: Style, scale: f32, color: Hsla, window: &Window, cx: &App) -> ShapedLine {
    // A line feed, possible in a file name, cannot be a part of a line.
    let text = text.replace('\n', " ");
    let run = TextRun {
        len: text.len(),
        font: style.font(cx),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text.into(), px(style.size * scale), &[run], None)
}

/// The corners of what floats over the picture.
const CORNER: f32 = 3.0;
const SHADOW_OPACITY: f32 = 0.55;

/// How far below the shadow of a box lies, and how much it is blurred.
pub type Shadow = (f32, f32);
/// A thin one along the edge.
pub const NEAR: Shadow = (2.0, 2.5);
pub const FAR: Shadow = (12.0, 24.0);

/// A rectangle of a sheet: left, top, width and height.
pub type Area = (f32, f32, f32, f32);

/// Where a sheet lies in the window and how many times its own size it is.
#[derive(Clone, Copy)]
pub struct Sheet {
    pub origin: Point<Pixels>,
    pub scale: f32,
}

impl Sheet {
    /// One of its own size.
    pub fn at(origin: Point<Pixels>) -> Self {
        Self { origin, scale: 1.0 }
    }

    /// One in the middle of the window, smaller when it does not fit.
    pub fn in_the_middle((width, height): (f32, f32), window: &Window) -> Self {
        let place = window.viewport_size();
        let scale = f32::min(place.width / px(width), place.height / px(height)).min(1.0);
        let origin = point(place.width - px(width * scale), place.height - px(height * scale)) / 2.0;
        Self { origin, scale }
    }

    /// Where a point of the window is on it.
    pub fn locate(&self, position: Point<Pixels>) -> (f32, f32) {
        let from = (position - self.origin) / self.scale;
        (from.x.into(), from.y.into())
    }

    pub fn point(&self, (x, y): (f32, f32)) -> Point<Pixels> {
        self.origin + point(px(x * self.scale), px(y * self.scale))
    }

    pub fn bounds(&self, (x, y, width, height): Area) -> Bounds<Pixels> {
        Bounds::new(self.point((x, y)), size(px(width * self.scale), px(height * self.scale)))
    }

    pub fn fill(&self, area: Area, radius: f32, color: impl Into<Hsla>, window: &mut Window) {
        window.paint_quad(fill(self.bounds(area), color.into()).corner_radii(px(radius * self.scale)));
    }

    /// A line inside of the edges.
    pub fn frame(&self, area: Area, radius: f32, width: f32, color: Color, window: &mut Window) {
        let (bounds, radius, width) = (self.bounds(area), px(radius * self.scale), px(width * self.scale));
        window.paint_quad(quad(bounds, radius, transparent_black(), width, rgb(color), BorderStyle::Solid));
    }

    /// A box that floats over the picture, with what `draw` draws in it.
    pub fn float(
        &self,
        area: Area,
        shadows: &[Shadow],
        colors: Colors,
        window: &mut Window,
        draw: impl FnOnce(&mut Window),
    ) {
        let (left, top, width, height) = area;
        let shadows = shadows.iter().map(|(down, blur)| BoxShadow {
            color: black().opacity(SHADOW_OPACITY),
            offset: point(px(0.0), px(down * self.scale)),
            blur_radius: px(blur * self.scale),
            spread_radius: px(0.0),
            inset: false,
        });
        let corners = Corners::all(px(CORNER * self.scale));
        window.paint_drop_shadows(self.bounds(area), corners, &shadows.collect::<Vec<_>>());
        self.fill(area, CORNER, rgb(colors.surface), window);
        self.inside((left + 1.0, top + 1.0, width - 2.0, height - 2.0), window, draw);
        self.frame(area, CORNER, 1.0, colors.fill, window);
    }

    /// Lines of this width that go up to the right, one at every `step` from left to right.
    pub fn hatch(&self, area: Area, (width, step): (f32, f32), color: Color, window: &mut Window) {
        let scale = self.scale * window.scale_factor();
        // Along the edge a slanted line is longer than it is wide.
        let width = width * SQRT_2;
        window.paint_quad(fill(self.bounds(area), pattern_slash(rgb(color), width * scale, (step - width) * scale)));
    }

    /// Hides what is there more and more towards the upper or the lower edge.
    pub fn fade(&self, area: Area, edge: Edge, color: Color, window: &mut Window) {
        let angle = if edge == Edge::Top { 0.0 } else { 180.0 };
        let stops = [(rgba(color << 8), 0.0), (rgb(color), 1.0)].map(|(color, at)| linear_color_stop(color, at));
        window.paint_quad(fill(self.bounds(area), linear_gradient(angle, stops[0], stops[1])));
    }

    /// A drawing of one color from the built-in files.
    pub fn icon(&self, name: &'static str, area: Area, color: Color, window: &mut Window, cx: &App) {
        let bounds = self.bounds(area);
        let painted = window.paint_svg(bounds, name.into(), None, TransformationMatrix::unit(), rgb(color).into(), cx);
        debug_assert!(painted.is_ok(), "{name}: {painted:?}");
    }

    pub fn shape(&self, text: &str, style: Style, color: Color, window: &Window, cx: &App) -> ShapedLine {
        shape(text, style, self.scale, rgb(color).into(), window, cx)
    }

    /// How long something is on it.
    pub fn length(&self, length: Pixels) -> f32 {
        f32::from(length) / self.scale
    }

    /// `at` is the left end of the baseline.
    pub fn line(&self, line: &ShapedLine, at: (f32, f32), window: &mut Window, cx: &mut App) {
        let origin = self.point(at) - point(px(0.0), line.ascent);
        let painted = line.paint(origin, line.ascent + line.descent, TextAlign::Left, None, window, cx);
        debug_assert!(painted.is_ok(), "{painted:?}");
    }

    /// Writes from the left end of the baseline on. Tells where the text ends.
    pub fn text(
        &self,
        text: &str,
        (x, y): (f32, f32),
        (style, color): (Style, Color),
        window: &mut Window,
        cx: &mut App,
    ) -> f32 {
        let line = self.shape(text, style, color, window, cx);
        self.line(&line, (x, y), window, cx);
        x + self.length(line.width)
    }

    /// Draws only what is inside of this area.
    pub fn inside(&self, area: Area, window: &mut Window, draw: impl FnOnce(&mut Window)) {
        window.with_content_mask(Some(ContentMask { bounds: self.bounds(area) }), draw);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

pub fn contains((left, top, width, height): Area, (x, y): (f32, f32)) -> bool {
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}
