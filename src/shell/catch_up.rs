use std::sync::Mutex;

use bevy::prelude::*;

use super::plugin::{AppState, Links, TICKS_PER_SECOND};
use crate::net::client::CatchingUp;

const PATIENCE_S: f32 = 1.5;
const REST_ABOVE_TICKS: u64 = 640;

static WORDS: Mutex<String> = Mutex::new(String::new());

pub fn words() -> String {
    WORDS.lock().expect("catch up words").clone()
}

#[derive(Resource, Default)]
struct Told(String);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureRests(pub bool);

pub(super) fn is_far(ticks: u64) -> bool {
    ticks > REST_ABOVE_TICKS
}

pub struct CatchUpPlugin;

impl Plugin for CatchUpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Told>()
            .init_resource::<PictureRests>()
            .add_systems(Update, (tell_how_far.run_if(in_state(AppState::Match)), publish.run_if(resource_changed::<Told>)).chain())
            .add_systems(OnExit(AppState::Match), fall_silent);
    }
}

fn clock(ticks: u64) -> String {
    let seconds = (ticks as f64 / TICKS_PER_SECOND) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn rests(state: Option<CatchingUp>, rested: bool) -> bool {
    matches!(state, Some(CatchingUp::Behind { at, until }) if rested || is_far(until - at))
}

fn line(state: CatchingUp, rests: bool) -> String {
    match state {
        CatchingUp::Unheard => "Waiting for the host to send the match so far".to_owned(),
        CatchingUp::Behind { at, until } => {
            let picture = if rests { "The picture moves again when it is there" } else { "What you see is from the past" };
            format!("Catching up with the match: {} of {}. {picture}", clock(at), clock(until))
        }
    }
}

fn tell_how_far(time: Res<Time<Real>>, links: Res<Links>, mut unheard_s: Local<f32>, mut told: ResMut<Told>, mut picture: ResMut<PictureRests>) {
    let state = links.catching_up();
    *unheard_s = if state == Some(CatchingUp::Unheard) { *unheard_s + time.delta_secs() } else { 0.0 };
    let resting = PictureRests(rests(state, picture.0));
    picture.set_if_neq(resting);
    let shown = state.filter(|state| *state != CatchingUp::Unheard || *unheard_s > PATIENCE_S);
    let said = shown.map(|state| line(state, resting.0)).unwrap_or_default();
    if told.0 != said {
        told.0 = said;
    }
}

fn fall_silent(mut told: ResMut<Told>, mut picture: ResMut<PictureRests>) {
    told.0.clear();
    picture.0 = false;
}

fn publish(told: Res<Told>) {
    WORDS.lock().expect("catch up words").clone_from(&told.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_how_far_the_page_is() {
        let state = CatchingUp::Behind { at: 2000, until: 8590 };
        assert_eq!(line(state, false), "Catching up with the match: 2:05 of 8:56. What you see is from the past");
        assert_eq!(line(state, true), "Catching up with the match: 2:05 of 8:56. The picture moves again when it is there");
        assert!(line(CatchingUp::Unheard, false).starts_with("Waiting for the host"));
    }

    #[test]
    fn the_picture_rests_only_far_behind_and_until_the_page_has_caught_up() {
        let behind = |ticks: u64| Some(CatchingUp::Behind { at: 100, until: 100 + ticks });
        assert!(!rests(behind(REST_ABOVE_TICKS), false) && rests(behind(REST_ABOVE_TICKS + 1), false));
        assert!(rests(behind(100), true) && !rests(None, true) && !rests(Some(CatchingUp::Unheard), true));
    }

    #[test]
    fn a_page_that_hosts_or_follows_closely_says_nothing() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>().init_resource::<Links>().insert_resource(PictureRests(true)).insert_resource(Told("Catching up".to_owned())).add_systems(Update, tell_how_far);
        app.update();
        assert_eq!(app.world().resource::<Told>().0, "");
        assert!(!app.world().resource::<PictureRests>().0);
    }
}
