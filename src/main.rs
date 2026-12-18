use bevy_jayzee::{engine_check, osdt_gen, s1};
#[cfg(test)]
mod rts;
#[cfg(test)]
mod camera_rig;
mod offscreen;
mod features;
mod features_ecs;
#[cfg(test)]
mod fire_stage_map;
#[cfg(test)]
mod fire_terrain;
#[cfg(test)]
mod flight_model;
#[cfg(test)]
mod fx_program;
mod glb;
mod height;
#[cfg(test)]
mod hitscan;
#[cfg(test)]
mod character;
#[cfg(test)]
mod chart_transfer;
#[cfg(test)]
mod field_lattice;
#[cfg(test)]
mod field_layers;
#[cfg(test)]
mod field_paint;
#[cfg(test)]
mod height_delta;
#[cfg(test)]
mod press_router;
#[cfg(test)]
mod terrain_grid_sample;
#[cfg(test)]
mod lattice_surface;
mod rock_shapes;
#[cfg(test)]
mod spline_carve;
#[cfg(test)]
mod terrain_marks;
#[cfg(test)]
mod chart_reexpress;
#[cfg(test)]
mod terrain_config;
#[cfg(test)]
mod spawn_clearance;
#[cfg(test)]
mod field_names;
mod rock_tri_table;
#[cfg(test)]
mod canonical_json;
#[cfg(test)]
mod fnv1a;
#[cfg(test)]
mod terrain_mesh_surface;
#[cfg(test)]
mod tps_game;
#[cfg(test)]
mod world_name;
#[cfg(test)]
mod baked_field_load;
#[cfg(test)]
mod game_rules;
#[cfg(test)]
mod chart_anchor;
#[cfg(test)]
mod chart_reanchor_policy;
#[cfg(test)]
mod hud_overlay;
#[cfg(test)]
mod chart_reanchor_service;
#[cfg(test)]
mod chart_local_point;
mod cave_sdf;
#[cfg(test)]
mod biome_override;
#[cfg(test)]
mod brush_stroke;
#[cfg(test)]
mod brush_result;
#[cfg(test)]
mod climate_cache;
#[cfg(test)]
mod player_bodies;
#[cfg(test)]
mod hud;
#[cfg(test)]
mod terrain_physics;
#[cfg(test)]
mod terrain_stream;
mod globe;
mod gltf_check;
mod png_check;
mod basisu;
mod css_anim;
mod bench;
mod bench_host;
mod bench_planet;
mod frame_clock;
mod render_stats;
mod runtime;
mod script;
mod spec;
mod texture_quality;
mod tree;
mod ui_html;
mod viewer;
mod viewer_world;
mod planet_lod;
mod planet_poses;
mod planet_assets;
mod planet_scene;
mod refusal;
mod planet_material;
mod planet_sky;
mod planet_veg;
mod planet_water;
mod world;
mod js_math;
mod vec3;
#[cfg(test)]
#[cfg(test)]
mod testkit;

fn exit_when_no_gpu_adapter() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.to_string().contains("Unable to find a GPU") {
            eprintln!("bevy-jayzee: no GPU adapter was found, so the renderer cannot start. Check the graphics driver (on Linux, the Vulkan ICD files) and run again. Exit status 3.");
            std::process::exit(3);
        }
        default_hook(info);
    }));
}

fn default_launch() -> Vec<String> {
    let world = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/spec-world");
    ["viewer".to_string(), world.display().to_string(), "globe".to_string()].into()
}

