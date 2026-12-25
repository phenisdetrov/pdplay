//! What a file has in it, packet by packet.

use super::{Owned, Packet, ffi, is_ok, with_reason};
use crate::{error::Error, file::Stop, stream};
use std::{ffi::CString, mem::MaybeUninit, ops::Range, os::unix::ffi::OsStrExt, path::Path, ptr};

pub struct Input {
    raw: Owned<ffi::Input>,
    pub info: ffi::Info,
    /// The C side looks at it for as long as it lives.
    _stop: Stop,
}

/// Which part of a file to read: all of it when `bytes` is empty. Its first moment has the time `start`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub bytes: Range<u64>,
    pub start: f64,
}

impl Input {
    /// `is_thorough` finds out what only a description needs.
    pub fn open(path: &Path, part: &Part, is_thorough: bool, stop: &Stop) -> Result<Self, Error> {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(Error::of("CString::new"))?;
        let (from, to) = (part.bytes.start as i64, part.bytes.end as i64);
        let mut info = ffi::Info::default();
        let raw = with_reason(|reason| {
            let (thorough, stop) = (is_thorough.into(), stop.as_ptr());
            let raw =
                unsafe { ffi::pd_input_open(path.as_ptr(), from, to, part.start, thorough, stop, &mut info, reason) };
            Owned::new(raw, ffi::pd_input_close)
        })?;
        Ok(Self { raw, info, _stop: stop.clone() })
    }

    pub fn raw(&self) -> *mut ffi::Input {
        self.raw.get()
    }

    /// The next packet of any stream. Only those of this kind have data.
    pub fn read(&mut self, kind: i32) -> Result<Option<stream::Packet<Packet>>, Error> {
        let (mut raw, mut info) = (ptr::null_mut(), ffi::PacketInfo::default());
        with_reason(|reason| match unsafe { ffi::pd_input_read(self.raw(), &mut raw, &mut info, reason) } {
            ffi::OK => Some(Owned::new(raw, ffi::pd_packet_free)),
            ffi::END => Some(None),
            _ => None,
        })
        .map(|data| {
            data.map(|data| stream::Packet {
                data: (info.kind == kind).then_some(data),
                is_key: info.is_key != 0,
                decoded_at: Some(info.time).filter(|time| !time.is_nan()),
                played_at: Some(info.pts).filter(|time| !time.is_nan()),
                duration: info.duration,
                stream: info.stream as u32,
                place: info.place,
                is_sound: info.kind == ffi::SOUND,
                bytes: info.size as u64,
            })
        })
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        let is_done = is_ok(unsafe { ffi::pd_input_seek(self.raw(), seconds) });
        if is_done { Ok(()) } else { Err(Error::new("avformat_seek_file", "no way to seek")) }
    }

    pub fn keyframe(&self, seconds: f64) -> Option<usize> {
        usize::try_from(unsafe { ffi::pd_input_keyframe(self.raw(), seconds) }).ok()
    }

    /// The streams of the file one after another. What is a part of another stream is left out.
    pub fn streams(&self) -> impl Iterator<Item = (i32, ffi::Stream)> {
        (0..)
            .map_while(|index| {
                let mut stream = MaybeUninit::uninit();
                match unsafe { ffi::pd_stream_describe(self.raw(), index, stream.as_mut_ptr()) } {
                    // SAFETY: it is filled when the call succeeds.
                    ffi::OK => Some(Some((index, unsafe { stream.assume_init() }))),
                    ffi::NONE => Some(None),
                    _ => None,
                }
            })
            .flatten()
    }
}
