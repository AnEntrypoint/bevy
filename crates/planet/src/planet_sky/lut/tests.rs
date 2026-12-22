use super::*;
use crate::planet_lod::guard::{builds_on_main_thread, mark_main_thread};

const HALF_RELATIVE_ERROR: f32 = 1.0 / 2048.0;

#[test]
fn half_conversion_matches_the_ieee_binary16_values() {
    let cases: [(f32, u16); 9] = [
        (0.0, 0x0000),
        (1.0, 0x3c00),
        (0.5, 0x3800),
        (-2.0, 0xc000),
        (65504.0, 0x7bff),
        (65520.0, 0x7c00),
        (6.1035156e-5, 0x0400),
        (5.9604645e-8, 0x0001),
        (0.333_333_34, 0x3555),
    ];
    for (value, bits) in cases {
        assert_eq!(half_bits(value), bits, "{value}");
    }
    assert_eq!(half_bits(1.0 + 1.0 / 2048.0), 0x3c00, "ties round to even");
    assert_eq!(half_bits(1.0 + 3.0 / 2048.0), 0x3c02, "ties round to even upward");
}

#[test]
fn every_baked_value_survives_the_half_float_upload_within_half_precision() {
    let baked = baked();
    let (transmittance, scattering) = baked.images();
    let check = |image: &Image, expected: Vec<f32>| {
        let data = image.data.as_ref().unwrap();
        assert_eq!(data.len(), expected.len() * 2);
        for (chunk, want) in data.chunks_exact(2).zip(&expected) {
            let got = half_value(u16::from_le_bytes([chunk[0], chunk[1]]));
            let tolerance = want.abs() * HALF_RELATIVE_ERROR + 6.0e-8;
            assert!((got - want).abs() <= tolerance, "{got} against {want}");
        }
    };
    check(&transmittance, baked.transmittance.data.chunks_exact(3).flat_map(|texel| [texel[0], texel[1], texel[2], 1.0]).collect());
    check(&scattering, baked.scattering.data.clone());
}

#[test]
fn the_images_have_the_reference_sizes_formats_views_and_samplers() {
    let (transmittance, scattering) = baked().images();
    assert_eq!((transmittance.width(), transmittance.height(), transmittance.texture_descriptor.size.depth_or_array_layers), (256, 128, 1));
    assert_eq!((scattering.width(), scattering.height(), scattering.texture_descriptor.size.depth_or_array_layers), (64, 32, 24));
    for image in [&transmittance, &scattering] {
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba16Float);
        assert!(matches!(&image.sampler, ImageSampler::Descriptor(d) if d.mag_filter == bevy::image::ImageFilterMode::Linear && d.address_mode_u == bevy::image::ImageAddressMode::ClampToEdge));
    }
    assert_eq!(scattering.texture_view_descriptor.as_ref().unwrap().dimension, Some(TextureViewDimension::D2Array));
    assert!(transmittance.texture_view_descriptor.is_none());
}

#[test]
fn the_sampling_source_binds_the_requested_slots_and_leaves_no_token() {
    let source = sampling_source("2", 105, 106, 107);
    assert!(source.contains("@group(2) @binding(105) var atm_transmittance_lut"));
    assert!(source.contains("@group(2) @binding(106) var atm_scattering_lut"));
    assert!(source.contains("@group(2) @binding(107) var atm_lut_sampler"));
    assert!(!source.contains("ATM_LUT_"));
}

#[test]
fn the_shipped_tables_are_the_computed_half_float_tables() {
    let (transmittance, scattering) = baked().half_bytes();
    let computed = [transmittance, scattering].concat();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/planet_sky/atmosphere_luts_half.bin");
    if std::env::var_os("BAKE_ATMOSPHERE_LUTS").is_some() {
        std::fs::write(path, &computed).unwrap();
    }
    assert_eq!(computed.len(), TRANSMITTANCE_BYTES + SCATTERING_BYTES);
    assert!(SHIPPED_LUTS == computed.as_slice(), "the shipped atmosphere tables are stale; rerun with BAKE_ATMOSPHERE_LUTS=1");
}

#[test]
fn the_plugin_inserts_the_shipped_tables_at_startup_without_a_bake() {
    mark_main_thread();
    let builds = builds_on_main_thread();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<Image>().add_plugins(AtmosphereLutPlugin);
    assert!(!app.world_mut().run_system_cached(luts_ready).unwrap());
    app.update();
    let luts = app.world().resource::<AtmosphereLuts>().clone();
    let images = app.world().resource::<Assets<Image>>();
    let (transmittance, scattering) = (images.get(&luts.transmittance).unwrap(), images.get(&luts.scattering).unwrap());
    assert_eq!(transmittance.width(), 256);
    assert_eq!(scattering.texture_descriptor.size.depth_or_array_layers, 24);
    assert_eq!(builds_on_main_thread(), builds, "no table is computed at startup");
    let (transmittance, scattering) = (transmittance.data.clone(), scattering.data.clone());
    assert!(app.world_mut().run_system_cached(luts_ready).unwrap());
    let (want_transmittance, want_scattering) = baked().images();
    assert_eq!(transmittance, want_transmittance.data);
    assert_eq!(scattering, want_scattering.data);
}
