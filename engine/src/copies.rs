//! Giant pictures: they are drawn in parts, and when they are shown small, from copies that are smaller by powers of 2.

use crate::picture::{Alpha, Content, Picture, Pixels, Plane};
use std::{ops::Range, sync::Arc, thread};

/// A picture that takes more than this is drawn in parts, so that the graphics card holds only what is seen.
const WHOLE: usize = 256 << 20;
/// Most graphics cards take pictures of this side. The copies of what is larger are made before it is shown.
const SIDE: u32 = 16384;
/// The copies end with one whose sides are not larger than this.
const SMALLEST: u32 = 512;

/// A picture made smaller, or the picture itself.
#[derive(Clone)]
pub struct Copy {
    /// How many pixels of the picture a pixel of this takes in each direction.
    pub step: u32,
    pub width: u32,
    pub height: u32,
    planes: [Plane; 3],
    alpha: Option<Plane>,
}

impl Picture {
    /// Whether to draw it in parts, even when the graphics card takes it as it is.
    pub fn is_giant(&self) -> bool {
        self.pixels().is_some_and(|pixels| pixels.card.is_none())
            && (self.bytes() > WHOLE || self.width.max(self.height) > SIDE)
    }

    /// With its copies, when it needs them.
    pub(crate) fn prepared(self) -> Self {
        if self.is_giant() {
            self.copies();
        }
        self
    }

    /// The picture itself, then its copies, each half as large as the one before. A drawing has none.
    pub fn copies(&self) -> &[Copy] {
        self.pixels().map_or(&[], |pixels| pixels.copies.get_or_init(|| copies(pixels, (self.width, self.height))))
    }

    /// A part of one of the copies as a picture of its own, stored and to be turned like the whole. `x` and `y` have
    /// to be divisible by 4: a color may belong to so many pixels.
    pub fn part(&self, copy: &Copy, x: Range<u32>, y: Range<u32>) -> Option<Self> {
        let pixels = self.pixels()?;
        let part = |plane: &Plane, is_wide: bool| part(plane, is_wide, (copy.width, copy.height), &x, &y);
        let alpha = pixels.alpha.as_ref().zip(copy.alpha.as_ref());
        let pixels = Pixels {
            planes: copy.planes.each_ref().map(|plane| part(plane, pixels.samples.are_two_bytes)),
            alpha: alpha.map(|(alpha, plane)| Alpha { plane: part(plane, alpha.samples.are_two_bytes), ..*alpha }),
            copies: Arc::default(),
            ..pixels.clone()
        };
        let content = Content::Pixels(pixels);
        Some(Self { width: x.end - x.start, height: y.end - y.start, content, ..self.clone() })
    }
}

/// How many pixels of a picture a sample takes in one direction, `None` when that is not a whole number.
fn share(own: u32, picture: u32) -> Option<u32> {
    let share = picture.div_ceil(own);
    (picture.div_ceil(share) == own && [1, 2, 4].contains(&share)).then_some(share)
}

/// A plane of a single sample has the same everywhere.
fn is_one(plane: &Plane) -> bool {
    (plane.width, plane.height) == (1, 1)
}

/// The bytes of some rows of a plane.
struct Rows {
    data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    range: Range<usize>,
}

impl AsRef<[u8]> for Rows {
    fn as_ref(&self) -> &[u8] {
        &(*self.data).as_ref()[self.range.clone()]
    }
}

fn part(plane: &Plane, is_wide: bool, (width, height): (u32, u32), x: &Range<u32>, y: &Range<u32>) -> Plane {
    if is_one(plane) {
        return plane.clone();
    }
    // The planes of a copy have such shares.
    let of = |own: u32, whole: u32, range: &Range<u32>| {
        let share = share(own, whole).unwrap_or(1);
        range.start / share..range.end.div_ceil(share)
    };
    let (x, y) = (of(plane.width, width, x), of(plane.height, height, y));
    let sample = if is_wide { 2 } else { 1 };
    let at = |x: u32, y: u32| y as usize * plane.bytes_per_row as usize + x as usize * sample;
    let data = Rows { data: plane.data.clone(), range: at(x.start, y.start)..at(x.end, y.end - 1) };
    Plane { data: Arc::new(data), width: x.end - x.start, height: y.end - y.start, bytes_per_row: plane.bytes_per_row }
}

