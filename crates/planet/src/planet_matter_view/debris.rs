use super::field::noise;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_veg::gpu::buffers::Packer;
use bevy::math::{DVec3, Vec3};
use jayzee_world::material::Material;
use std::collections::VecDeque;
use std::sync::Arc;

pub const FLECKS_MAX: usize = 1024;
pub const PUFFS_MAX: usize = 48;
pub const FLECK_BYTES: usize = 80;
const FLECK_KIND_AT: usize = 60;
pub const PUFF_BYTES: usize = 64;
pub const TIME_WRAP_S: f64 = 4096.0;
const CHIP: u32 = 0;
const BARK: u32 = 1;
const SPLINTER: u32 = 2;
const SHARD: u32 = 3;
const GRIT: u32 = 4;
const SAND: u32 = 5;
const LEAF: u32 = 6;
const DRY_SAND: [u8; 3] = [190, 160, 110];
const DAMP_SAND: [u8; 3] = [122, 96, 66];
const FROND: [u8; 3] = [74, 104, 40];
const DUST: u32 = 0;
const STEAM: u32 = 1;

pub fn wrapped(seconds: f64) -> f32 {
    seconds.rem_euclid(TIME_WRAP_S) as f32
}

pub fn solid_flecks(packed: &[u8]) -> usize {
    let sand = (SAND as f32).to_le_bytes();
    packed.chunks_exact(FLECK_BYTES).take_while(|fleck| fleck[FLECK_KIND_AT..FLECK_KIND_AT + 4] != sand).count()
}

