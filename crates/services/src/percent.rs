//! A share from 0 to 100: volumes and brightness.

/// Clamped to 0-100 on the way in, so every reader can trust the range.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct Percent(f64);

impl Percent {
    pub fn new(value: f64) -> Self {
        Self(if value.is_nan() {
            0.
        } else {
            value.clamp(0., 100.)
        })
    }

    pub fn from_ratio(ratio: f64) -> Self {
        Self::new(ratio * 100.)
    }

    pub fn get(self) -> f64 {
        self.0
    }

    pub fn ratio(self) -> f64 {
        self.0 / 100.
    }

    /// `delta` percentage points up or down, clamped.
    pub fn step(self, delta: f64) -> Self {
        Self::new(self.0 + delta)
    }

    /// The nearest whole percent.
    pub fn round(self) -> u8 {
        self.0.round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_steps() {
        assert_eq!(Percent::new(150.).get(), 100.);
        assert_eq!(Percent::new(f64::NAN).get(), 0.);
        assert_eq!(Percent::new(3.).step(-5.).get(), 0.);
        assert_eq!(Percent::from_ratio(0.425).round(), 43);
        assert_eq!(Percent::new(80.).ratio(), 0.8);
    }
}
