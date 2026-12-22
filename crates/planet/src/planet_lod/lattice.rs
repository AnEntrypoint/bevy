use crate::js_math::round_half_up;

pub const PRESET_EXTENT_M: f64 = 256.0;
pub const PRESET_RESOLUTION_M: f64 = 2.0;
pub const KEEP_FRACTION: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    pub n: usize,
    pub spacing: f64,
    pub extent: f64,
}

impl Lattice {
    pub fn of(extent: f64, resolution: f64) -> Self {
        let rounded = round_half_up(extent / resolution).max(2.0);
        let n = if rounded % 2.0 == 0.0 { rounded } else { rounded + 1.0 };
        Self { n: n as usize, spacing: extent / (n - 1.0), extent }
    }

    pub fn keep_radius(&self) -> f64 {
        self.extent * KEEP_FRACTION
    }

    pub fn corner(&self, centre: f64) -> f64 {
        round_half_up((centre - self.extent / 2.0) / self.spacing) * self.spacing
    }
}

impl Default for Lattice {
    fn default() -> Self {
        Self::of(PRESET_EXTENT_M, PRESET_RESOLUTION_M)
    }
}
