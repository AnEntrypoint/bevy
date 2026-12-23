use super::buffers::VegGpuConfig;
use jayzee_world::sway;
use std::fmt::Write;

pub const BAND_FADE_M: f32 = 3.0;
pub const FAR_FADE_SHARE: f32 = 0.12;
const RIGID: f32 = 0.0;
const HARDWOOD_STIFFNESS: f32 = 2.2;
const PINE_STIFFNESS: f32 = 2.6;
const SHRUB_STIFFNESS: f32 = 0.9;
const PINES: [u32; 3] = [1, 13, 14];
const HARDWOODS: [u32; 9] = [0, 2, 3, 5, 6, 7, 8, 11, 12];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoreBand {
    pub near_end_m: f32,
    pub far_end_m: f32,
    pub far: bool,
    pub stiffness: f32,
}

const fn whole(end_m: f32, stiffness: f32) -> ShoreBand {
    ShoreBand { near_end_m: end_m, far_end_m: end_m, far: false, stiffness }
}

const fn tiered(near_end_m: f32, far_end_m: f32, stiffness: f32) -> ShoreBand {
    ShoreBand { near_end_m, far_end_m, far: true, stiffness }
}

pub const SHORE_BANDS: [ShoreBand; 14] = [
    tiered(42.0, 350.0, 1.0),
    tiered(42.0, 350.0, 1.0),
    tiered(42.0, 350.0, 1.0),
    tiered(34.0, 260.0, 0.8),
    tiered(34.0, 260.0, 1.1),
    tiered(34.0, 260.0, 0.9),
    tiered(24.0, 120.0, 0.45),
    tiered(24.0, 120.0, 0.45),
    whole(48.0, 0.7),
    whole(44.0, RIGID),
    whole(90.0, RIGID),
    whole(30.0, RIGID),
    whole(180.0, RIGID),
    whole(80.0, RIGID),
];

impl ShoreBand {
    pub fn drawn_near(&self, distance: f32) -> bool {
        distance < self.near_end_m
    }

    pub fn drawn_far(&self, distance: f32) -> bool {
        self.far && distance >= self.near_end_m - BAND_FADE_M && distance < self.far_end_m
    }
}

pub fn tree_stiffness(species: u32) -> f32 {
    if PINES.contains(&species) {
        PINE_STIFFNESS
    } else if HARDWOODS.contains(&species) {
        HARDWOOD_STIFFNESS
    } else {
        SHRUB_STIFFNESS
    }
}

pub fn shore_tables(config: &VegGpuConfig) -> String {
    let count = config.shore.len();
    let mut out = format!("const SHORE_BASE: u32 = {}u;\nconst BAND_FADE_M: f32 = {BAND_FADE_M:?};\nconst FAR_FADE_SHARE: f32 = {FAR_FADE_SHARE:?};\n", config.rock_base());
    let bands: Vec<String> = (0..count)
        .map(|index| {
            let band = config.shore[index];
            let far = config.far_slot(config.rock_base() + index as u32).map_or(-1.0, |slot| slot as f32);
            format!("vec4<f32>({:?}, {:?}, {:?}, {far:?})", band.near_end_m, band.far_end_m, band.stiffness)
        })
        .collect();
    let _ = writeln!(out, "var<private> SHORE_BANDS: array<vec4<f32>, {count}> = array<vec4<f32>, {count}>({});", bands.join(", "));
    out
}

fn cycles_text(stiffness: impl Iterator<Item = f32>) -> Vec<String> {
    stiffness.map(|stiffness| sway::cycles(stiffness)).map(|[along, across]| format!("vec2<u32>({along}u, {across}u)")).collect()
}

pub fn sway_tables(config: &VegGpuConfig) -> String {
    let species = config.tree_species;
    let stiffness: Vec<String> = (0..species).map(|species| format!("{:?}", tree_stiffness(species))).collect();
    let trees = cycles_text((0..species).map(tree_stiffness));
    let shore = cycles_text(config.shore.iter().map(|band| band.stiffness));
    let count = shore.len();
    [
        shore_tables(config),
        format!("var<private> TREE_STIFFNESS: array<f32, {species}> = array<f32, {species}>({});\n", stiffness.join(", ")),
        format!("var<private> TREE_CYCLES: array<vec2<u32>, {species}> = array<vec2<u32>, {species}>({});\n", trees.join(", ")),
        format!("var<private> SHORE_CYCLES: array<vec2<u32>, {count}> = array<vec2<u32>, {count}>({});\n", shore.join(", ")),
    ]
    .concat()
}
