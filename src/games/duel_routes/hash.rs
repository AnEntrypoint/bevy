use bevy::prelude::*;

#[derive(Resource, Default, Debug)]
pub struct DuelHashLog {
    pub ticks: Vec<(u32, u64)>,
}
