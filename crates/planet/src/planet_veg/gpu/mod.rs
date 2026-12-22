pub mod bands;
pub mod buffers;
pub mod cull;
pub mod draw;
pub mod reach;
pub mod store;

use bevy::core_pipeline::core_3d::{OpaquePassAppends, main_opaque_pass_3d};
use bevy::core_pipeline::schedule::{Core3d, camera_driver};
use bevy::pbr::main_transmissive_pass_3d;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponentPlugin;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::render_resource::SpecializedMeshPipelines;
use bevy::render::renderer::RenderGraph;
use bevy::render::{GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems};

use crate::planet_sky::air::{self, PlanetAirPlugin};
use buffers::{VegBounds, VegGpuConfig, apply_bounds, apply_frame};
use cull::{CULL_SHADER, CULL_SHADER_PATH, CULL_STATS_SHADER, CULL_STATS_SHADER_PATH, VegCullSettings, VegWitness, append_cull, init_cull, poll_draws, poll_stats, prepare_cull, run_cull};
use draw::{VegCamera, VegDrawPipeline, VegDrawSet, VegEnvironment, VegMaterialGroups, init_draw, prepare_draws, render_vegetation};
use store::{VegFrame, VegStore, publish_frame};

#[derive(Default)]
pub struct VegGpuPlugin {
    pub config: VegGpuConfig,
}

impl Plugin for VegGpuPlugin {
    fn build(&self, app: &mut App) {
        let config = if air::enabled() && !self.config.living { self.config.clone().with_life() } else { self.config.clone() };
        if config.living {
            PlanetAirPlugin::ensure(app);
        }
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<bevy::shader::Shader>>() {
            for (handle, stats, path) in [(CULL_SHADER, false, CULL_SHADER_PATH), (CULL_STATS_SHADER, true, CULL_STATS_SHADER_PATH)] {
                let _ = shaders.insert(handle.id(), bevy::shader::Shader::from_wgsl(if config.living { cull::living_cull_source(stats, &config) } else { cull::cull_source(stats) }, path));
            }
        }
        let witness = VegWitness::default();
        app.insert_resource(config.clone())
            .insert_resource(VegStore::new(&config))
            .insert_resource(witness.clone())
            .init_resource::<VegFrame>()
            .init_resource::<VegCullSettings>()
            .init_resource::<VegBounds>()
            .init_resource::<VegEnvironment>()
            .add_plugins((
                ExtractResourcePlugin::<VegFrame>::default(),
                ExtractResourcePlugin::<VegCullSettings>::default(),
                ExtractResourcePlugin::<VegBounds>::default(),
                ExtractResourcePlugin::<VegEnvironment>::default(),
                ExtractComponentPlugin::<VegCamera>::default(),
                ExtractComponentPlugin::<VegDrawSet>::default(),
            ))
            .add_systems(PostUpdate, publish_frame);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, cull::follow_inspector);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(config)
            .insert_resource(witness)
            .init_resource::<VegMaterialGroups>()
            .init_resource::<reach::VegReach>()
            .init_gpu_resource::<SpecializedMeshPipelines<VegDrawPipeline>>()
            .add_systems(RenderStartup, (init_cull, init_draw).chain().after(air::create_air_buffer))
            .add_systems(Render, (apply_frame, apply_bounds, poll_stats, poll_draws).in_set(RenderSystems::Prepare))
            .add_systems(Render, prepare_cull.in_set(RenderSystems::PrepareResources))
            .add_systems(Render, prepare_draws.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(RenderGraph, run_cull.before(camera_driver))
            .add_systems(Core3d, render_vegetation.run_if(draw::drawn_in_own_pass).after(main_opaque_pass_3d).before(main_transmissive_pass_3d))
            .init_resource::<OpaquePassAppends>();
        render_app.world_mut().resource_mut::<OpaquePassAppends>().add(0, draw::append_vegetation);
        render_app.init_resource::<bevy::pbr::ComputePassAppends>();
        render_app.world_mut().resource_mut::<bevy::pbr::ComputePassAppends>().add(0, append_cull);
    }
}

#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod twin;
