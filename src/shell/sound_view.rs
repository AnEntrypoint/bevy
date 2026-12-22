use std::collections::BTreeSet;

use bevy::audio::AudioSource;
use bevy::prelude::*;

use super::match_view::LocalSeat;
use super::panels::Click;
use super::plugin::GameOut;
use super::seam::OutEvent;

const CLICK: &str = "ui_click";
const PACKAGED: [&str; 1] = [CLICK];

pub struct SoundViewPlugin;

impl Plugin for SoundViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (play_events, play_clicks));
    }
}

pub fn packaged(name: &str) -> bool {
    PACKAGED.contains(&name)
}

pub fn heard_by<'a>(events: impl Iterator<Item = &'a OutEvent>, seat: u8) -> BTreeSet<&'a str> {
    events
        .filter_map(|event| match event {
            OutEvent::Sound { to, name } if to.is_none_or(|to| to == seat) && packaged(name) => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

pub fn play(commands: &mut Commands, assets: &AssetServer, name: &str) {
    let source: Handle<AudioSource> = assets.load(format!("sounds/{name}.ogg"));
    commands.spawn((AudioPlayer(source), PlaybackSettings::DESPAWN));
}

fn play_events(mut commands: Commands, assets: Res<AssetServer>, seat: Option<Res<LocalSeat>>, mut events: MessageReader<GameOut>) {
    let Some(seat) = seat else { return };
    for name in heard_by(events.read().map(|out| &out.0), seat.0) {
        play(&mut commands, &assets, name);
    }
}

fn play_clicks(mut commands: Commands, assets: Res<AssetServer>, buttons: Query<&Interaction, (Changed<Interaction>, With<Click>)>) {
    if buttons.iter().any(|interaction| *interaction == Interaction::Pressed) {
        play(&mut commands, &assets, CLICK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_plays_once_for_its_listener_and_only_when_it_is_packaged() {
        let sound = |to: Option<u8>, name: &str| OutEvent::Sound { to, name: name.to_owned() };
        let events = [sound(None, CLICK), sound(Some(2), CLICK), sound(None, "rampage")];
        assert_eq!(heard_by(events.iter(), 2).into_iter().collect::<Vec<_>>(), vec![CLICK]);
        let private = [sound(Some(3), CLICK)];
        assert!(heard_by(private.iter(), 2).is_empty());
    }
}
