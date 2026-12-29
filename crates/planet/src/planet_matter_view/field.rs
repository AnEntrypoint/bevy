use bevy::math::{DAffine3, DVec3, Vec3};
use jayzee_world::breakage::{Broken, Clip, ClipKind, Piece, Region};
use jayzee_world::material;

const SHEAR_ONE: f64 = 4096.0;
const NORMAL_ONE: f64 = 1024.0;
const GRAIN_ROW_ONE: f64 = 16384.0;
const CARVE_FLOOR_MM: f64 = -200.0;
const UNTOUCHED_MM: f64 = 1.0e6;
const WOOD_STEPS_PER_RADIUS: f64 = 9.0;
const WOOD_STEP_MM: [f64; 2] = [10.0, 40.0];
const ROCK_STEPS_PER_EXTENT: f64 = 28.0;
const ROCK_STEP_MM: [f64; 2] = [14.0, 120.0];
const BARE_RADIUS_MM: f64 = 100.0;
pub(super) const SPLINTER_MOST_OF_RADIUS: f64 = 0.22;

fn hash(x: i64, y: i64, z: i64, seed: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ (z as u32).wrapping_mul(0xc2b2_ae3d) ^ (seed as u32).wrapping_mul(0x27d4_eb2f);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

pub fn noise(at: DVec3, seed: i32) -> f64 {
    let cell = at.floor();
    let part = at - cell;
    let ease = part * part * (DVec3::splat(3.0) - part * 2.0);
    let [x, y, z] = cell.to_array().map(|v| v as i64);
    let corner = |dx: i64, dy: i64, dz: i64| hash(x + dx, y + dy, z + dz, seed);
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let row = |dy: i64, dz: i64| mix(corner(0, dy, dz), corner(1, dy, dz), ease.x);
    mix(mix(row(0, 0), row(1, 0), ease.y), mix(row(0, 1), row(1, 1), ease.y), ease.z)
}

fn sampled(region: &Region, values: &[i16], p: DVec3, least: f64) -> Option<f64> {
    let p = region.lay.rows().map_or(p, |rows| DVec3::from_array(rows.map(|row| DVec3::from_array(row.map(f64::from)).dot(p) / GRAIN_ROW_ONE)));
    let rise = p.y - f64::from(region.lo[1]);
    let q = [p.x - f64::from(region.shear[0]) * rise / SHEAR_ONE, p.y, p.z - f64::from(region.shear[1]) * rise / SHEAR_ONE];
    let mut base = [0usize; 3];
    let mut part = [0.0; 3];
    for k in 0..3 {
        let at = (q[k] - f64::from(region.lo[k])) / f64::from(region.cell[k]) - 0.5;
        let last = region.dims[k] as f64 - 1.0;
        if at < -0.5 || at > last + 0.5 || region.dims[k] < 2 {
            return None;
        }
        let at = at.clamp(0.0, last);
        base[k] = (at as usize).min(region.dims[k] - 2);
        part[k] = at - base[k] as f64;
    }
    let [nx, ny, _] = region.dims;
    let mut sum = 0.0;
    for corner in 0..8usize {
        let step = [corner & 1, corner >> 1 & 1, corner >> 2];
        let weight: f64 = (0..3).map(|k| if step[k] == 1 { part[k] } else { 1.0 - part[k] }).product();
        let index = base[0] + step[0] + nx * (base[1] + step[1] + ny * (base[2] + step[2]));
        sum += weight * f64::from(values[index]).max(least);
    }
    Some(sum)
}

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Bounds {
    pub const NONE: Bounds = Bounds { lo: DVec3::INFINITY, hi: DVec3::NEG_INFINITY };

    pub fn take(&mut self, p: DVec3) {
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }

    pub fn is_empty(&self) -> bool {
        self.lo.x > self.hi.x
    }

    pub fn away(&self, p: DVec3) -> f64 {
        if self.is_empty() { UNTOUCHED_MM } else { (p.clamp(self.lo, self.hi) - p).length() }
    }

    pub fn near(&self, centre: DVec3, reach: f64) -> bool {
        !self.is_empty() && self.away(centre) <= reach
    }
}

pub fn grain_of(broken: &Broken) -> (DVec3, DVec3, f64) {
    let corner = |p: [i32; 3]| DVec3::from_array(p.map(f64::from));
    let regions = broken.regions();
    regions.iter().find(|region| region.limb.is_none()).or(regions.first()).map_or((DVec3::ZERO, DVec3::Y, BARE_RADIUS_MM), |region| {
        let [under, over] = region.axis.map(corner);
        (under, (over - under).normalize_or(DVec3::Y), f64::from(region.radius.max(1)))
    })
}

pub struct Field<'a> {
    broken: &'a Broken,
    to_body: DAffine3,
    touched: Vec<Bounds>,
    wounds: Vec<Bounds>,
    pub foot: DVec3,
    pub grain: DVec3,
    side: [DVec3; 2],
    pub radius_mm: f64,
    pub fibrous: f64,
    pub step_mm: f64,
    pub mm_per_unit: f64,
}

