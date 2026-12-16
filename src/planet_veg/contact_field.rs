pub const FIELD_SIZE: usize = 512;
pub const FIELD_WINDOW_M: f64 = 512.0;
const LIT: u8 = 255;

#[derive(Clone, Debug, PartialEq)]
pub struct ContactField {
    texels: Vec<u8>,
    origin: [f64; 2],
    dirty: bool,
}

impl Default for ContactField {
    fn default() -> Self {
        Self {
            texels: vec![LIT; FIELD_SIZE * FIELD_SIZE],
            origin: [-FIELD_WINDOW_M / 2.0, -FIELD_WINDOW_M / 2.0],
            dirty: true,
        }
    }
}

impl ContactField {
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }

    pub fn texels(&self) -> &[u8] {
        &self.texels
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn recentre_if_needed(&mut self, focus: [f64; 2]) -> bool {
        let centre = [self.origin[0] + FIELD_WINDOW_M / 2.0, self.origin[1] + FIELD_WINDOW_M / 2.0];
        let moved = (focus[0] - centre[0]).abs().max((focus[1] - centre[1]).abs());
        if moved < FIELD_WINDOW_M / 4.0 {
            return false;
        }
        self.origin = [focus[0] - FIELD_WINDOW_M / 2.0, focus[1] - FIELD_WINDOW_M / 2.0];
        self.texels.fill(LIT);
        self.dirty = true;
        true
    }

    pub fn darken(&mut self, centre: [f64; 2], radius_m: f64, strength: f64) {
        let texel = FIELD_WINDOW_M / FIELD_SIZE as f64;
        let last = FIELD_SIZE as i64 - 1;
        let x0 = ((centre[0] - radius_m - self.origin[0]) / texel).floor() as i64;
        let x1 = ((centre[0] + radius_m - self.origin[0]) / texel).ceil() as i64;
        let z0 = ((centre[1] - radius_m - self.origin[1]) / texel).floor() as i64;
        let z1 = ((centre[1] + radius_m - self.origin[1]) / texel).ceil() as i64;
        for tz in z0.max(0)..=z1.min(last) {
            for tx in x0.max(0)..=x1.min(last) {
                let px = self.origin[0] + (tx as f64 + 0.5) * texel;
                let pz = self.origin[1] + (tz as f64 + 0.5) * texel;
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

    pub fn sample(&self, point: [f64; 2]) -> f64 {
        let texel = FIELD_WINDOW_M / FIELD_SIZE as f64;
        let tx = ((point[0] - self.origin[0]) / texel).floor() as i64;
        let tz = ((point[1] - self.origin[1]) / texel).floor() as i64;
        let last = FIELD_SIZE as i64 - 1;
        if tx < 0 || tz < 0 || tx > last || tz > last {
            return 1.0;
        }
        f64::from(self.texels[tz as usize * FIELD_SIZE + tx as usize]) / f64::from(LIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unstamped_field_is_fully_lit_inside_and_outside_its_window() {
        let field = ContactField::default();
        assert_eq!(field.sample([0.0, 0.0]), 1.0);
        assert_eq!(field.sample([10_000.0, -10_000.0]), 1.0);
    }

    #[test]
    fn a_stamp_darkens_its_centre_more_than_its_edge_and_leaves_the_far_field_lit() {
        let mut field = ContactField::default();
        field.darken([0.0, 0.0], 20.0, 0.8);
        let centre = field.sample([0.0, 0.0]);
        let edge = field.sample([15.0, 0.0]);
        assert!(centre < 0.4, "centre {centre}");
        assert!(centre < edge && edge < 1.0, "centre {centre} edge {edge}");
        assert_eq!(field.sample([100.0, 0.0]), 1.0);
    }

    #[test]
    fn overlapping_stamps_keep_the_darker_value() {
        let mut field = ContactField::default();
        field.darken([0.0, 0.0], 20.0, 0.4);
        let once = field.sample([0.0, 0.0]);
        field.darken([0.0, 0.0], 20.0, 0.9);
        let twice = field.sample([0.0, 0.0]);
        assert!(twice < once);
        field.darken([0.0, 0.0], 20.0, 0.1);
        assert_eq!(field.sample([0.0, 0.0]), twice);
    }

    #[test]
    fn a_stamp_across_the_window_edge_is_clipped_without_panicking() {
        let mut field = ContactField::default();
        let half = FIELD_WINDOW_M / 2.0;
        field.darken([half + 5.0, 0.0], 30.0, 0.8);
        assert!(field.sample([half - 5.0, 0.0]) < 1.0);
        field.darken([-half - 500.0, 0.0], 30.0, 0.8);
        assert_eq!(field.sample([-half, 0.0]), 1.0);
    }

    #[test]
    fn recentring_waits_for_a_quarter_window_of_travel_then_clears_and_marks_dirty() {
        let mut field = ContactField::default();
        field.darken([0.0, 0.0], 20.0, 0.8);
        field.take_dirty();
        assert!(!field.recentre_if_needed([50.0, 0.0]));
        assert!(field.sample([0.0, 0.0]) < 1.0);
        assert!(field.recentre_if_needed([400.0, 0.0]));
        assert_eq!(field.origin(), [400.0 - FIELD_WINDOW_M / 2.0, -FIELD_WINDOW_M / 2.0]);
        assert_eq!(field.sample([0.0, 0.0]), 1.0);
        assert!(field.take_dirty());
        assert!(!field.take_dirty());
    }

    #[test]
    fn a_stamp_is_visible_after_recentring_when_it_is_restamped_in_the_new_window() {
        let mut field = ContactField::default();
        field.recentre_if_needed([400.0, 0.0]);
        field.darken([400.0, 0.0], 20.0, 0.8);
        assert!(field.sample([400.0, 0.0]) < 0.4);
    }
}
