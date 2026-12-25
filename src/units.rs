//! The units of the bitrate. They go by powers of 1000.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitrateUnit {
    Bit,
    Byte,
}

/// A unit with a prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefixed {
    pub name: &'static str,
    /// How many there are in it, as a power of ten.
    pub power: i32,
}

impl BitrateUnit {
    /// How many of them these bytes are.
    pub fn count(self, bytes: f64) -> f64 {
        if self == Self::Bit { bytes * 8.0 } else { bytes }
    }

    /// The one that suits so many of them a second.
    pub fn prefixed(self, count: f64) -> Prefixed {
        let [kilo, mega, giga] = match self {
            Self::Bit => ["Kbit/s", "Mbit/s", "Gbit/s"],
            Self::Byte => ["KB/s", "MB/s", "GB/s"],
        };
        let (name, power) = match count {
            ..1e6 => (kilo, 3),
            ..1e9 => (mega, 6),
            _ => (giga, 9),
        };
        Prefixed { name, power }
    }

    /// `2.40 Mbit/s`
    pub fn text(self, bytes_per_second: f64) -> String {
        let count = self.count(bytes_per_second);
        let unit = self.prefixed(count);
        format!("{} {}", unit.number(count), unit.name)
    }
}

impl Prefixed {
    /// How many of this unit so many without a prefix are.
    pub fn number(self, count: f64) -> String {
        let number = count / 10f64.powi(self.power);
        let digits = match number {
            ..10.0 if self.power > 3 => 2,
            ..10.0 => 1,
            ..100.0 if self.power > 3 => 1,
            _ => 0,
        };
        format!("{number:.digits$}")
    }
}
