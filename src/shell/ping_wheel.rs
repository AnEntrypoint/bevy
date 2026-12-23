use bevy::prelude::*;

use super::chat_view::{rgb, PLAIN_COLOUR};
use super::controls::{Aimed, Mods};
use super::panels::{Tree, ACTIVE_FILL, ARMED_EDGE, EDGE, PANEL_FILL};
use crate::games::moba::pings;

pub const WHEEL_KEYS: [KeyCode; 2] = [KeyCode::KeyG, KeyCode::KeyV];

const PLAIN: u8 = 0;
const DANGER: u8 = 1;
const ON_MY_WAY: u8 = 2;
const SEGMENTS: [(u8, &str); 8] = [
    (PLAIN, "Ping"),
    (DANGER, "Danger"),
    (ON_MY_WAY, "On my way"),
    (4, "Attack here"),
    (5, "Need help"),
    (6, "Retreat"),
    (7, "Watch here"),
    (8, "Missing"),
];
const RING_PX: f32 = 64.0;
const DEAD_PX: f32 = 14.0;
const LABEL_WIDTH: f32 = 78.0;
const LABEL_HEIGHT: f32 = 18.0;
const SEGMENT_TURN: f32 = std::f32::consts::TAU / SEGMENTS.len() as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opener {
    Press { at: Aimed, mods: Mods },
    Key(KeyCode),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub opener: Opener,
    centre: Vec2,
    lit: Option<u8>,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct PingWheel(pub Option<Wheel>);

impl Wheel {
    pub fn new(centre: Vec2, opener: Opener) -> Wheel {
        Wheel { opener, centre, lit: None }
    }

    pub fn kind_at(&self, cursor: Vec2) -> Option<u8> {
        let from = cursor - self.centre;
        if from.length() < DEAD_PX {
            return None;
        }
        let turn = from.x.atan2(-from.y).rem_euclid(std::f32::consts::TAU);
        Some(SEGMENTS[(turn / SEGMENT_TURN).round() as usize % SEGMENTS.len()].0)
    }

    pub fn lit_by(self, cursor: Vec2) -> Wheel {
        Wheel { lit: self.kind_at(cursor), ..self }
    }
}

pub fn kind_of(mods: Mods) -> u8 {
    if mods.ctrl {
        DANGER
    } else if mods.shift {
        ON_MY_WAY
    } else {
        PLAIN
    }
}

fn colour_of(kind: u8) -> Color {
    let hex = pings::KINDS[usize::from(kind)].colour.trim_start_matches('#');
    u32::from_str_radix(hex, 16).map_or(PLAIN_COLOUR, rgb)
}

pub fn wheel_tree(wheel: &Wheel) -> Tree {
    let labels = SEGMENTS
        .iter()
        .enumerate()
        .map(|(at, &(kind, name))| {
            let (across, up) = (at as f32 * SEGMENT_TURN).sin_cos();
            let lit = wheel.lit == Some(kind);
            Tree::row(0.0, vec![Tree::small(name, colour_of(kind))])
                .sized(LABEL_WIDTH, LABEL_HEIGHT)
                .placed(across * RING_PX - LABEL_WIDTH / 2.0, -up * RING_PX - LABEL_HEIGHT / 2.0)
                .node(|n| {
                    n.justify_content = JustifyContent::Center;
                    n.align_items = AlignItems::Center;
                })
                .fill(if lit { ACTIVE_FILL } else { PANEL_FILL })
                .edge(if lit { ARMED_EDGE } else { EDGE })
        })
        .collect();
    Tree::row(0.0, labels).sized(0.0, 0.0).placed(wheel.centre.x, wheel.centre.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_wheel_reaches_every_ping_kind_but_the_item_one_clockwise_from_the_top() {
        let wheel = Wheel::new(Vec2::new(300.0, 200.0), Opener::Key(KeyCode::KeyG));
        let picked = |x: f32, y: f32| wheel.kind_at(Vec2::new(300.0 + x, 200.0 + y)).map(|kind| pings::KINDS[usize::from(kind)].name);
        let around = [(0.0, -64.0), (45.0, -45.0), (64.0, 0.0), (45.0, 45.0), (0.0, 64.0), (-45.0, 45.0), (-64.0, 0.0), (-45.0, -45.0)];
        let names = around.map(|(x, y)| picked(x, y));
        assert_eq!(names, ["ping", "danger", "on_my_way", "attack", "help", "retreat", "vision", "missing"].map(Some));
        assert_eq!(picked(-2.0, -64.0), Some("ping"), "just left of the top is still the first segment");
        assert_eq!(picked(6.0, 6.0), None, "a short move picks nothing");
        let reached: BTreeSet<u8> = SEGMENTS.iter().map(|segment| segment.0).collect();
        assert_eq!(reached, (0..pings::KINDS.len() as u8).filter(|&kind| kind != pings::ITEM).collect::<BTreeSet<u8>>());
    }

    #[test]
    fn a_plain_ping_takes_its_kind_from_the_held_modifier() {
        let mods = Mods { alt: true, ..Mods::default() };
        assert_eq!([mods, Mods { ctrl: true, ..mods }, Mods { shift: true, ..mods }].map(kind_of), [PLAIN, DANGER, ON_MY_WAY]);
    }
}
