use super::fall::PieceQ;
use super::fixed::{div_round, to_spot};
use super::lay::area;
use super::pack::{put_int, put_ints, take_int, take_ints};
use super::{Clip, extent, woody};
use crate::place::{Ground, Shape, Triangle};
use std::collections::BTreeMap;

const HALF_TURN: i32 = 1 << 15;
const TURN_PER_SLOPE: i64 = 10_430;
const TURN_MAX: i64 = 1_500;
const PASSES: usize = 2;
const ROUNDS: usize = 16;
const STEP_MM: [i32; 2] = [32, 400];
const SIDE_MM: i32 = 64;
const STEPS_ALONG: i32 = 48;
const FALL_MM_PER_STEP2: [i64; 2] = [9_810, 8_192];
const WHOLE: i64 = 1 << 14;
const BOUNCE_STEPS: i64 = 44;
const BOUNCE_HEIGHT: i64 = 5;
const STEPS_MAX: i32 = 4_096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settle {
    pub from_q16: i32,
    pub to_q16: i32,
    pub from: [i32; 3],
    pub to: [i32; 3],
    pub steps: i32,
}

struct Body {
    low: Vec<[i32; 3]>,
    centre: [i32; 3],
}

fn met(a: ([i32; 3], i64), b: ([i32; 3], i64)) -> [i32; 3] {
    let ((p, dp), (q, dq)) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let (part, whole) = if dp >= dq { (dp, dp - dq) } else { (-dp, dq - dp) };
    [0, 1, 2].map(|k| p[k] + div_round((i64::from(q[k]) - i64::from(p[k])) * part, whole) as i32)
}

fn kept(corners: &[[i32; 3]], clip: &Clip) -> Vec<[i32; 3]> {
    let side = |p: [i32; 3]| {
        let reach: i64 = (0..3).map(|k| i64::from(clip.normal[k]) * i64::from(p[k])).sum();
        i64::from(clip.side) * (reach - 1024 * i64::from(clip.offset))
    };
    let mut out = Vec::with_capacity(corners.len() + 1);
    for (at, &a) in corners.iter().enumerate() {
        let b = corners[(at + 1) % corners.len()];
        let (da, db) = (side(a), side(b));
        if da >= 0 {
            out.push(a);
        }
        if (da >= 0) != (db >= 0) {
            out.push(met((a, da), (b, db)));
        }
    }
    out
}

fn outline(t: &Triangle, clips: &[Clip]) -> Vec<[i32; 3]> {
    let mut ring = clips.iter().fold(t.corners.to_vec(), |ring, clip| kept(&ring, clip));
    if ring.len() < 3 {
        return Vec::new();
    }
    let first = (0..ring.len()).min_by_key(|&n| ring[n]).unwrap_or(0);
    ring.rotate_left(first);
    if ring[1] > ring[ring.len() - 1] {
        ring[1..].reverse();
    }
    ring
}

fn ahead(pose: &PieceQ, p: [i32; 3]) -> i32 {
    let [x, z] = [0, 2].map(|k| i64::from(p[k] - pose.pivot[k] - pose.shift[k]));
    div_round(x * i64::from(pose.towards[0]) + z * i64::from(pose.towards[1]), 1 << 14) as i32
}

fn aside(pose: &PieceQ, p: [i32; 3]) -> i32 {
    let [x, z] = [0, 2].map(|k| i64::from(p[k] - pose.pivot[k] - pose.shift[k]));
    div_round(z * i64::from(pose.towards[0]) - x * i64::from(pose.towards[1]), 1 << 14) as i32
}

impl Body {
    fn of(shape: &Shape, clips: &[Clip], pose: &PieceQ) -> Option<Body> {
        let (lo, hi) = extent(woody(&shape.triangles))?;
        let longest = (0..3).map(|k| hi[k] - lo[k]).max().unwrap_or(0);
        let step = (longest / STEPS_ALONG).clamp(STEP_MM[0], STEP_MM[1]);
        let mut low: BTreeMap<(i32, i32), (i32, [i32; 3])> = BTreeMap::new();
        let (mut whole, mut sum) = (0_i128, [0_i128; 3]);
        for t in woody(&shape.triangles) {
            let ring = outline(t, clips);
            for n in 2..ring.len() {
                let fan = [ring[0], ring[n - 1], ring[n]];
                let weight = area(fan);
                whole += weight;
                for (k, total) in sum.iter_mut().enumerate() {
                    *total += weight * fan.iter().map(|p| i128::from(p[k])).sum::<i128>();
                }
            }
            for (n, &p) in ring.iter().enumerate() {
                let q = ring[(n + 1) % ring.len()];
                let (a, b) = (p.min(q), p.max(q));
                let count = (0..3).map(|k| (b[k] - a[k]).abs()).max().unwrap_or(0) / step + 1;
                for part in 0..=count {
                    let at = [0, 1, 2].map(|k| a[k] + div_round(i64::from(b[k] - a[k]) * i64::from(part), i64::from(count)) as i32);
                    let there = pose.apply(at);
                    let bin = (ahead(pose, there).div_euclid(step), aside(pose, there).div_euclid(step.min(SIDE_MM)));
                    let found = (there[1], at);
                    low.entry(bin).and_modify(|least| *least = found.min(*least)).or_insert(found);
                }
            }
        }
        if whole == 0 {
            return None;
        }
        let centre = sum.map(|s| s.div_euclid(3 * whole) as i32);
        Some(Body { low: low.into_values().map(|(_, at)| at).collect(), centre })
    }
}

