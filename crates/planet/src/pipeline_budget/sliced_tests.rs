use bevy::asset::AssetId;
use bevy::asset::uuid::Uuid;
use bevy::render::render_resource::{ShaderLookup, SlicedShaderCache};
use bevy::shader::{Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ValidateShader};
use std::cell::Cell;

type LoadModule = fn(&(), ShaderCacheSource, &ValidateShader) -> Result<String, ShaderCacheError>;

fn id(n: u128) -> AssetId<Shader> {
    AssetId::Uuid { uuid: Uuid::from_u128(n) }
}

fn text(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<String, ShaderCacheError> {
    match source {
        ShaderCacheSource::Wgsl(text) => Ok(text),
        ShaderCacheSource::SpirV(_) => panic!("the shaders are text"),
    }
}

fn shaders() -> [(AssetId<Shader>, Shader); 3] {
    let shared = "struct Glow { warmth: f32, }\nfn scale(x: f32) -> f32 { let twice = x * 2.0; return twice; }\nfn unused() -> f32 { return 9.0; }\n";
    let light = "import made::shared::{scale, Glow};\nfn brighten(x: f32) -> f32 { var glow: Glow; glow.warmth = 0.1; return scale(x) + glow.warmth; }\n";
    let root = "import made::light::brighten;\nimport made::shared::scale;\n@fragment\nfn fragment() -> @location(0) vec4<f32> {\n    var value = scale(f32(constants::STEPS));\n    @if(BRIGHT) { value = brighten(value); }\n    return vec4<f32>(value);\n}\n";
    [
        (id(1), Shader::from_wesl(shared, "embedded://made/shared.wesl")),
        (id(2), Shader::from_wesl(light, "embedded://made/light.wesl")),
        (id(3), Shader::from_wesl(root, "embedded://made/root.wesl")),
    ]
}

fn variants() -> [Vec<ShaderDefVal>; 3] {
    [
        vec![ShaderDefVal::Bool("BRIGHT".into(), true), ShaderDefVal::Int("STEPS".into(), 3)],
        vec![ShaderDefVal::Bool("BRIGHT".into(), false), ShaderDefVal::UInt("STEPS".into(), 4)],
        vec![ShaderDefVal::Bool("BRIGHT".into(), true), ShaderDefVal::Int("STEPS".into(), 3)],
    ]
}

fn lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    lines.sort_unstable();
    lines
}

fn caches() -> (SlicedShaderCache<String, ()>, ShaderCache<String, ()>) {
    let mut caches = (SlicedShaderCache::new((), text as LoadModule), ShaderCache::new((), text));
    for (id, shader) in shaders() {
        caches.0.set_shader(id, shader.clone());
        caches.1.set_shader(id, shader);
    }
    caches
}

#[test]
fn variants_from_one_parse_are_the_text_the_plain_cache_composes() {
    let (mut sliced, mut plain) = caches();
    for defs in variants() {
        let made = sliced.get(0, id(3), &defs).unwrap();
        let wanted = plain.get(0, id(3), &defs).unwrap();
        assert!(wanted.contains("fn fragment"), "{wanted}");
        assert_eq!(lines(&made), lines(&wanted));
    }
    assert_eq!(sliced.parsed_modules(), 3);
}

#[test]
fn a_sliced_composition_rests_between_its_modules_and_makes_the_same_text() {
    let (mut sliced, mut plain) = caches();
    let [defs, ..] = variants();
    let Ok(ShaderLookup::Compose(job)) = sliced.look_up(0, id(3), &defs) else { panic!("nothing is composed yet") };
    let rests = Cell::new(0);
    let rest = || {
        rests.set(rests.get() + 1);
        std::future::ready(())
    };
    let composed = bevy::tasks::block_on(job.compose_in_slices(&rest));
    let made = sliced.settle(0, &job, composed).unwrap();
    assert!(rests.get() >= 6, "three modules rested {} times", rests.get());
    assert_eq!(lines(&made), lines(&plain.get(0, id(3), &defs).unwrap()));
    assert!(matches!(sliced.look_up(1, id(3), &defs), Ok(ShaderLookup::Ready(_))));
    assert!(sliced.set_shader(id(1), shaders()[0].1.clone()).contains(&1), "a pipeline must follow the modules its shader imports");
}

#[test]
fn a_composition_that_outlived_its_sources_is_asked_for_again() {
    let (mut sliced, _) = caches();
    let [defs, ..] = variants();
    let Ok(ShaderLookup::Compose(job)) = sliced.look_up(0, id(3), &defs) else { panic!("nothing is composed yet") };
    let composed = job.compose();
    sliced.set_shader(id(1), Shader::from_wesl("struct Glow { warmth: f32, }\nfn scale(x: f32) -> f32 { return x * 7.0; }\n", "embedded://made/shared.wesl"));
    assert!(matches!(sliced.settle(0, &job, composed), Err(ShaderCacheError::ShaderImportNotYetAvailable)));
    assert!(sliced.get(0, id(3), &defs).unwrap().contains("7.0"));
}

#[test]
fn a_shader_whose_import_is_missing_waits_for_it() {
    let mut sliced = SlicedShaderCache::new((), text as LoadModule);
    let [shared, light, root] = shaders();
    sliced.set_shader(light.0, light.1);
    sliced.set_shader(root.0, root.1);
    let [defs, ..] = variants();
    assert!(matches!(sliced.get(0, id(3), &defs), Err(ShaderCacheError::ShaderImportNotYetAvailable)));
    sliced.set_shader(shared.0, shared.1);
    assert!(sliced.get(0, id(3), &defs).is_ok());
}
