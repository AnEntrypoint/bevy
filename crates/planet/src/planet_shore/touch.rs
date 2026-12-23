use super::bed::{FaceSpot, ShoreSand};
use super::chart::{Anchor, HALF_M, Seat};
use bevy::math::Vec3;
use bevy::prelude::*;
use bytemuck::{Pod, Zeroable};
use jayzee_world::place::Place;
use std::collections::VecDeque;
use std::sync::Arc;

pub const TOUCHES_PER_FRAME: usize = 16;
pub const TOUCHES_WAITING: usize = 64;
pub const BED_WINDOW_CELLS: u32 = 512;
pub const BED_WINDOWS_PER_FRAME: usize = 2;
pub const BED_WINDOWS_WAITING: usize = 16;
const RADIUS_LEAST_M: f32 = 0.05;
const RADIUS_MOST_M: f32 = 3.0;
const SPEED_MOST_MPS: f32 = 4.0;
const RADIUS_CELLS: f32 = 1.5;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ShoreTouch {
    pub place: Place,
    pub radius_m: f32,
    pub push_mps: f32,
    pub velocity: Vec3,
    pub wet: f32,
    pub foam: f32,
}

impl ShoreTouch {
    pub fn splash(place: Place, radius_m: f32, fall_mps: f32) -> ShoreTouch {
        ShoreTouch { place, radius_m, push_mps: fall_mps.abs() * 0.5, velocity: Vec3::ZERO, wet: 1.0, foam: (fall_mps.abs() / 5.0).min(1.0) }
    }

    pub fn wade(place: Place, radius_m: f32, velocity: Vec3) -> ShoreTouch {
        ShoreTouch { place, radius_m, push_mps: velocity.length() * 0.15, velocity: velocity * 0.3, wet: 0.0, foam: 0.0 }
    }

    pub fn wet_mark(place: Place, radius_m: f32, wet: f32) -> ShoreTouch {
        ShoreTouch { place, radius_m, push_mps: 0.0, velocity: Vec3::ZERO, wet, foam: 0.0 }
    }

    fn is_sound(&self) -> bool {
        self.place.face < 6 && self.radius_m > 0.0 && self.velocity.is_finite() && [self.radius_m, self.push_mps, self.wet, self.foam].iter().all(|value| value.is_finite())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Touch {
    pub at: [f32; 2],
    pub radius: f32,
    pub push: f32,
    pub along: [f32; 2],
    pub wet: f32,
    pub foam: f32,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct ShoreBedWindow {
    pub face: u8,
    pub low: [i32; 2],
    pub size: [u32; 2],
    pub deltas_mm: Arc<Vec<i16>>,
}

impl ShoreBedWindow {
    pub fn is_sound(&self) -> bool {
        self.face < 6 && self.size.iter().all(|side| (1..=BED_WINDOW_CELLS).contains(side)) && self.deltas_mm.len() == (self.size[0] * self.size[1]) as usize
    }
}

#[derive(Resource, Default)]
pub struct ShoreInbox {
    pub(super) touches: VecDeque<ShoreTouch>,
    windows: VecDeque<ShoreBedWindow>,
}

impl ShoreInbox {
    pub fn touch(&mut self, touch: ShoreTouch) {
        if !touch.is_sound() {
            return;
        }
        if self.touches.len() == TOUCHES_WAITING {
            self.touches.pop_front();
        }
        self.touches.push_back(touch);
    }

    pub fn bed(&mut self, window: ShoreBedWindow, sand: &mut ShoreSand) {
        if !window.is_sound() {
            return;
        }
        self.windows.push_back(window);
        if self.windows.len() > BED_WINDOWS_WAITING {
            self.lay(1, sand);
        }
    }

    pub fn lay(&mut self, most: usize, sand: &mut ShoreSand) {
        for _ in 0..most {
            let Some(window) = self.windows.pop_front() else { return };
            sand.lay(&window);
        }
    }
}

pub fn chosen(waiting: &VecDeque<ShoreTouch>, seat: &Seat, frame: &Anchor, radius: f64) -> Vec<Touch> {
    let least = RADIUS_CELLS * seat.cell_m() as f32;
    let mut inside: Vec<Touch> = waiting
        .iter()
        .filter_map(|touch| {
            let at = seat.offset_m(FaceSpot::of_place(touch.place, radius).dir(), radius)?;
            if at.length() > HALF_M {
                return None;
            }
            let asked = touch.radius_m.clamp(RADIUS_LEAST_M, RADIUS_MOST_M);
            let spread = asked.max(least);
            let thinned = (asked / spread) * (asked / spread);
            let along = Vec2::new(touch.velocity.dot(frame.east.as_vec3()), touch.velocity.dot(frame.north.as_vec3())).clamp_length_max(SPEED_MOST_MPS) * thinned;
            Some(Touch {
                at: at.as_vec2().to_array(),
                radius: spread,
                push: touch.push_mps.clamp(-SPEED_MOST_MPS, SPEED_MOST_MPS) * thinned,
                along: along.to_array(),
                wet: touch.wet.clamp(0.0, 1.0),
                foam: touch.foam.clamp(0.0, 1.0) * thinned,
            })
        })
        .collect();
    inside.sort_by(|a, b| Vec2::from_array(a.at).length_squared().total_cmp(&Vec2::from_array(b.at).length_squared()));
    inside.truncate(TOUCHES_PER_FRAME);
    inside
}

pub fn take_messages(mut touches: MessageReader<ShoreTouch>, mut windows: MessageReader<ShoreBedWindow>, mut inbox: ResMut<ShoreInbox>, mut sand: ResMut<ShoreSand>) {
    for touch in touches.read() {
        inbox.touch(*touch);
    }
    for window in windows.read() {
        inbox.bed(window.clone(), &mut sand);
    }
    if !inbox.windows.is_empty() {
        inbox.lay(BED_WINDOWS_PER_FRAME, &mut sand);
    }
}
