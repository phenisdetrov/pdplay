//! What a file consists of and what is written in it.

/// A name and a value, both as they are in the file.
pub type Tag = (String, String);

#[derive(Clone, Debug, Default)]
pub struct Description {
    /// In bytes.
    pub size: u64,
    /// The name of the container or of the image format.
    pub format: String,
    pub is_image: bool,
    pub tags: Vec<Tag>,
    pub exif: Vec<Tag>,
    pub streams: Vec<StreamDescription>,
}

/// A stream of the file, also one that is not played. What the file does not say is `None`.
#[derive(Clone, Debug, Default)]
pub struct StreamDescription {
    pub kind: StreamKind,
    pub codec: Option<String>,
    pub profile: Option<String>,
    /// In pixels.
    pub size: Option<(u32, u32)>,
    pub frame_rate: Option<f64>,
    pub pixel_format: Option<String>,
    pub color_space: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<String>,
    /// In bits per second.
    pub bitrate: Option<f64>,
    pub language: Option<String>,
    pub tags: Vec<Tag>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StreamKind {
    #[default]
    Video,
    Audio,
    Subtitles,
    Attachment,
    Data,
    /// One picture: the file itself or a cover.
    Image,
}

/// `1.84 GB`, the units are powers of 1000.
pub fn size_text(bytes: u64) -> String {
    let bytes = bytes as f64;
    let (unit, name) = match bytes {
        ..1e3 => return format!("{bytes} B"),
        ..1e6 => (1e3, "KB"),
        ..1e9 => (1e6, "MB"),
        ..1e12 => (1e9, "GB"),
        _ => (1e12, "TB"),
    };
    let number = bytes / unit;
    let digits = match number {
        ..10.0 if unit > 1e3 => 2,
        ..10.0 => 1,
        ..100.0 if unit > 1e3 => 1,
        _ => 0,
    };
    format!("{number:.digits$} {name}")
}