pub fn linear(colour: [u8; 3]) -> [f32; 3] {
    colour.map(|c| (f32::from(c) / 255.0).powf(2.2))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fleck {
    pub at: DVec3,
    pub birth: f64,
    pub velocity: Vec3,
    pub size: f32,
    pub up: Vec3,
    pub floor: f32,
    pub colour: [f32; 3],
    pub kind: u32,
    pub seed: f32,
    pub life: f32,
    pub spin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    pub at: DVec3,
    pub birth: f64,
    pub velocity: Vec3,
    pub size: f32,
    pub colour: [f32; 3],
    pub life: f32,
    pub kind: u32,
    pub seed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub at: DVec3,
    pub outward: Vec3,
    pub up: Vec3,
    pub floor: f32,
    pub strength: f32,
    pub seed: i32,
    pub now: f64,
    pub density: f32,
}

#[derive(Default)]
pub struct Debris {
    flecks: VecDeque<Fleck>,
    puffs: VecDeque<Puff>,
    packed_for: Option<DVec3>,
    fleck_bytes: Arc<Vec<u8>>,
    puff_bytes: Arc<Vec<u8>>,
}

struct Dice {
    seed: i32,
    thrown: i32,
}

impl Dice {
    fn next(&mut self) -> f32 {
        self.thrown += 1;
        noise(DVec3::new(f64::from(self.thrown), f64::from(self.seed & 0xffff), f64::from(self.seed >> 16)), 77) as f32
    }

    fn even(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }

    fn around(&mut self) -> Vec3 {
        Vec3::new(self.even(), self.even(), self.even())
    }
}

impl Debris {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.flecks.is_empty() && self.puffs.is_empty()
    }

    #[cfg(test)]
    pub fn flecks(&self) -> impl Iterator<Item = &Fleck> {
        self.flecks.iter()
    }

    pub fn puffs(&self) -> impl Iterator<Item = &Puff> {
        self.puffs.iter()
    }

    fn fleck(&mut self, fleck: Fleck) {
        self.flecks.push_back(fleck);
        if self.flecks.len() > FLECKS_MAX {
            self.flecks.pop_front();
        }
        self.packed_for = None;
    }

    fn puff(&mut self, puff: Puff) {
        self.puffs.push_back(puff);
        if self.puffs.len() > PUFFS_MAX {
            self.puffs.pop_front();
        }
        self.packed_for = None;
    }

    pub fn burst(&mut self, made_of: &Material, burst: &Burst) {
        let mut dice = Dice { seed: burst.seed, thrown: 0 };
        let (face, late, bark) = (linear(made_of.face), linear(made_of.late), linear(made_of.bark));
        let blend = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        let whole = if made_of.fibre { 30.0 } else { 26.0 };
        let torn = burst.strength.clamp(1.0, 1.35);
        let count = (whole * burst.strength.clamp(0.3, 4.0) * burst.density).ceil() as usize;
        for n in 0..count {
            let pick = dice.next();
            let (kind, size, colour) = if made_of.fibre {
                if n % 4 == 3 {
                    (BARK, 0.015 + 0.022 * dice.next(), blend(bark, face, 0.12 * dice.next()))
                } else if pick < 0.3 + 0.4 * made_of.fibrous as f32 / 255.0 {
                    (SPLINTER, (0.022 + 0.045 * dice.next() * dice.next()) * torn, blend(face, late, 0.5 * dice.next()))
                } else {
                    (CHIP, 0.015 + 0.028 * dice.next() * dice.next(), blend(face, late, 0.35 * dice.next()))
                }
            } else if pick < 0.55 {
                (GRIT, 0.004 + 0.007 * dice.next(), blend(face, late, dice.next()))
            } else {
                (SHARD, 0.012 + 0.04 * dice.next() * dice.next(), blend(face, late, 0.6 * dice.next()))
            };
            let light = (0.03 / (size + 0.012)).clamp(0.6, 1.5);
            let velocity = (burst.outward * (1.3 + 2.4 * dice.next()) + burst.up * (0.7 + 2.0 * dice.next()) + dice.around() * 1.1) * light * (0.8 + 0.2 * burst.strength.min(2.0));
            self.fleck(Fleck {
                at: burst.at + (dice.around() * 0.05).as_dvec3(),
                birth: burst.now + f64::from(dice.next()) * 0.03,
                velocity,
                size,
                up: burst.up,
                floor: burst.floor,
                colour,
                kind,
                seed: dice.next(),
                life: 9.0 + 7.0 * dice.next(),
                spin: 7.0 + 20.0 * dice.next(),
            });
        }
        let clouds = if made_of.fibre { 1 } else { 3 };
        for _ in 0..clouds {
            let size = if made_of.fibre { 0.16 } else { 0.24 } * (0.8 + 0.4 * dice.next()) * burst.strength.clamp(0.6, 2.0);
            self.puff(Puff {
                at: burst.at,
                birth: burst.now,
                velocity: burst.outward * (0.5 + 0.5 * dice.next()) + burst.up * 0.25 + dice.around() * 0.2,
                size,
                colour: blend(face, [0.6; 3], 0.45),
                life: 1.6 + dice.next(),
                kind: DUST,
                seed: dice.next(),
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn landing(&mut self, made_of: &Material, at: DVec3, along: Vec3, up: Vec3, length: f32, ground: [f32; 3], wind: Vec3, seed: i32, now: f64) {
        let mut dice = Dice { seed, thrown: 0 };
        for n in 0..14 {
            let reach = (n as f32 + 0.5) / 14.0 * length;
            let side = along.cross(up) * dice.even();
            self.puff(Puff {
                at: at + (along * reach + up * 0.12).as_dvec3(),
                birth: now + f64::from(dice.next()) * 0.12,
                velocity: side * 1.7 + up * (0.4 + 0.7 * dice.next()) + wind * 0.25,
                size: 0.55 + 0.75 * dice.next(),
                colour: ground,
                life: 2.6 + 2.0 * dice.next(),
                kind: DUST,
                seed: dice.next(),
            });
        }
        if !made_of.fibre {
            return;
        }
        let (face, bark) = (linear(made_of.face), linear(made_of.bark));
        let (dry, frond) = (linear(DRY_SAND), linear(FROND));
        for n in 0..150 {
            let (kind, reach, size, colour) = match n % 5 {
                0 => (BARK, dice.next(), 0.025 + 0.04 * dice.next(), bark),
                1 => (SPLINTER, dice.next(), 0.035 + 0.08 * dice.next() * dice.next(), face),
                2 => (SAND, dice.next(), 0.012 + 0.02 * dice.next(), dry),
                _ => (LEAF, 0.72 + 0.36 * dice.next(), 0.1 + 0.22 * dice.next(), frond),
            };
            let side = along.cross(up) * dice.even();
            let velocity = side * (0.8 + 2.2 * dice.next()) + up * (1.0 + 2.6 * dice.next()) + along * (1.2 * dice.next()) + wind * 0.25;
            self.fleck(Fleck {
                at: at + (along * reach * length + side * 0.25 + up * 0.15).as_dvec3(),
                birth: now + f64::from(dice.next()) * 0.1,
                velocity,
                size,
                up,
                floor: 0.15,
                colour: colour.map(|c| c * (0.8 + 0.3 * dice.next())),
                kind,
                seed: dice.next(),
                life: 8.0 + 6.0 * dice.next(),
                spin: 5.0 + 14.0 * dice.next(),
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spoil(&mut self, at: DVec3, up: Vec3, radius: f32, seed: i32, now: f64, density: f32) {
        let mut dice = Dice { seed, thrown: 0 };
        let (dry, damp) = (linear(DRY_SAND), linear(DAMP_SAND));
        let side = up.any_orthonormal_vector();
        let ahead = up.cross(side);
        let count = (100.0 * density).ceil() as usize;
        for n in 0..count {
            let clod = n % 7 == 0;
            let turn = dice.next() * std::f32::consts::TAU;
            let out = side * turn.cos() + ahead * turn.sin();
            let size = if clod { 0.025 + 0.035 * dice.next() * dice.next() } else { 0.006 + 0.012 * dice.next() };
            let wet = if clod { 0.3 + 0.35 * dice.next() } else { 0.55 * dice.next() * dice.next() };
            self.fleck(Fleck {
                at: at + (out * radius * 0.6 * dice.next() + up * 0.08).as_dvec3(),
                birth: now + f64::from(dice.next()) * 0.14,
                velocity: out * (0.35 + 1.15 * dice.next()) + up * (0.8 + 1.7 * dice.next()),
                size,
                up,
                floor: 0.08,
                colour: [0, 1, 2].map(|k| dry[k] + (damp[k] - dry[k]) * wet),
                kind: SAND,
                seed: dice.next(),
                life: 3.5 + 4.0 * dice.next(),
                spin: 4.0 + 10.0 * dice.next(),
            });
        }
        for _ in 0..2 {
            let size = radius * (0.35 + 0.25 * dice.next());
            self.puff(Puff {
                at: at + (up * 0.05).as_dvec3(),
                birth: now + f64::from(dice.next()) * 0.1,
                velocity: up * (0.25 + 0.2 * dice.next()) + dice.around() * 0.25,
                size,
                colour: dry,
                life: 0.8 + 0.6 * dice.next(),
                kind: DUST,
                seed: dice.next(),
            });
        }
    }

    pub fn steam(&mut self, at: DVec3, up: Vec3, radius: f32, wind: Vec3, seed: i32, now: f64) {
        let mut dice = Dice { seed, thrown: 0 };
        for n in 0..3 {
            self.puff(Puff {
                at: at + (dice.around() * radius * 0.5).as_dvec3(),
                birth: now + f64::from(n) * 0.22,
                velocity: up * (1.5 + dice.next()) + wind * 0.5 + dice.around() * 0.25,
                size: radius * (0.8 + 0.6 * dice.next()) + 0.15,
                colour: [0.86, 0.88, 0.9],
                life: 3.0 + 2.0 * dice.next(),
                kind: STEAM,
                seed: dice.next(),
            });
        }
    }

    pub fn expire(&mut self, now: f64) {
        let held = (self.flecks.len(), self.puffs.len());
        let lives = |birth: f64, life: f32| (-1.0..=f64::from(life)).contains(&(now - birth));
        self.flecks.retain(|fleck| lives(fleck.birth, fleck.life));
        self.puffs.retain(|puff| lives(puff.birth, puff.life));
        if held != (self.flecks.len(), self.puffs.len()) {
            self.packed_for = None;
        }
    }

    pub fn packed(&mut self, origin: &FloatingOrigin) -> (Arc<Vec<u8>>, Arc<Vec<u8>>) {
        if self.packed_for != Some(origin.position) {
            self.packed_for = Some(origin.position);
            let mut bytes = Vec::with_capacity(self.flecks.len() * FLECK_BYTES);
            let thrown = |sand: bool| self.flecks.iter().filter(move |fleck| (fleck.kind == SAND) == sand);
            for fleck in thrown(false).chain(thrown(true)) {
                Packer(&mut bytes)
                    .f32s(&origin.to_local(fleck.at).to_array())
                    .f32s(&[wrapped(fleck.birth)])
                    .f32s(&fleck.velocity.to_array())
                    .f32s(&[fleck.size])
                    .f32s(&fleck.up.to_array())
                    .f32s(&[fleck.floor])
                    .f32s(&fleck.colour)
                    .f32s(&[fleck.kind as f32, fleck.seed, fleck.life, fleck.spin, 0.0]);
            }
            self.fleck_bytes = Arc::new(bytes);
            let mut bytes = Vec::with_capacity(self.puffs.len() * PUFF_BYTES);
            for puff in &self.puffs {
                Packer(&mut bytes)
                    .f32s(&origin.to_local(puff.at).to_array())
                    .f32s(&[wrapped(puff.birth)])
                    .f32s(&puff.velocity.to_array())
                    .f32s(&[puff.size])
                    .f32s(&puff.colour)
                    .f32s(&[puff.life, puff.kind as f32, puff.seed, 0.0, 0.0]);
            }
            self.puff_bytes = Arc::new(bytes);
        }
        (self.fleck_bytes.clone(), self.puff_bytes.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_world::material::{self, GRANITE, PALM};

    fn hit(seed: i32) -> Burst {
        Burst { at: DVec3::new(5.0, 1.0, 2.0), outward: Vec3::X, up: Vec3::Y, floor: 1.0, strength: 1.0, seed, now: 100.0, density: 1.0 }
    }

    #[test]
    fn one_blow_throws_the_same_debris_everywhere_in_the_colours_of_its_material() {
        let throw = |material: u8, seed: i32| {
            let mut debris = Debris::default();
            debris.burst(&material::of(material), &hit(seed));
            debris
        };
        let (first, again, other) = (throw(PALM, 3), throw(PALM, 3), throw(PALM, 4));
        assert!(first.flecks().eq(again.flecks()));
        assert!(!first.flecks().eq(other.flecks()));
        assert!(first.flecks().any(|fleck| fleck.kind == BARK) && first.flecks().any(|fleck| fleck.kind == SPLINTER));
        let rock = throw(GRANITE, 3);
        assert!(rock.flecks().all(|fleck| fleck.kind == SHARD || fleck.kind == GRIT));
        assert!(rock.puffs().count() > first.puffs().count());
    }

    #[test]
    fn debris_expires_and_is_packed_again_only_when_it_or_the_origin_changes() {
        let mut debris = Debris::default();
        debris.burst(&material::of(PALM), &hit(1));
        let origin = FloatingOrigin::default();
        let (first, _) = debris.packed(&origin);
        assert_eq!(first.len(), debris.flecks().count() * FLECK_BYTES);
        assert!(Arc::ptr_eq(&first, &debris.packed(&origin).0));
        let moved = FloatingOrigin { position: DVec3::X };
        assert!(!Arc::ptr_eq(&first, &debris.packed(&moved).0));
        debris.expire(101.0);
        assert!(!debris.is_empty());
        debris.expire(140.0);
        assert!(debris.is_empty() && debris.packed(&moved).0.is_empty());
        (0..60).for_each(|seed| debris.burst(&material::of(PALM), &hit(seed)));
        assert_eq!(debris.flecks().count(), FLECKS_MAX);
    }

    #[test]
    fn thrown_sand_is_packed_after_every_solid_fleck() {
        let mut debris = Debris::default();
        debris.spoil(DVec3::ZERO, Vec3::Y, 0.4, 1, 100.0, 1.0);
        debris.burst(&material::of(PALM), &hit(2));
        let sand = debris.flecks().filter(|fleck| fleck.kind == SAND).count();
        let (packed, _) = debris.packed(&FloatingOrigin::default());
        assert!(sand > 0 && sand < debris.flecks().count());
        assert_eq!(solid_flecks(&packed), debris.flecks().count() - sand);
    }
}
