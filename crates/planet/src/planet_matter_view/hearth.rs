use super::debris::wrapped;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_veg::gpu::buffers::Packer;
use bevy::math::{DVec3, Vec2, Vec3};
use std::collections::BTreeMap;

pub const HEARTHS_MAX: usize = 4;
pub const EMITTERS_MAX: usize = 16;
pub const HEARTH_BYTES: usize = (5 + 2 * EMITTERS_MAX) * 16;
pub const VOLUME: [u32; 3] = [48, 96, 48];
pub const CELL_M: f32 = 0.1;
pub const BELOW_M: f32 = 1.0;
pub const LIGHTS_MAX: usize = 8;
pub const EMBERS_PER_HEARTH: u32 = 40;
pub const PLUMES_PER_HEARTH: u32 = 16;
const REACH_M: f64 = 1.9;
const RISE_M: f64 = 6.0;
const KEY_MM: i32 = 200;
const KINDLE_PER_S: f64 = 3.0;
const DIE_PER_S: f64 = 0.9;
const POWER_LEAST: f32 = 0.02;
const LEAN_PER_MPS: f64 = 0.13;
const LEAN_MOST: f64 = 0.8;
pub const SEEN_M: f64 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    pub key: [i32; 4],
    pub at: DVec3,
    pub up: DVec3,
    pub radius: f32,
    pub power: f32,
    pub leaf: f32,
}

impl Lit {
    pub fn key(face: u8, u: i32, v: i32, height_mm: i32) -> [i32; 4] {
        [i32::from(face), u.div_euclid(KEY_MM), v.div_euclid(KEY_MM), height_mm.div_euclid(KEY_MM)]
    }
}

