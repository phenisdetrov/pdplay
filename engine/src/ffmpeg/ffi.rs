//! The mirror of `ffmpeg.h`.

use std::ffi::{c_char, c_int, c_void};

macro_rules! opaque {
    ($($name:ident),*) => {
        $(#[repr(C)]
        pub struct $name {
            _private: [u8; 0],
        })*
    };
}
opaque!(Input, Decoder, Card, Copy, Packet, Frame);

pub const OK: c_int = 1;
pub const NONE: c_int = 0;
pub const END: c_int = -1;

pub const PICTURES: c_int = 0;
pub const SOUND: c_int = 1;
pub const OTHER: c_int = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub duration: f64,
    pub picture_duration: f64,
    pub has_pictures: i32,
    pub has_sound: i32,
    pub sample_rate: i32,
    pub channels: i32,
    pub is_heif_image: i32,
}

#[repr(C)]
#[derive(Default)]
pub struct PacketInfo {
    pub time: f64,
    pub pts: f64,
    pub duration: f64,
    pub place: i64,
    pub stream: i32,
    pub kind: i32,
    pub is_key: i32,
    pub size: i32,
}

#[repr(C)]
pub struct Stream {
    pub kind: i32,
    pub codec: *const c_char,
    pub codec_long: *const c_char,
    pub profile: *const c_char,
    pub bitrate: i64,
    pub width: i32,
    pub height: i32,
    pub turn: [f32; 4],
    pub frame_rate: f64,
    pub pixel_format: *const c_char,
    pub matrix: *const c_char,
    pub primaries: *const c_char,
    pub transfer: *const c_char,
    pub icc: *const u8,
    pub icc_size: i64,
    pub cover: *const u8,
    pub cover_size: i64,
    pub sample_rate: i32,
    pub channels: [c_char; 64],
}

#[repr(C)]
#[derive(Clone, std::marker::Copy)]
pub struct Plane {
    pub data: *const u8,
    pub bytes_per_row: i32,
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, std::marker::Copy)]
pub struct Samples {
    pub depth: i32,
    pub shift: i32,
    pub is_plain: i32,
}

#[repr(C)]
pub struct Picture {
    pub time: f64,
    pub duration: f64,
    pub width: i32,
    pub height: i32,
    pub pixel_aspect: f64,
    pub turn: [f32; 4],
    pub is_rgb: i32,
    pub is_gray: i32,
    pub full_range: i32,
    pub is_bgr: i32,
    pub matrix: i32,
    pub samples: Samples,
    pub planes: [Plane; 3],
    pub has_alpha: i32,
    pub is_palette: i32,
    pub is_premultiplied: i32,
    pub alpha_samples: Samples,
    pub alpha: Plane,
    pub alpha_component: i32,
}

#[repr(C)]
#[derive(Default)]
pub struct Sound {
    pub time: f64,
    pub sample_rate: i32,
    pub channels: i32,
    pub samples: i32,
}

/// Queues of a Vulkan device that nobody else uses.
#[repr(C)]
#[derive(Clone, std::marker::Copy, Debug)]
pub struct QueueFamily {
    pub index: u32,
    pub count: u32,
    /// `VkQueueFlags`.
    pub flags: u32,
}

#[repr(C)]
pub struct Device {
    pub get_instance_proc_addr: *const c_void,
    pub instance: u64,
    pub physical_device: u64,
    pub device: u64,
    pub families: *const QueueFamily,
    pub family_count: i32,
    pub extensions: *const *const c_char,
    pub extension_count: i32,
    pub lock: extern "C" fn(),
    pub unlock: extern "C" fn(),
}

#[repr(C)]
#[derive(Default)]
pub struct Images {
    pub image: [u64; 2],
    pub width: [i32; 2],
    pub height: [i32; 2],
    pub two_bytes: i32,
    _unused: i32,
}

type Failure = *mut *mut c_char;

