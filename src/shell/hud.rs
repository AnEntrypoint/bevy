use bevy::prelude::*;

use super::lobby::{Action, Lobby, CHAT_PHRASES, OFFERS};
use crate::engine::draft_data::HEROES;
use super::plugin::LOCAL_PEER;
use super::plugin::{AppState, HashCheck};
use super::seam::{EngineHandle, MAX_SEATS, SeatKind};

pub const FILL_RECT: [f32; 4] = [16.0, 90.0, 200.0, 34.0];
pub const START_RECT: [f32; 4] = [16.0, 132.0, 200.0, 34.0];
pub const MODE_RECT: [f32; 4] = [16.0, 174.0, 200.0, 34.0];
pub const SEAT_TOP: f32 = 300.0;
pub const CHAT_TOP: f32 = 254.0;

pub fn chat_rect(slot: usize) -> [f32; 4] {
    [16.0 + slot as f32 * 80.0, CHAT_TOP, 74.0, 26.0]
}

pub fn pick_rect(slot: usize) -> [f32; 4] {
    [16.0 + slot as f32 * 104.0, 214.0, 96.0, 30.0]
}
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
pub struct PickButton(pub u8);

#[derive(Component)]
pub struct PickLabel(pub u8);

#[derive(Component)]
pub struct ChatButton(pub u8);

#[derive(Component)]
pub struct ChatLabel;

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
            .add_systems(Update, lobby_click.run_if(in_state(AppState::Lobby)))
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
            for (slot, phrase) in CHAT_PHRASES.iter().enumerate() {
                panel
                    .spawn((Interaction::default(), ChatButton(slot as u8), Node { display: Display::Flex, ..absolute(chat_rect(slot)) }, BackgroundColor(Color::srgb(0.2, 0.25, 0.35))))
                    .with_children(|b| {
                        b.spawn(Text::new(*phrase));
                    });
            }
            panel.spawn((Text::new(""), TextFont { font_size: FontSize::Px(14.0), ..default() }, ChatLabel, Node { position_type: PositionType::Absolute, left: Val::Px(16.0), top: Val::Px(284.0), ..default() }));
            for slot in 0..OFFERS {
                panel
                    .spawn((Interaction::default(), PickButton(slot as u8), Node { display: Display::None, ..absolute(pick_rect(slot)) }, BackgroundColor(Color::srgb(0.25, 0.4, 0.3))))
                    .with_children(|b| {
                        b.spawn((Text::new(""), PickLabel(slot as u8)));
                    });
            }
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

fn lobby_click(
    mut commands: Commands,
    assets: Res<AssetServer>,
    buttons: Query<&Interaction, (Changed<Interaction>, Or<(With<FillButton>, With<StartButton>, With<ModeButton>, With<PickButton>, With<RemoveBotButton>, With<ChatButton>)>)>,
) {
    if buttons.iter().any(|interaction| *interaction == Interaction::Pressed) {
        let click: Handle<bevy::audio::AudioSource> = assets.load("sounds/ui_click.ogg");
        commands.spawn((AudioPlayer(click), PlaybackSettings::DESPAWN));
    }
}

fn lobby_buttons(
    mut lobby: ResMut<Lobby>,
    fill: Query<&Interaction, (Changed<Interaction>, With<FillButton>)>,
    remove: Query<(&Interaction, &RemoveBotButton), Changed<Interaction>>,
    start: Query<&Interaction, (Changed<Interaction>, With<StartButton>)>,
    mode: Query<&Interaction, (Changed<Interaction>, With<ModeButton>)>,
    picks: Query<(&Interaction, &PickButton), Changed<Interaction>>,
    chats: Query<(&Interaction, &ChatButton), Changed<Interaction>>,
) {
    for (i, chat) in &chats {
        if *i == Interaction::Pressed {
            let _ = lobby.act(LOCAL_PEER, Action::Chat(chat.0));
        }
    }
    for (i, pick) in &picks {
        if *i == Interaction::Pressed {
            if let Some(seat) = lobby.human_seat_of(LOCAL_PEER) {
                let code = lobby.offers[usize::from(seat)][usize::from(pick.0)];
                if code != 0 {
                    let _ = lobby.act(LOCAL_PEER, Action::Pick(code - 1));
                }
            }
        }
    }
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
    mut labels: Query<(&SeatLabel, &mut Text), Without<ChatLabel>>,
    mut removers: Query<(&RemoveBotButton, &mut Node), Without<PickButton>>,
    mut picks: Query<(&PickButton, &mut Node), Without<RemoveBotButton>>,
    mut pick_labels: Query<(&PickLabel, &mut Text), (Without<SeatLabel>, Without<HudText>, Without<ModeLabel>, Without<ChatLabel>)>,
    mut status: Query<&mut Text, (With<HudText>, Without<SeatLabel>, Without<ChatLabel>)>,
    mut mode_label: Query<&mut Text, (With<ModeLabel>, Without<SeatLabel>, Without<HudText>, Without<ChatLabel>)>,
    mut chat_label: Query<&mut Text, (With<ChatLabel>, Without<SeatLabel>, Without<HudText>, Without<ModeLabel>)>,
) {
    if !lobby.is_changed() {
        return;
    }
    for mut text in &mut chat_label {
        **text = if lobby.chat_phrase == 0 { String::new() } else { format!("seat {}: {}", lobby.chat_from, super::lobby::CHAT_PHRASES[usize::from(lobby.chat_phrase - 1)]) };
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
    let seat = lobby.human_seat_of(LOCAL_PEER);
    let offered = |slot: u8| seat.map(|s| lobby.offers[usize::from(s)][usize::from(slot)]).unwrap_or(0);
    for (pick, mut node) in &mut picks {
        node.display = if lobby.drafting && offered(pick.0) != 0 { Display::Flex } else { Display::None };
    }
    for (label, mut text) in &mut pick_labels {
        let code = offered(label.0);
        **text = if code == 0 { String::new() } else { format!("Pick {}", HEROES[usize::from(code - 1)]) };
    }
    let bots = lobby.seats.iter().filter(|s| s.kind == SeatKind::Bot).count();
    let players = lobby.seats.iter().filter(|s| s.kind == SeatKind::Human).count();
    let turn = match (lobby.drafting, lobby.turn) {
        (true, Some(seat)) => format!(", draft turn: seat {seat}"),
        (true, None) => ", drafting".to_string(),
        _ => String::new(),
    };
    for mut text in &mut status {
        **text = format!("{players} player, {bots} bot seats{turn}");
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
