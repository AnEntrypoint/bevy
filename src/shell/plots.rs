use std::collections::HashMap;

use bevy::camera::primitives::Frustum;
use bevy::prelude::{Transform, Vec3, Vec4};

pub const PLOT_SIDE: f32 = 16.0;
const LONGEST_SHADOW: f32 = 200.0;
const DROP_BELOW_THE_LOWEST_PROP: f32 = 8.0;

pub fn thrown(sun: Option<Vec3>, drop: f32) -> Vec3 {
    sun.map(Vec3::normalize_or_zero).map_or(Vec3::ZERO, |sun| {
        let steep = -sun.y;
        sun * if steep * LONGEST_SHADOW > drop { drop / steep } else { LONGEST_SHADOW }
    })
}

pub struct Sight {
    sides: [Vec4; 6],
    sun: Option<Vec3>,
}

impl Sight {
    pub fn new(frustum: &Frustum, sun: Option<Vec3>) -> Sight {
        Sight { sides: frustum.half_spaces.map(|side| side.normal_d()), sun }
    }

    fn meets(&self, low: Vec3, high: Vec3, floor: f32) -> bool {
        let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0);
        let shadow = thrown(self.sun, (high.y - floor).max(0.0));
        self.sides.iter().all(|side| {
            let normal = side.truncate();
            normal.dot(middle) + side.w + normal.abs().dot(half) + normal.dot(shadow).max(0.0) > 0.0
        })
    }
}

pub fn boxed(place: &Transform, low: Vec3, high: Vec3) -> (Vec3, Vec3) {
    (0..8)
        .map(|corner| Vec3::new(if corner & 1 == 0 { low.x } else { high.x }, if corner & 2 == 0 { low.y } else { high.y }, if corner & 4 == 0 { low.z } else { high.z }))
        .map(|corner| place.transform_point(corner))
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(least, most), at| (least.min(at), most.max(at)))
}

struct Plot {
    low: Vec3,
    high: Vec3,
    shown: bool,
    props: Vec<usize>,
}

#[derive(Default)]
pub struct Plots {
    places: HashMap<(i32, i32), usize>,
    plots: Vec<Plot>,
}

impl Plots {
    pub fn put(&mut self, prop: usize, low: Vec3, high: Vec3) -> usize {
        let middle = (low + high) / 2.0 / PLOT_SIDE;
        let next = self.plots.len();
        let at = *self.places.entry((middle.x.floor() as i32, middle.z.floor() as i32)).or_insert(next);
        if at == next {
            self.plots.push(Plot { low, high, shown: false, props: Vec::new() });
        }
        self.plots[at].props.push(prop);
        self.grow(at, low, high);
        at
    }

    pub fn grow(&mut self, plot: usize, low: Vec3, high: Vec3) {
        if let Some(plot) = self.plots.get_mut(plot) {
            plot.low = plot.low.min(low);
            plot.high = plot.high.max(high);
        }
    }

    pub fn is_shown(&self, plot: usize) -> bool {
        self.plots.get(plot).is_some_and(|plot| plot.shown)
    }

