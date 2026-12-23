use bevy::prelude::*;

use super::catch_up::CatchUpPlugin;
use super::chat_view::Notices;
use super::lobby::{Action, Lobby};
use super::plugin::{AppState, LOCAL_PEER};

pub const LONGEST_HOLD_S: f32 = 20.0;
const NAMES_SHOWN: usize = 3;
const LINE_WIDTH: f32 = 298.0;
const LOBBY_TOP: f32 = 636.0;
const MATCH_TOP: f32 = 110.0;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Opening {
    pub needed: Vec<String>,
    pub others: usize,
    held: Option<f32>,
}

impl Opening {
    pub fn press(&mut self) -> bool {
        if self.needed.is_empty() || self.held.is_some() {
            self.held = None;
            return true;
        }
        self.held = Some(LONGEST_HOLD_S);
        false
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn pass(&mut self, seconds: f32) -> bool {
        let Some(left) = self.held.map(|left| left - seconds) else { return false };
        let over = self.needed.is_empty() || left <= 0.0;
        self.held = (!over).then_some(left);
        over
    }

    pub fn line(&self) -> String {
        let count = self.needed.len();
        if count == 0 {
            return if self.others == 0 { String::new() } else { format!("Loading the scenery: {} models to go", self.others) };
        }
        let mut names = self.needed.iter().take(NAMES_SHOWN).map(|name| title_of(name)).collect::<Vec<_>>().join(", ");
        if count > NAMES_SHOWN {
            names.push_str(&format!(" and {} more", count - NAMES_SHOWN));
        }
        match self.held {
            Some(left) => format!("The match starts in at most {} s, still loading {names}. Press Start again to start now", left.ceil()),
            None => format!("Loading {names}"),
        }
    }
}

fn title_of(model: &str) -> String {
    model.trim_end_matches("-skinned").trim_end_matches("-lowpoly").replace(['-', '_'], " ")
}

#[derive(Component)]
struct OpeningLine;

pub struct OpeningPlugin;

impl Plugin for OpeningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Opening>()
            .add_plugins(CatchUpPlugin)
            .add_systems(Startup, spawn_line)
            .add_systems(OnExit(AppState::Lobby), |mut opening: ResMut<Opening>| opening.let_go())
            .add_systems(Update, (start_when_loaded.run_if(in_state(AppState::Lobby)), show_line).chain());
    }
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        OpeningLine,
        Text::default(),
        TextFont { font_size: FontSize::Px(14.0), ..default() },
        TextColor(Color::srgb(0.85, 0.8, 0.6)),
        Node { position_type: PositionType::Absolute, left: Val::Px(16.0), top: Val::Px(LOBBY_TOP), width: Val::Px(LINE_WIDTH), ..default() },
        GlobalZIndex(1),
    ));
}

fn start_when_loaded(time: Res<Time<Real>>, mut opening: ResMut<Opening>, mut lobby: ResMut<Lobby>, mut notices: ResMut<Notices>) {
    if !opening.is_held() {
        return;
    }
    if !lobby.start_opens_the_match() {
        opening.let_go();
    } else if opening.pass(time.delta_secs()) {
        if let Err(why) = lobby.act(LOCAL_PEER, Action::Start) {
            notices.tell(why);
        }
    }
}

fn show_line(opening: Res<Opening>, state: Res<State<AppState>>, mut lines: Query<(&mut Text, &mut Node), With<OpeningLine>>) {
    if !opening.is_changed() && !state.is_changed() {
        return;
    }
    for (mut text, mut node) in &mut lines {
        let line = opening.line();
        if text.0 != line {
            text.0 = line;
        }
        let top = Val::Px(if *state.get() == AppState::Lobby { LOBBY_TOP } else { MATCH_TOP });
        if node.top != top {
            node.top = top;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loading(names: &[&str]) -> Opening {
        Opening { needed: names.iter().map(|name| (*name).to_owned()).collect(), ..Opening::default() }
    }

    #[test]
    fn start_waits_for_the_models_but_never_longer_than_the_limit() {
        let mut opening = loading(&["axe-skinned"]);
        assert!(!opening.press());
        assert!(!opening.pass(LONGEST_HOLD_S - 1.0));
        assert!(opening.pass(1.5), "a slow connection does not keep the match closed");
        assert!(!opening.pass(1.0), "it starts once");

        assert!(!opening.press());
        opening.needed.clear();
        assert!(opening.pass(0.1), "the last model opens the match at once");
    }

    #[test]
    fn a_second_press_or_loaded_models_start_at_once() {
        let mut opening = loading(&["axe-skinned"]);
        assert!(!opening.press());
        assert!(opening.press() && !opening.is_held());
        assert!(Opening::default().press());
        assert!(Opening { others: 9, ..Opening::default() }.press(), "scenery holds nothing back");
    }

    #[test]
    fn the_page_names_what_it_waits_for() {
        let mut opening = loading(&["monkey-king-skinned", "tower-t2-skinned", "axe-skinned", "lina-skinned"]);
        assert_eq!(opening.line(), "Loading monkey king, tower t2, axe and 1 more");
        opening.press();
        assert!(opening.line().starts_with("The match starts in at most 20 s"));
        assert_eq!(Opening { others: 2, ..Opening::default() }.line(), "Loading the scenery: 2 models to go");
        assert_eq!(Opening::default().line(), "");
    }

    #[test]
    fn a_held_start_opens_the_match_when_the_models_are_there() {
        let mut lobby = Lobby::server();
        lobby.act(LOCAL_PEER, Action::Claim(0)).expect("a free seat");
        lobby.local_seat = Some(0);
        lobby.mark_world_ready();
        let mut app = App::new();
        app.init_resource::<Time<Real>>().init_resource::<Notices>().insert_resource(lobby).insert_resource(loading(&["axe-skinned"])).add_systems(Update, start_when_loaded);
        assert!(!app.world_mut().resource_mut::<Opening>().press());
        app.update();
        assert!(!app.world().resource::<Lobby>().started);
        app.world_mut().resource_mut::<Opening>().needed.clear();
        app.update();
        assert!(app.world().resource::<Lobby>().started);
    }
}
