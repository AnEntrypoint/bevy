pub mod gpu;
pub mod grid;
pub mod material;
pub mod place;
pub mod posts;
pub mod scene;

#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod twin;

pub use grid::SoftTier;
pub use scene::{SoftPusher, SoftPushers, SoftScene};

use crate::globe::GlobeWorld;
use crate::planet_living::messages::Happened;
use crate::planet_living::{Living, LivingSet};
use bevy::prelude::*;

pub struct SoftPlugin {
    pub tier: SoftTier,
}

impl SoftPlugin {
    pub fn asked(query: impl Fn(&str) -> Option<String>) -> Option<SoftPlugin> {
        let tier = query("softtier").and_then(|name| SoftTier::named(&name)).unwrap_or_default();
        (query("soft").as_deref() != Some("0")).then_some(SoftPlugin { tier })
    }
}

impl Plugin for SoftPlugin {
    fn build(&self, app: &mut App) {
        gpu::build(app, self.tier);
        material::build(app);
        let planter = scene::planter_of(app.world().resource::<GlobeWorld>());
        app.insert_resource(SoftScene::new(self.tier, planter))
            .init_resource::<SoftPushers>()
            .add_message::<Happened>()
            .add_systems(
                Update,
                (scene::look_around, scene::seat_things, scene::feel_blows, scene::drive_seats).chain().in_set(LivingSet::Place).run_if(resource_exists::<Living>),
            );
    }
}