impl<'a> Field<'a> {
    pub fn new(broken: &'a Broken, to_body: DAffine3, extent_mm: f64) -> Field<'a> {
        let made_of = material::of(broken.material());
        let corner = |p: [i32; 3]| DVec3::from_array(p.map(f64::from));
        let (foot, grain, radius_mm) = grain_of(broken);
        let step_mm = if made_of.fibre { (radius_mm / WOOD_STEPS_PER_RADIUS).clamp(WOOD_STEP_MM[0], WOOD_STEP_MM[1]) } else { (extent_mm / ROCK_STEPS_PER_EXTENT).clamp(ROCK_STEP_MM[0], ROCK_STEP_MM[1]) };
        let touched = broken
            .regions()
            .iter()
            .map(|region| {
                let mut bounds = Bounds::NONE;
                let cell = DVec3::from_array(region.cell.map(f64::from));
                let reach = if region.lay.rows().is_some() { DVec3::splat(cell.max_element()) } else { cell };
                for (at, _) in region.carve.iter().enumerate().filter(|(_, carve)| f64::from(**carve) > CARVE_FLOOR_MM) {
                    let p = corner(region.point(at));
                    bounds.take(p - reach);
                    bounds.take(p + reach);
                }
                bounds
            })
            .collect();
        let wounds = broken
            .regions()
            .iter()
            .flat_map(|region| {
                let cell = DVec3::from_array(region.cell.map(f64::from));
                let [lean_x, lean_z] = region.shear.map(|shear| f64::from(shear).abs() / SHEAR_ONE * cell.y);
                let leant = cell + DVec3::new(lean_x, 0.0, lean_z);
                let reach = if region.lay.rows().is_some() { DVec3::splat(leant.length()) } else { leant };
                let [nx, ny, _] = region.dims;
                let mut rows = vec![Bounds::NONE; ny];
                for (at, _) in region.carve.iter().enumerate().filter(|(_, carve)| **carve > 0) {
                    let p = corner(region.point(at));
                    let row = &mut rows[at / nx % ny];
                    row.take(p - reach);
                    row.take(p + reach);
                }
                rows.into_iter().filter(|row| !row.is_empty())
            })
            .collect();
        let one = grain.any_orthonormal_vector();
        Field {
            broken,
            to_body,
            touched,
            wounds,
            foot,
            grain,
            side: [one, grain.cross(one)],
            radius_mm,
            fibrous: if made_of.fibre { f64::from(made_of.fibrous) / 255.0 } else { 0.0 },
            step_mm,
            mm_per_unit: to_body.matrix3.determinant().abs().cbrt(),
        }
    }

    pub fn body(&self, mould: Vec3) -> DVec3 {
        self.to_body.transform_point3(mould.as_dvec3())
    }

    pub fn mould_direction(&self, body: DVec3) -> Vec3 {
        (self.to_body.matrix3.inverse() * body).as_vec3().normalize_or_zero()
    }

    fn along_grain(&self, p: DVec3) -> DVec3 {
        let q = p - self.foot;
        DVec3::new(q.dot(self.side[0]), q.dot(self.grain), q.dot(self.side[1])) / self.step_mm
    }

    fn ragged(&self, clip: &Clip, p: DVec3) -> f64 {
        let q = self.along_grain(p);
        let both = |v: f64| v * 2.0 - 1.0;
        let amplitude = f64::from(clip.amplitude);
        let amplitude = if clip.kind == ClipKind::Splinter { amplitude.min(self.radius_mm * SPLINTER_MOST_OF_RADIUS) } else { amplitude };
        amplitude
            * match clip.kind {
                ClipKind::Splinter => {
                    let strand = |size: f64, salt: i32| noise(DVec3::new(q.x / size, 0.5, q.z / size), clip.seed + salt);
                    let h = both(strand(1.7, 1) * 0.4 + strand(4.3, 2) * 0.35 + strand(9.0, 3) * 0.25);
                    h.signum() * h.abs().powf(0.75)
                }
                ClipKind::Cleft => {
                    let streak = |size: f64, salt: i32| noise(DVec3::new(q.x / size, q.y / (size * 8.0), q.z / size), clip.seed + salt);
                    both(streak(2.5, 1) * 0.6 + streak(7.0, 2) * 0.4)
                }
                ClipKind::Conchoidal => {
                    let from = (p - DVec3::from_array(clip.at.map(f64::from))).length() / self.step_mm;
                    let ripple = (from * 1.15 + f64::from(clip.seed)).sin() * (-from / 13.0).exp();
                    let lump = both(noise(q / 5.5, clip.seed + 4) * 0.7 + noise(q / 2.2, clip.seed + 5) * 0.3);
                    ripple * 0.5 + lump * 0.5
                }
            }
    }

    fn flat(clip: &Clip, p: DVec3) -> f64 {
        p.dot(DVec3::from_array(clip.normal.map(f64::from))) / NORMAL_ONE - f64::from(clip.offset)
    }

    pub fn kept(&self, piece: &Piece, p: DVec3) -> f64 {
        piece
            .clips
            .iter()
            .map(|clip| {
                let flat = Self::flat(clip, p);
                let ragged = if flat.abs() > 2.0 * f64::from(clip.amplitude) { 0.0 } else { self.ragged(clip, p) };
                f64::from(clip.side) * (flat + ragged)
            })
            .fold(UNTOUCHED_MM, f64::min)
    }

    pub fn solid(&self, piece: &Piece, p: DVec3) -> f64 {
        let carved = self.broken.regions().iter().filter_map(|region| sampled(region, &region.carve, p, CARVE_FLOOR_MM)).fold(-UNTOUCHED_MM, f64::max);
        self.kept(piece, p).min(-carved)
    }

    pub fn away(&self, piece: &Piece, p: DVec3) -> f64 {
        let breaks = piece.clips.iter().map(|clip| (Self::flat(clip, p).abs() - 2.0 * f64::from(clip.amplitude)).max(0.0));
        self.wounds.iter().map(|bounds| bounds.away(p)).chain(breaks).fold(UNTOUCHED_MM, f64::min)
    }

    pub fn depth(&self, p: DVec3) -> Option<f64> {
        self.broken.regions().iter().filter_map(|region| sampled(region, &region.depth, p, CARVE_FLOOR_MM)).reduce(f64::max)
    }

    pub fn may_cut(&self, piece: &Piece, centre: DVec3, reach: f64) -> bool {
        self.touched.iter().any(|bounds| bounds.near(centre, reach)) || piece.clips.iter().any(|clip| Self::flat(clip, centre).abs() <= reach + 2.0 * f64::from(clip.amplitude))
    }

    pub fn outward(&self, piece: &Piece, mould: Vec3) -> Vec3 {
        let reach = (self.step_mm * 0.4 / self.mm_per_unit) as f32;
        let slope = Vec3::from_array([Vec3::X, Vec3::Y, Vec3::Z].map(|axis| (self.solid(piece, self.body(mould - axis * reach)) - self.solid(piece, self.body(mould + axis * reach))) as f32));
        slope.normalize_or(Vec3::Y)
    }

    pub fn open_sky(&self, piece: &Piece, mould: Vec3, outward: Vec3) -> f32 {
        let shut = (1..=4).filter(|k| {
            let p = self.body(mould + outward * (self.step_mm * 1.3 * f64::from(*k) / self.mm_per_unit) as f32);
            self.solid(piece, p) > 0.0 && self.depth(p).is_some_and(|depth| depth > 0.0)
        });
        1.0 - shut.count() as f32 * 0.22
    }
}
