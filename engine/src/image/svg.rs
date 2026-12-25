//! SVG: a picture without pixels, drawn at the size it is shown at.

use super::has_usable_size;
use crate::{
    error::Error,
    picture::{Content, Drawing, Picture},
};
use flate2::read::GzDecoder;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{
        FontResolver, Group, ImageHrefResolver, ImageKind, Node, Options, Tree,
        filter::Kind,
        fontdb::{Database, Family, Query, Style},
    },
};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
    sync::{Arc, LazyLock},
};

const GZIP: &[u8] = b"\x1f\x8b";
/// An SVG that unpacks to more is made to harm.
const LARGEST_TEXT: u64 = 1 << 30;
/// In seconds. Drawing cannot be stopped, and filters are made that take years.
const LONGEST_DRAWING: f64 = 30.0;

// ---- what is an SVG

/// Whether the root element is `svg`. `start` is how the file starts.
pub fn recognize(start: &[u8], path: &Path) -> bool {
    let Ok(file) = File::open(path) else { return false };
    let root = if start.starts_with(GZIP) {
        root_name(BufReader::new(GzDecoder::new(file)))
    } else {
        root_name(BufReader::new(file))
    };
    root.is_some_and(|name| name.rsplit(|byte| *byte == b':').next() == Some(b"svg"))
}

/// The name of the first element of an XML text, `None` if it is not XML.
fn root_name(text: impl BufRead) -> Option<Vec<u8>> {
    let mut bytes = text.bytes().map_while(Result::ok).peekable();
    if bytes.peek() == Some(&0xef) {
        // The mark of UTF-8.
        bytes.nth(2);
    }
    loop {
        if bytes.find(|byte| !byte.is_ascii_whitespace())? != b'<' {
            return None;
        }
        match bytes.next()? {
            b'?' => skip_to(&mut bytes, b"?>")?,
            b'!' if bytes.peek() == Some(&b'-') => {
                bytes.nth(1)?;
                skip_to(&mut bytes, b"-->")?;
            }
            b'!' => skip_declaration(&mut bytes)?,
            first => {
                let rest = bytes.take_while(|byte| !byte.is_ascii_whitespace() && !b"/>".contains(byte));
                return Some(std::iter::once(first).chain(rest.take(100)).collect());
            }
        }
    }
}

fn skip_to(bytes: &mut impl Iterator<Item = u8>, end: &[u8]) -> Option<()> {
    let mut last = Vec::new();
    while last != end {
        if last.len() == end.len() {
            last.remove(0);
        }
        last.push(bytes.next()?);
    }
    Some(())
}

/// The document type may hold declarations of its own in brackets.
fn skip_declaration(bytes: &mut impl Iterator<Item = u8>) -> Option<()> {
    let mut depth = 1;
    while depth > 0 {
        match bytes.next()? {
            b'<' => depth += 1,
            b'>' => depth -= 1,
            quote @ (b'"' | b'\'') => skip_to(bytes, &[quote])?,
            _ => {}
        }
    }
    Some(())
}

// ---- opening and drawing

pub fn open(path: &Path) -> Result<Picture, Error> {
    let mut data = std::fs::read(path).map_err(Error::of("fs::read"))?;
    if data.starts_with(GZIP) {
        let packed = std::mem::take(&mut data);
        let mut unpacked = GzDecoder::new(&*packed).take(LARGEST_TEXT);
        unpacked.read_to_end(&mut data).map_err(Error::of("GzDecoder::read"))?;
    }
    let tree = Tree::from_data(&data, &options()).map_err(Error::of("usvg::Tree::from_data"))?;
    let size = tree.size();
    let time = time_of_filters(tree.root(), f64::from(size.width()) * f64::from(size.height()));
    if time > LONGEST_DRAWING {
        return Err(Error::new("svg::time_of_filters", format!("Its filters would be drawn for {time:.0} s")));
    }
    let size = size.to_int_size();
    Ok(Picture::new((size.width(), size.height()), true, Content::Drawing(Arc::new(Svg(tree)))))
}

struct Svg(Tree);

