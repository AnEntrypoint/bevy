use super::fixed::{QUARTER, TURN, cosine, div_round, sine, to_spot, unit_of};
use super::settle::Settle;
use super::Clip;
use super::pack::{put_int, put_ints, put_uint, take_byte, take_int, take_ints, take_uint};
use crate::place::{Ground, Shape, Spot};

pub const STEPS_PER_TICK: u64 = 4;
const STEPS_MAX: u64 = 4096;
const GRAVITY_Q32: i64 = 2_455_728_279;
const START_ANGLE_Q32: i64 = 20_506_958;
const START_SPEED_Q32: i64 = 1_495_299;
const LEAST_LEAN_Q32: i64 = 34_178_264;
const TIP_LEAN_Q32: i64 = 136_713_055;
const REST_SPEED_Q32: i64 = 2_670_177;
const HINGE_BOUNCE: i64 = 22;
const TIP_BOUNCE: i64 = 12;
const WHOLE_Q12: i64 = 4096;
const DROP_PER_STEP_Q12: u64 = 154;
const PUSH_PER_STEP_Q12: u64 = 141;
const NUDGE_TICKS: i64 = 8;
const SETTLED: u8 = 2;

const SCAN_Q16: i32 = 209;
const SCAN_FREE_Q16: i32 = 313;
const FALL_FROM_Q16: i32 = 417;
const LIE_FROM_Q16: i32 = 5215;
const OVER_MAX_Q16: i32 = 26_076;
const TIP_WIDE_Q16: i32 = 5737;
const TIP_NARROW_Q16: i32 = 2295;
const TIP_LEAST_Q16: i32 = 1043;
const TIP_WIDE_PUSH_MM: i32 = 160;
const TIP_NARROW_PUSH_MM: i32 = 70;
const TIP_SLACK_MM: i32 = 120;
const WOOD_SINK_MM: i32 = 40;
const LEAF_SINK_MM: i32 = 2600;
const LANE_STEP_MM: i32 = 400;
const LANE_BEHIND: i32 = 5;
const LANE_AHEAD_MAX: i32 = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fall {
    pub tips: bool,
    pub pivot: [i32; 3],
    pub towards: [i32; 2],
    pub length_mm: i32,
    pub radius_mm: i32,
    pub limit_q16: i32,
    pub rest_q16: i32,
    pub drop_mm: i32,
    pub slide_mm: i32,
    pub shift: [i32; 2],
    pub nudge: [i32; 2],
    pub nudge_tick: u64,
    pub settle: Option<Settle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceQ {
    pub pivot: [i32; 3],
    pub towards: [i32; 2],
    pub angle_q16: i32,
    pub shift: [i32; 3],
    pub moving: bool,
}

struct Swing {
    angle: i64,
    eased: i64,
    settled: bool,
}

struct Lane {
    heights: Vec<i32>,
}

struct Outline {
    points: Vec<[i32; 3]>,
}

pub(super) fn level_unit(towards: [i32; 2]) -> [i32; 2] {
    let u = unit_of([i64::from(towards[0]), 0, i64::from(towards[1])], 1 << 14);
    if u == [0; 3] { [1 << 14, 0] } else { [u[0], u[2]] }
}

fn scaled(a: i32, b: i32, bits: u32) -> i32 {
    div_round(i64::from(a) * i64::from(b), 1 << bits) as i32
}

impl PieceQ {
    pub const STILL: PieceQ = PieceQ { pivot: [0; 3], towards: [1 << 14, 0], angle_q16: 0, shift: [0; 3], moving: false };

    fn swing_by(&self, v: [i32; 3], angle: i32) -> [i32; 3] {
        if angle == 0 {
            return v;
        }
        let [dx, dz] = self.towards;
        let ahead = div_round(i64::from(v[0]) * i64::from(dx) + i64::from(v[2]) * i64::from(dz), 1 << 14);
        let (c, s) = (i64::from(cosine(angle)), i64::from(sine(angle)));
        let reach = div_round(ahead * c + i64::from(v[1]) * s, 1 << 16) - ahead;
        let rise = div_round(i64::from(v[1]) * c - ahead * s, 1 << 16);
        [
            v[0] + div_round(reach * i64::from(dx), 1 << 14) as i32,
            rise as i32,
            v[2] + div_round(reach * i64::from(dz), 1 << 14) as i32,
        ]
    }

    pub fn swung(&self, direction: [i32; 3]) -> [i32; 3] {
        self.swing_by(direction, self.angle_q16)
    }

    pub fn unswung(&self, direction: [i32; 3]) -> [i32; 3] {
        self.swing_by(direction, -self.angle_q16)
    }

    pub fn apply(&self, point: [i32; 3]) -> [i32; 3] {
        let v = self.swung([0, 1, 2].map(|k| point[k] - self.pivot[k]));
        [0, 1, 2].map(|k| self.pivot[k] + v[k] + self.shift[k])
    }

    pub fn unapply(&self, point: [i32; 3]) -> [i32; 3] {
        let v = self.unswung([0, 1, 2].map(|k| point[k] - self.pivot[k] - self.shift[k]));
        [0, 1, 2].map(|k| self.pivot[k] + v[k])
    }

    pub fn spot(&self, shape: &Shape, point: [i32; 3]) -> Spot {
        to_spot(shape, self.apply(point))
    }
}

impl Fall {
    pub fn hinge(pivot: [i32; 3], towards: [i32; 2], radius_mm: i32, top_mm: i32) -> Fall {
        let length_mm = (top_mm - pivot[1]).max(600);
        let below = (i64::from(pivot[1].max(0)) * i64::from(TURN) * 1000 / (i64::from(length_mm) * 6283)) as i32;
        Fall {
            tips: false,
            pivot,
            towards: level_unit(towards),
            length_mm,
            radius_mm,
            limit_q16: (QUARTER + below).min(OVER_MAX_Q16),
            rest_q16: QUARTER,
            drop_mm: (pivot[1] - radius_mm * 23 / 20).max(0),
            slide_mm: radius_mm * 13 / 5,
            shift: [0; 2],
            nudge: [0; 2],
            nudge_tick: 0,
            settle: None,
        }
    }

    pub fn tip(pivot: [i32; 3], towards: [i32; 2], radius_mm: i32, wide: bool) -> Fall {
        let limit = if wide { TIP_WIDE_Q16 } else { TIP_NARROW_Q16 };
        Fall {
            tips: true,
            pivot,
            towards: level_unit(towards),
            length_mm: radius_mm.max(1),
            radius_mm,
            limit_q16: limit,
            rest_q16: limit,
            drop_mm: 0,
            slide_mm: if wide { TIP_WIDE_PUSH_MM } else { TIP_NARROW_PUSH_MM },
            shift: [0; 2],
            nudge: [0; 2],
            nudge_tick: 0,
            settle: None,
        }
    }

    pub fn settled(from: &PieceQ) -> Fall {
        Fall {
            tips: false,
            pivot: from.pivot,
            towards: from.towards,
            length_mm: 1,
            radius_mm: 0,
            limit_q16: 0,
            rest_q16: 0,
            drop_mm: 0,
            slide_mm: 0,
            shift: [0; 2],
            nudge: [0; 2],
            nudge_tick: 0,
            settle: Some(Settle::still(from)),
        }
    }

    pub fn rest_on(&mut self, shape: &Shape, ground: &dyn Ground, clips: &[Clip], slide: [i32; 2]) {
        if let Some(settle) = self.settle {
            let (towards, settle) = settle.onto(self.pivot, self.towards, shape, ground, clips, slide);
            (self.towards, self.settle) = (towards, Some(settle));
        }
    }

    pub fn part(&mut self, normal: [i32; 3], gap_mm: i32, tick: u64) {
        let resting = PieceQ { towards: self.towards, angle_q16: self.rest_q16, ..PieceQ::STILL };
        let away = resting.swung(normal);
        self.shift = [self.shift[0] + self.nudge[0], self.shift[1] + self.nudge[1]];
        self.nudge = [scaled(away[0], gap_mm, 10), scaled(away[2], gap_mm, 10)];
        self.nudge_tick = tick;
    }

    fn swing(&self, steps: u64) -> Swing {
        if self.tips { self.tipping(steps) } else { self.toppling(steps) }
    }

    fn toppling(&self, steps: u64) -> Swing {
        let limit = i64::from(self.limit_q16) << 16;
        let rest = i64::from(self.rest_q16) << 16;
        let pull = GRAVITY_Q32 / i64::from(self.length_mm);
        let (mut angle, mut speed) = (START_ANGLE_Q32.min(limit), START_SPEED_Q32);
        for step in 1..=steps.min(STEPS_MAX) {
            speed += (pull * i64::from(sine((angle.max(LEAST_LEAN_Q32) >> 16) as i32))) >> 16;
            angle += speed;
            if angle < limit {
                continue;
            }
            angle = limit;
            speed = -speed * HINGE_BOUNCE / 100;
            if speed.abs() < REST_SPEED_Q32 {
                let passed = ((steps - step).min(STEPS_MAX) * DROP_PER_STEP_Q12) as i64;
                let t = passed.min(WHOLE_Q12);
                let eased = t * t / WHOLE_Q12;
                return Swing { angle: limit + (rest - limit) * eased / WHOLE_Q12, eased, settled: t == WHOLE_Q12 };
            }
        }
        if steps >= STEPS_MAX {
            return Swing { angle: rest, eased: WHOLE_Q12, settled: true };
        }
        Swing { angle, eased: 0, settled: false }
    }

    fn tipping(&self, steps: u64) -> Swing {
        let limit = i64::from(self.limit_q16) << 16;
        let (mut angle, mut speed) = (0_i64, 0_i64);
        for step in 1..=steps.min(STEPS_MAX) {
            speed += (5 * (TIP_LEAN_Q32 + angle)) >> 12;
            angle += speed;
            if angle < limit {
                continue;
            }
            angle = limit;
            speed = -speed * TIP_BOUNCE / 100;
            if speed.abs() < REST_SPEED_Q32 && step * PUSH_PER_STEP_Q12 >= WHOLE_Q12 as u64 {
                return Swing { angle: limit, eased: WHOLE_Q12, settled: true };
            }
        }
        if steps >= STEPS_MAX {
            return Swing { angle: limit, eased: WHOLE_Q12, settled: true };
        }
        Swing { angle, eased: ((steps * PUSH_PER_STEP_Q12) as i64).min(WHOLE_Q12), settled: false }
    }

    pub fn pose(&self, fell_tick: u64, tick: u64) -> PieceQ {
        let steps = tick.saturating_sub(fell_tick).min(STEPS_MAX) * STEPS_PER_TICK;
        if let Some(settle) = &self.settle {
            return settle.pose(self.pivot, self.towards, steps);
        }
        let swing = self.swing(steps);
        let parted = tick.saturating_sub(self.nudge_tick).min(NUDGE_TICKS as u64) as i64;
        let shift = [0, 1].map(|k| {
            let slide = i64::from(self.towards[k]) * i64::from(self.slide_mm) * swing.eased / (WHOLE_Q12 << 14);
            let nudge = i64::from(self.nudge[k]) * parted * parted / (NUDGE_TICKS * NUDGE_TICKS);
            self.shift[k] + (slide + nudge) as i32
        });
        PieceQ {
            pivot: self.pivot,
            towards: self.towards,
            angle_q16: (swing.angle >> 16) as i32,
            shift: [shift[0], (-i64::from(self.drop_mm) * swing.eased / WHOLE_Q12) as i32, shift[1]],
            moving: !swing.settled || (self.nudge != [0; 2] && parted < NUDGE_TICKS),
        }
    }

    pub fn fit(&mut self, shape: &Shape, ground: Option<&dyn Ground>, keeps: impl Fn([i32; 3]) -> bool) {
        let outline = Outline::of(self, shape, keeps);
        let Some(top) = outline.points.iter().map(|p| p[1]).max() else { return };
        if self.tips {
            let points = outline.above(250);
            let lane = Lane::of(self, shape, ground, self.radius_mm * 2);
            let most = if self.slide_mm == TIP_WIDE_PUSH_MM { TIP_WIDE_Q16 } else { TIP_NARROW_Q16 };
            let limit = self.contact(&points, &lane, [0, 0], [0, most], TIP_SLACK_MM);
            self.limit_q16 = limit.max(TIP_LEAST_Q16);
            self.rest_q16 = self.limit_q16;
            return;
        }
        self.length_mm = top.max(600);
        let points = outline.above((self.length_mm / 3).min(1200));
        let lane = Lane::of(self, shape, ground, self.length_mm + self.slide_mm);
        self.limit_q16 = self.contact(&points, &lane, [0, 0], [FALL_FROM_Q16, OVER_MAX_Q16], 0);
        self.drop_mm = (self.pivot[1] - self.radius_mm * 23 / 20 - lane.at(self.slide_mm)).max(0);
        self.rest_q16 = self.contact(&points, &lane, [self.slide_mm, -self.drop_mm], [LIE_FROM_Q16, OVER_MAX_Q16], 0);
    }

    fn contact(&self, points: &[[i32; 3]], lane: &Lane, shift: [i32; 2], [from, limit]: [i32; 2], slack: i32) -> i32 {
        let touches = |angle: i32| {
            let (c, s) = (i64::from(cosine(angle)), i64::from(sine(angle)));
            points.iter().any(|&[ahead, up, sink]| {
                let (ahead, up) = (i64::from(ahead), i64::from(up));
                let along = div_round(ahead * c + up * s, 1 << 16) as i32 + shift[0];
                let height = div_round(up * c - ahead * s, 1 << 16) as i32 + self.pivot[1] + shift[1];
                height - lane.at(along) < -sink - slack
            })
        };
        let mut free = from + SCAN_FREE_Q16;
        while free < limit {
            let next = (free + SCAN_Q16).min(limit);
            if touches(next) {
                let (mut clear, mut hit) = (free, next);
                while hit - clear > 1 {
                    let middle = (clear + hit) / 2;
                    if touches(middle) { hit = middle } else { clear = middle }
                }
                return clear;
            }
            free = next;
        }
        limit
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        if let Some(settle) = &self.settle {
            out.push(SETTLED);
            put_ints(out, &self.pivot);
            put_ints(out, &self.towards);
            settle.encode(out);
            return;
        }
        out.push(u8::from(self.tips));
        put_ints(out, &self.pivot);
        put_ints(out, &self.towards);
        put_ints(out, &[self.length_mm, self.radius_mm, self.limit_q16, self.rest_q16, self.drop_mm, self.slide_mm]);
        put_ints(out, &self.shift);
        put_ints(out, &self.nudge);
        put_uint(out, self.nudge_tick);
    }

    pub fn decode(input: &mut &[u8]) -> Option<Fall> {
        const FAR: i32 = 1 << 24;
        let tips = match take_byte(input)? {
            0 => false,
            1 => true,
            SETTLED => {
                let pivot = take_ints(input, -FAR..=FAR)?;
                let towards = take_ints(input, -(1 << 14)..=1 << 14)?;
                let from = PieceQ { pivot, towards, ..PieceQ::STILL };
                return Some(Fall { settle: Some(Settle::decode(input)?), ..Fall::settled(&from) });
            }
            _ => return None,
        };
        Some(Fall {
            tips,
            pivot: take_ints(input, -FAR..=FAR)?,
            towards: take_ints(input, -(1 << 14)..=1 << 14)?,
            length_mm: take_int(input, 1..=FAR)?,
            radius_mm: take_int(input, 0..=FAR)?,
            limit_q16: take_int(input, 0..=TURN / 2)?,
            rest_q16: take_int(input, 0..=TURN / 2)?,
            drop_mm: take_int(input, 0..=FAR)?,
            slide_mm: take_int(input, 0..=FAR)?,
            shift: take_ints(input, -FAR..=FAR)?,
            nudge: take_ints(input, -FAR..=FAR)?,
            nudge_tick: take_uint(input)?,
            settle: None,
        })
    }
}

impl Outline {
    fn of(fall: &Fall, shape: &Shape, keeps: impl Fn([i32; 3]) -> bool) -> Outline {
        let mut points: Vec<[i32; 3]> = shape
            .triangles
            .iter()
            .flat_map(|t| t.corners.map(|p| (p, t.leaf)))
            .filter(|&(p, _)| keeps(p))
            .map(|(p, leaf)| {
                let (x, z) = (i64::from(p[0] - fall.pivot[0]), i64::from(p[2] - fall.pivot[2]));
                let ahead = div_round(x * i64::from(fall.towards[0]) + z * i64::from(fall.towards[1]), 1 << 14) as i32;
                [ahead, p[1] - fall.pivot[1], if leaf { LEAF_SINK_MM } else { WOOD_SINK_MM }]
            })
            .collect();
        let bin = |p: &[i32; 3]| (p[2], p[0] >> 6, p[1] >> 6);
        points.sort_unstable_by_key(|p| (bin(p), *p));
        points.dedup_by_key(|p| bin(p));
        Outline { points }
    }

    fn above(&self, least: i32) -> Vec<[i32; 3]> {
        self.points.iter().copied().filter(|p| p[1] > least).collect()
    }
}

impl Lane {
    fn of(fall: &Fall, shape: &Shape, ground: Option<&dyn Ground>, reach_mm: i32) -> Lane {
        let Some(ground) = ground else { return Lane { heights: Vec::new() } };
        let ahead = (reach_mm / LANE_STEP_MM + 3).min(LANE_AHEAD_MAX);
        let heights = (-LANE_BEHIND..=ahead)
            .map(|n| {
                let [x, z] = [0, 1].map(|k| scaled(fall.towards[k], n * LANE_STEP_MM, 14));
                let spot = to_spot(shape, [fall.pivot[0] + x, 0, fall.pivot[2] + z]);
                ground.height_mm(spot.place) - shape.root.height_mm
            })
            .collect();
        Lane { heights }
    }

    fn at(&self, ahead: i32) -> i32 {
        if self.heights.is_empty() {
            return 0;
        }
        let from = (ahead + LANE_BEHIND * LANE_STEP_MM).clamp(0, (self.heights.len() as i32 - 1) * LANE_STEP_MM);
        let n = (from / LANE_STEP_MM) as usize;
        let (low, high) = (self.heights[n], self.heights[(n + 1).min(self.heights.len() - 1)]);
        low + (high - low) * (from % LANE_STEP_MM) / LANE_STEP_MM
    }
}

pub fn put_fall(out: &mut Vec<u8>, fall: &Option<Fall>) {
    put_int(out, i32::from(fall.is_some()));
    if let Some(fall) = fall {
        fall.encode(out);
    }
}

pub fn take_fall(input: &mut &[u8]) -> Option<Option<Fall>> {
    match take_int(input, 0..=1)? {
        0 => Some(None),
        _ => Fall::decode(input).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poses(fall: &Fall) -> Vec<PieceQ> {
        (100..100 + 16 * 20).map(|tick| fall.pose(100, tick)).collect()
    }

    #[test]
    fn a_trunk_starts_slowly_speeds_up_bounces_and_lies_still() {
        let fall = Fall::hinge([0, 1000, -120], [0, -1024], 150, 7000);
        let angles: Vec<i32> = poses(&fall).iter().map(|p| p.angle_q16).collect();
        let landed = angles.iter().position(|&a| a >= fall.limit_q16 - 400).unwrap();
        assert!((16..16 * 8).contains(&landed), "landed after {landed} ticks");
        assert!(angles[..landed].windows(2).all(|w| w[1] > w[0]));
        assert!(angles[landed] - angles[landed - 1] > 4 * (angles[4] - angles[3]));
        assert!(angles[landed..landed + 24].windows(2).any(|w| w[1] < w[0]), "no bounce");
        let last = poses(&fall).pop().unwrap();
        assert!(!last.moving);
        let top = last.apply([0, 7000, 0]);
        assert!(top[2] < -5000 && (-50..600).contains(&top[1]), "{top:?}");
    }

    #[test]
    fn a_pose_undoes_itself_and_starts_near_the_upright() {
        let fall = Fall::hinge([40, 900, 60], [700, 700], 200, 9000);
        for pose in poses(&fall).iter().step_by(9) {
            let there = pose.apply([-300, 6500, 220]);
            let back = pose.unapply(there);
            assert!((0..3).all(|k| (back[k] - [-300, 6500, 220][k]).abs() <= 3), "{back:?}");
        }
        let first = fall.pose(100, 100).apply([0, 9000, 0]);
        assert!(first[0].abs() < 300 && first[2].abs() < 300, "{first:?}");
    }

    #[test]
    fn a_fall_round_trips() {
        let mut fall = Fall::tip([5, 0, -9], [3, 4], 800, true);
        fall.part([1024, 0, 0], 50, 77);
        let mut bytes = Vec::new();
        fall.encode(&mut bytes);
        assert_eq!(Fall::decode(&mut bytes.as_slice()), Some(fall));
        assert_eq!(Fall::decode(&mut &bytes[..bytes.len() - 1]), None);
    }
}