fn copies(pixels: &Pixels, (width, height): (u32, u32)) -> Vec<Copy> {
    let is_wide = pixels.samples.are_two_bytes;
    let fit = |plane: &Plane, is_wide: bool| {
        let has_shares = share(plane.width, width).is_some() && share(plane.height, height).is_some();
        if is_one(plane) || has_shares { plane.clone() } else { stretch(plane, is_wide, (width, height)) }
    };
    let planes = pixels.planes.each_ref().map(|plane| fit(plane, is_wide));
    let alpha = pixels.alpha.as_ref().map(|alpha| fit(&alpha.plane, alpha.samples.are_two_bytes));
    let mut copies = vec![Copy { step: 1, width, height, planes, alpha }];
    while let Some(last) = copies.last().filter(|last| last.width.max(last.height) > SMALLEST) {
        // The color of what is not seen must not show in what is.
        let weights = pixels.alpha.as_ref().filter(|alpha| !alpha.is_premultiplied).and_then(|alpha| {
            let plane = last.alpha.as_ref()?;
            Some((plane, alpha.samples.are_two_bytes))
        });
        let [first, second, third] = &last.planes;
        let half_of = |plane: &Plane| halve(plane, is_wide, weights);
        let first_half = half_of(first);
        // The three of a gray picture are one.
        let is_first = |plane: &Plane| Arc::ptr_eq(&plane.data, &first.data);
        let [second, third] =
            [second, third].map(|plane| if is_first(plane) { first_half.clone() } else { half_of(plane) });
        let alpha = pixels.alpha.as_ref().zip(last.alpha.as_ref());
        copies.push(Copy {
            step: last.step * 2,
            width: last.width.div_ceil(2),
            height: last.height.div_ceil(2),
            planes: [first_half, second, third],
            alpha: alpha.map(|(alpha, plane)| halve(plane, alpha.samples.are_two_bytes, None)),
        });
    }
    copies
}

/// A sample of a row.
fn sample(row: &[u8], is_wide: bool, x: usize) -> u64 {
    if is_wide { u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]).into() } else { row[x].into() }
}

/// A plane of this size whose rows are written by `write`, which gets the number of the row. All cores work on it.
fn plane((width, height): (u32, u32), is_wide: bool, write: impl Fn(usize, &mut [u8]) + Sync) -> Plane {
    let bytes_per_row = width as usize * if is_wide { 2 } else { 1 };
    let mut data = vec![0; bytes_per_row * height as usize];
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let rows = (height as usize).div_ceil(workers).max(1);
    thread::scope(|scope| {
        for (piece, data) in data.chunks_mut(rows * bytes_per_row).enumerate() {
            let write = &write;
            scope.spawn(move || {
                let numbers = piece * rows..;
                numbers.zip(data.chunks_exact_mut(bytes_per_row)).for_each(|(number, row)| write(number, row));
            });
        }
    });
    Plane { data: Arc::new(data), width, height, bytes_per_row: bytes_per_row as u32 }
}

fn put(row: &mut [u8], is_wide: bool, x: usize, value: u64) {
    if is_wide {
        row[x * 2..x * 2 + 2].copy_from_slice(&(value as u16).to_le_bytes());
    } else {
        row[x] = value as u8;
    }
}

/// Each sample is the mean of four, by their weights when these are as many as the samples.
fn halve(from: &Plane, is_wide: bool, weights: Option<(&Plane, bool)>) -> Plane {
    if is_one(from) {
        return from.clone();
    }
    let weights = weights.filter(|(plane, _)| (plane.width, plane.height) == (from.width, from.height));
    let rows = |plane: &Plane, y: usize| {
        let start = |y: usize| y.min(plane.height as usize - 1) * plane.bytes_per_row as usize;
        [start(y * 2), start(y * 2 + 1)]
    };
    let (own, weighing) =
        ((*from.data).as_ref(), weights.map(|(plane, is_wide)| (plane, (*plane.data).as_ref(), is_wide)));
    let last = from.width as usize - 1;
    plane((from.width.div_ceil(2), from.height.div_ceil(2)), is_wide, |y, row| {
        let [above, below] = rows(from, y).map(|start| &own[start..]);
        let weighing = weighing.map(|(plane, data, is_wide)| (rows(plane, y).map(|start| &data[start..]), is_wide));
        for x in 0..from.width.div_ceil(2) as usize {
            let (left, right) = (x * 2, (x * 2 + 1).min(last));
            let four = |[above, below]: [&[u8]; 2], is_wide: bool| {
                [(above, left), (above, right), (below, left), (below, right)].map(|(row, x)| sample(row, is_wide, x))
            };
            let samples = four([above, below], is_wide);
            let weights = weighing.map(|(rows, is_wide)| four(rows, is_wide)).unwrap_or([1; 4]);
            let sum = weights.iter().sum::<u64>();
            let (weights, sum) = if sum == 0 { ([1; 4], 4) } else { (weights, sum) };
            let total = samples.iter().zip(weights).map(|(sample, weight)| sample * weight).sum::<u64>();
            put(row, is_wide, x, (total + sum / 2) / sum);
        }
    })
}

/// A plane whose samples do not lie on the pixels, as large as the picture: each gets the nearest one.
fn stretch(from: &Plane, is_wide: bool, (width, height): (u32, u32)) -> Plane {
    let nearest = |at: usize, own: u32, whole: u32| at * own as usize / whole as usize;
    let data = (*from.data).as_ref();
    plane((width, height), is_wide, |y, row| {
        let from_row = &data[nearest(y, from.height, height) * from.bytes_per_row as usize..];
        (0..width as usize)
            .for_each(|x| put(row, is_wide, x, sample(from_row, is_wide, nearest(x, from.width, width))));
    })
}
