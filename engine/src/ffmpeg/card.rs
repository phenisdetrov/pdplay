//! Decoding on the graphics card. The frames stay there, for whoever draws with the same device.

use super::{
    Frame, Owned,
    decoder::Decoder,
    ffi, is_ok,
    pictures::{samples, to_rgb},
};
use crate::{
    error::Error,
    picture::{Pixels, Plane},
};
use std::{
    any::Any,
    cell::Cell,
    ffi::{CStr, c_void},
    mem::{self, MaybeUninit},
    sync::{
        Arc, Mutex, Once, OnceLock, PoisonError, RwLock, RwLockReadGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub use ffi::QueueFamily;

/// Below this many pixels the card takes longer to show the first picture than the processor.
pub const WORTH_THE_CARD: i32 = 1280 * 720;
/// So many images are kept for the next frames when nobody shows them any more.
const SPARE: usize = 4;

pub fn failure(function: &str) -> Error {
    Error::new(function, "the card has failed")
}

// ---- the driver, which crashes whoever is still in it when the process ends

/// Held for reading while the driver is in use, and for writing by the end of the process.
static DRIVER: RwLock<()> = RwLock::new(());
/// Nobody else may begin to use it.
static IS_CLOSING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HAS_DRIVER: Cell<bool> = const { Cell::new(false) };
}

/// Uses the driver. From the end of the process on this does not return on any other thread.
pub fn with_driver<T>(work: impl FnOnce() -> T) -> T {
    if HAS_DRIVER.get() {
        return work();
    }
    let guard = DRIVER.read().unwrap_or_else(PoisonError::into_inner);
    if IS_CLOSING.load(Ordering::SeqCst) {
        drop(guard);
        loop {
            thread::park();
        }
    }
    // Also ends when the work panics.
    struct Use(#[expect(dead_code)] RwLockReadGuard<'static, ()>);
    impl Drop for Use {
        fn drop(&mut self) {
            HAS_DRIVER.set(false);
        }
    }
    HAS_DRIVER.set(true);
    let _use = Use(guard);
    work()
}

/// Frees what the driver has a part of.
pub unsafe extern "C" fn free_frame(frame: *mut ffi::Frame) {
    with_driver(|| unsafe { ffi::pd_frame_free(frame) });
}

pub unsafe extern "C" fn free_decoder(decoder: *mut ffi::Decoder) {
    with_driver(|| unsafe { ffi::pd_decoder_close(decoder) });
}

unsafe extern "C" fn free_copy(copy: *mut ffi::Copy) {
    with_driver(|| unsafe { ffi::pd_copy_free(copy) });
}

unsafe extern "C" fn free_card(card: *mut ffi::Card) {
    with_driver(|| unsafe { ffi::pd_card_close(card) });
}

extern "C" fn close_driver() {
    IS_CLOSING.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while !HAS_DRIVER.get() && start.elapsed() < Duration::from_secs(1) {
        match DRIVER.try_write() {
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(1)),
            guard => {
                mem::forget(guard);
                HAS_DRIVER.set(true);
            }
        }
    }
}

// ---- the card

/// A Vulkan device made for drawing and for decoding, as raw handles.
pub struct Device {
    pub get_instance_proc_addr: *const c_void,
    pub instance: u64,
    pub physical_device: u64,
    pub device: u64,
    /// Queues that nobody else uses.
    pub families: Vec<QueueFamily>,
    pub extensions: Vec<&'static CStr>,
    /// Called around each use of a queue.
    pub lock: extern "C" fn(),
    pub unlock: extern "C" fn(),
    /// Keeps the device alive.
    pub owner: Arc<dyn Any + Send + Sync>,
}

/// Gives the card, if there is one that decodes. That may have to be waited for.
pub type GiveCard<'a> = &'a dyn Fn() -> Option<Card>;

/// A graphics card that decodes videos.
#[derive(Clone)]
pub struct Card {
    inner: Arc<Inner>,
    /// The least number of pixels that a video needs to be decoded here.
    pub smallest: i32,
}

struct Inner {
    /// Made for the first video, which most files are not. `None` when the device cannot decode. Goes before the
    /// device.
    raw: OnceLock<Option<Owned<ffi::Card>>>,
    is_lost: AtomicBool,
    device: Device,
}

// SAFETY: the handles are not changed, and Vulkan allows any thread to use them.
unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}

impl Card {
    /// # Safety
    /// The handles are valid for as long as `owner` lives, and the device has the listed queues and extensions.
    pub unsafe fn new(device: Device, smallest: i32) -> Self {
        Self { inner: Arc::new(Inner { raw: OnceLock::new(), is_lost: false.into(), device }), smallest }
    }

    pub(super) fn raw(&self) -> Option<*const ffi::Card> {
        let raw = self.inner.raw.get_or_init(|| open(&self.inner.device));
        raw.as_ref().map(|raw| raw.get().cast_const())
    }

    /// The handle of its device.
    pub fn device(&self) -> u64 {
        self.inner.device.device
    }

    /// The card is not to be used any more: what it decodes goes on on the processor.
    pub fn lose(&self) {
        self.inner.is_lost.store(true, Ordering::Relaxed);
    }

    pub fn is_lost(&self) -> bool {
        self.inner.is_lost.load(Ordering::Relaxed)
    }
}