#[derive(Clone, Copy, Debug)]
struct Glow {
    lit: Lit,
    power: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Anchor {
    at: DVec3,
    up: DVec3,
    side: DVec3,
}

impl Anchor {
    fn holds(&self, at: DVec3) -> bool {
        let from = at - self.at;
        let rise = from.dot(self.up);
        (-f64::from(BELOW_M) * 0.8..=RISE_M).contains(&rise) && (from - self.up * rise).length() <= REACH_M
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hearth {
    pub corner: DVec3,
    pub axes: [Vec3; 3],
    pub lean: Vec2,
    pub power: f32,
    pub seed: f32,
    pub emitters: Vec<[f32; 6]>,
    pub middle: DVec3,
}

#[derive(Default)]
pub struct Fires {
    glows: BTreeMap<[i32; 4], Glow>,
    anchors: Vec<Anchor>,
}

impl Fires {
    pub fn is_out(&self) -> bool {
        self.glows.is_empty()
    }

    pub fn feed(&mut self, seen: &[Lit], elapsed_s: Option<f64>) {
        let mut wanted: BTreeMap<[i32; 4], Lit> = BTreeMap::new();
        for lit in seen {
            let held = wanted.entry(lit.key).or_insert(*lit);
            if lit.power > held.power {
                *held = *lit;
            }
        }
        let share = |rate: f64| elapsed_s.map_or(1.0, |elapsed| 1.0 - (-elapsed.clamp(0.0, 1.0) * rate).exp()) as f32;
        let (kindle, die) = (share(KINDLE_PER_S), share(DIE_PER_S));
        for (key, glow) in &mut self.glows {
            match wanted.remove(key) {
                Some(lit) => {
                    glow.power += (lit.power - glow.power) * if lit.power > glow.power { kindle } else { die };
                    glow.lit = lit;
                }
                None => glow.power -= glow.power * die + if elapsed_s == Some(0.0) { 0.0 } else { 0.001 },
            }
        }
        self.glows.retain(|key, glow| glow.power > POWER_LEAST || seen.iter().any(|lit| lit.key == *key));
        self.glows.extend(wanted.into_iter().map(|(key, lit)| (key, Glow { lit, power: lit.power * kindle })));
        self.settle();
    }

    fn settle(&mut self) {
        let glows = &self.glows;
        self.anchors.retain(|anchor| glows.values().any(|glow| anchor.holds(glow.lit.at)));
        loop {
            let loose = glows.values().filter(|glow| !self.anchors.iter().any(|anchor| anchor.holds(glow.lit.at)));
            let Some(strongest) = loose.reduce(|best, glow| if glow.lit.power > best.lit.power { glow } else { best }) else { break };
            let up = strongest.lit.up;
            self.anchors.push(Anchor { at: strongest.lit.at, up, side: up.any_orthonormal_vector() });
        }
    }

    pub fn hearths(&self, eye: DVec3, wind: impl Fn(DVec3) -> DVec3, most: usize) -> Vec<Hearth> {
        let mut held: Vec<Vec<&Glow>> = vec![Vec::new(); self.anchors.len()];
        for glow in self.glows.values() {
            let nearest = self
                .anchors
                .iter()
                .enumerate()
                .filter(|(_, anchor)| anchor.holds(glow.lit.at))
                .min_by(|a, b| (a.1.at - glow.lit.at).length_squared().total_cmp(&(b.1.at - glow.lit.at).length_squared()));
            if let Some((at, _)) = nearest {
                held[at].push(glow);
            }
        }
        let mut hearths: Vec<(f64, Hearth)> = self
            .anchors
            .iter()
            .zip(held)
            .filter(|(anchor, glows)| !glows.is_empty() && (anchor.at - eye).length() < SEEN_M)
            .map(|(anchor, mut glows)| {
                glows.sort_by(|a, b| (b.power * b.lit.radius).total_cmp(&(a.power * a.lit.radius)));
                let whole: f32 = glows.iter().map(|glow| glow.power).sum();
                glows.truncate(EMITTERS_MAX);
                let shown: f32 = glows.iter().map(|glow| glow.power).sum::<f32>().max(0.001);
                let gain = (whole / shown).sqrt().min(1.3);
                let other = anchor.side.cross(anchor.up);
                let half = f64::from(VOLUME[0] as f32 * CELL_M) * 0.5;
                let corner = anchor.at - (anchor.side + other) * half - anchor.up * f64::from(BELOW_M);
                let blown = wind(anchor.at);
                let lean = DVec3::new(blown.dot(anchor.side), 0.0, blown.dot(other)) * LEAN_PER_MPS;
                let lean = lean.clamp_length_max(LEAN_MOST);
                let emitters = glows
                    .iter()
                    .map(|glow| {
                        let from = glow.lit.at - corner;
                        let rise = from.dot(anchor.up);
                        let above = rise - f64::from(BELOW_M);
                        [(from.dot(anchor.side) - lean.x * above) as f32, rise as f32, (from.dot(other) - lean.z * above) as f32, glow.lit.radius, glow.power * gain, glow.lit.leaf]
                    })
                    .collect();
                let weight: f64 = glows.iter().map(|glow| f64::from(glow.power)).sum::<f64>().max(1e-6);
                let middle = glows.iter().map(|glow| (glow.lit.at - anchor.at) * f64::from(glow.power)).sum::<DVec3>() / weight + anchor.at;
                let seed = (anchor.at.dot(DVec3::new(0.317, 0.731, 0.529))).rem_euclid(64.0).floor() as f32;
                let hearth = Hearth { corner, axes: [anchor.side.as_vec3(), anchor.up.as_vec3(), other.as_vec3()], lean: Vec2::new(lean.x as f32, lean.z as f32), power: whole, seed, emitters, middle };
                let away = (anchor.at - eye).length();
                (away / f64::from(whole.max(0.05)).sqrt(), hearth)
            })
            .collect();
        hearths.sort_by(|a, b| a.0.total_cmp(&b.0));
        hearths.truncate(most.min(HEARTHS_MAX));
        let mut hearths: Vec<Hearth> = hearths.into_iter().map(|(_, hearth)| hearth).collect();
        hearths.sort_by(|a, b| (b.middle - eye).length_squared().total_cmp(&(a.middle - eye).length_squared()));
        hearths
    }
}

impl Hearth {
    pub fn pack(&self, origin: &FloatingOrigin, out: &mut Vec<u8>) {
        let start = out.len();
        let [x, up, z] = self.axes;
        Packer(out)
            .f32s(&origin.to_local(self.corner).to_array())
            .f32s(&[CELL_M])
            .f32s(&x.to_array())
            .f32s(&[self.lean.x])
            .f32s(&up.to_array())
            .f32s(&[self.emitters.len() as f32])
            .f32s(&z.to_array())
            .f32s(&[self.lean.y, self.power, self.seed, BELOW_M, 0.0]);
        for [px, py, pz, radius, power, leaf] in &self.emitters {
            Packer(out).f32s(&[*px, *py, *pz, *radius, *power, *leaf, 0.0, 0.0]);
        }
        out.resize(start + HEARTH_BYTES, 0);
    }

    pub fn lights(&self, now_s: f64) -> [([f32; 4], [f32; 4], DVec3); 2] {
        let heat = self.power.min(6.0).sqrt();
        let beat = f64::from(wrapped(now_s));
        let flicker = |salt: f64| 0.84 + 0.32 * super::field::noise(DVec3::new(beat * 7.0, salt, f64::from(self.seed)), 9) as f32;
        [(0.45, 0.0), (1.35, 1.0)].map(|(lift, salt)| {
            let at = self.middle + (self.axes[1] * lift + self.axes[0] * self.lean.x * lift + self.axes[2] * self.lean.y * lift).as_dvec3();
            let level = heat * flicker(salt) * if salt == 0.0 { 1.0 } else { 0.55 };
            ([0.0, 0.0, 0.0, 5.0 + 3.5 * heat], [2.6 * level, 0.98 * level, 0.24 * level, 0.0], at)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(x: f64, y: f64, power: f32) -> Lit {
        Lit { key: Lit::key(0, (x * 1000.0) as i32, 0, (y * 1000.0) as i32), at: DVec3::new(x, y, 0.0), up: DVec3::Y, radius: 0.3, power, leaf: 0.0 }
    }

    #[test]
    fn a_fire_kindles_holds_and_dies_without_a_step() {
        let mut fires = Fires::default();
        let mut last = 0.0;
        for frame in 0..600 {
            let seen = if frame < 240 { vec![lit(0.0, 0.0, 0.8)] } else { Vec::new() };
            fires.feed(&seen, Some(1.0 / 60.0));
            let power = fires.hearths(DVec3::Z * 5.0, |_| DVec3::ZERO, 4).first().map_or(0.0, |hearth| hearth.power);
            assert!((power - last).abs() < 0.06, "frame {frame}: {last} to {power}");
            if frame == 239 {
                assert!(power > 0.75);
            }
            last = power;
        }
        assert!(fires.is_out() && last == 0.0);
    }

    #[test]
    fn a_stopped_clock_repeats_the_same_hearths() {
        let mut fires = Fires::default();
        let seen = [lit(0.0, 0.0, 0.8), lit(0.9, 2.0, 0.4), lit(9.0, 0.0, 0.6)];
        fires.feed(&seen, None);
        let look = |fires: &Fires| fires.hearths(DVec3::Z * 5.0, |_| DVec3::X * 4.0, 4);
        let first = look(&fires);
        assert_eq!(first.len(), 2);
        for _ in 0..5 {
            fires.feed(&seen, Some(0.0));
            assert_eq!(look(&fires), first);
        }
    }

    #[test]
    fn every_emitter_lies_inside_the_leaning_volume_that_draws_it() {
        let mut fires = Fires::default();
        let seen: Vec<Lit> = (0..120).map(|n| lit(f64::from(n % 12) * 0.8, f64::from(n / 12) * 0.7, 0.5)).collect();
        fires.feed(&seen, None);
        for wind in [DVec3::ZERO, DVec3::new(9.0, 0.0, -5.0)] {
            for hearth in fires.hearths(DVec3::Z * 5.0, |_| wind, 4) {
                let size = VOLUME.map(|cells| cells as f32 * CELL_M);
                let mut bytes = Vec::new();
                hearth.pack(&FloatingOrigin::default(), &mut bytes);
                assert_eq!(bytes.len(), HEARTH_BYTES);
                assert!(hearth.emitters.len() <= EMITTERS_MAX);
                for [_, y, ..] in &hearth.emitters {
                    assert!(*y > 0.0 && *y < size[1], "{y}");
                }
                if wind == DVec3::ZERO {
                    assert!(hearth.emitters.iter().all(|[x, _, z, ..]| *x > 0.3 && *x < size[0] - 0.3 && *z > 0.3 && *z < size[2] - 0.3));
                }
            }
        }
    }
}
