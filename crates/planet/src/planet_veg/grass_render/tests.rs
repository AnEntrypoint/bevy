use super::*;
use crate::planet_lod::guard;
use serde_json::Value;

const REFERENCE: &str = include_str!("../../../../../testdata/parity/spoint-planet-grass-clump.json");

fn reference() -> Value {
    serde_json::from_str(REFERENCE).unwrap()
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|number| number.as_f64().unwrap()).collect()
}

fn flat3(rows: &[[f32; 3]]) -> Vec<f64> {
    rows.iter().flatten().map(|value| f64::from(*value)).collect()
}

fn assert_close(got: &[f64], want: &[f64], tolerance: f64, label: &str) {
    assert_eq!(got.len(), want.len(), "{label} length");
    for (index, (got, want)) in got.iter().zip(want).enumerate() {
        assert!((got - want).abs() <= tolerance, "{label}[{index}]: got {got} want {want}");
    }
}

#[test]
fn clump_geometry_equals_the_reference_make_clump_geo() {
    let reference = reference();
    for (key, segments, cards) in [("2_1", NEAR_SEGMENTS, CLUMP_CARDS), ("1_1", MID_SEGMENTS, CLUMP_CARDS), ("3_3", 3, 3)] {
        let want = &reference["geo"][key];
        let got = clump_geometry(segments, cards);
        assert_close(&flat3(&got.positions), &numbers(&want["position"]), 1e-6, &format!("{key} position"));
        assert_close(&flat3(&got.normals), &numbers(&want["normal"]), 1e-6, &format!("{key} normal"));
        let uvs: Vec<f64> = got.uvs.iter().flatten().map(|value| f64::from(*value)).collect();
        assert_close(&uvs, &numbers(&want["uv"]), 1e-6, &format!("{key} uv"));
        let indices: Vec<f64> = got.indices.iter().map(|index| f64::from(*index)).collect();
        assert_eq!(indices, numbers(&want["index"]), "{key} index");
    }
}

#[test]
fn the_near_and_mid_lods_differ_in_segments_only() {
    let near = clump_geometry(NEAR_SEGMENTS, CLUMP_CARDS);
    let mid = clump_geometry(MID_SEGMENTS, CLUMP_CARDS);
    assert_eq!((near.indices.len(), near.positions.len()), (12, 6));
    assert_eq!((mid.indices.len(), mid.positions.len()), (6, 4));
}

#[test]
fn the_blade_table_follows_the_reference_painter_order() {
    let blades = clump_blades();
    assert_eq!(blades.len(), CLUMP_BLADES);
    assert!(blades.windows(2).all(|pair| pair[0].height <= pair[1].height));
    assert!(blades.iter().all(|blade| (0.1..=0.9).contains(&blade.base_x) && (0.5..=0.98).contains(&blade.height) && (0.62..=1.0).contains(&blade.shade)));
}

#[test]
fn the_baked_clump_texture_equals_the_reference_polygons_away_from_edges() {
    let reference = reference();
    let bytes = bake_clump_mips();
    let probes = reference["probes"].as_array().unwrap();
    let painted = probes.iter().filter(|probe| probe[2].as_f64().unwrap() > 0.0).count();
    assert!(painted >= 30, "{painted} painted probes");
    for probe in probes {
        let (x, y, want) = (probe[0].as_u64().unwrap() as usize, probe[1].as_u64().unwrap() as usize, probe[2].as_f64().unwrap());
        let got = f64::from(bytes[y * CLUMP_TEX_SIZE + x]);
        assert!((got - want).abs() <= 2.0, "pixel ({x}, {y}): got {got} want {want}");
    }
}

#[test]
fn the_clump_texture_carries_a_full_mip_chain() {
    let bytes = bake_clump_mips();
    let expected: usize = (0..CLUMP_MIP_LEVELS).map(|level| (CLUMP_TEX_SIZE >> level).pow(2)).sum();
    assert_eq!(bytes.len(), expected);
    let mean = |slice: &[u8]| slice.iter().map(|value| f64::from(*value)).sum::<f64>() / slice.len() as f64;
    let top = CLUMP_TEX_SIZE * CLUMP_TEX_SIZE;
    assert!((mean(&bytes[..top]) - mean(&bytes[top..top + top / 4])).abs() < 0.5);
    assert!(mean(&bytes[..top]) > 5.0);
}

