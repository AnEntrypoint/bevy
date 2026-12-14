use bevy::prelude::*;

use super::lobby::{Action, Lobby};
use super::plugin::LOCAL_PEER;
use super::plugin::{AppState, HashCheck};
use super::seam::{EngineHandle, MAX_SEATS, SeatKind};

pub const FILL_RECT: [f32; 4] = [16.0, 90.0, 200.0, 34.0];
pub const START_RECT: [f32; 4] = [16.0, 132.0, 200.0, 34.0];
pub const MODE_RECT: [f32; 4] = [16.0, 174.0, 200.0, 34.0];
pub const SEAT_TOP: f32 = 220.0;
pub const SEAT_STEP: f32 = 32.0;
pub const PANEL_WIDTH: f32 = 330.0;

pub fn remove_rect(seat: usize) -> [f32; 4] {
    [180.0, SEAT_TOP + seat as f32 * SEAT_STEP, 120.0, 26.0]
}

pub fn seat_label_rect(seat: usize) -> [f32; 4] {
    [16.0, SEAT_TOP + seat as f32 * SEAT_STEP + 2.0, 150.0, 24.0]
}

#[derive(Component)]
pub struct FillButton;

#[derive(Component)]
pub struct RemoveBotButton(pub u8);

#[derive(Component)]
pub struct StartButton;

#[derive(Component)]
pub struct ModeButton;

#[derive(Component)]
pub struct ModeLabel;

#[derive(Component)]
pub struct HudText;

#[derive(Component)]
pub struct SeatLabel(pub u8);

#[derive(Component)]
pub struct LobbyRoot;

#[derive(Component)]
pub struct SelectionText;

fn absolute(rect: [f32; 4]) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(rect[0]),
        top: Val::Px(rect[1]),
        width: Val::Px(rect[2]),
        height: Val::Px(rect[3]),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Lobby), spawn_lobby)
            .add_systems(OnExit(AppState::Lobby), despawn_lobby)
            .add_systems(OnEnter(AppState::Match), spawn_match_hud)
            .add_systems(Update, (lobby_buttons, refresh_lobby).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, refresh_match_hud.run_if(in_state(AppState::Match)));
    }
}

fn spawn_lobby(mut commands: Commands) {
    commands
        .spawn((
            LobbyRoot,
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(PANEL_WIDTH), height: Val::Px(720.0), ..default() },
            BackgroundColor(Color::srgb(0.08, 0.09, 0.11)),
        ))
        .with_children(|panel| {
            panel.spawn((Text::new("Lobby"), TextFont { font_size: FontSize::Px(28.0), ..default() }, Node { position_type: PositionType::Absolute, left: Val::Px(16.0), top: Val::Px(14.0), ..default() }));
            panel.spawn((Text::new(""), TextFont { font_size: FontSize::Px(16.0), ..default() }, HudText, Node { position_type: PositionType::Absolute, left: Val::Px(16.0), top: Val::Px(58.0), ..default() }));
            panel
                .spawn((Interaction::default(), FillButton, absolute(FILL_RECT), BackgroundColor(Color::srgb(0.2, 0.3, 0.2))))
                .with_children(|b| {
                    b.spawn(Text::new("Fill with bots"));
                });
            panel
                .spawn((Interaction::default(), StartButton, absolute(START_RECT), BackgroundColor(Color::srgb(0.25, 0.35, 0.7))))
                .with_children(|b| {
                    b.spawn(Text::new("Start match"));
                });
            panel
                .spawn((Interaction::default(), ModeButton, absolute(MODE_RECT), BackgroundColor(Color::srgb(0.3, 0.25, 0.4))))
                .with_children(|b| {
                    b.spawn((Text::new(format!("Draft: {}", super::draft::Mode::Default.label())), ModeLabel));
                });
            for seat in 0..MAX_SEATS {
                let r = seat_label_rect(seat);
                panel.spawn((SeatLabel(seat as u8), Text::new(format!("seat {seat}: open")), TextFont { font_size: FontSize::Px(18.0), ..default() }, Node { position_type: PositionType::Absolute, left: Val::Px(r[0]), top: Val::Px(r[1]), ..default() }));
                let rr = remove_rect(seat);
                panel
                    .spawn((Interaction::default(), RemoveBotButton(seat as u8), Node { display: Display::None, ..absolute(rr) }, BackgroundColor(Color::srgb(0.35, 0.2, 0.2))))
                    .with_children(|b| {
                        b.spawn(Text::new("Remove bot"));
                    });
            }
        });
}

