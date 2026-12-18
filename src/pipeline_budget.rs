use bevy::app::App;
use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, PipelineQueuePolicy};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::tasks::AsyncComputeTaskPool;
use std::time::Duration;

pub const CREATE_BUDGET: Duration = Duration::from_micros(7900);

#[derive(Resource, Default)]
pub struct AppReady(pub bool);

pub struct PipelineBudgetPlugin;

impl Plugin for PipelineBudgetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AppReady>();
        let render = app.get_sub_app_mut(RenderApp).expect("the render sub-app");
        render.insert_resource(PipelineQueuePolicy { open: false, budget: Some(CREATE_BUDGET), prepare_elsewhere: true });
        render.add_systems(ExtractSchedule, open_when_ready);
        render.add_systems(Render, prepare_shaders_between_frames.in_set(RenderSystems::Prepare));
    }
}

fn open_when_ready(ready: Extract<Res<AppReady>>, mut policy: ResMut<PipelineQueuePolicy>) {
    if ready.0 {
        policy.open = true;
    }
}

fn prepare_shaders_between_frames(mut cache: ResMut<PipelineCache>, policy: Res<PipelineQueuePolicy>) {
    if !policy.open || !policy.prepare_elsewhere {
        return;
    }
    for preparation in cache.take_shader_preparations() {
        AsyncComputeTaskPool::get().spawn(crate::planet_lod::yield_slice::sliced(async move { preparation.run() })).detach();
    }
}
