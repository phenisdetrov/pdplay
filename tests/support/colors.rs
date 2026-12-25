//! The colors of a picture as it is seen, without a graphics card.

use pdplay_engine::picture::{Content, Picture, Pixels, Plane, Samples};

pub const RED: [u8; 3] = [255, 0, 0];
pub const GREEN: [u8; 3] = [0, 255, 0];
pub const BLUE: [u8; 3] = [0, 0, 255];
pub const YELLOW: [u8; 3] = [255, 255, 0];
pub const WHITE: [u8; 3] = [255; 3];
pub const BLACK: [u8; 3] = [0; 3];

/// The value of a plane at a place, from 0 to 1 along each side.
fn value(plane: &Plane, samples: Samples, (x, y): (f64, f64)) -> f64 {
    let at = |part: f64, length: u32| ((part * f64::from(length)) as u32).min(length - 1) as usize;
    let start = at(y, plane.height) * plane.bytes_per_row as usize;
    let bytes = (*plane.data).as_ref();
    let normal = if samples.are_two_bytes {
        let first = start + at(x, plane.width) * 2;
        f64::from(u16::from_le_bytes([bytes[first], bytes[first + 1]])) / 65535.0
    } else {
        f64::from(bytes[start + at(x, plane.width)]) / 255.0
    };
    normal * f64::from(samples.scale)
}

fn stored_color(pixels: &Pixels, place: (f64, f64), background: [u8; 3]) -> [u8; 3] {
    let values = pixels.planes.each_ref().map(|plane| value(plane, pixels.samples, place));
    let alpha = pixels.alpha.as_ref().map(|alpha| (value(&alpha.plane, alpha.samples, place), alpha.is_premultiplied));
    let (alpha, is_premultiplied) = alpha.unwrap_or((1.0, false));
    std::array::from_fn(|index| {
        let [a, b, c, rest] = pixels.to_rgb[index].map(f64::from);
        let color = (a * values[0] + b * values[1] + c * values[2] + rest).clamp(0.0, 1.0);
        let color = if is_premultiplied { color } else { color * alpha };
        (color * 255.0 + f64::from(background[index]) * (1.0 - alpha)).round() as u8
    })
}

/// What is seen at a place of the shown picture, from 0 to 1 along each side, over this background.
pub fn color_over(background: [u8; 3], picture: &Picture, (x, y): (f64, f64)) -> [u8; 3] {
    let [[a, b], [c, d]] = picture.turn.to_stored().map(|row| row.map(f64::from));
    let (x, y) = (x - 0.5, y - 0.5);
    let place = (a * x + b * y + 0.5, c * x + d * y + 0.5);
    match &picture.content {
        Content::Pixels(pixels) => stored_color(pixels, place, background),
        Content::Drawing(drawing) => {
            let whole = (f64::from(picture.width), f64::from(picture.height));
            let drawn = drawing.draw(whole, (0.0, 0.0), (picture.width, picture.height));
            stored_color(drawn.pixels().unwrap(), place, background)
        }
    }
}

pub fn color(picture: &Picture, place: (f64, f64)) -> [u8; 3] {
    color_over(BLACK, picture, place)
}

pub fn is_near(color: [u8; 3], expected: [u8; 3], most: u8) -> bool {
    color.iter().zip(expected).all(|(value, expected)| value.abs_diff(expected) <= most)
}

#[track_caller]
pub fn assert_color(color: [u8; 3], expected: [u8; 3]) {
    assert!(is_near(color, expected, 14), "{color:?} is not {expected:?}");
}
