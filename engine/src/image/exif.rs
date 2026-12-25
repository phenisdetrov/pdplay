//! The EXIF fields of an image as text.

use crate::{
    description::{Tag, size_text},
    turn::Turn,
};
use exif::{Error, Exif, Field, In, Reader, Value};
use std::{fs::File, io::BufReader, path::Path};

/// Bytes of a field that has more of them than this are not numbers to read.
const MOST_NUMBERS: usize = 16;

/// All fields in the order of the file. Of damaged data, what can be read.
pub fn of_file(path: &Path) -> Vec<Tag> {
    read_file(path).map_or(Vec::new(), |exif| list(&exif))
}

/// All fields of the data itself.
pub fn of_data(data: &[u8]) -> Vec<Tag> {
    let read = Reader::new().continue_on_error(true).read_raw(data.to_vec());
    readable(read).map_or(Vec::new(), |exif| list(&exif))
}

/// How the image has to be turned.
pub fn turn(path: &Path) -> Turn {
    let turn = || read_file(path)?.get_field(exif::Tag::Orientation, In::PRIMARY)?.value.get_uint(0);
    turn().map_or(Turn::default(), Turn::of_exif)
}

fn read_file(path: &Path) -> Option<Exif> {
    let mut file = BufReader::new(File::open(path).ok()?);
    readable(Reader::new().continue_on_error(true).read_from_container(&mut file))
}

fn readable(read: Result<Exif, Error>) -> Option<Exif> {
    read.or_else(|error| error.distill_partial_result(|_| ())).ok()
}

fn list(exif: &Exif) -> Vec<Tag> {
    exif.fields().map(|field| (name(field), value(field, exif))).collect()
}

fn name(field: &Field) -> String {
    match field.tag {
        // What everybody calls it.
        exif::Tag::PhotographicSensitivity => "ISO".to_owned(),
        tag if tag.description().is_some() => tag.to_string(),
        tag => format!("0x{:04X}", tag.number()),
    }
}

fn value(field: &Field, exif: &Exif) -> String {
    use exif::Tag as T;
    let side = |tag| exif.get_field(tag, field.ifd_num).map(|field| value(field, exif)).unwrap_or_default();
    let special = match field.tag {
        T::ExposureTime => first(&field.value).and_then(exposure),
        T::FocalLength => first(&field.value).and_then(decimal).map(|length| format!("{length} mm")),
        T::GPSLatitude => degrees(&field.value, &side(T::GPSLatitudeRef)),
        T::GPSLongitude => degrees(&field.value, &side(T::GPSLongitudeRef)),
        T::GPSDestLatitude => degrees(&field.value, &side(T::GPSDestLatitudeRef)),
        T::GPSDestLongitude => degrees(&field.value, &side(T::GPSDestLongitudeRef)),
        T::GPSTimeStamp => time(&field.value),
        T::UserComment | T::GPSProcessingMethod | T::GPSAreaInformation => marked_text(&field.value, exif),
        // Where it is in the data says nothing.
        T::JPEGInterchangeFormat if field.ifd_num == In::THUMBNAIL => {
            let length = exif.get_field(T::JPEGInterchangeFormatLength, In::THUMBNAIL);
            length.and_then(|length| length.value.get_uint(0)).map(|length| size_text(length.into()))
        }
        T::MakerNote => match &field.value {
            Value::Undefined(bytes, _) => Some(size_text(bytes.len() as u64)),
            _ => None,
        },
        _ => None,
    };
    special.unwrap_or_else(|| plain(&field.value))
}