    pub fn look(&mut self, sight: &Sight, mut turned: impl FnMut(&[usize], bool)) {
        let floor = self.plots.iter().fold(f32::INFINITY, |floor, plot| floor.min(plot.low.y)) - DROP_BELOW_THE_LOWEST_PROP;
        for plot in &mut self.plots {
            let shown = sight.meets(plot.low, plot.high, floor);
            if shown != plot.shown {
                plot.shown = shown;
                turned(&plot.props, shown);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::{CameraProjection, PerspectiveProjection};
    use bevy::prelude::*;

    use super::*;
    use crate::shell::scene_math::{camera_eye, camera_rotation, CAMERA_DISTANCE, CAMERA_FAR, CAMERA_FOV_Y};

    const MAP: usize = 327;
    const TALL: f32 = 6.0;

    fn view(centre: Vec3) -> (PerspectiveProjection, GlobalTransform) {
        let projection = PerspectiveProjection { fov: CAMERA_FOV_Y, far: CAMERA_FAR, aspect_ratio: 16.0 / 9.0, ..default() };
        (projection, GlobalTransform::from(Transform::from_translation(camera_eye(centre, CAMERA_DISTANCE)).with_rotation(camera_rotation())))
    }

    fn on_screen((projection, eye): &(PerspectiveProjection, GlobalTransform), at: Vec3) -> bool {
        let clip = projection.get_clip_from_view() * eye.affine().inverse() * at.extend(1.0);
        clip.w > 0.0 && clip.x.abs() <= clip.w && clip.y.abs() <= clip.w
    }

    fn wood() -> (Vec<Vec3>, Plots) {
        let feet: Vec<Vec3> = (0..MAP).step_by(3).flat_map(|z| (0..MAP).step_by(3).map(move |x| Vec3::new(x as f32, 0.4 * (x as f32 * 0.2).sin(), z as f32))).collect();
        let mut plots = Plots::default();
        for (prop, foot) in feet.iter().enumerate() {
            plots.put(prop, *foot - Vec3::new(0.5, 0.0, 0.5), *foot + Vec3::new(0.5, TALL, 0.5));
        }
        (feet, plots)
    }

    fn shown_after(plots: &mut Plots, shown: &mut [bool], sight: &Sight) {
        plots.look(sight, |props, on| props.iter().for_each(|&prop| shown[prop] = on));
    }

    #[test]
    fn every_prop_on_the_screen_or_with_its_shadow_on_the_screen_is_shown_and_most_of_the_map_is_not() {
        let (feet, mut plots) = wood();
        let mut shown = vec![false; feet.len()];
        for (sun, centre) in [(None, Vec3::new(160.0, 0.0, 160.0)), (Some(Vec3::new(0.9, -0.4, 0.2)), Vec3::new(60.0, 0.0, 200.0)), (Some(Vec3::new(-0.3, -0.35, 0.9)), Vec3::new(300.0, 0.0, 12.0))] {
            let view = view(centre);
            shown_after(&mut plots, &mut shown, &Sight::new(&view.0.compute_frustum(&view.1), sun));
            for (foot, shown) in feet.iter().zip(&shown) {
                let top = *foot + Vec3::Y * TALL;
                let shade = sun.map(|sun| top + sun * ((top.y + 0.4) / -sun.y));
                if on_screen(&view, *foot) || on_screen(&view, top) || shade.is_some_and(|shade| on_screen(&view, shade)) {
                    assert!(*shown, "the prop at {foot} is hidden with the sun {sun:?}");
                }
            }
            let count = shown.iter().filter(|shown| **shown).count();
            assert!(count > 0 && count * 5 < shown.len(), "{count} of {} props are drawn", shown.len());
        }
    }

    #[test]
    fn a_shadow_is_what_keeps_a_prop_outside_the_screen_shown() {
        let view = view(Vec3::ZERO);
        let frustum = view.0.compute_frustum(&view.1);
        let edge = (0..200).map(|step| step as f32 * 0.5).find(|x| !Sight::new(&frustum, None).meets(Vec3::new(*x, 0.0, 0.0), Vec3::new(x + 1.0, TALL, 1.0), 0.0)).expect("the screen ends");
        let (low, high) = (Vec3::new(edge, 0.0, 0.0), Vec3::new(edge + 1.0, TALL, 1.0));
        assert!(Sight::new(&frustum, Some(Vec3::new(-0.9, -0.4, 0.0))).meets(low, high, 0.0), "its shadow falls into the view");
        assert!(!Sight::new(&frustum, Some(Vec3::new(0.9, -0.4, 0.0))).meets(low, high, 0.0), "its shadow falls away from the view");
        assert!(Sight::new(&frustum, Some(Vec3::NEG_X)).meets(low, high, 0.0), "a level sun throws the longest shadow");
    }

    #[test]
    fn a_plot_turns_once_and_a_prop_put_into_it_later_learns_its_state() {
        let mut plots = Plots::default();
        let first = plots.put(0, Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 1.0, 2.0));
        let view = view(Vec3::ONE);
        let sight = Sight::new(&view.0.compute_frustum(&view.1), None);
        let mut turns = Vec::new();
        plots.look(&sight, |props, on| turns.push((props.to_vec(), on)));
        plots.look(&sight, |props, on| turns.push((props.to_vec(), on)));
        assert_eq!(turns, [(vec![0], true)]);
        assert_eq!(plots.put(1, Vec3::new(3.0, 0.0, 3.0), Vec3::new(4.0, 1.0, 4.0)), first);
        assert!(plots.is_shown(first));
        let away = super::tests::view(Vec3::new(300.0, 0.0, 300.0));
        let mut gone = Vec::new();
        plots.look(&Sight::new(&away.0.compute_frustum(&away.1), None), |props, on| gone.push((props.to_vec(), on)));
        assert_eq!(gone, [(vec![0, 1], false)]);
    }

    #[test]
    fn a_turned_and_scaled_box_holds_its_corners() {
        let place = Transform { translation: Vec3::new(5.0, 1.0, -2.0), rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), scale: Vec3::splat(2.0) };
        let (low, high) = boxed(&place, Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 2.0, 3.0));
        assert!(low.distance(Vec3::new(5.0, 1.0, -4.0)) < 1e-4 && high.distance(Vec3::new(11.0, 5.0, -2.0)) < 1e-4, "{low} {high}");
    }
}
