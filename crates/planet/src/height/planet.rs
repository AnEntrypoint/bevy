use super::anchor::sea_bias_faces;
use super::height_spec::{Carve, HashVersion, HeightSpec, Params};
use super::ops_jsgen::{Ops, Precision, V3};
use super::planet_frame::{anchor_basis, tangent_local_to_dir};
use super::plot::Plot;
use std::borrow::Cow;

const RELIEF_DESIGN_RADIUS_M: f64 = 63_600_000.0;
const LAND_BIAS_M: f64 = -100_000.0;

#[derive(Clone, Debug, PartialEq)]
pub enum CarveConfig {
    Parsed { dir: V3, inner_m: f64, outer_m: f64 },
    Centre { x: f64, z: f64, radius_m: f64, falloff_m: f64 },
    Plot { plot: Plot, falloff_m: f64, level_m: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanetConfig {
    pub seed: i32,
    pub hpf_res: usize,
    pub hash: HashVersion,
    pub relief_scale: Option<f64>,
    pub anchor_dir: V3,
    pub radius: f64,
    pub carves: Vec<CarveConfig>,
}

#[derive(Clone)]
struct ResolvedCarve {
    dir: V3,
    inner_m: f64,
    outer_m: f64,
    target_h: f64,
}

#[derive(Clone, Copy)]
struct LevelPlot {
    plot: Plot,
    falloff_m: f64,
    level_m: f64,
}

impl LevelPlot {
    fn ease(&self, dir: V3, radius: f64, height: f64) -> f64 {
        let t = self.plot.outside_m(dir, radius) / self.falloff_m;
        if t >= 1.0 {
            return height;
        }
        self.level_m + (height - self.level_m) * (t * t * (3.0 - 2.0 * t))
    }
}

#[derive(Clone)]
pub struct Planet {
    pub(super) hpf: Vec<Vec<f32>>,
    hpf_res: usize,
    hash: HashVersion,
    relief_scale: Option<f64>,
    carves: Vec<ResolvedCarve>,
    radius: f64,
    carves_at_radius: Vec<Carve>,
    plots: Vec<LevelPlot>,
}

fn precision_of(hash: HashVersion) -> Precision {
    match hash {
        HashVersion::Float => Precision::F32,
        HashVersion::Integer => Precision::F64,
    }
}

fn spec<'a>(hpf: &'a [Vec<f32>], hpf_res: usize, hash: HashVersion, carves: Cow<'a, [Carve]>) -> HeightSpec<'a> {
    let params = Params { hpf_res: hpf_res as f64, land_bias: LAND_BIAS_M, beach_shelf_m: 0.0, relief_scale: 0.0 };
    HeightSpec::with_carves(hash, precision_of(hash), params, carves, hpf).expect("a planet spec within the carve limit always builds")
}

fn carves_at(resolved: &[ResolvedCarve], radius: f64) -> Vec<Carve> {
    resolved
        .iter()
        .map(|carve| Carve {
            dir: carve.dir,
            inner_chord2: carve_chord2(carve.inner_m, radius),
            outer_chord2: carve_chord2(carve.outer_m, radius),
            target_h: carve.target_h,
        })
        .collect()
}

fn carve_chord2(radius_m: f64, planet_radius: f64) -> f64 {
    let a = radius_m / planet_radius;
    a * a
}

fn centre_dir(anchor: V3, radius: f64, x: f64, z: f64) -> V3 {
    tangent_local_to_dir(&anchor_basis(anchor), radius, x, z)
}

impl Planet {
    pub fn new(config: &PlanetConfig) -> Self {
        let hpf = sea_bias_faces(i64::from(config.seed), config.hpf_res);
        let carves: &[CarveConfig] = if config.hash == HashVersion::Float { &[] } else { &config.carves };
        let plots = carves
            .iter()
            .filter_map(|carve| match *carve {
                CarveConfig::Plot { plot, falloff_m, level_m } => Some(LevelPlot { plot, falloff_m, level_m }),
                CarveConfig::Parsed { .. } | CarveConfig::Centre { .. } => None,
            })
            .collect();
        let resolved: Vec<ResolvedCarve> = {
            let natural = spec(&hpf, config.hpf_res, config.hash, Cow::Borrowed(&[]));
            carves
                .iter()
                .filter_map(|carve| {
                    let (dir, inner_m, outer_m) = match *carve {
                        CarveConfig::Parsed { dir, inner_m, outer_m } => (Ops::new(Precision::F64).normalize(dir), inner_m, outer_m),
                        CarveConfig::Centre { x, z, radius_m, falloff_m } => (centre_dir(config.anchor_dir, config.radius, x, z), radius_m, radius_m + falloff_m),
                        CarveConfig::Plot { .. } => return None,
                    };
                    Some(ResolvedCarve { dir, inner_m, outer_m, target_h: natural.compose(dir) })
                })
                .collect()
        };
        let carves_at_radius = carves_at(&resolved, config.radius);
        Self { hpf, hpf_res: config.hpf_res, hash: config.hash, relief_scale: config.relief_scale, carves: resolved, radius: config.radius, carves_at_radius, plots }
    }

    pub fn relief(&self, radius: f64) -> f64 {
        self.relief_scale.unwrap_or(radius / RELIEF_DESIGN_RADIUS_M)
    }

    pub fn height(&self, dir: V3, radius: f64) -> f64 {
        let carves = if radius == self.radius { Cow::Borrowed(self.carves_at_radius.as_slice()) } else { Cow::Owned(carves_at(&self.carves, radius)) };
        let dir = Ops::new(Precision::F64).normalize(dir);
        let height = spec(&self.hpf, self.hpf_res, self.hash, carves).compose(dir) * self.relief(radius);
        self.plots.iter().fold(height, |height, plot| plot.ease(dir, radius, height))
    }
}

impl std::fmt::Debug for Planet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Planet")
    }
}