fn plain(value: &Value) -> String {
    fn join<T>(values: &[T], text: impl Fn(&T) -> String) -> String {
        values.iter().map(text).collect::<Vec<_>>().join(", ")
    }
    match value {
        Value::Ascii(texts) => join(texts, |text| String::from_utf8_lossy(text).trim_end_matches('\0').to_owned()),
        Value::Byte(bytes) if bytes.len() > MOST_NUMBERS => size_text(bytes.len() as u64),
        Value::Byte(bytes) => join(bytes, u8::to_string),
        Value::SByte(bytes) if bytes.len() > MOST_NUMBERS => size_text(bytes.len() as u64),
        Value::SByte(bytes) => join(bytes, i8::to_string),
        // Versions are texts of four characters.
        Value::Undefined(bytes, _) if bytes.len() == 4 && bytes.trim_ascii_end().iter().all(u8::is_ascii_graphic) => {
            String::from_utf8_lossy(bytes.trim_ascii_end()).into_owned()
        }
        Value::Undefined(bytes, _) if bytes.len() > 4 => size_text(bytes.len() as u64),
        Value::Undefined(bytes, _) => join(bytes, u8::to_string),
        Value::Short(numbers) => join(numbers, u16::to_string),
        Value::Long(numbers) => join(numbers, u32::to_string),
        Value::SShort(numbers) => join(numbers, i16::to_string),
        Value::SLong(numbers) => join(numbers, i32::to_string),
        Value::Float(numbers) => join(numbers, f32::to_string),
        Value::Double(numbers) => join(numbers, f64::to_string),
        Value::Rational(numbers) => join(numbers, |number| fraction((number.num.into(), number.denom.into()))),
        Value::SRational(numbers) => join(numbers, |number| fraction((number.num.into(), number.denom.into()))),
        Value::Unknown(..) => String::new(),
    }
}

type Fraction = (i64, i64);

fn first(value: &Value) -> Option<Fraction> {
    match value {
        Value::Rational(numbers) => numbers.first().map(|number| (number.num.into(), number.denom.into())),
        Value::SRational(numbers) => numbers.first().map(|number| (number.num.into(), number.denom.into())),
        _ => None,
    }
}

/// `None` when it is not a number.
fn decimal((above, below): Fraction) -> Option<String> {
    (below != 0).then(|| rounded(above as f64 / below as f64))
}

/// Cameras write `0/0` for what they do not know.
fn fraction(number: Fraction) -> String {
    decimal(number).unwrap_or_else(|| format!("{}/{}", number.0, number.1))
}

/// At most four digits after the point, or the first ones that are not 0.
fn rounded(number: f64) -> String {
    let is_small = number != 0.0 && number.abs() < 0.001;
    let digits = if is_small { (1.0 - number.abs().log10().floor()) as usize } else { 4 };
    let text = format!("{number:.digits$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

/// Seconds, as cameras show them: a part of a second when it is short.
fn exposure((above, below): Fraction) -> Option<String> {
    if above <= 0 || below <= 0 {
        return None;
    }
    let parts = below as f64 / above as f64;
    let is_part = parts > 1.0 && (below % above == 0 || parts > 4.0);
    if is_part { Some(format!("1/{}", parts.round())) } else { decimal((above, below)) }
}

fn three(value: &Value) -> Option<[f64; 3]> {
    let Value::Rational(numbers) = value else { return None };
    let numbers: Vec<f64> = numbers.iter().map(|number| number.num as f64 / number.denom as f64).collect();
    <[f64; 3]>::try_from(numbers).ok().filter(|numbers| numbers.iter().all(|number| number.is_finite()))
}

fn degrees(value: &Value, side: &str) -> Option<String> {
    let [degrees, minutes, seconds] = three(value)?;
    Some(format!("{:.4} {side}", degrees + minutes / 60.0 + seconds / 3600.0).trim_end().to_owned())
}

fn time(value: &Value) -> Option<String> {
    let [hours, minutes, seconds] = three(value)?;
    Some(format!("{hours:02}:{minutes:02}:{seconds:02}"))
}

/// A text that starts with eight characters for how the rest is written.
fn marked_text(value: &Value, exif: &Exif) -> Option<String> {
    let Value::Undefined(bytes, _) = value else { return None };
    let (mark, text) = bytes.split_at_checked(8)?;
    // A single zero may follow the last sign.
    let signs = text.as_chunks::<2>().0.as_flattened();
    let text = match mark {
        b"ASCII\0\0\0" => String::from_utf8_lossy(text).into_owned(),
        b"UNICODE\0" if exif.little_endian() => String::from_utf16le_lossy(signs),
        b"UNICODE\0" => String::from_utf16be_lossy(signs),
        _ => return None,
    };
    Some(text.trim_end_matches(['\0', ' ']).to_owned())
}
