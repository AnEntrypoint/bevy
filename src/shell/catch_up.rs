use std::sync::Mutex;

use bevy::prelude::*;

use super::plugin::{AppState, Links, TICKS_PER_SECOND};
use crate::net::client::CatchingUp;

const PATIENCE_S: f32 = 1.5;

static WORDS: Mutex<String> = Mutex::new(String::new());

pub fn words() -> String {
    WORDS.lock().expect("catch up words").clone()
}

#[derive(Resource, Default)]
struct Told(String);

pub struct CatchUpPlugin;

impl Plugin for CatchUpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Told>().add_systems(Update, (tell_how_far.run_if(in_state(AppState::Match)), publish.run_if(resource_changed::<Told>)).chain()).add_systems(OnExit(AppState::Match), fall_silent);
    }
}

fn clock(ticks: u64) -> String {
    let seconds = (ticks as f64 / TICKS_PER_SECOND) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn line(state: CatchingUp) -> String {
    match state {
        CatchingUp::Unheard => "Waiting for the host to send the match so far".to_owned(),
        CatchingUp::Behind { at, until } => format!("Catching up with the match: {} of {}. What you see is from the past", clock(at), clock(until)),
    }
}

fn tell_how_far(time: Res<Time<Real>>, links: Res<Links>, mut unheard_s: Local<f32>, mut told: ResMut<Told>) {
    let state = links.catching_up();
    *unheard_s = if state == Some(CatchingUp::Unheard) { *unheard_s + time.delta_secs() } else { 0.0 };
    let shown = state.filter(|state| *state != CatchingUp::Unheard || *unheard_s > PATIENCE_S);
    let said = shown.map(line).unwrap_or_default();
    if told.0 != said {
        told.0 = said;
    }
}

fn fall_silent(mut told: ResMut<Told>) {
    told.0.clear();
}

fn publish(told: Res<Told>) {
    WORDS.lock().expect("catch up words").clone_from(&told.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_how_far_the_page_is() {
        assert_eq!(line(CatchingUp::Behind { at: 2000, until: 8590 }), "Catching up with the match: 2:05 of 8:56. What you see is from the past");
        assert!(line(CatchingUp::Unheard).starts_with("Waiting for the host"));
    }

    #[test]
    fn a_page_that_hosts_or_follows_closely_says_nothing() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>().init_resource::<Links>().insert_resource(Told("Catching up".to_owned())).add_systems(Update, tell_how_far);
        app.update();
        assert_eq!(app.world().resource::<Told>().0, "");
    }
}
