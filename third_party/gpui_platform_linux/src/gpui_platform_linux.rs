#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub use linux::{current_platform, linux_platform};
#[cfg(any(feature = "wayland", feature = "x11"))]
pub use linux::{RawKey, listen_to_raw_keys};
