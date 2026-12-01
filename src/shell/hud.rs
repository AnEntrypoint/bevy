use bevy::prelude::*;

use super::lobby::Lobby;
use super::plugin::{AppState, HashCheck};
use super::seam::{EngineHandle, MAX_SEATS, SeatKind};

#[derive(Component)]
pub struct FillButton;

#[derive(Component)]
pub struct RemoveBotButton(pub u8);

#[derive(Component)]
pub struct StartButton;

#[derive(Component)]
pub struct HudText;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Lobby), spawn_lobby)
            .add_systems(OnEnter(AppState::Match), spawn_match_hud)
            .add_systems(Update, (lobby_buttons, refresh_lobby).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, refresh_match_hud.run_if(in_state(AppState::Match)));
    }
}

fn spawn_lobby(mut commands: Commands) {
    commands
        .spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(12.0)), row_gap: Val::Px(8.0), ..default() }, BackgroundColor(Color::srgb(0.08, 0.09, 0.11))))
        .with_children(|root| {
            root.spawn((Text::new("Lobby"), TextFont { font_size: FontSize::Px(28.0), ..default() }));
            root.spawn((Text::new(""), HudText));
            root.spawn((Interaction::default(), FillButton, Node { padding: UiRect::all(Val::Px(8.0)), ..default() }, BackgroundColor(Color::srgb(0.2, 0.3, 0.2))))
                .with_children(|b| {
                    b.spawn(Text::new("Fill with bots"));
                });
            for seat in 0..MAX_SEATS as u8 {
                root.spawn((Interaction::default(), RemoveBotButton(seat), Node { padding: UiRect::all(Val::Px(6.0)), ..default() }, BackgroundColor(Color::srgb(0.25, 0.2, 0.2))))
                    .with_children(|b| {
                        b.spawn(Text::new(format!("Remove bot in seat {seat}")));
                    });
            }
            root.spawn((Interaction::default(), StartButton, Node { padding: UiRect::all(Val::Px(8.0)), ..default() }, BackgroundColor(Color::srgb(0.2, 0.2, 0.35))))
                .with_children(|b| {
                    b.spawn(Text::new("Start match"));
                });
        });
}

fn lobby_buttons(
    mut lobby: ResMut<Lobby>,
    fill: Query<&Interaction, (Changed<Interaction>, With<FillButton>)>,
    remove: Query<(&Interaction, &RemoveBotButton), Changed<Interaction>>,
    start: Query<&Interaction, (Changed<Interaction>, With<StartButton>)>,
    mut next: ResMut<NextState<AppState>>,
) {
    for i in &fill {
        if *i == Interaction::Pressed {
            let _ = lobby.fill_with_bots();
        }
    }
    for (i, seat) in &remove {
        if *i == Interaction::Pressed {
            let _ = lobby.remove_bot(seat.0);
        }
    }
    for i in &start {
        if *i == Interaction::Pressed && lobby.start().is_ok() {
            next.set(AppState::Match);
        }
    }
}

fn refresh_lobby(lobby: Res<Lobby>, mut text: Query<&mut Text, With<HudText>>) {
    if !lobby.is_changed() {
        return;
    }
    let mut line = String::new();
    for (i, s) in lobby.seats.iter().enumerate() {
        let who = match s.kind { SeatKind::Empty => "open", SeatKind::Human => "player", SeatKind::Bot => "bot" };
        line.push_str(&format!("seat {i}: {who}\n"));
    }
    for mut t in &mut text {
        **t = line.clone();
    }
}

fn spawn_match_hud(mut commands: Commands) {
    commands.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(8.0), top: Val::Px(8.0), ..default() }, Text::new(""), TextFont { font_size: FontSize::Px(16.0), ..default() }, HudText));
}

fn refresh_match_hud(check: Res<HashCheck>, engine: Res<EngineHandle>, mut text: Query<&mut Text, With<HudText>>) {
    let line = format!("tick {}  hash {:016x}  checked {}  mismatches {}  refused {}{}", engine.0.tick_number(), check.last_hash, check.checked, check.mismatches, check.refused, check.last_error.as_ref().map(|e| format!("  error: {e}")).unwrap_or_default());
    for mut t in &mut text {
        **t = line.clone();
    }
}
