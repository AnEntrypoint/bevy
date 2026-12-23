use crate::planet_sky::air;

const AIR_GROUP: u32 = 0;
const AIR_BINDING: u32 = 2;
const COMMON: &str = include_str!("../../../../assets/shaders/planet/vegetation_living.wgsl");
pub const TREE_LEAN: &str = include_str!("../../../../assets/shaders/planet/vegetation_living_tree.wgsl");
pub const ROCK_LEAN: &str = include_str!("../../../../assets/shaders/planet/vegetation_living_lean.wgsl");
const ROCK_SURFACE: &str = include_str!("../../../../assets/shaders/planet/vegetation_living_rock.wgsl");
const PLAIN_ENTRIES: [(&str, &str); 5] = [
    (" * ROCK_TINT_GAIN;", " * mix(ROCK_TINT_GAIN, LIVING_ROCK_GAIN, air.amount);"),
    ("fn light_surface(", "fn plain_light_surface("),
    ("@vertex\nfn vs_rock(", "fn plain_vs_rock("),
    ("@fragment\nfn fs_rock(in: RockVarying) -> @location(0) vec4<f32> {", "fn plain_fs_rock(in: RockVarying) -> vec4<f32> {"),
    ("    wind_strength: f32,\n    reserved0: f32,\n    reserved1: f32,\n    reserved2: f32,\n", "    wind_strength: f32,\n    pixel_slope: f32,\n    middle: vec2<f32>,\n"),
];

fn set_aside(source: &str) -> String {
    PLAIN_ENTRIES.iter().fold(air::variant(source, true), |source, (from, to)| source.replace(from, to))
}

pub fn living_source(source: &str, additions: &[&str]) -> String {
    let mut out = [air::source(AIR_GROUP, AIR_BINDING), set_aside(source), COMMON.to_string()].concat();
    additions.iter().for_each(|addition| out.push_str(addition));
    out
}

pub fn plain_source(source: &str) -> String {
    air::variant(source, false)
}

