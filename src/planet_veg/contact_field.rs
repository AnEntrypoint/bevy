use bevy::math::DVec3;

pub const FIELD_SIZE: usize = 512;
pub const FIELD_WINDOW_M: f64 = 512.0;
pub const LIT: u8 = 255;
const TEXEL_M: f64 = FIELD_WINDOW_M / FIELD_SIZE as f64;

#[derive(Clone, Debug, PartialEq)]
pub struct ContactField {
    texels: Vec<u8>,
    origin: [f64; 2],
    dirty: bool,
    centre: DVec3,
    east: DVec3,
    north: DVec3,
}

impl Default for ContactField {
    fn default() -> Self {
        Self {
            texels: vec![LIT; FIELD_SIZE * FIELD_SIZE],
            origin: [-FIELD_WINDOW_M / 2.0, -FIELD_WINDOW_M / 2.0],
            dirty: true,
            centre: DVec3::ZERO,
            east: DVec3::X,
            north: DVec3::Z,
        }
    }
}

impl ContactField {
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }

    pub fn centre(&self) -> DVec3 {
        self.centre
    }

    pub fn east(&self) -> DVec3 {
        self.east
    }

    pub fn north(&self) -> DVec3 {
        self.north
    }

    pub fn texels(&self) -> &[u8] {
        &self.texels
    }

    pub fn clear(&mut self) {
        self.texels.fill(LIT);
        self.dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn plane_of(&self, point: DVec3) -> [f64; 2] {
        let d = point - self.centre;
        [d.dot(self.east), d.dot(self.north)]
    }

    pub fn cell_of(&self, point: DVec3) -> Option<(usize, usize)> {
        let p = self.plane_of(point);
        let tx = ((p[0] - self.origin[0]) / TEXEL_M).floor() as i64;
        let tz = ((p[1] - self.origin[1]) / TEXEL_M).floor() as i64;
        let last = FIELD_SIZE as i64 - 1;
        (0..=last).contains(&tx).then_some(()).and((0..=last).contains(&tz).then_some(())).map(|_| (tx as usize, tz as usize))
    }

    pub fn anchor(&mut self, centre: DVec3, east: DVec3, north: DVec3) -> bool {
        let window_centre = [self.origin[0] + FIELD_WINDOW_M / 2.0, self.origin[1] + FIELD_WINDOW_M / 2.0];
        let focus = self.plane_of(centre);
        let moved = (focus[0] - window_centre[0]).abs().max((focus[1] - window_centre[1]).abs());
        if moved < FIELD_WINDOW_M / 4.0 && self.centre != DVec3::ZERO {
            return false;
        }
        self.centre = centre;
        self.east = east;
        self.north = north;
        self.origin = [-FIELD_WINDOW_M / 2.0, -FIELD_WINDOW_M / 2.0];
        self.texels.fill(LIT);
        self.dirty = true;
        true
    }

    pub fn darken_world(&mut self, point: DVec3, radius_m: f64, strength: f64) {
        let p = self.plane_of(point);
        self.darken(p, radius_m, strength);
    }

    pub fn darken(&mut self, centre: [f64; 2], radius_m: f64, strength: f64) {
        let last = FIELD_SIZE as i64 - 1;
        let x0 = ((centre[0] - radius_m - self.origin[0]) / TEXEL_M).floor() as i64;
        let x1 = ((centre[0] + radius_m - self.origin[0]) / TEXEL_M).ceil() as i64;
        let z0 = ((centre[1] - radius_m - self.origin[1]) / TEXEL_M).floor() as i64;
        let z1 = ((centre[1] + radius_m - self.origin[1]) / TEXEL_M).ceil() as i64;
        for tz in z0.max(0)..=z1.min(last) {
            for tx in x0.max(0)..=x1.min(last) {
                let px = self.origin[0] + (tx as f64 + 0.5) * TEXEL_M;
                let pz = self.origin[1] + (tz as f64 + 0.5) * TEXEL_M;
                let distance = ((px - centre[0]).powi(2) + (pz - centre[1]).powi(2)).sqrt();
                if distance >= radius_m {
                    continue;
                }
                let inner = radius_m * 0.5;
                let t = ((distance - inner) / (radius_m - inner)).clamp(0.0, 1.0);
                let falloff = 1.0 - t * t * (3.0 - 2.0 * t);
                let occlusion = (strength * falloff).clamp(0.0, 1.0);
                let value = (f64::from(LIT) * (1.0 - occlusion)).round() as u8;
                let index = tz as usize * FIELD_SIZE + tx as usize;
                if value < self.texels[index] {
                    self.texels[index] = value;
                    self.dirty = true;
                }
            }
        }
    }

    pub fn sample(&self, point: DVec3) -> f64 {
        match self.cell_of(point) {
            Some((tx, tz)) => f64::from(self.texels[tz * FIELD_SIZE + tx]) / f64::from(LIT),
            None => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_at(centre: DVec3) -> (DVec3, DVec3, DVec3) {
        (centre, DVec3::Y, DVec3::Z)
    }

    #[test]
    fn an_unstamped_field_is_fully_lit_everywhere() {
        let field = ContactField::default();
        assert_eq!(field.sample(DVec3::new(0.0, 0.0, 0.0)), 1.0);
        assert_eq!(field.sample(DVec3::new(10_000.0, -10_000.0, 3.0)), 1.0);
    }

    #[test]
    fn a_stamp_darkens_its_centre_more_than_its_edge_and_leaves_the_far_field_lit() {
        let mut field = ContactField::default();
        field.darken([0.0, 0.0], 20.0, 0.8);
        let centre = field.sample(DVec3::new(0.0, 0.0, 0.0));
        let edge = field.sample(DVec3::new(15.0, 0.0, 0.0));
        assert!(centre < 0.4, "centre {centre}");
        assert!(centre < edge && edge < 1.0, "centre {centre} edge {edge}");
        assert_eq!(field.sample(DVec3::new(100.0, 0.0, 0.0)), 1.0);
    }

    #[test]
    fn overlapping_stamps_keep_the_darker_value() {
        let mut field = ContactField::default();
        field.darken([0.0, 0.0], 20.0, 0.4);
        let once = field.sample(DVec3::ZERO);
        field.darken([0.0, 0.0], 20.0, 0.9);
        let twice = field.sample(DVec3::ZERO);
        assert!(twice < once);
        field.darken([0.0, 0.0], 20.0, 0.1);
        assert_eq!(field.sample(DVec3::ZERO), twice);
    }

    #[test]
    fn a_stamp_across_the_window_edge_is_clipped_without_panicking() {
        let mut field = ContactField::default();
        let half = FIELD_WINDOW_M / 2.0;
        field.darken([half + 5.0, 0.0], 30.0, 0.8);
        assert!(field.sample(DVec3::new(half - 5.0, 0.0, 0.0)) < 1.0);
        field.darken([-half - 500.0, 0.0], 30.0, 0.8);
        assert_eq!(field.sample(DVec3::new(-half, 0.0, 0.0)), 1.0);
    }

    #[test]
    fn anchoring_waits_for_a_quarter_window_of_travel_then_clears_and_marks_dirty() {
        let mut field = ContactField::default();
        let (c0, e, n) = frame_at(DVec3::new(6.36e6, 0.0, 0.0));
        assert!(field.anchor(c0, e, n));
        field.darken_world(c0, 20.0, 0.8);
        field.take_dirty();
        assert!(!field.anchor(c0 + DVec3::Y * 50.0, e, n));
        assert!(field.sample(c0) < 1.0);
        assert!(field.anchor(c0 + DVec3::Y * 400.0, e, n));
        assert_eq!(field.sample(c0), 1.0);
        assert!(field.take_dirty());
        assert!(!field.take_dirty());
    }

    #[test]
    fn a_world_stamp_after_a_recentre_darkens_the_cell_it_maps_to() {
        let mut field = ContactField::default();
        let far = DVec3::new(6.36e6, 0.0, 0.0);
        field.anchor(DVec3::new(1.0e6, 0.0, 0.0), DVec3::Y, DVec3::Z);
        field.anchor(far, DVec3::Y, DVec3::Z);
        let stamp = far + DVec3::Y * 10.5 + DVec3::Z * -2.5;
        field.darken_world(stamp, 2.0, 0.9);
        let expected = field.cell_of(stamp).expect("inside the window");
        assert_eq!(expected, (266, 253));
        let minimum = *field.texels().iter().min().unwrap();
        assert_eq!(field.texels()[expected.1 * FIELD_SIZE + expected.0], minimum);
        assert!(minimum < LIT);
        assert!(field.sample(stamp) < 0.4);
    }

    #[test]
    fn a_stamp_outside_the_window_after_a_recentre_is_not_visible() {
        let mut field = ContactField::default();
        let centre = DVec3::new(6.36e6, 0.0, 0.0);
        field.anchor(centre, DVec3::Y, DVec3::Z);
        assert_eq!(field.cell_of(centre + DVec3::Y * 300.0), None);
    }
}
