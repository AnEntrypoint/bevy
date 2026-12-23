use std::sync::atomic::{AtomicU64, Ordering};

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};

const PUBLISH_FRAMES: u32 = 30;

static UPDATE_MICROS: AtomicU64 = AtomicU64::new(0);

#[derive(Resource)]
struct Split {
    began: Instant,
    window: Instant,
    frames: u32,
    pump_ms: f64,
    systems_ms: f64,
}

impl Default for Split {
    fn default() -> Self {
        let now = Instant::now();
        Self { began: now, window: now, frames: 0, pump_ms: 0.0, systems_ms: 0.0 }
    }
}

#[derive(Resource, Clone, Copy)]
struct UpdateBegan(Instant);

#[cfg(feature = "planet")]
mod planet {
    use bevy::prelude::World;
    use jayzee_planet::frame_clock;
    use jayzee_planet::planet_lod::stream::PlanetLodStats;
    use jayzee_planet::planet_lod::yield_slice;

    const PLANET_SECTIONS: usize = 11;

    pub fn is_on(world: &World) -> bool {
        world.contains_resource::<PlanetLodStats>()
    }

    pub fn pump_ms() -> f64 {
        yield_slice::last_frame().1
    }

    pub fn systems_ms() -> f64 {
        frame_clock::totals_ms()[..PLANET_SECTIONS].iter().sum()
    }
}

#[cfg(not(feature = "planet"))]
mod planet {
    use bevy::prelude::World;

    pub fn is_on(_world: &World) -> bool {
        false
    }

    pub fn pump_ms() -> f64 {
        0.0
    }

    pub fn systems_ms() -> f64 {
        0.0
    }
}

pub struct FrameSplitPlugin;

impl Plugin for FrameSplitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Split>().add_systems(First, begin_update).add_systems(Last, publish_split);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, extract_began).add_systems(Render, end_update.in_set(RenderSystems::Cleanup));
        }
    }
}

fn begin_update(mut split: ResMut<Split>) {
    split.began = Instant::now();
}

fn extract_began(mut commands: Commands, split: Extract<Res<Split>>) {
    commands.insert_resource(UpdateBegan(split.began));
}

fn end_update(began: Option<Res<UpdateBegan>>) {
    if let Some(began) = began {
        UPDATE_MICROS.fetch_add(began.0.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
}

fn publish_split(world: &mut World) {
    let on = planet::is_on(world);
    let mut split = world.resource_mut::<Split>();
    split.frames += 1;
    if on {
        split.pump_ms += planet::pump_ms();
    }
    if split.frames < PUBLISH_FRAMES {
        return;
    }
    let frames = f64::from(split.frames);
    let window_ms = split.window.elapsed().as_secs_f64() * 1000.0;
    let systems_ms = planet::systems_ms();
    let update_ms = UPDATE_MICROS.swap(0, Ordering::Relaxed) as f64 / 1000.0;
    let hundredths = |ms: f64| (ms * 100.0).round() / 100.0;
    let text = serde_json::json!({
        "planet": on,
        "fps": hundredths(frames * 1000.0 / window_ms.max(1.0)),
        "frameMs": hundredths(window_ms / frames),
        "updateMs": hundredths(update_ms / frames),
        "planetMs": { "systems": hundredths((systems_ms - split.systems_ms) / frames), "pump": hundredths(split.pump_ms / frames) },
    })
    .to_string();
    split.window = Instant::now();
    split.frames = 0;
    split.pump_ms = 0.0;
    split.systems_ms = systems_ms;
    if let Some(body) = web_sys::window().and_then(|window| window.document()).and_then(|document| document.body()) {
        let _ = body.dataset().set("frameSplit", &text);
    }
}
