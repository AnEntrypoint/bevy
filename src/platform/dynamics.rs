use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hold,
    Hang,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Rig {
    pub joints: BTreeMap<String, [f32; 3]>,
}

pub fn attached_at(rig: &Rig, part: &str, mode: Mode, carrier: [f32; 3], hang_length: f32) -> Option<[f32; 3]> {
    let j = rig.joints.get(part)?;
    let joint = [carrier[0] + j[0], carrier[1] + j[1], carrier[2] + j[2]];
    Some(match mode {
        Mode::Hold => joint,
        Mode::Hang => [joint[0], joint[1] - hang_length, joint[2]],
    })
}

pub fn wind_drift(density: f32, wind: [f32; 3], dt: f32) -> [f32; 3] {
    if density <= 0.0 {
        return [0.0; 3];
    }
    [wind[0] * dt / density, wind[1] * dt / density, wind[2] * dt / density]
}

pub fn fog_visibility(density: f32, distance: f32) -> f32 {
    (-density.max(0.0) * distance.max(0.0)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> Rig {
        Rig { joints: BTreeMap::from([("hand".to_owned(), [0.5, 1.0, 0.0])]) }
    }

    #[test]
    fn a_held_item_sits_at_its_joint_and_a_hung_one_below_it() {
        let held = attached_at(&rig(), "hand", Mode::Hold, [0.0, 0.0, 0.0], 0.0).unwrap();
        assert_eq!(held, [0.5, 1.0, 0.0]);
        let hung = attached_at(&rig(), "hand", Mode::Hang, [0.0, 0.0, 0.0], 0.5).unwrap();
        assert_eq!(hung, [0.5, 0.5, 0.0]);
        assert!(attached_at(&rig(), "back", Mode::Hold, [0.0; 3], 0.0).is_none());
    }

    #[test]
    fn a_hung_item_follows_its_carrier() {
        let moved = attached_at(&rig(), "hand", Mode::Hang, [4.0, 0.0, -2.0], 0.5).unwrap();
        assert_eq!(moved, [4.5, 0.5, -2.0]);
    }

    #[test]
    fn wind_moves_light_things_further_than_dense_ones() {
        let light = wind_drift(0.5, [2.0, 0.0, 0.0], 1.0);
        let dense = wind_drift(4.0, [2.0, 0.0, 0.0], 1.0);
        assert!(light[0] > dense[0] && dense[0] > 0.0);
        assert_eq!(wind_drift(0.0, [2.0, 0.0, 0.0], 1.0), [0.0; 3]);
    }

    #[test]
    fn fog_fades_with_distance_and_is_clear_at_zero() {
        assert_eq!(fog_visibility(0.3, 0.0), 1.0);
        assert!(fog_visibility(0.3, 10.0) < fog_visibility(0.3, 2.0));
        assert!(fog_visibility(0.3, 10.0) > 0.0);
    }
}