fn despawn_lobby(mut commands: Commands, roots: Query<Entity, With<LobbyRoot>>) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn lobby_buttons(
    mut lobby: ResMut<Lobby>,
    fill: Query<&Interaction, (Changed<Interaction>, With<FillButton>)>,
    remove: Query<(&Interaction, &RemoveBotButton), Changed<Interaction>>,
    start: Query<&Interaction, (Changed<Interaction>, With<StartButton>)>,
    mode: Query<&Interaction, (Changed<Interaction>, With<ModeButton>)>,
) {
    for i in &mode {
        if *i == Interaction::Pressed {
            let next = (lobby.mode + 1) % 6;
            let _ = lobby.act(LOCAL_PEER, Action::Mode(next));
        }
    }
    for i in &fill {
        if *i == Interaction::Pressed {
            let _ = lobby.act(LOCAL_PEER, Action::FillBots);
        }
    }
    for (i, seat) in &remove {
        if *i == Interaction::Pressed {
            let _ = lobby.act(LOCAL_PEER, Action::Remove(seat.0));
        }
    }
    for i in &start {
        if *i == Interaction::Pressed {
            let _ = lobby.act(LOCAL_PEER, Action::Start);
        }
    }
}

fn refresh_lobby(
    lobby: Res<Lobby>,
    mut labels: Query<(&SeatLabel, &mut Text)>,
    mut removers: Query<(&RemoveBotButton, &mut Node)>,
    mut status: Query<&mut Text, (With<HudText>, Without<SeatLabel>)>,
    mut mode_label: Query<&mut Text, (With<ModeLabel>, Without<SeatLabel>, Without<HudText>)>,
) {
    if !lobby.is_changed() {
        return;
    }
    for mut text in &mut mode_label {
        **text = format!("Draft: {}", super::draft::Mode::from_code(lobby.mode).label());
    }
    for (label, mut text) in &mut labels {
        let seat = lobby.seats[usize::from(label.0)];
        let who = match seat.kind {
            SeatKind::Empty => "open",
            SeatKind::Human => "player",
            SeatKind::Bot => "bot",
        };
        **text = format!("seat {}: {who}", label.0);
    }
    for (remover, mut node) in &mut removers {
        let bot = lobby.seats[usize::from(remover.0)].kind == SeatKind::Bot;
        node.display = if bot { Display::Flex } else { Display::None };
    }
    let bots = lobby.seats.iter().filter(|s| s.kind == SeatKind::Bot).count();
    let players = lobby.seats.iter().filter(|s| s.kind == SeatKind::Human).count();
    for mut text in &mut status {
        **text = format!("{players} player, {bots} bot seats");
    }
}

fn spawn_match_hud(mut commands: Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(PANEL_WIDTH), height: Val::Px(720.0), padding: UiRect::all(Val::Px(8.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), ..default() },
            BackgroundColor(Color::srgb(0.08, 0.09, 0.11)),
        ))
        .with_children(|panel| {
            panel.spawn((Text::new(""), TextFont { font_size: FontSize::Px(15.0), ..default() }, Node { width: Val::Px(PANEL_WIDTH - 16.0), ..default() }, HudText));
            panel.spawn((Text::new(""), TextFont { font_size: FontSize::Px(15.0), ..default() }, Node { width: Val::Px(PANEL_WIDTH - 16.0), ..default() }, SelectionText));
        });
}

fn refresh_match_hud(check: Res<HashCheck>, engine: Res<EngineHandle>, mut text: Query<&mut Text, With<HudText>>) {
    let line = format!("tick {}  hash {:016x}  checked {}  mismatches {}  refused {}{}", engine.0.tick_number(), check.last_hash, check.checked, check.mismatches, check.refused, check.last_error.as_ref().map(|e| format!("  error: {e}")).unwrap_or_default());
    for mut t in &mut text {
        **t = line.clone();
    }
}
