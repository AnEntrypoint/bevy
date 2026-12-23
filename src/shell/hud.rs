use bevy::prelude::*;

use super::chat_view::{ChatViewPlugin, Notices, PLAIN_COLOUR};
use super::controls::{Aim, KeyAction, NextClick};
use super::match_view::BoardArea;
use super::opening::{Opening, OpeningPlugin};
use super::panels::{armed_item, clock, hero_label, item_title, lines_of, CourierButton, PanelsPlugin, Scene, TextFocus, Tree, UiAct, Window, ACTIVE_FILL, ARMED_EDGE, BAD, CELL_FILL, DIM, EDGE, GOLD, GOOD, LETTER_WIDTH_PER_SIZE, NEUTRAL_SLOT, PANEL_FILL};
use super::sound_view::{SoundBank, SoundViewPlugin, CLICK};
use super::ui_idle::UiIdlePlugin;
use super::lobby::{hero_at, Action, Lobby, CHAT_PHRASES, OFFERS};
use super::plugin::LOCAL_PEER;
use super::plugin::{AppState, HashCheck};
use crate::games::moba::rules::Pack;
use super::seam::{AbilityHud, EngineHandle, HeroHud, HudView, ItemHud, MAX_SEATS, SeatKind};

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

#[derive(Component)]
struct BoardColumn;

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
        app.add_plugins((PanelsPlugin, ChatViewPlugin, SoundViewPlugin, OpeningPlugin, UiIdlePlugin))
            .add_systems(OnEnter(AppState::Lobby), spawn_lobby)
            .add_systems(OnExit(AppState::Lobby), despawn_lobby)
            .add_systems(OnEnter(AppState::Match), spawn_match_hud)
            .add_systems(Update, (lobby_buttons, refresh_lobby).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, lobby_click.run_if(in_state(AppState::Lobby)))
            .add_systems(Update, (refresh_match_hud, show_board_column).run_if(super::plugin::playing));
    }
}

fn mode_text(mode: super::draft::Mode) -> String {
    format!("Draft: {}", mode.label())
}

fn pick_text(pack: Pack, hero: &str) -> String {
    format!("Pick {}", hero_label(pack, hero))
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
                    b.spawn((Text::new(mode_text(super::draft::Mode::Default)), TextFont { font_size: FontSize::Px(MODE_TEXT), ..default() }, ModeLabel));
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
                        b.spawn((Text::new(""), TextFont { font_size: FontSize::Px(SMALL), ..default() }, PickLabel(slot as u8)));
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
    mut bank: ResMut<SoundBank>,
    buttons: Query<&Interaction, (Changed<Interaction>, Or<(With<FillButton>, With<StartButton>, With<ModeButton>, With<PickButton>, With<RemoveBotButton>, With<ChatButton>)>)>,
) {
    if buttons.iter().any(|interaction| *interaction == Interaction::Pressed) {
        bank.play(CLICK);
    }
}