unsafe extern "C" {
    pub fn pd_error_free(error: *mut c_char);

    pub fn pd_input_open(
        path: *const c_char,
        from: i64,
        to: i64,
        shift: f64,
        is_thorough: c_int,
        stop: *mut c_int,
        info: *mut Info,
        error: Failure,
    ) -> *mut Input;
    pub fn pd_input_close(input: *mut Input);
    pub fn pd_input_has_decoders(input: *const Input) -> c_int;
    pub fn pd_input_read(input: *mut Input, packet: *mut *mut Packet, info: *mut PacketInfo, error: Failure) -> c_int;
    pub fn pd_input_seek(input: *mut Input, seconds: f64) -> c_int;
    pub fn pd_input_keyframe(input: *const Input, seconds: f64) -> c_int;
    pub fn pd_packet_free(packet: *mut Packet);
    pub fn pd_text_stream(input: *const Input) -> c_int;
    pub fn pd_text_is_of_mp4(input: *const Input, stream: c_int) -> c_int;
    pub fn pd_text_only(input: *mut Input, stream: c_int);
    pub fn pd_packet_data(packet: *const Packet, size: *mut c_int) -> *const u8;

    pub fn pd_format_name(input: *const Input, is_long: c_int) -> *const c_char;
    pub fn pd_stream_describe(input: *const Input, index: c_int, out: *mut Stream) -> c_int;
    pub fn pd_next_tag(
        input: *const Input,
        index: c_int,
        previous: *const c_void,
        name: *mut *const c_char,
        value: *mut *const c_char,
    ) -> *const c_void;
    pub fn pd_color_names(
        primaries: c_int,
        transfer: c_int,
        primaries_name: *mut *const c_char,
        transfer_name: *mut *const c_char,
    );

    pub fn pd_decoder_open(
        input: *mut Input,
        kind: c_int,
        card: *const Card,
        smallest: c_int,
        error: Failure,
    ) -> *mut Decoder;
    pub fn pd_decoder_close(decoder: *mut Decoder);
    pub fn pd_decoder_is_on_card(decoder: *const Decoder) -> c_int;
    pub fn pd_decoder_send(decoder: *mut Decoder, packet: *const Packet) -> c_int;
    pub fn pd_decoder_receive(decoder: *mut Decoder, frame: *mut *mut Frame, alpha: *mut *mut Frame) -> c_int;
    pub fn pd_decoder_flush(decoder: *mut Decoder);
    pub fn pd_decoder_leave_out(decoder: *mut Decoder, leave_out: c_int);
    pub fn pd_heif_decode(input: *mut Input, frame: *mut *mut Frame, alpha: *mut *mut Frame, error: Failure) -> c_int;
    pub fn pd_frame_free(frame: *mut Frame);

    pub fn pd_picture_describe(
        decoder: *const Decoder,
        frame: *const Frame,
        alpha: *const Frame,
        out: *mut Picture,
    ) -> c_int;
    pub fn pd_plane_unpack(frame: *const Frame, component: c_int, out: *mut u16);
    pub fn pd_sound_describe(decoder: *const Decoder, frame: *const Frame, out: *mut Sound);
    pub fn pd_sound_samples(frame: *const Frame, out: *mut f32) -> c_int;

    pub fn pd_card_open(device: *const Device) -> *mut Card;
    pub fn pd_card_close(card: *mut Card);
    pub fn pd_frame_is_damaged(frame: *const Frame) -> c_int;
    pub fn pd_card_describe(decoder: *const Decoder, frame: *const Frame, out: *mut Picture) -> c_int;
    pub fn pd_copy_create(card: *const Card, frame: *const Frame) -> *mut Copy;
    pub fn pd_copy_fits(copy: *const Copy, frame: *const Frame) -> c_int;
    pub fn pd_copy_start(copy: *mut Copy, frame: *const Frame) -> c_int;
    pub fn pd_copy_is_done(copy: *const Copy, patient: c_int) -> c_int;
    pub fn pd_copy_images(copy: *const Copy, out: *mut Images);
    pub fn pd_copy_free(copy: *mut Copy);

    pub fn atexit(function: extern "C" fn()) -> c_int;
}