#[test]
fn the_params_block_keeps_the_wgsl_layout() {
    let look = GrassLook { wind_origin: Vec2::new(3.0, 4.0), ..GrassLook::default() };
    let environment = VegEnvironment { time_s: 8.0, wind_strength: 2.0, ..VegEnvironment::default() };
    let bytes = grass_params_bytes(&look, &environment, &VegCullSettings::default().grass);
    assert_eq!(bytes.len(), GRASS_PARAMS_BYTES);
    let words: Vec<f32> = bytes.chunks_exact(4).map(|word| f32::from_le_bytes(word.try_into().unwrap())).collect();
    assert_eq!(words[..18], [1.0, 0.0, 0.0, 2.8, 0.0, 0.0, 1.0, 0.5, 3.0, 4.0, 0.8, 0.6, 80.0, 16.0, 5.0, 2.268, 1.176, 0.75]);
    for (got, want) in words[18..22].iter().zip([4.6, 4.4, 0.56, 0.42]) {
        assert!((got - want).abs() < 1e-6, "{:?}", &words[18..]);
    }
    assert_eq!(words[22..], [0.0, 0.0]);
}

#[test]
fn a_late_world_clock_keeps_the_wind_of_the_blades_exact() {
    let look = GrassLook::default();
    let settings = VegCullSettings::default().grass;
    let words = |whole_s: f64, time_s: f32| -> Vec<u8> { grass_params_bytes(&look, &VegEnvironment { whole_s, time_s, ..VegEnvironment::default() }, &settings) };
    let float = |bytes: &[u8], word: usize| f64::from(f32::from_le_bytes(bytes[word * 4..word * 4 + 4].try_into().unwrap()));
    let cell = |bytes: &[u8], word: usize| f64::from(i32::from_le_bytes(bytes[word * 4..word * 4 + 4].try_into().unwrap()));
    let year = 3600.0 * 24.0 * 365.0;
    let (before, after) = (words(year, 0.0), words(year, 0.016));
    for (word, speed) in [(3, 1.4), (18, 2.3), (19, 2.2)] {
        let step = (float(&after, word) - float(&before, word)).rem_euclid(TAU);
        assert!((step - 0.016 * 0.25 * speed).abs() < 1e-5, "word {word} moved {step}");
    }
    for (axis, direction) in [0.8, 0.6].into_iter().enumerate() {
        let carried = |bytes: &[u8]| cell(bytes, 22 + axis) + float(bytes, 20 + axis);
        assert!((carried(&before) - year * 0.25 * 0.35 * direction).abs() < 0.1);
        assert!((carried(&after) - carried(&before) - 0.016 * 0.25 * 0.35 * direction).abs() < 1e-6);
    }
}

#[test]
fn the_clump_and_meshes_are_built_off_the_main_thread() {
    guard::mark_main_thread();
    let built = bevy::tasks::block_on(AsyncComputeTaskPool::get_or_init(Default::default).spawn(async { build_assets().await.clump.data.map(|data| data.len()) }));
    assert!(built.is_some());
    assert_eq!(guard::builds_on_main_thread(), 0);
}

#[test]
fn the_trimmed_clump_keeps_every_texel_that_can_pass_the_alpha_test() {
    let mips = bake_clump_mips();
    let extent = clump_pass_extent(&mips);
    println!("CLUMP_EXTENT {extent}");
    assert!(extent > 0.0 && extent < 0.5, "the clump trims to {extent}");
    let (mut at, mut side) = (0, CLUMP_TEX_SIZE);
    loop {
        let level = &mips[at..at + side * side];
        for row in 0..side {
            for column in 0..side {
                if f32::from(level[row * side + column]) / 255.0 * 1.25 * 0.92 >= 0.599 {
                    assert!(((column + 1) * (CLUMP_TEX_SIZE / side)) as f32 / CLUMP_TEX_SIZE as f32 <= extent, "level side {side} column {column} passes outside {extent}");
                }
            }
        }
        at += side * side;
        if side == 1 {
            break;
        }
        side /= 2;
    }
    let original = clump_geometry(NEAR_SEGMENTS, CLUMP_CARDS);
    let mut trimmed = original.clone();
    trim_clump_geometry(&mut trimmed, extent);
    assert_eq!((trimmed.indices.clone(), trimmed.positions.len()), (original.indices.clone(), original.positions.len()));
    for ((position, uv), (before, before_uv)) in trimmed.positions.iter().zip(&trimmed.uvs).zip(original.positions.iter().zip(&original.uvs)) {
        assert_eq!((position[1], uv[1]), (before[1], before_uv[1]));
        assert!((position[0] - (uv[0] - 0.5)).abs() < 1e-6 && uv[0] <= extent.max(before_uv[0].min(extent)));
    }
    let mut whole = original.clone();
    trim_clump_geometry(&mut whole, 1.0);
    assert_eq!(whole, original);
}
