//! The colors of the interface. Everything that is drawn takes them from here.

/// Red, green and blue, a byte each.
pub type Color = u32;

/// Reads `RRGGBB`.
pub fn parse_color(text: &str) -> Option<Color> {
    let is_color = text.len() == 6 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    Color::from_str_radix(text, 16).ok().filter(|_| is_color)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Color,
    pub surface: Color,
    pub raised: Color,
    pub line: Color,
    pub fill: Color,
    pub dim: Color,
    pub text: Color,
    pub accent: Color,
}

impl Colors {
    pub const NAMES: [&str; 8] = ["background", "surface", "raised", "line", "fill", "dim", "text", "accent"];

    /// In the order of the names.
    pub fn new([background, surface, raised, line, fill, dim, text, accent]: [Color; 8]) -> Self {
        Self { background, surface, raised, line, fill, dim, text, accent }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub colors: Colors,
}