fn main() {
    exit_when_no_gpu_adapter();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        args = default_launch();
    }
    let number = |index: usize, fallback: usize| {
        args.get(index)
            .and_then(|value| value.parse().ok())
            .unwrap_or(fallback)
    };
    match args.first().map(String::as_str) {
        Some("duel-s1") => std::process::exit(s1::run_all()),
        Some("duel-routes") => std::process::exit(bevy_jayzee::games::duel_routes::witness::run_all()),
        Some("mapexport") => std::process::exit(bevy_jayzee::osdt_data::cli(args.get(1..).unwrap_or(&[]))),
        Some("moba-witness") => std::process::exit(bevy_jayzee::games::moba::witness::run_all()),
        Some("bota-witness") => std::process::exit(bevy_jayzee::games::moba::witness::run_bota_all()),
        Some("mapgen") => {
            if let Err(error) = osdt_gen::cli(&args[1..]) {
                eprintln!("{error:#}");
                std::process::exit(1);
            }
        }
        Some("engine-check") => std::process::exit(engine_check::run_all()),
        Some("bench") => bench::run(number(1, 2000), number(2, 300)),
        Some("bench-phases") => bench::phases(number(1, 500), number(2, 300)),
        Some("bench-schedules") => bench::schedules(number(1, 500), number(2, 300)),
        Some("bench-passes") => bench_planet::passes_main(),
        Some("bench-planet") => {
            let verdict = bench_planet::run(number(1, usize::MAX), number(2, bench_planet::IDLE_FRAMES));
            if verdict != bench_planet::Verdict::Pass {
                std::process::exit(verdict.exit_code());
            }
        }
        Some("det") => {
            if !bench::det(number(1, 2000), number(2, 300)) {
                std::process::exit(1);
            }
        }
        Some("world") => {
            let directory = args.get(1).map(String::as_str).unwrap_or(".");
            let place = args.get(2).map(String::as_str);
            let ticks = number(3, 120);
            if let Err(error) = world::run(directory, place, ticks) {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        Some("bake-terrain") => {
            let directory = args.get(1).map(String::as_str).unwrap_or(".");
            let Some(place) = args.get(2).map(String::as_str) else {
                eprintln!("usage: bevy-jayzee bake-terrain <dir> <place>");
                std::process::exit(2);
            };
            match world::bake_terrain(directory, place) {
                Ok(path) => println!("{{\"kind\":\"terrain-bake\",\"path\":{:?}}}", path.display().to_string()),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            }
        }
        Some("gltf-check") => {
            let directory = args.get(1).map(String::as_str).unwrap_or("/workspace/neon-syndicates/assets/cdn");
            let project = args.get(2).map(String::as_str);
            let target = match args.get(3) {
                None => basisu::TextureTarget::Bc7,
                Some(name) => match basisu::TextureTarget::from_name(name) {
                    Some(target) => target,
                    None => {
                        eprintln!("usage: bevy-jayzee gltf-check <dir> [project] [rgba8|bc7|etc2|astc4x4]");
                        std::process::exit(2);
                    }
                },
            };
            if !gltf_check::run(directory, project, target) {
                std::process::exit(1);
            }
        }
        Some("texture-quality") => {
            let directory = args.get(1).map(String::as_str).unwrap_or("/workspace/neon-syndicates/assets/cdn");
            if !texture_quality::run(directory) {
                std::process::exit(1);
            }
        }
        Some("viewer") => {
            let directory = args.get(1).map(String::as_str).unwrap_or("testdata/spec-world");
            let place = args.get(2).map(String::as_str);
            let report = viewer::browser_report_path(directory, place);
            if let Err(error) = std::fs::write(&report, generate_static_report(directory, place)) {
                eprintln!("{error}");
                std::process::exit(1);
            }
            if let Err(error) = viewer::run(directory, place) {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        Some("web") => {
            let directory = args.get(1).map(String::as_str).unwrap_or("testdata/spec-world");
            let place = args.get(2).map(String::as_str);
            let report = viewer::browser_report_path(directory, place);
            if let Err(error) = std::fs::write(&report, generate_static_report(directory, place)) {
                eprintln!("{error}");
                std::process::exit(1);
            }
            println!("{{\"kind\":\"web-report\",\"path\":\"{}\"}}", report);
        }
        _ => {
            eprintln!("usage: bevy-jayzee <bench [bodies] [ticks] | bench-phases [bodies] [ticks] | bench-planet [path-frames] [idle-frames] | det [bodies] [ticks] | world <dir> [place] [ticks] | viewer <dir> [place] | web <dir> [place] | bake-terrain <dir> <place> | gltf-check <dir> [project] | server | client>");
            std::process::exit(2);
        }
    }
}

fn generate_static_report(directory: &str, place: Option<&str>) -> String {
    let tree = match tree::WorldTree::load(std::path::Path::new(directory)) {
        Ok(tree) => tree,
        Err(error) => return serde_json::json!({ "kind": "viewer-status", "error": error }).to_string(),
    };
    let name = place
        .map(str::to_string)
        .or(tree.config.default_place.clone())
        .or_else(|| tree.places.keys().next().cloned())
        .unwrap_or_else(|| "world".to_string());
    let objects = tree.places.get(&name).map(|place| place.objects.len()).unwrap_or(0);
    serde_json::json!({
        "kind": "viewer-status",
        "title": format!("bevy-jayzee browser report — {name}"),
        "directory": directory,
        "place": name,
        "objects": objects,
        "meshes": objects + 1,
        "lights": 1,
        "camera": [12.0, 10.0, 18.0],
        "renderer": "Bevy native window + Bevy WebGPU WASM browser app",
        "nativeDepth": {
            "ecs": "world/runtime/features_ecs.rs systems and components",
            "scriptBridge": "rquickjs API boundary",
            "render": "bevy_window, bevy_winit, bevy_render, bevy_core_pipeline, bevy_pbr, bevy_ui"
        },
        "wasm": { "built": true, "renderer": "Bevy 0.20 WebGPU WASM", "output": "web/wasm/", "url": "http://127.0.0.1:8092/web/wasm/" }
    }).to_string()
}

#[cfg(test)]
mod default_launch_tests {
    use super::default_launch;
    use crate::globe::GlobeWorld;
    use crate::tree::WorldTree;
    use std::path::Path;

    #[test]
    fn the_default_launch_is_the_preset_planet_from_any_working_directory() {
        let launch = default_launch();
        assert_eq!(launch[0], "viewer");
        assert!(Path::new(&launch[1]).is_absolute(), "the world path depends on the working directory");
        let tree = WorldTree::load(Path::new(&launch[1])).expect("the default world loads");
        let place = tree.places.get(&launch[2]).expect("the default place exists");
        assert!(place.config.extra.contains_key("globe"), "the default place has no globe");
        let launched = GlobeWorld::from_value(place.config.extra.get("globe"));
        let preset = GlobeWorld::default();
        assert_eq!((launched.radius, launched.seed, launched.max_level, launched.anchor_dir), (preset.radius, preset.seed, preset.max_level, preset.anchor_dir));
        let radius = f64::from(preset.radius);
        assert_eq!(launched.planet.relief(radius), preset.planet.relief(radius));
    }
}
