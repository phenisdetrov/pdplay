//! How a picture lies in its file, and how it has to be shown.

/// What has to be done with a picture: first its left and right side change places, then it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub is_mirrored: bool,
    /// Clockwise.
    pub quarters: u8,
}

/// From the middle of a picture, y down: `[[a, b], [c, d]]` takes (x, y) to (ax + by, cx + dy).
pub type Matrix = [[f32; 2]; 2];

impl Turn {
    /// By the number that EXIF has for it. One that is not in the standard changes nothing.
    pub fn of_exif(number: u32) -> Self {
        let (is_mirrored, quarters) = match number {
            2 => (true, 0),
            3 => (false, 2),
            4 => (true, 2),
            5 => (true, 3),
            6 => (false, 1),
            7 => (true, 1),
            8 => (false, 3),
            _ => (false, 0),
        };
        Self { is_mirrored, quarters }
    }

    /// The one that is nearest to a matrix from the stored picture to the shown one.
    pub fn of_matrix(matrix: Matrix) -> Self {
        let likeness = |turn: &Self| {
            // The way back of these is the matrix with its rows for columns.
            let [[a, c], [b, d]] = turn.to_stored();
            a * matrix[0][0] + b * matrix[0][1] + c * matrix[1][0] + d * matrix[1][1]
        };
        let turns = (1..=8).map(Self::of_exif);
        // Of equal ones the first: a matrix of zeros changes nothing.
        turns.reduce(|best, turn| if likeness(&turn) > likeness(&best) { turn } else { best }).unwrap_or_default()
    }

    /// Where in the stored picture lies what is shown at a place.
    pub fn to_stored(self) -> Matrix {
        let mut matrix = [[1.0, 0.0], [0.0, 1.0]];
        for _ in 0..self.quarters {
            let [x, y] = matrix;
            matrix = [y, x.map(|factor: f32| -factor)];
        }
        if self.is_mirrored {
            matrix[0] = matrix[0].map(|factor| -factor);
        }
        matrix
    }

    /// The width and the height that a picture of this size is shown with.
    pub fn size<T>(self, (width, height): (T, T)) -> (T, T) {
        if self.quarters % 2 == 1 { (height, width) } else { (width, height) }
    }
}
