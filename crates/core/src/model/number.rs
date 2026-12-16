//! JSON numbers as the contracts write them: an integral value prints without a fraction, an absent index as -1.

use serde::{Serialize, Serializer};

/// Largest magnitude below which every integer is exact in an `f64`.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// A contract number: `1`, not `1.0`, when the value is integral.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Number(pub f64);

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = self.0;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "integral and below 2^53, so the cast is exact"
        )]
        let integral = (value.fract() == 0.0 && value.abs() < EXACT).then_some(value as i64);
        match integral {
            Some(int) => serializer.serialize_i64(int),
            None => serializer.serialize_f64(value),
        }
    }
}

/// An index into a projection array, or none: written as the index or -1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Slot(pub Option<usize>);

impl Serialize for Slot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Some(index) => serializer.serialize_u64(index as u64),
            None => serializer.serialize_i64(-1),
        }
    }
}
