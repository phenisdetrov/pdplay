//! From packets to frames, on the processor or on the card.

use super::{
    Card, Frame, Owned, Packet,
    card::{free_decoder, free_frame, with_driver},
    ffi,
    input::Input,
    is_ok, with_reason,
};
use crate::error::Error;
use std::ptr;

pub struct Decoder {
    raw: Owned<ffi::Decoder>,
    is_on_card: bool,
}

pub enum Output {
    /// The second one is the transparency when it is a frame of its own.
    Frame(Frame, Option<Frame>),
    Hungry,
    End,
}

fn damaged() -> Error {
    Error::new("avcodec", "damaged data")
}

impl Decoder {
    /// It is on the card only when that is worth it for this video.
    pub fn open(input: &Input, kind: i32, card: Option<&Card>) -> Result<Self, Error> {
        let open = |card: *const ffi::Card, smallest, free| {
            with_reason(|reason| {
                Owned::new(unsafe { ffi::pd_decoder_open(input.raw(), kind, card, smallest, reason) }, free)
            })
        };
        let raw = match card.and_then(|card| Some((card.raw()?, card.smallest))) {
            Some((card, smallest)) => with_driver(|| open(card, smallest, free_decoder))?,
            None => open(ptr::null(), 0, ffi::pd_decoder_close)?,
        };
        let is_on_card = unsafe { ffi::pd_decoder_is_on_card(raw.get()) } != 0;
        Ok(Self { raw, is_on_card })
    }

    pub fn is_on_card(&self) -> bool {
        self.is_on_card
    }

    pub fn raw(&self) -> *mut ffi::Decoder {
        self.raw.get()
    }

    fn call<T>(&self, call: impl FnOnce(*mut ffi::Decoder) -> T) -> T {
        if self.is_on_card { with_driver(|| call(self.raw())) } else { call(self.raw()) }
    }

    pub fn send(&mut self, packet: Option<&Packet>) -> Result<(), Error> {
        let packet = packet.map_or(ptr::null_mut(), Owned::get);
        let code = self.call(|raw| unsafe { ffi::pd_decoder_send(raw, packet) });
        if is_ok(code) { Ok(()) } else { Err(damaged()) }
    }

    pub fn receive(&mut self) -> Result<Output, Error> {
        let (mut frame, mut alpha) = (ptr::null_mut(), ptr::null_mut());
        let code = self.call(|raw| unsafe { ffi::pd_decoder_receive(raw, &mut frame, &mut alpha) });
        let free = if self.is_on_card { free_frame } else { ffi::pd_frame_free };
        match (code, Owned::new(frame, free)) {
            (ffi::OK, Some(frame)) => Ok(Output::Frame(frame, Owned::new(alpha, ffi::pd_frame_free))),
            (ffi::NONE, _) => Ok(Output::Hungry),
            (ffi::END, _) => Ok(Output::End),
            _ => Err(damaged()),
        }
    }

    pub fn flush(&mut self) {
        self.call(|raw| unsafe { ffi::pd_decoder_flush(raw) });
    }

    pub fn leave_out(&mut self, leave_out: bool) {
        unsafe { ffi::pd_decoder_leave_out(self.raw(), leave_out.into()) }
    }
}
