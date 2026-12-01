use bevy::prelude::*;

use crate::engine::bots::Bots;
use super::lobby::Lobby;

pub fn sync_bots(lobby: Res<Lobby>, mut bots: ResMut<Bots>) {
    if lobby.is_changed() {
        bots.sync(&lobby.bot_seats());
    }
}
