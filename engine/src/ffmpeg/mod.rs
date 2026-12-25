//! Videos, sound and the images that ffmpeg reads. The C side is `ffmpeg.h`.

mod card;
mod decoder;
mod describe;
mod ffi;
mod input;
mod open;
mod pictures;
mod seams;
mod sounds;
mod text;

pub use card::{Card, CardPicture, Device, GiveCard, QueueFamily, WORTH_THE_CARD};
pub use describe::{color_space_of_numbers, describe, describe_pixels};
pub use input::Part;
pub use open::{can_open, open};
pub use text::TextTrack;

use crate::error::Error;
use std::{
    ffi::{CStr, c_char, c_int},
    ptr::{self, NonNull},
};

/// `None` for a null pointer. A string of the C side lives longer than the call that uses it here.
fn text(pointer: *const c_char) -> Option<String> {
    (!pointer.is_null()).then(|| unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned())
}

/// Runs a call that tells by its last argument why it has failed.
fn with_reason<T>(call: impl FnOnce(*mut *mut c_char) -> Option<T>) -> Result<T, Error> {
    let mut reason = ptr::null_mut();
    call(&mut reason).ok_or_else(|| {
        let text = text(reason).unwrap_or_default();
        unsafe { ffi::pd_error_free(reason) };
        let (function, returned) = text.split_once('\n').unwrap_or((&text, ""));
        Error::new(function, returned.trim_end())
    })
}

/// Something of the C side that has one owner.
struct Owned<T>(NonNull<T>, unsafe extern "C" fn(*mut T));

// SAFETY: nothing of ffmpeg is tied to a thread, and what is shared between threads is not changed any more.
unsafe impl<T> Send for Owned<T> {}
unsafe impl<T> Sync for Owned<T> {}

impl<T> Owned<T> {
    fn new(raw: *mut T, free: unsafe extern "C" fn(*mut T)) -> Option<Self> {
        NonNull::new(raw).map(|raw| Self(raw, free))
    }

    fn get(&self) -> *mut T {
        self.0.as_ptr()
    }
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        unsafe { (self.1)(self.0.as_ptr()) }
    }
}

type Packet = Owned<ffi::Packet>;
type Frame = Owned<ffi::Frame>;

fn is_ok(code: c_int) -> bool {
    code == ffi::OK
}
