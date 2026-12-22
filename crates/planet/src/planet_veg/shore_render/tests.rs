use super::*;
use crate::planet_sky::air::tests::validate;
use crate::planet_veg::gpu::bands::SHORE_BANDS;

#[test]
fn the_shore_shader_validates_and_has_every_entry_its_materials_name() {
    let config = VegGpuConfig::default().with_life();
    let module = validate("shore", &shore_source(&config));
    let entries: Vec<&str> = module.entry_points.iter().map(|entry| entry.name.as_str()).collect();
    for class in 0..SHORE_BANDS.len() as u32 {
        for far in [false, true] {
            let material = material(class, far);
            assert!(entries.contains(&material.vertex_entry) && entries.contains(&material.fragment_entry), "class {class} far {far}: {entries:?}");
        }
    }
}

#[test]
fn the_shore_classes_and_the_bands_line_up() {
    assert_eq!(CONTACT_SHADE as usize + 1, SHORE_BANDS.len());
    assert_eq!(VegGpuConfig::default().rock_base(), super::super::shore::FIRST_CLASS);
    let tiered: Vec<u32> = (0..SHORE_BANDS.len() as u32).filter(|class| SHORE_BANDS[*class as usize].far).collect();
    assert_eq!(tiered, (PALM..CREEPER).collect::<Vec<_>>());
}
