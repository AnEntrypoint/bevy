use bevy::app::MainScheduleOrder;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::PipelineMakers;
use jayzee_planet::pipeline_budget::{PipelineBudgetPlugin, RecordShaderKeys, warm_in_play};
use jayzee_planet::planet_lod::yield_slice;

const PLANET_MAP_KEYS: &str = include_str!("shader_keys.txt");
const BARE_MAP_KEYS: &str = include_str!("shader_keys_bare.txt");
const PUMP_FLOOR_MS: f64 = 1.0;
const FIRST_VIEW_PUMP_FLOOR_MS: f64 = 3.0;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PumpFrame;

pub fn asked(name: &str) -> Option<String> {
    let search = web_sys::window().and_then(|window| window.location().search().ok()).unwrap_or_default();
    web_sys::UrlSearchParams::new_with_str(&search).ok().and_then(|query| query.get(name))
}

pub struct ShaderWarmPlugin {
    pub planet: bool,
}

impl Plugin for ShaderWarmPlugin {
    fn build(&self, app: &mut App) {
        let recording = asked("recordshaders").as_deref() == Some("1");
        yield_slice::configure_pump(false, PUMP_FLOOR_MS, false);
        yield_slice::set_first_view_floor(FIRST_VIEW_PUMP_FLOOR_MS);
        app.world_mut().resource_mut::<MainScheduleOrder>().insert_before(First, PumpFrame);
        app.add_systems(PumpFrame, yield_slice::pump_frame_begin).add_plugins(PipelineBudgetPlugin {
            prewarm_keys: "",
            publish_misses: recording,
            makers: Some(PipelineMakers { render: wgpu::create_render_pipeline_elsewhere, compute: wgpu::create_compute_pipeline_elsewhere }),
        });
        warm_in_play(app, if self.planet { PLANET_MAP_KEYS } else { BARE_MAP_KEYS });
        if recording {
            app.sub_app_mut(RenderApp).insert_resource(RecordShaderKeys);
        }
    }
}