fn open(device: &Device) -> Option<Owned<ffi::Card>> {
    let extensions: Vec<_> = device.extensions.iter().map(|name| name.as_ptr()).collect();
    let raw = ffi::Device {
        get_instance_proc_addr: device.get_instance_proc_addr,
        instance: device.instance,
        physical_device: device.physical_device,
        device: device.device,
        families: device.families.as_ptr(),
        family_count: device.families.len() as i32,
        extensions: extensions.as_ptr(),
        extension_count: extensions.len() as i32,
        lock: device.lock,
        unlock: device.unlock,
    };
    // The driver is loaded by now, and what is registered last is called first.
    static CLOSE: Once = Once::new();
    CLOSE.call_once(|| {
        unsafe { ffi::atexit(close_driver) };
    });
    Owned::new(with_driver(|| unsafe { ffi::pd_card_open(&raw) }), free_card)
}

// ---- copies of frames, because a decoder needs its own memory again

/// Two images on the card. They are written only while nobody shows them.
struct Memory {
    copy: Owned<ffi::Copy>,
    /// Outlives them.
    _card: Card,
}

impl Memory {
    fn is_done(&self, is_patient: bool) -> bool {
        with_driver(|| unsafe { ffi::pd_copy_is_done(self.copy.get(), is_patient.into()) }) != 0
    }
}

type Spare = Arc<Mutex<Vec<Memory>>>;

/// Gives the memory back once nobody needs what is in it.
struct Lease {
    memory: Option<Memory>,
    spare: Spare,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut spare = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        let memory = self.memory.take().filter(|_| spare.len() < SPARE);
        spare.extend(memory);
    }
}

#[derive(Default)]
pub struct Copies(Spare);

impl Copies {
    /// Has the card copy a frame. The planes get their sizes, but no data.
    pub fn copy(&self, card: &Card, frame: &Frame, info: &ffi::Picture) -> Result<Pixels, Error> {
        let picture = with_driver(|| self.start(card, frame))?;
        let samples = samples(info.samples);
        let nothing: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new([0u8; 0]);
        let planes = info.planes.map(|plane| Plane {
            data: nothing.clone(),
            width: plane.width as u32,
            height: plane.height as u32,
            bytes_per_row: plane.width as u32 * if samples.are_two_bytes { 2 } else { 1 },
        });
        Ok(Pixels {
            planes,
            card: Some(Arc::new(picture)),
            samples,
            to_rgb: to_rgb(info),
            alpha: None,
            copies: Arc::default(),
        })
    }

    fn start(&self, card: &Card, frame: &Frame) -> Result<CardPicture, Error> {
        let spare = self.0.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let fits = |memory: &Memory| {
            (unsafe { ffi::pd_copy_fits(memory.copy.get(), frame.get()) }) != 0 && memory.is_done(true)
        };
        let memory = spare.filter(fits).or_else(|| {
            let copy = Owned::new(unsafe { ffi::pd_copy_create(card.raw()?, frame.get()) }, free_copy);
            copy.map(|copy| Memory { copy, _card: card.clone() })
        });
        let memory = memory.ok_or_else(|| failure("pd_copy_create"))?;
        if !is_ok(unsafe { ffi::pd_copy_start(memory.copy.get(), frame.get()) }) {
            return Err(failure("pd_copy_start"));
        }
        let mut images = ffi::Images::default();
        unsafe { ffi::pd_copy_images(memory.copy.get(), &mut images) };
        Ok(CardPicture {
            lease: Arc::new(Lease { memory: Some(memory), spare: self.0.clone() }),
            images: images.image,
            device: card.device(),
            prepared: OnceLock::new(),
        })
    }
}

/// A decoded picture on the card: the luma in one image, both colors in the other. A sample of two bytes is two
/// channels, the low byte first.
pub struct CardPicture {
    lease: Arc<Lease>,
    images: [u64; 2],
    device: u64,
    prepared: OnceLock<Box<dyn Any + Send + Sync>>,
}

impl CardPicture {
    /// The `VkImage`s in the layout for being copied to.
    pub fn images(&self) -> [u64; 2] {
        self.images
    }

    /// The `VkDevice` of the images.
    pub fn device(&self) -> u64 {
        self.device
    }

    /// Keeps the images and what is in them.
    pub fn memory(&self) -> Arc<dyn Any + Send + Sync> {
        self.lease.clone()
    }

    /// A place for what the images need to be drawn.
    pub fn prepared(&self) -> &OnceLock<Box<dyn Any + Send + Sync>> {
        &self.prepared
    }

    /// Whether the copy is there. It is a failure when a patient caller does not get it.
    pub(super) fn is_there(&self, is_patient: bool) -> Result<bool, Error> {
        let is_done = self.lease.memory.as_ref().is_some_and(|memory| memory.is_done(is_patient));
        if is_patient && !is_done { Err(failure("pd_copy_is_done")) } else { Ok(is_done) }
    }
}

/// What is in a frame on the card.
pub fn describe(decoder: &Decoder, frame: &Frame) -> Result<ffi::Picture, Error> {
    if unsafe { ffi::pd_frame_is_damaged(frame.get()) } != 0 {
        // The processor hides the damage as well as it can.
        return Err(failure("avcodec_receive_frame"));
    }
    let mut picture = MaybeUninit::uninit();
    if !is_ok(unsafe { ffi::pd_card_describe(decoder.raw(), frame.get(), picture.as_mut_ptr()) }) {
        return Err(failure("pd_card_describe"));
    }
    // SAFETY: it is filled when the call succeeds.
    Ok(unsafe { picture.assume_init() })
}