fn bearing(mut clear: Vec<[i64; 2]>, centre: i64) -> [i64; 2] {
    clear.sort_unstable();
    clear.dedup_by_key(|p| p[0]);
    let mut hull: Vec<[i64; 2]> = Vec::new();
    for p in clear {
        while let [.., a, b] = hull[..] {
            if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0 {
                break;
            }
            hull.pop();
        }
        hull.push(p);
    }
    let (Some(first), Some(last)) = (hull.first(), hull.last()) else { return [0; 2] };
    let centre = centre.clamp(first[0], last[0]);
    let edge = hull.windows(2).find(|edge| edge[0][0] <= centre && centre <= edge[1][0]);
    let Some(&[a, b]) = edge else { return [0, first[1]] };
    let (rise, run) = (b[1] - a[1], b[0] - a[0]);
    [div_round(rise * TURN_PER_SLOPE, run), a[1] - div_round(rise * a[0], run)]
}

impl Settle {
    pub fn still(pose: &PieceQ) -> Settle {
        Settle { from_q16: pose.angle_q16, to_q16: pose.angle_q16, from: pose.shift, to: pose.shift, steps: 0 }
    }

    pub fn onto(
        &self,
        pivot: [i32; 3],
        towards: [i32; 2],
        shape: &Shape,
        ground: &dyn Ground,
        clips: &[Clip],
        slide: [i32; 2],
    ) -> ([i32; 2], Settle) {
        let start = PieceQ { pivot, towards, angle_q16: self.from_q16, shift: self.from, moving: false };
        let mut pose = PieceQ { shift: [self.from[0] + slide[0], self.from[1], self.from[2] + slide[1]], ..start };
        let height = |pose: &PieceQ, at: [i32; 3]| {
            let p = pose.apply(at);
            let level = ground.height_mm(to_spot(shape, [p[0], 0, p[2]]).place) - shape.root.height_mm;
            (ahead(pose, p), p[1] - level)
        };
        let mut bedded: Vec<([i32; 3], i32)> = Vec::new();
        for _ in 0..PASSES {
            let Some(body) = Body::of(shape, clips, &pose) else { return (towards, Settle::still(&start)) };
            bedded = body.low.iter().map(|&at| (at, height(&start, at).1.min(0))).collect();
            for _ in 0..ROUNDS {
                let clear = bedded.iter().map(|&(at, bed)| {
                    let (reach, above) = height(&pose, at);
                    [i64::from(reach), i64::from(above - bed)]
                });
                let [turn, drop] = bearing(clear.collect(), i64::from(ahead(&pose, pose.apply(body.centre))));
                if turn == 0 && drop == 0 {
                    break;
                }
                pose.angle_q16 = (pose.angle_q16 + turn.clamp(-TURN_MAX, TURN_MAX) as i32).clamp(-HALF_TURN, HALF_TURN);
                pose.shift[1] -= drop as i32;
            }
        }
        if start.angle_q16 == 0 && pose.angle_q16 < 0 {
            pose = PieceQ { towards: pose.towards.map(|d| -d), angle_q16: -pose.angle_q16, ..pose };
        }
        let least = bedded.iter().map(|&(at, bed)| height(&pose, at).1 - bed).min().unwrap_or(0);
        pose.shift[1] -= least;
        let sunk = bedded.iter().map(|&(at, _)| (start.apply(at)[1] - pose.apply(at)[1]).abs()).max().unwrap_or(0);
        if sunk <= 1 && slide == [0; 2] {
            return (towards, Settle::still(&start));
        }
        let far = i64::from(sunk.max(slide[0].abs()).max(slide[1].abs()));
        let steps = (far * FALL_MM_PER_STEP2[1] / FALL_MM_PER_STEP2[0]).isqrt() as i32 + 1;
        (pose.towards, Settle { to_q16: pose.angle_q16, to: pose.shift, steps: steps.min(STEPS_MAX), ..*self })
    }

    pub fn pose(&self, pivot: [i32; 3], towards: [i32; 2], steps: u64) -> PieceQ {
        let fall = i64::from(self.steps);
        let after = steps as i64 - fall;
        let back = fall * BOUNCE_STEPS / 100;
        let share = if after >= back {
            WHOLE
        } else if after < 0 {
            (after + fall) * (after + fall) * WHOLE / (fall * fall)
        } else {
            WHOLE - 4 * after * (back - after) * WHOLE / (back * back) * BOUNCE_HEIGHT / 100
        };
        let part = |from: i32, to: i32| from + div_round((i64::from(to) - i64::from(from)) * share, WHOLE) as i32;
        PieceQ {
            pivot,
            towards,
            angle_q16: part(self.from_q16, self.to_q16),
            shift: [0, 1, 2].map(|k| part(self.from[k], self.to[k])),
            moving: after < back,
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        put_ints(out, &[self.from_q16, self.to_q16]);
        put_ints(out, &self.from);
        put_ints(out, &self.to);
        put_int(out, self.steps);
    }

    pub fn decode(input: &mut &[u8]) -> Option<Settle> {
        const FAR: i32 = 1 << 24;
        Some(Settle {
            from_q16: take_int(input, -HALF_TURN..=HALF_TURN)?,
            to_q16: take_int(input, -HALF_TURN..=HALF_TURN)?,
            from: take_ints(input, -FAR..=FAR)?,
            to: take_ints(input, -FAR..=FAR)?,
            steps: take_int(input, 0..=STEPS_MAX)?,
        })
    }
}