fn lobby_buttons(
    mut lobby: ResMut<Lobby>,
    mut opening: ResMut<Opening>,
    fill: Query<&Interaction, (Changed<Interaction>, With<FillButton>)>,
    remove: Query<(&Interaction, &RemoveBotButton), Changed<Interaction>>,
    start: Query<&Interaction, (Changed<Interaction>, With<StartButton>)>,
    mode: Query<&Interaction, (Changed<Interaction>, With<ModeButton>)>,
    picks: Query<(&Interaction, &PickButton), Changed<Interaction>>,
    chats: Query<(&Interaction, &ChatButton), Changed<Interaction>>,
    mut notices: ResMut<Notices>,
) {
    let mut answer = |done: Result<(), &'static str>| {
        if let Err(why) = done {
            notices.tell(why);
        }
    };
    for (i, chat) in &chats {
        if *i == Interaction::Pressed {
            answer(lobby.act(LOCAL_PEER, Action::Chat(chat.0)));
        }
    }
    for (i, pick) in &picks {
        if *i == Interaction::Pressed {
            if let Some(seat) = lobby.local_seat {
                let code = lobby.offers[usize::from(seat)][usize::from(pick.0)];
                if code != 0 {
                    answer(lobby.act(LOCAL_PEER, Action::Pick(code - 1)));
                }
            }
        }
    }
    for i in &mode {
        if *i == Interaction::Pressed {
            let next = (lobby.mode + 1) % 6;
            answer(lobby.act(LOCAL_PEER, Action::Mode(next)));
        }
    }
    for i in &fill {
        if *i == Interaction::Pressed {
            answer(lobby.act(LOCAL_PEER, Action::FillBots));
        }
    }
    for (i, seat) in &remove {
        if *i == Interaction::Pressed {
            answer(lobby.act(LOCAL_PEER, Action::Remove(seat.0)));
        }
    }
    for i in &start {
        if *i == Interaction::Pressed && (!lobby.start_opens_the_match() || opening.press()) {
            answer(lobby.act(LOCAL_PEER, Action::Start));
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
        **text = mode_text(super::draft::Mode::from_code(lobby.mode));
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
    let seat = lobby.local_seat;
    let offered = |slot: u8| seat.map(|s| lobby.offers[usize::from(s)][usize::from(slot)]).unwrap_or(0);
    for (pick, mut node) in &mut picks {
        node.display = if lobby.drafting && offered(pick.0) != 0 { Display::Flex } else { Display::None };
    }
    for (label, mut text) in &mut pick_labels {
        **text = hero_at(lobby.pack(), offered(label.0)).map_or_else(String::new, |hero| pick_text(lobby.pack(), hero));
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
            BoardColumn,
            Node { display: Display::None, position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(PANEL_WIDTH), height: Val::Px(720.0), padding: UiRect::all(Val::Px(8.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), ..default() },
            BackgroundColor(Color::srgb(0.08, 0.09, 0.11)),
        ))
        .with_children(|panel| {
            for marker in [true, false] {
                let mut line = panel.spawn((Text::new(""), TextFont { font_size: FontSize::Px(15.0), ..default() }, Node { width: Val::Px(PANEL_WIDTH - 16.0), ..default() }));
                if marker {
                    line.insert(HudText);
                } else {
                    line.insert(SelectionText);
                }
            }
        });
}

fn show_board_column(area: Res<BoardArea>, mut columns: Query<&mut Node, With<BoardColumn>>) {
    let display = if area.full { Display::Flex } else { Display::None };
    for mut node in &mut columns {
        if node.display != display {
            node.display = display;
        }
    }
}

fn refresh_match_hud(area: Res<BoardArea>, check: Res<HashCheck>, engine: Res<EngineHandle>, mut text: Query<&mut Text, With<HudText>>) {
    if !area.full {
        return;
    }
    let line = format!("tick {}  hash {:016x}  checked {}  mismatches {}  refused {}{}", engine.0.tick_number(), check.last_hash, check.checked, check.mismatches, check.refused, check.last_error.as_ref().map(|e| format!("  error: {e}")).unwrap_or_default());
    for mut t in &mut text {
        if t.0 != line {
            t.0.clone_from(&line);
        }
    }
}

const SMALL: f32 = 11.0;
const MODE_TEXT: f32 = 12.0;
const BODY: f32 = 13.0;
const RIGHT_COLUMN: f32 = 240.0;
const HERO_BAR_WIDTH: f32 = 1032.0;
const ABILITY_LETTERS: usize = 8;
const ABILITY_TITLE_LINES: usize = 3;
const ABILITY_TITLE_HEIGHT: f32 = 40.0;
const ABILITY_HEIGHT: f32 = 86.0;
const ABILITY_PADDING: f32 = 3.0;
const ABILITY_EDGE: f32 = 1.0;
const HERO_BAR_TOP: f32 = 196.0;
const LINE_PADDING: f32 = 6.0;
const ITEM_KEYS: [&str; 6] = ["Z", "X", "C", "V", "B", "N"];
const GROUP_COLUMNS: usize = 6;
const GROUP_PAGE: usize = 12;
const HEALTH: Color = Color::srgb(0.2, 0.55, 0.22);
const MANA: Color = Color::srgb(0.18, 0.32, 0.7);
const EXPERIENCE: Color = Color::srgb(0.5, 0.38, 0.14);

const COURIER_BUTTONS: [(CourierButton, &str, &str); 10] = [
    (CourierButton::Home, "Home", "Return to the fountain (E)"),
    (CourierButton::Deliver, "Deliver", "Bring its items to your hero"),
    (CourierButton::DeliverAndReturn, "Deliver, home", "Bring its items to your hero, then return"),
    (CourierButton::Drop, "Drop items", "Drop its items where it is (D)"),
    (CourierButton::TakeItems, "Take stash", "Take your items out of the stash (A)"),
    (CourierButton::Secret, "Secret shop", "Fly to the secret shop (F)"),
    (CourierButton::Burst, "Burst", "Speed burst (R)"),
    (CourierButton::Shield, "Shield", "Shield the courier"),
    (CourierButton::Ping, "Ping", "Show your allies where it is (W)"),
    (CourierButton::Skin, "Look", "Change how it looks (G)"),
];

pub fn key_name(key: char) -> String {
    if key == char::default() { String::new() } else { key.to_ascii_uppercase().to_string() }
}

pub fn short_seconds(seconds: f32) -> String {
    if seconds >= 10.0 { format!("{}", seconds.ceil()) } else { format!("{seconds:.1}") }
}

pub fn top_bar(scene: &Scene) -> Tree {
    let hud = scene.hud;
    let time = format!("{}{}", clock(hud.clock_s), if hud.night { "  night" } else { "" });
    let score = Tree::row(
        14.0,
        vec![
            Tree::text(hud.kills[0].to_string(), 20.0, Color::srgb(0.55, 0.75, 1.0)),
            Tree::text(time, 17.0, PLAIN_COLOUR),
            Tree::text(hud.kills[1].to_string(), 20.0, Color::srgb(1.0, 0.6, 0.5)),
        ],
    );
    let windows = [
        (Window::Shop, "Shop", "F4"),
        (Window::Skills, "Skills", "Abilities and quick cast"),
        (Window::Scoreboard, "Scoreboard", "Hold Tab"),
        (Window::NetWorth, "Net worth", "Hold K"),
        (Window::Settings, "Settings", "Casting, courier and replay options"),
        (Window::Controls, "Controls", "Every key (/)"),
    ];
    let mut buttons: Vec<Tree> = windows
        .iter()
        .map(|&(window, label, tip)| {
            let button = Tree::button(label, UiAct::Toggle(window)).tip(tip);
            if scene.panels.is_open(window) { button.fill(ACTIVE_FILL) } else { button }
        })
        .collect();
    buttons.push(Tree::button("Map", UiAct::Board).tip("Full map (O)"));
    let mut parts = vec![score, Tree::row(4.0, buttons)];
    if !scene.panels.info.modes.title.is_empty() {
        let rules: Vec<String> = scene.panels.info.modes.rows.iter().map(|row| format!("{}: {}", row.get(1).map_or("", String::as_str), row.get(3).map_or("", String::as_str))).collect();
        let badge = Tree::small(scene.panels.info.modes.title.clone(), DIM);
        parts.push(if rules.is_empty() { badge } else { badge.tip(rules.join("\n")) });
    }
    let width = 560.0;
    let bar = Tree::row(16.0, parts).node(|n| {
        n.justify_content = JustifyContent::Center;
        n.min_width = Val::Px(width);
    });
    bar.padded(10.0, 5.0).placed(((scene.width - width) / 2.0 - 60.0).max(0.0), 6.0).fill(PANEL_FILL).edge(EDGE).solid()
}

pub fn leave_map_button() -> Tree {
    Tree::button("Close map", UiAct::Board).tip("Back to the battlefield (O)").placed(16.0, 684.0)
}

fn ability_cell(scene: &Scene, hero: &HeroHud, ability: &AbilityHud) -> Tree {
    let armed = scene.controls.armed.is_some_and(|armed| !armed.item && armed.slot == ability.slot);
    let quick = scene.controls.quick.get(usize::from(ability.slot)).copied().unwrap_or(false);
    let width = ability_width(ability);
    let raise = if ability.learnable && hero.skill_points > 0 {
        Tree::button("+", UiAct::SkillUp(ability.slot)).fill(ACTIVE_FILL).tip("level up this ability (ctrl+key)")
    } else {
        Tree::new(Node { height: Val::Px(24.0), ..default() }, Vec::new())
    };
    Tree::column(2.0, vec![raise.wide(width), ability_tile(ability, hero.mana, armed, quick)])
}

fn ability_state(ability: &AbilityHud) -> String {
    if ability.cooldown_s > 0.0 {
        short_seconds(ability.cooldown_s)
    } else if ability.passive {
        "passive".to_owned()
    } else if ability.mana > 0 {
        format!("{} mana", ability.mana)
    } else {
        String::new()
    }
}

fn ability_width(ability: &AbilityHud) -> f32 {
    let least = ABILITY_LETTERS.max(ability_state(ability).chars().count());
    let longest = ability.title.chars().count().max(least);
    let letters = (least..longest).find(|&letters| lines_of(&ability.title, letters).is_some_and(|lines| lines <= ABILITY_TITLE_LINES)).unwrap_or(longest);
    (letters as f32 * SMALL * LETTER_WIDTH_PER_SIZE + 2.0 * (ABILITY_PADDING + ABILITY_EDGE)).ceil()
}

pub fn ability_tile(ability: &AbilityHud, mana: i64, armed: bool, quick: bool) -> Tree {
    let title = if ability.ready || ability.passive { PLAIN_COLOUR } else { DIM };
    let state = if ability.cooldown_s > 0.0 || (!ability.passive && ability.mana > mana) {
        BAD
    } else if ability.passive {
        DIM
    } else {
        Color::srgb(0.55, 0.7, 1.0)
    };
    let pips = (0..ability.max.clamp(0, 10))
        .map(|rank| Tree::new(Node { width: Val::Px(6.0), height: Val::Px(4.0), ..default() }, Vec::new()).fill(if rank < ability.rank { GOLD } else { EDGE }))
        .collect();
    let mark = if quick { "*" } else { "" };
    let body = Tree::column(
        2.0,
        vec![
            Tree::text(format!("{}{mark}", key_name(ability.key)), BODY, GOLD),
            Tree::column(0.0, vec![Tree::small(ability.title.clone(), title)]).node(|n| {
                n.height = Val::Px(ABILITY_TITLE_HEIGHT);
                n.flex_shrink = 0.0;
            }),
            Tree::small(ability_state(ability), state).one_line(),
            Tree::row(2.0, pips),
        ],
    )
    .padded(ABILITY_PADDING, 2.0)
    .sized(ability_width(ability), ABILITY_HEIGHT)
    .fill(CELL_FILL)
    .edge(if armed { ARMED_EDGE } else { EDGE })
    .tip(ability.text.clone());
    if ability.passive { body } else { body.act(UiAct::Cast(ability.slot)) }
}

fn item_cell(scene: &Scene, items: &[ItemHud], slot: u8) -> Tree {
    let held = items.iter().find(|item| item.slot == slot);
    let armed = armed_item(scene.controls) == Some(slot) || scene.controls.armed.is_some_and(|armed| armed.item && armed.slot == slot);
    let place = match slot {
        NEUTRAL_SLOT => "neutral",
        6..=8 => "backpack",
        _ => ITEM_KEYS.get(usize::from(slot)).copied().unwrap_or(""),
    };
    let mut head = vec![Tree::small(place, GOLD)];
    let mut lines = Vec::new();
    if let Some(item) = held {
        if item.count > 1 {
            head.push(Tree::small(format!("x{}", item.count), PLAIN_COLOUR));
        }
        if item.locked {
            head.push(Tree::small("locked", BAD));
        }
        if item.cooldown_s > 0.0 {
            head.push(Tree::small(short_seconds(item.cooldown_s), BAD));
        }
        lines.push(Tree::small(item_title(&item.name), if item.cooldown_s > 0.0 { DIM } else { PLAIN_COLOUR }));
    }
    lines.insert(0, Tree::row(4.0, head));
    let cell = Tree::column(0.0, lines).padded(3.0, 1.0).sized(76.0, 40.0).node(|n| n.overflow = Overflow::clip()).fill(CELL_FILL).edge(if armed { ARMED_EDGE } else { EDGE }).act(UiAct::Item(slot));
    match scene.panels.info.in_slot(slot).filter(|_| held.is_some()) {
        Some(info) => cell.tip(format!("{}\n{}", item_title(&info.name), info.tip)),
        None => cell,
    }
}

fn selection_tiles(scene: &Scene) -> Option<Tree> {
    let seen = &scene.sight.seen;
    let picked: Vec<u32> = scene.selection.0.iter().copied().collect();
    let hero = scene.hud.hero.as_ref().map(|h| h.unit);
    if picked.is_empty() || (picked.len() == 1 && picked.first().copied() == hero) {
        return None;
    }
    let pages = picked.len().div_ceil(GROUP_PAGE);
    let page = scene.panels.page.min(pages - 1);
    let tile = |id: &u32| {
        let unit = seen.units.binary_search_by_key(id, |u| u.id).ok().map(|at| &seen.units[at])?;
        let name = seen.kinds.iter().find(|(_, kind)| **kind == unit.kind).map_or_else(String::new, |(name, _)| item_title(name));
        let life = Tree::bar(84.0, 8.0, i64::from(unit.hp), i64::from(unit.hp_max), if unit.hostile { BAD } else { HEALTH }, String::new());
        let shown = Tree::column(1.0, vec![Tree::small(name, PLAIN_COLOUR), life]).padded(3.0, 1.0).sized(92.0, 28.0).node(|n| n.overflow = Overflow::clip());
        Some(shown.fill(CELL_FILL).edge(EDGE).act(UiAct::Select(*id)))
    };
    let shown: Vec<Tree> = picked.iter().skip(page * GROUP_PAGE).take(GROUP_PAGE).filter_map(tile).collect();
    let mut rows = Vec::new();
    let mut left = shown.into_iter().peekable();
    while left.peek().is_some() {
        rows.push(Tree::row(3.0, left.by_ref().take(GROUP_COLUMNS).collect()));
    }
    if pages > 1 {
        let tabs = (0..pages).map(|at| Tree::button((at + 1).to_string(), UiAct::Page(at)).fill(if at == page { ACTIVE_FILL } else { CELL_FILL })).collect();
        rows.push(Tree::row(3.0, tabs));
    }
    Some(Tree::column(3.0, rows))
}

pub fn hero_block(hero: &HeroHud) -> Tree {
    let points = if hero.skill_points > 0 { format!("{} skill points", hero.skill_points) } else { String::new() };
    let attributes = format!("str {}   agi {}   int {}", hero.strength, hero.agility, hero.intelligence);
    let span = (hero.xp_to - hero.xp_from).max(1);
    let earned = if hero.xp_to > hero.xp_from { format!("{} / {} xp", hero.xp, hero.xp_to) } else { "highest level".to_owned() };
    Tree::column(
        3.0,
        vec![
            Tree::row(0.0, vec![Tree::text(hero.name.clone(), BODY, PLAIN_COLOUR).one_line()]).node(|n| n.overflow = Overflow::clip()),
            Tree::row(8.0, vec![Tree::small(format!("level {}", hero.level), PLAIN_COLOUR).one_line(), Tree::small(points, GOLD).one_line()]),
            Tree::bar(180.0, 15.0, hero.hp, hero.hp_max, HEALTH, format!("{} / {}", hero.hp, hero.hp_max)),
            Tree::bar(180.0, 15.0, hero.mana, hero.mana_max, MANA, format!("{} / {}", hero.mana, hero.mana_max)),
            Tree::bar(180.0, 12.0, hero.xp - hero.xp_from, span, EXPERIENCE, earned),
            Tree::small(format!("damage {}   armor {}", hero.damage, hero.armor), DIM),
            Tree::small(format!("speed {}", hero.speed), DIM),
            Tree::small(attributes, DIM),
        ],
    )
    .wide(184.0)
}

fn buyback_label(hud: &HudView) -> String {
    let wait = if hud.buyback_wait_s > 0 { format!("  cooldown {}s", hud.buyback_wait_s) } else { String::new() };
    format!("Buyback {}g{wait}", hud.buyback_cost)
}

fn buyback_button(scene: &Scene) -> Tree {
    let hud = scene.hud;
    let dead = hud.hero.as_ref().is_some_and(|h| !h.alive);
    let tip = if hud.buyback_ready { "Come back at once" } else if dead { "Not enough gold, or still on cooldown" } else { "Only while your hero is dead" };
    Tree::button(buyback_label(hud), UiAct::Buyback).fill(if hud.buyback_ready { ACTIVE_FILL } else { CELL_FILL }).tip(tip)
}

pub fn hero_bar(scene: &Scene) -> Tree {
    let hud = scene.hud;
    let mut stack = Vec::new();
    stack.extend(selection_tiles(scene));
    let mut purse = vec![Tree::text(format!("{} gold", hud.gold), BODY, GOLD), Tree::small(format!("{} reliable", hud.reliable), DIM), buyback_button(scene)];
    let glyph = if hud.glyph_left_s > 0 { format!("Glyph {}", clock(hud.glyph_left_s)) } else { "Glyph".to_owned() };
    purse.push(Tree::button(glyph, UiAct::Glyph).fill(if hud.glyph_left_s > 0 { CELL_FILL } else { ACTIVE_FILL }).tip("Protect your side's buildings for a few seconds (F)"));
    purse.push(Tree::button("Taunt", UiAct::Taunt));
    let mut row = Vec::new();
    if let Some(hero) = &hud.hero {
        if !hero.statuses.is_empty() {
            let shown = hero.statuses.iter().map(|(name, left)| Tree::small(format!("{} {}", item_title(name), short_seconds(*left)), GOLD).padded(4.0, 1.0).fill(PANEL_FILL).edge(EDGE)).collect();
            stack.push(Tree::row(4.0, shown));
        }
        row.push(hero_block(hero));
        row.push(Tree::row(3.0, hero.abilities.iter().map(|ability| ability_cell(scene, hero, ability)).collect()));
        let line = |from: u8| Tree::row(2.0, (from..from + 3).map(|slot| item_cell(scene, &hero.items, slot)).collect());
        row.push(Tree::column(2.0, vec![line(0), line(3), line(6), item_cell(scene, &hero.items, NEUTRAL_SLOT)]));
    } else {
        row.push(Tree::text("No hero yet", BODY, DIM));
        let orders = [("Move", KeyAction::Move), ("Attack-move", KeyAction::AttackMove), ("Stop", KeyAction::Stop), ("Hold", KeyAction::Hold), ("Patrol", KeyAction::Patrol)];
        row.push(Tree::row(4.0, orders.into_iter().map(|(label, action)| Tree::button(label, UiAct::Command(action))).collect()));
    }
    row.push(Tree::column(3.0, purse));
    let bar = Tree::row(8.0, row).padded(8.0, 5.0).fill(PANEL_FILL).edge(EDGE).solid();
    stack.push(bar);
    let left = ((scene.width - RIGHT_COLUMN - HERO_BAR_WIDTH) / 2.0).max(0.0);
    Tree::column(4.0, stack).node(|n| {
        n.position_type = PositionType::Absolute;
        n.left = Val::Px(left);
        n.bottom = Val::Px(6.0);
        n.align_items = AlignItems::FlexStart;
    })
}

pub fn courier_box(scene: &Scene) -> Tree {
    let mut lines = Vec::new();
    match &scene.hud.courier {
        Some(courier) if courier.alive => {
            let load: Vec<String> = courier.items.iter().map(|item| item_title(&item.name)).collect();
            lines.push(Tree::row(6.0, vec![Tree::button("Courier", UiAct::Select(courier.unit)).tip("Select it (F8)"), Tree::small(if load.is_empty() { "carries nothing".to_owned() } else { load.join(", ") }, DIM)]));
            lines.push(Tree::wrapped(3.0, COURIER_BUTTONS.iter().map(|&(button, label, tip)| Tree::button(label, UiAct::Courier(button)).tip(tip)).collect()));
        }
        Some(courier) => lines.push(Tree::small(format!("Courier back in {}", clock(courier.respawn_s)), BAD)),
        None => lines.push(Tree::small("no courier", DIM)),
    }
    Tree::column(4.0, lines).padded(5.0, 4.0).wide(232.0).fill(PANEL_FILL).edge(EDGE).solid().node(|n| {
        n.position_type = PositionType::Absolute;
        n.right = Val::Px(4.0);
        n.bottom = Val::Px(238.0);
    })
}

pub fn notice_lines(notices: &Notices, kept: usize, size: f32) -> Vec<Tree> {
    let skipped = notices.lines.len().saturating_sub(kept);
    notices.lines.iter().skip(skipped).map(|notice| Tree::spans(notice.spans.clone(), size)).collect()
}

pub fn whole_lines(lines: Vec<Tree>, height: f32) -> Tree {
    let rows = lines
        .into_iter()
        .rev()
        .map(|line| {
            line.node(|n| {
                n.width = Val::Percent(100.0);
                n.flex_shrink = 0.0;
                n.padding = UiRect::horizontal(Val::Px(LINE_PADDING));
            })
        })
        .collect();
    Tree::column(1.0, rows).node(|n| {
        n.flex_direction = FlexDirection::ColumnReverse;
        n.flex_wrap = FlexWrap::Wrap;
        n.align_content = AlignContent::FlexStart;
        n.column_gap = Val::Px(LINE_PADDING);
        n.flex_basis = Val::Px(0.0);
        n.flex_grow = 1.0;
        n.height = Val::Px(height);
        n.overflow = Overflow::clip();
    })
}

pub fn raised_notices(notices: &Notices) -> Vec<Tree> {
    notice_lines(notices, usize::MAX, BODY).into_iter().map(|line| line.fill(PANEL_FILL).node(|n| n.align_self = AlignSelf::FlexStart).above_windows()).collect()
}

pub fn typing_line(prompt: &str, draft: &str) -> Tree {
    Tree::row(0.0, vec![Tree::text(format!("[{prompt}] {draft}_"), BODY, PLAIN_COLOUR)]).padded(6.0, 3.0).fill(PANEL_FILL).edge(ARMED_EDGE)
}

pub fn chat_line(scene: &Scene) -> Option<Tree> {
    let Some(TextFocus::Chat(channel)) = scene.panels.focus else { return None };
    let to = match channel {
        super::chat_view::Channel::All => "All",
        super::chat_view::Channel::Allies => "Allies",
    };
    Some(typing_line(to, &scene.panels.draft))
}

pub fn notice_area(scene: &Scene, said_elsewhere: bool) -> Tree {
    let mut lines = if said_elsewhere { Vec::new() } else { raised_notices(scene.notices) };
    if let Some(typed) = chat_line(scene) {
        lines.extend((!said_elsewhere).then(|| typed.above_windows()));
    } else {
        lines.push(Tree::row(0.0, vec![Tree::button("Chat", UiAct::Chat).tip("Enter: allies. Shift+Enter: everyone")]));
    }
    Tree::column(3.0, lines).wide(PANEL_WIDTH - 16.0).node(|n| {
        n.position_type = PositionType::Absolute;
        n.left = Val::Px(8.0);
        n.bottom = Val::Px(HERO_BAR_TOP + 40.0);
    })
}

fn recap_lines(lines: &[String]) -> impl Iterator<Item = Tree> {
    lines.iter().map(|line| Tree::text(line.clone(), SMALL, PLAIN_COLOUR))
}

fn fight_part(hud: &HudView, closed: Option<u32>) -> Vec<Tree> {
    let Some(fight) = hud.fight.as_ref().filter(|fight| closed != Some(fight.id)) else { return Vec::new() };
    let close = Tree::row(0.0, vec![Tree::button("Close", UiAct::CloseFight(fight.id))]);
    recap_lines(&fight.lines).chain([close]).collect()
}

pub fn fallen_panel(scene: &Scene) -> Option<Tree> {
    let hud = scene.hud;
    let dead = hud.hero.as_ref().filter(|hero| !hero.alive && !hero.hidden);
    let mut lines = fight_part(hud, scene.panels.closed_fight);
    if dead.is_none() && hud.recap.is_empty() && lines.is_empty() {
        return None;
    }
    lines.extend(recap_lines(&hud.recap));
    if let Some(hero) = dead {
        lines.push(Tree::text(format!("Respawn in {} s", hero.respawn_s), BODY, GOOD));
        lines.push(buyback_button(scene));
    }
    Some(Tree::column(3.0, lines).padded(8.0, 6.0).wide(280.0).placed(scene.width - 288.0, 64.0).fill(PANEL_FILL).edge(EDGE).solid())
}

pub fn aim_hint(scene: &Scene) -> Option<Tree> {
    let text = match (scene.controls.armed, scene.controls.next) {
        (Some(armed), _) => match armed.aim {
            Aim::Unit => "Click a unit to cast on",
            Aim::Point => "Click the ground to cast at",
            Aim::UnitOrPoint => "Click a unit or the ground to cast",
        },
        (None, NextClick::AttackMove) => "Click where to attack-move, or an enemy",
        (None, NextClick::Move) => "Click where to move",
        (None, NextClick::Patrol) => "Click where to patrol",
        (None, NextClick::Drop(_)) => "Item armed: click it again to sell, another slot to move it, the ground to drop it, an ally to give it",
        (None, NextClick::None) => return None,
    };
    let line = Tree::row(0.0, vec![Tree::text(text, BODY, GOLD)]).padded(8.0, 4.0).fill(PANEL_FILL).edge(ARMED_EDGE);
    Some(line.placed((scene.width / 2.0 - 200.0).max(0.0), if scene.full { 4.0 } else { 74.0 }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::FightHud;

    #[test]
    fn long_waits_read_in_whole_seconds_and_short_ones_in_tenths() {
        assert_eq!(short_seconds(12.2), "13");
        assert_eq!(short_seconds(3.3), "3.3");
        assert_eq!(short_seconds(0.5), "0.5");
    }

    #[test]
    fn the_buyback_button_counts_its_cooldown_down() {
        let mut hud = HudView { buyback_cost: 300, buyback_wait_s: 41, ..Default::default() };
        assert_eq!(buyback_label(&hud), "Buyback 300g  cooldown 41s");
        hud.buyback_wait_s = 0;
        assert_eq!(buyback_label(&hud), "Buyback 300g");
    }

    #[test]
    fn a_closed_teamfight_stays_closed_and_the_next_one_opens() {
        let hud = |id: u32| HudView { fight: Some(FightHud { id, lines: vec!["Teamfight".to_owned()] }), ..Default::default() };
        let words = |parts: &[Tree]| format!("{parts:?}");
        let open = fight_part(&hud(3), None);
        assert!(words(&open).contains("Teamfight") && words(&open).contains("CloseFight(3)"));
        assert!(fight_part(&hud(3), Some(3)).is_empty());
        assert_eq!(fight_part(&hud(4), Some(3)).len(), 2);
    }

    #[test]
    fn the_draft_mode_and_every_offered_hero_fit_their_buttons() {
        use crate::shell::panels::{lines_of, LETTER_WIDTH_PER_SIZE};
        let letters = |width: f32, size: f32| (width / (size * LETTER_WIDTH_PER_SIZE)) as usize;
        for mode in crate::shell::draft::Mode::ALL {
            assert!(mode_text(mode).chars().count() <= letters(MODE_RECT[2], MODE_TEXT), "{}", mode_text(mode));
        }
        for pack in [Pack::Moba, Pack::Bota] {
            for hero in pack.roster().heroes {
                let text = pick_text(pack, hero);
                assert!(lines_of(&text, letters(pick_rect(0)[2], SMALL)).is_some_and(|lines| lines <= 2), "{text}");
            }
        }
    }

    #[test]
    fn an_ability_without_a_key_shows_none() {
        assert_eq!(key_name(char::default()), "");
        assert_eq!(key_name('q'), "Q");
    }

    #[test]
    fn the_witness_scripts_find_the_lobby_buttons_where_they_were() {
        assert_eq!((FILL_RECT, START_RECT), ([16.0, 90.0, 200.0, 34.0], [16.0, 132.0, 200.0, 34.0]));
        assert_eq!(remove_rect(1), [180.0, 332.0, 120.0, 26.0]);
    }
}