pub fn living_rock_source(source: &str) -> String {
    living_source(source, &[ROCK_LEAN, ROCK_SURFACE])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offscreen::render_lock;
    use crate::planet_sky::air::tests::{on_the_gpu, validate};
    use crate::planet_sky::air::{AirLook, AirPlace, planet_air};
    use crate::planet_water::world_clock::WorldClockNow;
    use bevy::math::Vec3;
    use jayzee_world::clock::WorldClock;
    use jayzee_world::weather::Front;
    use crate::planet_veg::rock_render::ROCK_SOURCE;

    const VEG: &str = include_str!("../../../../assets/shaders/planet/vegetation_common.wgsl");
    const TREE_COMMON: &str = include_str!("../../../../assets/shaders/planet/vegetation_tree_common.wgsl");
    const TREE_MATERIAL: &str = include_str!("../../../../assets/shaders/planet/vegetation_tree_material.wgsl");
    const TREE: &str = include_str!("../../../../assets/shaders/planet/vegetation_tree.wgsl");
    const OCTAHEDRAL: &str = include_str!("../../../../assets/shaders/planet/vegetation_octahedral.wgsl");
    const IMPOSTOR: &str = include_str!("../../../../assets/shaders/planet/vegetation_impostor.wgsl");
    const GRASS: &str = include_str!("../../../../assets/shaders/planet/vegetation_grass.wgsl");
    const CAPTURE: &str = include_str!("../../../../assets/shaders/planet/vegetation_capture.wgsl");
    const SAND: [f32; 3] = [0.82, 0.76, 0.52];
    const MEADOW: [f32; 3] = [0.36, 0.55, 0.2];

    #[test]
    fn every_plant_shader_validates_with_and_without_the_living_air() {
        for (name, source, additions) in [("tree", [VEG, TREE_COMMON, TREE_MATERIAL, TREE].concat(), &[TREE_LEAN][..]), ("impostor", [VEG, TREE_COMMON, OCTAHEDRAL, IMPOSTOR].concat(), &[TREE_LEAN][..]), ("grass", [VEG, GRASS].concat(), &[][..])] {
            let (plain, living) = (plain_source(&source), living_source(&source, additions));
            assert!(!plain.contains("air_") && !plain.contains("VEG_LIVING"), "the plain {name} shader reads the air");
            assert!(living.contains("plant_through") && !living.contains("VEG_LIVING"), "the living {name} shader does not");
            validate(&format!("plain {name}"), &plain);
            validate(&format!("living {name}"), &living);
        }
        validate("plain rock", ROCK_SOURCE);
        validate("living rock", &living_rock_source(ROCK_SOURCE));
    }

    #[test]
    fn both_impostor_captures_validate() {
        let source = [OCTAHEDRAL, TREE_MATERIAL, CAPTURE].concat();
        validate("plain capture", &air::variant(&source, false));
        validate("living capture", &air::variant(&source, true));
    }

    #[test]
    fn grass_on_sand_is_green_and_grass_in_a_meadow_keeps_its_ground() {
        let _guard = render_lock();
        let grass = air::variant(GRASS, true);
        let constants: String = grass.lines().filter(|line| ["const BASE_COLOUR", "const SANDY_", "const SNOWY_"].iter().any(|name| line.starts_with(name))).map(|line| [line, "\n"].concat()).collect();
        let picked = ["fn blade_ground(", grass.split("fn blade_ground(").nth(1).unwrap().split("\n}\n").next().unwrap(), "\n}\n"].concat();
        assert!(grass.contains("out.ground = blade_ground(blade.ground_rgb);"));
        let text = format!(
            "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n{constants}{picked}@compute @workgroup_size(1) fn root(@builtin(global_invocation_id) id: vec3<u32>) {{ cases[id.x] = vec4<f32>(blade_ground(cases[id.x].xyz), 1.0); }}\n",
            air::source(0, 0)
        );
        let now = WorldClockNow { clock: WorldClock { seed: 1337, tick: 9000 }, fraction: 0.0, front: Front::steady(0) };
        let place = AirPlace { anchor: Vec3::ZERO, centre: Vec3::NEG_Y * 63_600.0, radius_m: 63_600.0, sun: Vec3::Y, day_fraction: 0.5, under_m: 0.0 };
        let cases = [SAND, MEADOW].map(|[red, green, blue]| [red, green, blue, 0.0]);
        let shown = |frozen: bool| on_the_gpu(&text, "root", &planet_air(&now, &place, frozen, AirLook::default()), &cases);
        let moving = shown(false);
        assert!(moving[0][1] > moving[0][0] * 1.2 && moving[0][1] < 0.4, "blades on sand start as {:?}", moving[0]);
        assert_eq!(moving[1][..3], MEADOW);
        assert_eq!(shown(true)[0][..3], SAND);
    }

    fn asked(source: &str, entry: &str) -> String {
        let source = source.replace("@group(0) @binding(1) var<uniform> light: VegLight;", "var<private> light: VegLight;").replace("@group(0) @binding(0) var<uniform> view: VegView;", "var<private> view: VegView;");
        [
            air::source(0, 0),
            set_aside(&source),
            COMMON.to_string(),
            "@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn root(@builtin(global_invocation_id) id: vec3<u32>) { ".to_string(),
            entry.to_string(),
            " }\n".to_string(),
        ]
        .concat()
    }

    fn fair_air(frozen: bool) -> crate::planet_sky::air::PlanetAir {
        let now = WorldClockNow { clock: WorldClock { seed: 1337, tick: 9000 }, fraction: 0.0, front: Front::steady(0) };
        let place = AirPlace { anchor: Vec3::ZERO, centre: Vec3::NEG_Y * 63_600.0, radius_m: 63_600.0, sun: Vec3::Y, day_fraction: 0.5, under_m: 0.0 };
        planet_air(&now, &place, frozen, AirLook::default())
    }

    #[test]
    fn grass_is_as_bright_and_as_green_as_the_terrain_under_it() {
        let _guard = render_lock();
        let ground = Vec3::new(0.30, 0.46, 0.12) * 1.12;
        let (climb, sun, ambient) = (std::f32::consts::FRAC_1_SQRT_2, Vec3::new(1.506, 1.385, 1.239), Vec3::new(0.361, 0.366, 0.369));
        let through_air = Vec3::new(0.926, 0.818, 0.681);
        let lit = ground * Vec3::new(1.474, 1.8504, 1.91198) * through_air * climb * std::f32::consts::FRAC_1_PI + ground * 0.14 + Vec3::new(0.020, 0.026, 0.038);
        let exposed = lit * 1.05;
        let curved = exposed * (exposed * 2.51 + 0.03) / (exposed * (exposed * 2.43 + 0.59) + 0.14);
        let terrain = Vec3::splat(curved.dot(Vec3::new(0.2126, 0.7152, 0.0722))).lerp(curved, 1.25);
        let entry = format!(
            "light.sun_direction = vec3<f32>({climb:?}, {climb:?}, 0.0); light.sun_irradiance = vec3<f32>({:?}, {:?}, {:?}); light.ambient_mul = vec3<f32>({:?}, {:?}, {:?}); let blade = grass_colour(1.0, cases[id.x].xyz, 0.5, 0.5, 1.0); cases[id.x] = vec4<f32>(grass_lit(blade, vec3<f32>(0.0, 1.0, 0.0), 0.0, 1.0), 1.0);",
            sun.x, sun.y, sun.z, ambient.x, ambient.y, ambient.z
        );
        let shown = on_the_gpu(&asked(&[VEG, GRASS].concat(), &entry), "root", &fair_air(false), &[[ground.x, ground.y, ground.z, 0.0]])[0];
        for (channel, want) in [(0, terrain.x), (1, terrain.y)] {
            assert!((0.65..1.55).contains(&(shown[channel] / want)), "channel {channel}: grass {shown:?} on terrain {terrain}");
        }
        assert!(shown[1] > shown[0] * 1.3 && shown[1] > shown[2] * 3.0, "the grass is {shown:?}");
    }

    #[test]
    fn a_living_rock_is_darker_than_chalk_and_a_frozen_one_keeps_its_colour() {
        let _guard = render_lock();
        let cases: Vec<[f32; 4]> = (0..64).map(|at| [at as f32 * 0.37, at as f32 * 0.61, at as f32 * 0.23, 0.0]).collect();
        let text = asked(ROCK_SOURCE, "cases[id.x] = vec4<f32>(rock_albedo(cases[id.x].xyz), 1.0);");
        let brightest = |frozen: bool| on_the_gpu(&text, "root", &fair_air(frozen), &cases).iter().map(|shown| shown[0]).fold(0.0f32, f32::max);
        let (moving, frozen) = (brightest(false), brightest(true));
        assert!(moving > 0.25 && moving < 0.54, "the brightest living rock reflects {moving}");
        assert!((frozen / moving - 2.05 / 0.8).abs() < 0.01, "frozen {frozen}, living {moving}");
    }

    #[test]
    fn the_shared_plant_text_has_no_condition_because_others_join_it_raw() {
        for text in [VEG, TREE_COMMON, TREE_MATERIAL, ROCK_SOURCE] {
            assert!(!text.contains("VEG_LIVING"));
        }
    }
}
