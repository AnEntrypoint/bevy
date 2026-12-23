use crate::planet_sky::air;
use crate::planet_water::surface::{underside_text, water_shader};

pub const FRAME_WGSL: &str = include_str!("shaders/shore_frame.wgsl");
pub const LOOK_WGSL: &str = include_str!("shaders/shore_look.wgsl");
pub const CUT_WGSL: &str = include_str!("shaders/shore_cut.wgsl");
pub const SHEET_WGSL: &str = include_str!("shaders/shore_sheet.wgsl");
pub const SPRAY_WGSL: &str = include_str!("shaders/shore_spray.wgsl");
pub const SIM_WGSL: &str = include_str!("shaders/shore_sim.wgsl");
pub const DRIVE_WGSL: &str = include_str!("shaders/shore_drive.wgsl");

const WATER_IN_MATERIAL: &str = "@group(3) @binding(0) var<storage, read> water: Water;";
const WATER_IN_DRIVE: &str = "@group(0) @binding(40) var<storage, read> water: Water;";

const ASKS_DEPTH: &str = "  if (water.underwater > 0.5) {\n";
const ASKS_SIDE: &str = "  if (water.cam_alt < water.tide && dot(in.rel, uz) > 0.0) {\n    let waves = wave_slope(charts, in.rel, basis, 0, SEA_OCTAVES) * clamp(1.0 - flat_dist / 120.0, 0.0, 1.0);\n    color = water_underside(in.rel, uz, water_normal(basis, waves), -land_height, 0.0);\n  } else if (water.underwater > 0.5) {\n";

pub const SPLICES: [(&str, &str); 10] = [
    ("@fragment\nfn water_fragment(in: WaterVertexOut) -> @location(0) vec4<f32> {", "fn far_water(in: WaterVertexOut, shored: ShoreSample) -> vec4<f32> {"),
    (
        ASKS_DEPTH,
        "  if (shored.below > 0.5) {\n    let waves = wave_slope(charts, in.rel, basis, 0, SEA_OCTAVES) * clamp(1.0 - flat_dist / 120.0, 0.0, 1.0);\n    color = water_underside(in.rel, uz, water_normal(basis, shore_slope(waves, charts, in.rel, basis, shored)), -land_height, shored.cover * shored.weight);\n  } else if (water.underwater > 0.5) {\n",
    ),
    ("if (flat_dist <= MARCH_NEAR_M) {", "if (flat_dist <= MARCH_NEAR_M && shored.weight < 0.999) {"),
    (
        "    let near_fade = clamp(1.0 - t_hit / 120.0, 0.0, 1.0);",
        "    t_hit = mix(t_hit, flat_dist, shored.weight);\n    hit = mix(hit, in.rel, shored.weight);\n    let near_fade = clamp(1.0 - t_hit / 120.0, 0.0, 1.0);",
    ),
    (
        "      slope_w += wave_slope_lf(charts, in.rel, basis) * far_fade;\n    }\n",
        "      slope_w += wave_slope_lf(charts, in.rel, basis) * far_fade;\n    }\n    slope_w = shore_slope(slope_w, charts, in.rel, basis, shored);\n",
    ),
    (
        "vec2<f32>(slope_w.x, -slope_w.y) * (refr_w * n_o_v * 0.36)",
        "shore_refracted(vec2<f32>(slope_w.x, -slope_w.y) * (refr_w * n_o_v * 0.36), in.rel, wn, uz, shored)",
    ),
    ("refr_col * absorb * 0.40", "shore_ground(refr_col, shored) * absorb"),
    ("fresnel * (1.0 - dot(absorb, vec3<f32>(1.0 / 3.0)))", "shore_mirror(fresnel, 1.0 - dot(absorb, vec3<f32>(1.0 / 3.0)), shored)"),
    ("clamp((length(slope_w) - 0.45) * 2.0, 0.0, 1.0)", "clamp((length(slope_w) - 0.45) * 2.0, 0.0, 1.0) * (1.0 - shored.weight)"),
    (
        "    let fog_w = t_hit / (t_hit + max(planet_r, 1.0));",
        "    wcol = shore_foam(wcol, shored, n_o_l);\n    let fog_w = t_hit / (t_hit + max(planet_r, 1.0));",
    ),
];

#[derive(Clone, Debug)]
pub struct ShoreSources {
    pub cut: String,
    pub sheet: String,
    pub spray: String,
    pub sim: String,
    pub drive: String,
}

pub fn far_text() -> String {
    water_shader().source.as_str().to_owned()
}

fn replaced_once(text: &str, anchor: &str, becomes: &str) -> Result<String, String> {
    match text.matches(anchor).count() {
        1 => Ok(text.replacen(anchor, becomes, 1)),
        found => Err(format!("the far water holds {found} of the line the shore hooks into: {anchor}")),
    }
}

pub fn spliced(far: &str) -> Result<String, String> {
    let living = far.contains(air::AIR_STRUCT);
    SPLICES.iter().try_fold(far.to_owned(), |text, (anchor, becomes)| {
        let anchor = if living && *anchor == ASKS_DEPTH { ASKS_SIDE } else { *anchor };
        replaced_once(&text, anchor, becomes)
    })
}

pub fn sources(far: &str) -> Result<ShoreSources, String> {
    let hooked = spliced(far)?;
    let drive = replaced_once(far, WATER_IN_MATERIAL, WATER_IN_DRIVE)?;
    let living = far.contains(air::AIR_STRUCT);
    let underside = if living { String::new() } else { underside_text(false) };
    let look = [underside, air::variant(LOOK_WGSL, living)].concat();
    Ok(ShoreSources {
        cut: [hooked.as_str(), FRAME_WGSL, look.as_str(), CUT_WGSL].join("\n"),
        sheet: [hooked.as_str(), FRAME_WGSL, look.as_str(), &air::variant(SHEET_WGSL, living)].join("\n"),
        spray: [far, FRAME_WGSL, &air::variant(SPRAY_WGSL, living)].join("\n"),
        sim: [FRAME_WGSL, SIM_WGSL].join("\n"),
        drive: [drive.as_str(), FRAME_WGSL, DRIVE_WGSL].join("\n"),
    })
}
