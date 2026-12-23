pub mod bed;
pub mod chart;
pub mod gpu;
pub mod material;
pub mod pace;
pub mod source;
pub mod swell;
pub mod touch;
pub mod view;
pub mod window;

#[cfg(test)]
mod kernel_tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod twin;

pub use bed::{ShoreObstacle, ShoreObstacles, ShoreSand};
pub use gpu::ShoreTier;
pub use touch::{ShoreBedWindow, ShoreTouch};
pub use window::ShoreState;

use crate::height::Planet;
use crate::planet_lod::origin::StreamHold;
use crate::planet_water::world_clock::WorldClockPlugin;
use bevy::camera::visibility::VisibilitySystems;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use std::sync::Arc;
use material::fit_fields;
use touch::{ShoreInbox, take_messages};
use window::{ShoreGround, ShoreWindow, drive_window, show_window};

pub struct ShorePipelinePlugin {
    pub tier: ShoreTier,
}

impl Plugin for ShorePipelinePlugin {
    fn build(&self, app: &mut App) {
        let sources = match source::sources(&source::far_text()) {
            Ok(sources) => sources,
            Err(reason) => {
                error!("the shore water stays off: {reason}");
                return;
            }
        };
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        let assets = gpu::ShoreAssets::add(app.world_mut(), self.tier);
        gpu::build(app, &sources, &assets);
        material::build(app, &sources);
        let tier = self.tier;
        app.add_systems(PostStartup, move |world: &mut World| material::spawn_drawn(world, tier));
    }
}

pub struct ShorePlugin {
    pub planet: Arc<Planet>,
    pub centre: DVec3,
    pub radius: f64,
    pub tier: ShoreTier,
}

impl Plugin for ShorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ShoreState { stage: "off", ..default() }).add_plugins(ShorePipelinePlugin { tier: self.tier });
        if !app.world().contains_resource::<gpu::ShoreAssets>() {
            return;
        }
        WorldClockPlugin::ensure(app);
        app.insert_resource(ShoreGround { planet: self.planet.clone(), centre: self.centre, radius: self.radius })
            .insert_resource(ShoreWindow::new(self.tier))
            .init_resource::<ShoreSand>()
            .init_resource::<ShoreObstacles>()
            .init_resource::<ShoreInbox>()
            .add_message::<ShoreTouch>()
            .add_message::<ShoreBedWindow>()
            .add_systems(PostUpdate, (take_messages, drive_window.run_if(not(resource_exists::<StreamHold>)), fit_fields, show_window).chain().before(VisibilitySystems::VisibilityPropagate));
    }
}