impl Drawing for Svg {
    fn draw(&self, whole: (f64, f64), origin: (f64, f64), (width, height): (u32, u32)) -> Picture {
        let mut pixels = Pixmap::new(width, height).expect("the size is that of a place in a window");
        let own = self.0.size();
        let place = Transform::from_scale(whole.0 as f32 / own.width(), whole.1 as f32 / own.height())
            .post_translate(-origin.0 as f32, -origin.1 as f32);
        resvg::render(&self.0, place, &mut pixels.as_mut());
        Picture::of_bytes(pixels.data(), 4, (width, height), true)
    }
}

/// About how many seconds the filters of a group and of all in it take in a picture of 1920x1080 pixels, by
/// measurement. The other parts of a drawing take no time that matters. `whole` is the area of the whole picture.
fn time_of_filters(group: &Group, whole: f64) -> f64 {
    let (x, y) = group.abs_transform().get_scale();
    let scale = f64::from(x * y);
    let share = |width: f32, height: f32| (f64::from(width) * f64::from(height) * scale / whole).min(1.0);
    let primitives = group.filters().iter().flat_map(|filter| filter.primitives());
    let own = primitives.map(|primitive| {
        let for_each_pixel = match primitive.kind() {
            Kind::Turbulence(noise) => f64::from(noise.num_octaves()) * 0.125,
            // It looks at every pixel within the radius.
            Kind::Morphology(shape) => share(shape.radius_x().get() * 2.0, shape.radius_y().get() * 2.0) * 2100.0,
            Kind::ConvolveMatrix(matrix) => matrix.matrix().data().len() as f64 * 0.007,
            _ => 0.0,
        };
        for_each_pixel * share(primitive.rect().width(), primitive.rect().height())
    });
    let mut time = own.sum();
    for node in group.children() {
        if let Node::Group(group) = node {
            time += time_of_filters(group, whole);
        }
        node.subroots(|group| time += time_of_filters(group, whole));
    }
    time
}

// ---- fonts and pictures inside it

fn options() -> Options<'static> {
    let select_font = FontResolver::default_font_selector();
    let resolve_data = ImageHrefResolver::default_data_resolver();
    Options {
        // Pictures inside the file are shown, other files and the network are not touched.
        image_href_resolver: ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(move |kind, data, options| {
                resolve_data(kind, data, options).filter(|picture| match picture {
                    ImageKind::SVG(_) => true,
                    ImageKind::JPEG(data) | ImageKind::PNG(data) | ImageKind::GIF(data) | ImageKind::WEBP(data) => {
                        has_usable_size(data)
                    }
                })
            }),
        },
        font_resolver: FontResolver {
            select_font: Box::new(move |font, fonts| {
                if fonts.is_empty() {
                    *fonts = FONTS.clone();
                }
                select_font(font, fonts)
            }),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The fonts of the system, read when the first text is met.
static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    name_generic_families(&mut fonts);
    Arc::new(fonts)
});

/// `serif` and the like stand for the family that the settings of the system name first, even when it is not
/// installed. Then any that is there is better than no text.
fn name_generic_families(fonts: &mut Database) {
    const SERIF: &[&str] = &["Liberation Serif", "Noto Serif", "DejaVu Serif"];
    const SANS: &[&str] = &["Liberation Sans", "Noto Sans", "DejaVu Sans"];
    const MONO: &[&str] = &["Liberation Mono", "Noto Sans Mono", "DejaVu Sans Mono"];
    let families: [(Family, &[&str], fn(&mut Database, String)); 5] = [
        (Family::Serif, SERIF, Database::set_serif_family),
        (Family::SansSerif, SANS, Database::set_sans_serif_family),
        (Family::Monospace, MONO, Database::set_monospace_family),
        (Family::Cursive, SANS, Database::set_cursive_family),
        (Family::Fantasy, SANS, Database::set_fantasy_family),
    ];
    let is_there =
        |fonts: &Database, family: Family| fonts.query(&Query { families: &[family], ..Default::default() }).is_some();
    for (family, names, set) in families {
        if is_there(fonts, family) {
            continue;
        }
        let known = names.iter().find(|name| is_there(fonts, Family::Name(name))).map(|name| name.to_string());
        let any = || Some(fonts.faces().find(|face| face.style == Style::Normal)?.families.first()?.0.clone());
        if let Some(name) = known.or_else(any) {
            set(fonts, name);
        }
    }
}
