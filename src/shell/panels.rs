use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::message::MessageReader;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::ui::{ComputedNode, FocusPolicy, IgnoreScroll, RelativeCursorPosition, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use super::chat_view::{coloured, readable, readable_on, rgb, Channel, Notices, SeatNames, PLAIN_COLOUR};
use super::controls::{skill_up, Controls, Intent, KeyAction, NextClick, Selection};
use super::match_view::{BoardArea, Intents, LocalSeat, Outcome, ShellSet, Sight};
use super::draft::hero_title;
use super::lobby::{hero_at, Action, Lobby, RANDOM_PICK};
use super::plugin::{playing, AppState, LOCAL_PEER};
use super::ping_wheel::{wheel_tree, PingWheel};
use super::seam::{HudView, Order, ScoreRow, Seat, SeatKind, ShopRow, ACT_BUY, MAX_SEATS};
use crate::games::moba::action::{ChatCommand, CourierOrder, RuleAction, SettingKey};
use crate::games::moba::hud::{self as moba_hud, sale_denied, shop_denied, ItemInfo, Offer, CATEGORIES};
use crate::games::moba::pings;
use crate::games::moba::post_view::{self, Cell, Choice, Commend, Report, Section, Tab, Tone, TABS, TEAM_VIEW};
use crate::games::moba::rules::Pack;
use crate::games::moba::scoreboard::Panel;
use crate::games::moba::{modes, seat_colours, ui_fill};

pub const PANEL_LAYER: i32 = 20;
const NOTICE_LAYER: i32 = 25;
const TIP_LAYER: i32 = 50;
const SMALL: f32 = 11.0;
const BODY: f32 = 13.0;
const TITLE: f32 = 17.0;
const VERDICT: f32 = 34.0;
const LINE_PX: f32 = 20.0;
const TIP_WIDTH: f32 = 300.0;
const SHOP_COLUMN_WIDTH: f32 = 440.0;
const CELL_GAP: f32 = 4.0;
pub const NEUTRAL_SLOT: u8 = 9;
const REFUSED_COLOUR: Color = Color::srgb(1.0, 0.55, 0.45);
const ALL_ITEMS: &str = "all";
const REFUSED_SECONDS: f32 = 3.0;
const GRAPH_HEIGHT: f32 = 60.0;
const GRAPH_NAME_WIDTH: f32 = 120.0;
const GRAPH_BAR_GAP: f32 = 1.0;
const GRAPH_BAR_MAX: f32 = 24.0;
const LOBBY_LEFT: f32 = 340.0;
const TILE_WIDTH: f32 = 96.0;
const TILE_HEIGHT: f32 = 19.0;
const TILE_PADDING: f32 = 4.0;
const LOBBY_BOTTOM: f32 = 8.0;
const LOBBY_WIDTH: f32 = 924.0;
const LOBBY_PADDING: f32 = 8.0;
const LOBBY_GROUP_WIDTH: f32 = 297.0;
const LOBBY_NOTICES: usize = 3;
const LOBBY_NOTICES_HEIGHT: f32 = 57.0;
const LOBBY_SEATS_WIDTH: f32 = 2.0 * (LOBBY_GROUP_WIDTH + LOBBY_PADDING);
const LOBBY_SHOWN_HEIGHT: f32 = 165.0;
const LOBBY_SHOWN_GAP: f32 = 6.0;
const SHOWN_PADDING: f32 = 10.0;
const SCORE_HEAD_WIDTH: f32 = 260.0;
const SCORE_NOTICES: usize = 3;
const SCORE_NOTICES_HEIGHT: f32 = 54.0;
const OWN_ROW_FILL: Color = Color::srgb(0.1, 0.14, 0.2);
const RESULT_TOP: f32 = 16.0;
const RESULT_AROUND_THE_PAGE: f32 = 190.0;
const GRAPH_GAP: f32 = 14.0;
const SCROLL_BAR_WIDTH: f32 = 8.0;
const SCROLL_BAR_ROOM: f32 = 12.0;
const LEAST_THUMB: f32 = 24.0;
const TRACK_FILL: Color = Color::srgb(0.16, 0.18, 0.22);
const THUMB_FILL: Color = Color::srgb(0.62, 0.66, 0.74);

pub const DIM: Color = Color::srgb(0.6, 0.62, 0.65);
pub const GOLD: Color = Color::srgb(0.95, 0.77, 0.24);
pub const GOOD: Color = Color::srgb(0.45, 0.95, 0.5);
pub const BAD: Color = Color::srgb(1.0, 0.45, 0.4);
pub const PANEL_FILL: Color = Color::srgba(0.06, 0.07, 0.09, 0.92);
const WINDOW_FILL: Color = Color::srgb(0.06, 0.07, 0.09);
pub const CELL_FILL: Color = Color::srgb(0.14, 0.16, 0.2);
pub const BUTTON_FILL: Color = Color::srgb(0.2, 0.26, 0.38);
pub const ACTIVE_FILL: Color = Color::srgb(0.32, 0.42, 0.24);
pub const EDGE: Color = Color::srgb(0.3, 0.33, 0.38);
pub const ARMED_EDGE: Color = Color::srgb(1.0, 0.85, 0.3);
const HOVER_EDGE: Color = Color::srgb(0.85, 0.88, 0.95);

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub colour: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Window {
    Shop,
    Skills,
    Scoreboard,
    NetWorth,
    Settings,
    Controls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Toggle {
    OneHand,
    AutoAttack,
    BottleAutoPickup,
    QuestLog,
    CourierShared,
    DenyMarks,
    AutoDeliver,
}

const ON_AT_START: [Toggle; 3] = [Toggle::AutoAttack, Toggle::BottleAutoPickup, Toggle::AutoDeliver];

const TOGGLES: [(Toggle, &str); 7] = [
    (Toggle::OneHand, "One-hand casting: a spell takes the nearest enemy"),
    (Toggle::AutoAttack, "Attack on its own"),
    (Toggle::BottleAutoPickup, "Bottle picks up runes on its own"),
    (Toggle::QuestLog, "Credits and contacts"),
    (Toggle::CourierShared, "Allies may use my courier"),
    (Toggle::DenyMarks, "Mark creeps that can be denied"),
    (Toggle::AutoDeliver, "The courier delivers bought items on its own"),
];

fn setting_action(toggle: Toggle, on: bool) -> RuleAction {
    let key = match toggle {
        Toggle::OneHand => SettingKey::OneHand,
        Toggle::AutoAttack => SettingKey::AutoAttack,
        Toggle::BottleAutoPickup => SettingKey::BottleAutoPickup,
        Toggle::QuestLog => SettingKey::QuestLog,
        Toggle::CourierShared => SettingKey::CourierShared,
        Toggle::DenyMarks => SettingKey::DenyMarks,
        Toggle::AutoDeliver => return RuleAction::Chat(ChatCommand::AutoDeliver(on)),
    };
    RuleAction::Setting { key, value: i32::from(on) }
}

fn toggle_of(key: SettingKey) -> Option<Toggle> {
    match key {
        SettingKey::OneHand => Some(Toggle::OneHand),
        SettingKey::AutoAttack => Some(Toggle::AutoAttack),
        SettingKey::BottleAutoPickup => Some(Toggle::BottleAutoPickup),
        SettingKey::QuestLog => Some(Toggle::QuestLog),
        SettingKey::CourierShared => Some(Toggle::CourierShared),
        SettingKey::DenyMarks => Some(Toggle::DenyMarks),
        SettingKey::QuickCast(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourierButton {
    Home,
    Deliver,
    DeliverAndReturn,
    Drop,
    TakeItems,
    Secret,
    Burst,
    Shield,
    Ping,
    Skin,
}

impl CourierButton {
    fn action(self) -> RuleAction {
        RuleAction::Courier(match self {
            CourierButton::Home => CourierOrder::Return,
            CourierButton::Deliver => CourierOrder::Transfer,
            CourierButton::DeliverAndReturn => CourierOrder::TransferAndReturn,
            CourierButton::Drop => CourierOrder::Drop,
            CourierButton::TakeItems => CourierOrder::TakeItems,
            CourierButton::Secret => CourierOrder::Secret,
            CourierButton::Burst => CourierOrder::Burst,
            CourierButton::Shield => CourierOrder::Shield,
            CourierButton::Ping => return RuleAction::CourierPing,
            CourierButton::Skin => return RuleAction::CourierSkin,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiAct {
    Toggle(Window),
    Board,
    Cast(u8),
    SkillUp(u8),
    QuickCast(u8),
    Item(u8),
    Unstash(u8),
    StashArmed,
    SellArmed,
    GrabAll,
    Buy(i32),
    Pick(i32),
    Pin(i32),
    Build(i32),
    QuickBuy,
    Category(String),
    Search,
    Chat,
    Talent { tier: u8, side: u8 },
    Buyback,
    Glyph,
    Taunt,
    Courier(CourierButton),
    Command(KeyAction),
    Select(u32),
    Page(usize),
    Setting(Toggle),
    Commend(u8),
    Post(Tab),
    Compare { side: i64, player: u8 },
    TeamView,
    ShowPost(bool),
    CloseShown(String),
    CloseFight(u32),
    PickHero(u8),
    Mode(u8),
    OtherGame(Pack),
    CopyInvite,
    TakeSeat(u8),
    LeaveSeat,
    Ready(bool),
    PlayAgain,
    NewGame,
    SaveReplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFocus {
    Chat(Channel),
    Search,
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub play_again: bool,
    pub new_game: bool,
    pub save_replay: bool,
    pub other_game: Option<Pack>,
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct InviteLink {
    pub offered: bool,
    pub area: Option<Rect>,
}

pub fn query_with_game(search: &str, pack: Pack) -> String {
    let kept = search.trim_start_matches('?').split('&').filter(|part| !part.is_empty() && part.split('=').next() != Some("game"));
    let mut query: String = kept.map(|part| format!("{part}&")).collect();
    query.insert(0, '?');
    query.push_str("game=");
    query.push_str(pack.name());
    query
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub place: String,
    pub slot: u8,
    pub name: String,
    pub count: i64,
    pub refusal: String,
    pub tip: String,
}

impl Held {
    fn read(cells: &[String]) -> Option<Held> {
        let [place, slot, name, count, refusal, tip] = <&[String; 6]>::try_from(cells).ok()?;
        Some(Held { place: place.clone(), slot: slot.parse().ok()?, name: name.clone(), count: count.parse().ok()?, refusal: refusal.clone(), tip: tip.clone() })
    }
}

#[derive(Debug, Default)]
pub struct Info {
    pub items: Vec<ItemInfo>,
    pub offers: Vec<Offer>,
    pub shop_note: String,
    pub held: Vec<Held>,
    pub scores: Panel,
    pub worth: Panel,
    pub modes: Panel,
    pub report: Option<Report>,
}

impl Info {
    pub fn take(&mut self, panel: &Panel) {
        match panel.id.as_str() {
            moba_hud::ITEMS => self.items = ItemInfo::read(panel),
            moba_hud::SHOP => {
                self.offers = Offer::read(panel);
                self.shop_note.clone_from(&panel.text);
            }
            moba_hud::INVENTORY => self.held = panel.rows.iter().filter_map(|cells| Held::read(cells)).collect(),
            moba_hud::SCORES => self.scores = panel.clone(),
            moba_hud::NET_WORTH => self.worth = panel.clone(),
            moba_hud::MODES => self.modes = panel.clone(),
            _ => {
                if let Some(report) = Report::decode(panel) {
                    self.report = Some(report);
                }
            }
        }
    }

    pub fn item(&self, index: i32) -> Option<&ItemInfo> {
        self.items.iter().find(|item| item.index == index)
    }

    pub fn offer(&self, index: i32) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.index == index)
    }

    pub fn price(&self, row: &ShopRow) -> i64 {
        self.offer(row.index).map_or(row.cost, |offer| offer.price)
    }

    pub fn in_slot(&self, slot: u8) -> Option<&Held> {
        self.held.iter().find(|held| held.place != STASH && held.slot == slot)
    }

    pub fn stash(&self) -> impl Iterator<Item = &Held> {
        self.held.iter().filter(|held| held.place == STASH)
    }
}

const STASH: &str = "stash";

#[derive(Resource, Default)]
pub struct PanelState {
    pub focus: Option<TextFocus>,
    pub draft: String,
    pub search: String,
    pub shown: BTreeMap<String, Panel>,
    pub dirty: bool,
    pub page: usize,
    pub closed_fight: Option<u32>,
    open: BTreeSet<Window>,
    held: BTreeSet<Window>,
    category: Option<String>,
    picked: Option<i32>,
    pinned: BTreeSet<i32>,
    build: Vec<i32>,
    settings: BTreeMap<(u8, Toggle), bool>,
    pub info: Info,
    choice: Choice,
    post_hidden: bool,
}

impl PanelState {
    pub fn typing(&self) -> bool {
        self.focus.is_some()
    }

    pub fn field(&mut self, focus: TextFocus) -> &mut String {
        match focus {
            TextFocus::Chat(_) => &mut self.draft,
            TextFocus::Search => &mut self.search,
        }
    }

    pub fn setting(&self, seat: u8, toggle: Toggle) -> bool {
        self.settings.get(&(seat, toggle)).copied().unwrap_or_else(|| ON_AT_START.contains(&toggle))
    }

    pub fn remember(&mut self, seat: u8, sent: &RuleAction) {
        let (toggle, on) = match *sent {
            RuleAction::Setting { key, value } => {
                let Some(toggle) = toggle_of(key) else { return };
                let flips = toggle == Toggle::BottleAutoPickup && !matches!(value, 0 | 1);
                (toggle, if flips { !self.setting(seat, toggle) } else { value != 0 })
            }
            RuleAction::Chat(ChatCommand::ShowDeny(on) | ChatCommand::CreepStatsPanel(on)) => (Toggle::DenyMarks, on),
            RuleAction::Chat(ChatCommand::AutoDeliver(on)) => (Toggle::AutoDeliver, on),
            _ => return,
        };
        self.settings.insert((seat, toggle), on);
    }

    pub fn is_open(&self, window: Window) -> bool {
        self.open.contains(&window) || self.held.contains(&window)
    }

    fn flip(&mut self, window: Window) {
        if !self.open.remove(&window) {
            self.open.insert(window);
        }
    }
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiHover(pub bool);

#[derive(Component)]
pub struct Click(pub UiAct);

#[derive(Component)]
struct Tip(String);

#[derive(Component)]
struct Edge(Color);

#[derive(Component)]
struct Scrolls;

#[derive(Component)]
struct ScrollBar {
    track: Entity,
    thumb: Entity,
}

#[derive(Component)]
struct ScrollTrack(Entity);

#[derive(Component)]
struct TipBox;

#[derive(Component)]
struct TipText;

#[derive(Clone, Debug, PartialEq)]
struct Own {
    node: Node,
    fill: Color,
    edge: Color,
    act: Option<UiAct>,
    tip: Option<String>,
    spans: Option<Vec<Span>>,
    size: f32,
    one_line: bool,
    solid: bool,
    scrolls: bool,
    layer: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    own: Own,
    kids: Vec<Tree>,
}

impl Tree {
    pub fn new(node: Node, kids: Vec<Tree>) -> Tree {
        Tree { own: Own { node, fill: Color::NONE, edge: Color::NONE, act: None, tip: None, spans: None, size: BODY, one_line: false, solid: false, scrolls: false, layer: None }, kids }
    }

    pub fn row(gap: f32, kids: Vec<Tree>) -> Tree {
        Tree::new(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(gap), ..default() }, kids)
    }

    pub fn wrapped(gap: f32, kids: Vec<Tree>) -> Tree {
        Tree::row(gap, kids).node(|n| {
            n.flex_wrap = FlexWrap::Wrap;
            n.row_gap = Val::Px(gap);
        })
    }

    pub fn column(gap: f32, kids: Vec<Tree>) -> Tree {
        Tree::new(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }, kids)
    }

    pub fn spans(spans: Vec<Span>, size: f32) -> Tree {
        let mut tree = Tree::new(Node::default(), Vec::new());
        tree.own.spans = Some(spans);
        tree.own.size = size;
        tree
    }

    pub fn text(text: impl Into<String>, size: f32, colour: Color) -> Tree {
        Tree::spans(vec![Span { text: text.into(), colour }], size)
    }

    pub fn label(text: impl Into<String>) -> Tree {
        Tree::text(text, BODY, PLAIN_COLOUR)
    }

    pub fn small(text: impl Into<String>, colour: Color) -> Tree {
        Tree::text(text, SMALL, colour)
    }

    pub fn title(text: impl Into<String>) -> Tree {
        Tree::text(text, TITLE, PLAIN_COLOUR)
    }

    pub fn button(text: impl Into<String>, act: UiAct) -> Tree {
        Tree::row(0.0, vec![Tree::label(text)]).padded(6.0, 3.0).fill(BUTTON_FILL).edge(EDGE).act(act)
    }

    pub fn bar(width: f32, height: f32, now: i64, max: i64, colour: Color, text: String) -> Tree {
        let share = (now.max(0) as f32 / max.max(1) as f32).clamp(0.0, 1.0);
        let filled = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px((width * share).round()), height: Val::Px(height), ..default() };
        Tree::new(
            Node { width: Val::Px(width), height: Val::Px(height), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            vec![Tree::new(filled, Vec::new()).fill(colour), Tree::small(text, Color::WHITE)],
        )
        .fill(Color::srgb(0.1, 0.1, 0.12))
    }

    pub fn node(mut self, change: impl FnOnce(&mut Node)) -> Tree {
        change(&mut self.own.node);
        self
    }

    pub fn padded(self, across: f32, down: f32) -> Tree {
        self.node(|n| n.padding = UiRect::axes(Val::Px(across), Val::Px(down)))
    }

    pub fn sized(self, width: f32, height: f32) -> Tree {
        self.node(|n| {
            n.width = Val::Px(width);
            n.height = Val::Px(height);
        })
    }

    fn at_least_high(self, height: f32) -> Tree {
        self.node(|n| n.min_height = Val::Px(height))
    }

    fn tiles(gap: f32, kids: Vec<Tree>) -> Tree {
        Tree::wrapped(gap, kids).node(|n| n.align_items = AlignItems::Stretch)
    }

    pub fn wide(self, width: f32) -> Tree {
        self.node(|n| n.width = Val::Px(width))
    }

    pub fn fill(mut self, colour: Color) -> Tree {
        self.own.fill = colour;
        self
    }

    pub fn edge(mut self, colour: Color) -> Tree {
        self.own.edge = colour;
        self.node(|n| n.border = UiRect::all(Val::Px(1.0)))
    }

    pub fn above_windows(mut self) -> Tree {
        self.own.layer = Some(NOTICE_LAYER);
        self
    }

    pub fn act(mut self, act: UiAct) -> Tree {
        self.own.act = Some(act);
        self
    }

    pub fn tip(mut self, tip: impl Into<String>) -> Tree {
        self.own.tip = Some(tip.into());
        self
    }

    pub fn scrolling(mut self, height: f32) -> Tree {
        self.own.scrolls = true;
        self.node(|n| {
            n.max_height = Val::Px(height);
            n.overflow = Overflow::scroll_y();
            if !matches!(n.padding.right, Val::Px(room) if room >= SCROLL_BAR_ROOM) {
                n.padding.right = Val::Px(SCROLL_BAR_ROOM);
            }
        })
    }

    pub fn one_line(mut self) -> Tree {
        self.own.one_line = true;
        self
    }

    pub fn solid(mut self) -> Tree {
        self.own.solid = true;
        self
    }

    pub fn placed(self, left: f32, top: f32) -> Tree {
        self.node(|n| {
            n.position_type = PositionType::Absolute;
            n.left = Val::Px(left);
            n.top = Val::Px(top);
        })
    }
}

struct Mounted {
    entity: Entity,
    own: Own,
    kids: Vec<Mounted>,
}

fn mount(commands: &mut Commands, parent: Option<Entity>, tree: Tree) -> Mounted {
    let Tree { own, kids } = tree;
    let entity = commands.spawn((own.node.clone(), BackgroundColor(own.fill), BorderColor::all(own.edge))).id();
    match parent {
        Some(parent) => {
            commands.entity(entity).insert(ChildOf(parent));
        }
        None => {
            commands.entity(entity).insert(GlobalZIndex(PANEL_LAYER));
        }
    }
    dress(commands, entity, None, &own);
    let kids = kids.into_iter().map(|kid| mount(commands, Some(entity), kid)).collect();
    Mounted { entity, own, kids }
}

fn reacts(own: &Own) -> bool {
    own.solid || own.scrolls || own.act.is_some() || own.tip.is_some()
}

fn head_text(spans: &[Span]) -> &str {
    spans.first().map_or("", |head| head.text.as_str())
}

fn head_colour(spans: &[Span]) -> Color {
    spans.first().map_or(PLAIN_COLOUR, |head| head.colour)
}

fn tail(spans: &[Span]) -> &[Span] {
    spans.get(1..).unwrap_or_default()
}

fn dress(commands: &mut Commands, entity: Entity, old: Option<&Own>, new: &Own) {
    let changed = |same: fn(&Own, &Own) -> bool| old.is_none_or(|old| !same(old, new));
    let mut target = commands.entity(entity);
    if old.is_some() {
        if changed(|a, b| a.node == b.node) {
            target.insert(new.node.clone());
        }
        if changed(|a, b| a.fill == b.fill) {
            target.insert(BackgroundColor(new.fill));
        }
        if changed(|a, b| a.edge == b.edge) {
            target.insert(BorderColor::all(new.edge));
        }
    }
    if changed(|a, b| a.edge == b.edge) {
        target.insert(Edge(new.edge));
    }
    if reacts(new) != old.is_some_and(reacts) {
        if reacts(new) {
            target.insert(Interaction::default());
        } else {
            target.remove::<Interaction>();
        }
    }
    if old.map(|old| old.solid) != Some(new.solid) {
        target.insert(if new.solid { FocusPolicy::Block } else { FocusPolicy::Pass });
    }
    if new.scrolls && !old.is_some_and(|old| old.scrolls) {
        target.insert((Scrolls, ScrollPosition::default()));
    } else if !new.scrolls && old.is_some_and(|old| old.scrolls) {
        target.remove::<Scrolls>();
    }
    let layer = old.and_then(|old| old.layer);
    if layer != new.layer {
        match new.layer {
            Some(layer) => {
                target.insert(GlobalZIndex(layer));
            }
            None => {
                target.remove::<GlobalZIndex>();
            }
        }
    }
    if old.map(|old| &old.act) != Some(&new.act) {
        match &new.act {
            Some(act) => {
                target.insert(Click(act.clone()));
            }
            None => {
                target.remove::<Click>();
            }
        }
    }
    if old.map(|old| &old.tip) != Some(&new.tip) {
        match &new.tip {
            Some(tip) => {
                target.insert(Tip(tip.clone()));
            }
            None => {
                target.remove::<Tip>();
            }
        }
    }
    if let Some(spans) = &new.spans {
        let before = old.and_then(|old| old.spans.as_deref());
        let resized = changed(|a, b| a.size == b.size);
        let font = || TextFont { font_size: FontSize::Px(new.size), ..default() };
        if before.map(head_text) != Some(head_text(spans)) {
            target.insert(Text::new(head_text(spans)));
        }
        if resized {
            target.insert(font());
        }
        if before.map(head_colour) != Some(head_colour(spans)) {
            target.insert(TextColor(head_colour(spans)));
        }
        if old.is_some_and(|old| old.one_line) != new.one_line {
            target.insert(if new.one_line { TextLayout::no_wrap() } else { TextLayout::default() });
        }
        if resized || before.map(tail) != Some(tail(spans)) {
            if before.is_some_and(|before| before.len() > 1) {
                target.despawn_children();
            }
            for span in tail(spans) {
                commands.spawn((TextSpan::new(span.text.clone()), font(), TextColor(span.colour), ChildOf(entity)));
            }
        }
    }
}

fn sync(commands: &mut Commands, mounted: &mut Mounted, tree: Tree) {
    let Tree { own, kids } = tree;
    if mounted.own != own {
        dress(commands, mounted.entity, Some(&mounted.own), &own);
        mounted.own = own;
    }
    let wanted = kids.len();
    let same = kids.iter().zip(&mounted.kids).take_while(|(kid, held)| kid.own.spans.is_some() == held.own.spans.is_some()).count();
    for stale in mounted.kids.drain(same..) {
        commands.entity(stale.entity).despawn();
    }
    mounted.kids.reserve(wanted - same);
    for (at, kid) in kids.into_iter().enumerate() {
        if at < same {
            sync(commands, &mut mounted.kids[at], kid);
        } else {
            let held = mount(commands, Some(mounted.entity), kid);
            mounted.kids.push(held);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelId {
    Lobby,
    Top,
    Hero,
    Courier,
    Notices,
    Fallen,
    Aim,
    Wheel,
    Shop,
    Skills,
    Scoreboard,
    NetWorth,
    Settings,
    Controls,
    Shown,
    Post,
}

#[derive(Resource, Default)]
struct Mounts(BTreeMap<PanelId, Mounted>);

impl Mounts {
    fn show(&mut self, commands: &mut Commands, id: PanelId, tree: Option<Tree>) {
        match (self.0.get_mut(&id), tree) {
            (Some(mounted), Some(tree)) => sync(commands, mounted, tree),
            (None, Some(tree)) => {
                let mounted = mount(commands, None, tree);
                self.0.insert(id, mounted);
            }
            (Some(_), None) => {
                if let Some(gone) = self.0.remove(&id) {
                    commands.entity(gone.entity).despawn();
                }
            }
            (None, None) => {}
        }
    }
}

pub struct PanelsPlugin;

impl Plugin for PanelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PanelState>()
            .init_resource::<UiHover>()
            .init_resource::<PageRequest>()
            .init_resource::<Mounts>()
            .init_resource::<InviteLink>()
            .add_systems(Update, watch_invite.before(ShellSet::Watch))
            .add_systems(Update, watch_hover.before(ShellSet::Watch).run_if(playing))
            .add_systems(Update, (panel_keys, do_acts).chain().after(ShellSet::Watch).before(ShellSet::Input).run_if(playing))
            .add_systems(Update, (scroll_panels, drag_scroll_bars, show_scroll_bars).chain().after(ShellSet::Watch).before(ShellSet::Input))
            .add_systems(Update, draw_panels.in_set(ShellSet::Draw).run_if(playing))
            .add_systems(Update, lobby_acts.before(ShellSet::Watch).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, draw_lobby.in_set(ShellSet::Draw).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, (light_edges, draw_tip).chain().after(ShellSet::Draw))
            .add_systems(OnEnter(AppState::Match), start_afresh);
    }
}

fn start_afresh(mut commands: Commands, mut panels: ResMut<PanelState>, mut mounts: ResMut<Mounts>) {
    *panels = PanelState::default();
    mounts.show(&mut commands, PanelId::Lobby, None);
}

fn watch_invite(mut invite: ResMut<InviteLink>, buttons: Query<(&Click, &ComputedNode, &UiGlobalTransform)>) {
    let area = buttons.iter().find(|(click, node, _)| click.0 == UiAct::CopyInvite && !node.is_empty()).map(|(_, node, transform)| {
        let scale = node.inverse_scale_factor();
        Rect::from_center_size(transform.translation * scale, node.size() * scale)
    });
    if invite.area != area {
        invite.area = area;
    }
}

fn lobby_acts(buttons: Query<(&Interaction, &Click), Changed<Interaction>>, mut lobby: ResMut<Lobby>, mut panels: ResMut<PanelState>, mut notices: ResMut<Notices>, mut page: ResMut<PageRequest>) {
    for (_, click) in buttons.iter().filter(|(interaction, _)| **interaction == Interaction::Pressed) {
        let done = match &click.0 {
            UiAct::PickHero(hero) => lobby.act(LOCAL_PEER, Action::Pick(*hero)),
            UiAct::Mode(button) => lobby.act(LOCAL_PEER, Action::Toggle(*button)),
            UiAct::TakeSeat(seat) => lobby.act(LOCAL_PEER, Action::Claim(*seat)),
            UiAct::LeaveSeat => lobby.act(LOCAL_PEER, Action::Leave),
            UiAct::Ready(ready) => lobby.act(LOCAL_PEER, Action::Ready(*ready)),
            UiAct::OtherGame(pack) => {
                page.other_game = Some(*pack);
                Ok(())
            }
            UiAct::Chat => {
                panels.focus = Some(TextFocus::Chat(Channel::All));
                Ok(())
            }
            UiAct::CloseShown(id) => {
                panels.shown.remove(id);
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(why) = done {
            notices.tell(why);
        }
    }
}

#[derive(Clone, PartialEq)]
struct LobbyLook {
    pack: Pack,
    refused: Option<String>,
    other: Option<Pack>,
    invite: bool,
    seats: [Seat; MAX_SEATS],
    assigned: [u8; MAX_SEATS],
    ready: [bool; MAX_SEATS],
    ready_players: (usize, usize),
    drafting: bool,
    turn: Option<u8>,
    codes: Vec<&'static str>,
    local_seat: Option<u8>,
    pickable: Vec<u8>,
}

impl LobbyLook {
    fn of(lobby: &Lobby) -> LobbyLook {
        LobbyLook {
            pack: lobby.pack(),
            refused: lobby.refused_host.clone(),
            other: lobby.refused_pack,
            invite: false,
            seats: lobby.seats,
            assigned: lobby.assigned,
            ready: lobby.ready,
            ready_players: lobby.ready_players(),
            drafting: lobby.drafting,
            turn: lobby.turn,
            codes: lobby.codes.clone(),
            local_seat: lobby.local_seat,
            pickable: lobby.local_seat.map_or_else(Vec::new, |seat| lobby.pickable(seat)),
        }
    }

    fn inviting(self, offered: bool) -> LobbyLook {
        LobbyLook { invite: offered && self.refused.is_none(), ..self }
    }

    fn own_hero(&self) -> Option<usize> {
        let held = self.assigned.get(usize::from(self.local_seat?))?;
        usize::from(*held).checked_sub(1)
    }
}

fn draw_lobby(mut commands: Commands, lobby: Res<Lobby>, invite: Res<InviteLink>, panels: Res<PanelState>, notices: Res<Notices>, mut mounts: ResMut<Mounts>, mut last: Local<Option<LobbyLook>>) {
    let look = LobbyLook::of(&lobby).inviting(invite.offered);
    if last.as_ref() != Some(&look) || !mounts.0.contains_key(&PanelId::Lobby) {
        mounts.show(&mut commands, PanelId::Lobby, Some(lobby_panel(&look)));
        *last = Some(look);
    }
    if panels.is_changed() || notices.is_changed() || !mounts.0.contains_key(&PanelId::Notices) {
        mounts.show(&mut commands, PanelId::Notices, Some(lobby_notices(&notices, &panels)));
        mounts.show(&mut commands, PanelId::Shown, (!panels.shown.is_empty()).then(|| lobby_shown(&panels)));
    }
}

fn from_the_bottom(tree: Tree, left: f32) -> Tree {
    tree.node(|n| {
        n.position_type = PositionType::Absolute;
        n.left = Val::Px(left);
        n.bottom = Val::Px(LOBBY_BOTTOM);
    })
}

fn lobby_notices(notices: &Notices, panels: &PanelState) -> Tree {
    let command = match panels.focus {
        Some(TextFocus::Chat(_)) => super::hud::typing_line("Command", &panels.draft).node(|n| n.max_width = Val::Percent(50.0)),
        _ => Tree::button("Type a command", UiAct::Chat).tip("Enter opens it too: -random, -repick, -swap, -switch, -roll").node(|n| n.flex_shrink = 0.0),
    };
    let lines: Vec<Tree> = super::hud::notice_lines(notices, LOBBY_NOTICES, SMALL).into_iter().map(|line| line.fill(PANEL_FILL)).collect();
    let mut strip = vec![command];
    if !lines.is_empty() {
        strip.push(super::hud::whole_lines(lines, LOBBY_NOTICES_HEIGHT));
    }
    let strip = Tree::row(LOBBY_PADDING, strip).wide(LOBBY_SEATS_WIDTH - LOBBY_PADDING).node(|n| n.align_items = AlignItems::FlexEnd);
    from_the_bottom(strip, LOBBY_LEFT + LOBBY_PADDING)
}

fn lobby_shown(panels: &PanelState) -> Tree {
    let count = panels.shown.len().max(1) as f32;
    let height = ((LOBBY_SHOWN_HEIGHT + LOBBY_SHOWN_GAP) / count - LOBBY_SHOWN_GAP).floor();
    let boxes = Tree::column(LOBBY_SHOWN_GAP, shown_boxes(panels, height, Some(LOBBY_GROUP_WIDTH)));
    from_the_bottom(boxes, LOBBY_LEFT + LOBBY_PADDING + LOBBY_SEATS_WIDTH)
}

fn hero_base(pack: Pack, kind: &str) -> Option<&'static ui_fill::HeroBase> {
    ui_fill::base(pack, kind).or_else(|| ui_fill::fill(pack, kind))
}

pub fn hero_label(pack: Pack, kind: &str) -> String {
    hero_title(pack, kind)
}

fn hero_tile(look: &LobbyLook, index: usize, kind: &str) -> Tree {
    let open = look.pickable.iter().any(|&hero| usize::from(hero) == index);
    let own = look.own_hero() == Some(index);
    let label = hero_label(look.pack, kind);
    let mut tip = label.clone();
    for line in [ui_fill::roles(look.pack, kind).map(str::to_owned), hero_base(look.pack, kind).map(ui_fill::base_line)].into_iter().flatten() {
        tip.push('\n');
        tip.push_str(&line);
    }
    let tile = Tree::row(0.0, vec![Tree::small(label, if open || own { PLAIN_COLOUR } else { DIM })])
        .padded(TILE_PADDING, 1.0)
        .wide(TILE_WIDTH)
        .node(|n| n.min_height = Val::Px(TILE_HEIGHT))
        .fill(if own { ACTIVE_FILL } else { CELL_FILL })
        .edge(if look.drafting && open { ARMED_EDGE } else { EDGE })
        .tip(tip);
    if open { tile.act(UiAct::PickHero(index as u8)) } else { tile }
}

fn mode_button(look: &LobbyLook, at: usize, code: &str) -> Tree {
    let on = look.codes.iter().any(|&held| held == code);
    Tree::row(0.0, vec![Tree::small(modes::display(code).to_owned(), PLAIN_COLOUR)])
        .padded(5.0, 2.0)
        .fill(if on { ACTIVE_FILL } else { BUTTON_FILL })
        .edge(EDGE)
        .tip(format!("-{code}"))
        .act(UiAct::Mode(at as u8))
}

pub fn heroes_of(pack: Pack, group: u8) -> impl Iterator<Item = (usize, &'static str)> {
    pack.roster().heroes.iter().copied().enumerate().filter(move |(_, kind)| ui_fill::hero_group(pack, kind, None) == group)
}

fn seat_button(text: &str, act: UiAct) -> Tree {
    Tree::row(0.0, vec![Tree::small(text, PLAIN_COLOUR)]).padded(5.0, 0.0).fill(BUTTON_FILL).edge(EDGE).act(act).node(|n| n.flex_shrink = 0.0)
}

fn seat_control(look: &LobbyLook, at: u8) -> Option<Tree> {
    match look.local_seat {
        None if !look.drafting && look.refused.is_none() && look.seats[usize::from(at)].kind != SeatKind::Human => Some(seat_button("Take", UiAct::TakeSeat(at)).tip("Sit here")),
        _ => None,
    }
}

fn ready_controls(look: &LobbyLook, own: u8) -> Vec<Tree> {
    let ready = look.ready[usize::from(own)];
    let (count, humans) = look.ready_players;
    let button = Tree::button(if ready { "Not ready" } else { "Ready" }, UiAct::Ready(!ready)).tip("Start waits until every player is ready, unless the host starts anyway");
    vec![if ready { button } else { button.fill(ACTIVE_FILL) }, Tree::small(format!("{count} of {humans} ready"), if count == humans { GOOD } else { DIM })]
}

fn lobby_panel(look: &LobbyLook) -> Tree {
    let groups = ui_fill::ATTRIBUTE_NAMES
        .iter()
        .zip(1u8..)
        .map(|(name, group)| {
            let tiles = heroes_of(look.pack, group).map(|(index, kind)| hero_tile(look, index, kind)).collect();
            Tree::column(4.0, vec![Tree::text(*name, BODY, GOLD), Tree::wrapped(3.0, tiles)]).wide(LOBBY_GROUP_WIDTH)
        })
        .collect();
    let row_of = |at: usize| {
        let state = match look.seats[at].kind {
            _ if look.drafting && look.turn == Some(at as u8) => "picking",
            _ if look.ready[at] => "ready",
            SeatKind::Empty => "open",
            SeatKind::Human => "player",
            SeatKind::Bot => "bot",
        };
        let hero = hero_at(look.pack, look.assigned[at]).map_or_else(|| "no hero yet".to_owned(), |kind| hero_label(look.pack, kind));
        let line = Tree::small(format!("{}  {state}  {hero}", seat_colours::name_of(at as u8)), readable(rgb(seat_colours::colour_of(at as u8))));
        Tree::row(6.0, [Some(line), seat_control(look, at as u8)].into_iter().flatten().collect())
    };
    let sides = (0..2usize)
        .map(|side| {
            let mut rows = vec![Tree::text(post_view::team_name(side as i64), BODY, side_colour(side as i64))];
            rows.extend((0..MAX_SEATS).filter(|&at| modes::side_of_player(at as u8) == Some(side as u8)).map(row_of));
            Tree::column(2.0, rows).wide(300.0)
        })
        .collect();
    let top = |tree: Tree| tree.node(|n| n.align_items = AlignItems::FlexStart);
    let mut head = vec![Tree::title("Heroes")];
    if !look.drafting && !look.pickable.is_empty() {
        head.push(Tree::button("Random hero", UiAct::PickHero(RANDOM_PICK)));
    }
    if let Some(own) = look.local_seat {
        head.extend(ready_controls(look, own));
        head.push(Tree::button("Leave seat", UiAct::LeaveSeat));
    }
    if look.invite {
        head.push(Tree::button("Copy invite link", UiAct::CopyInvite).tip("Send it to the players who should join this room"));
    }
    let mut parts = Vec::new();
    if let Some(why) = &look.refused {
        parts.push(Tree::text(why.clone(), BODY, BAD));
    }
    if let Some(pack) = look.other {
        parts.push(Tree::row(0.0, vec![Tree::button(format!("Open this room in {}", pack.title()), UiAct::OtherGame(pack))]));
    }
    parts.extend([Tree::row(10.0, head), top(Tree::row(LOBBY_PADDING, groups))]);
    if !look.drafting {
        parts.push(Tree::wrapped(4.0, modes::BUTTONS.iter().enumerate().map(|(at, code)| mode_button(look, at, code)).collect()));
    }
    parts.push(top(Tree::row(8.0, sides)));
    Tree::column(6.0, parts).padded(LOBBY_PADDING, 6.0).wide(LOBBY_WIDTH).placed(LOBBY_LEFT, 16.0).fill(PANEL_FILL)
}

fn watch_hover(mut hover: ResMut<UiHover>, nodes: Query<&Interaction>) {
    hover.set_if_neq(UiHover(nodes.iter().any(|i| *i != Interaction::None)));
}

fn panel_keys(keys: Res<ButtonInput<KeyCode>>, sight: Sight, controls: Res<Controls>, mut panels: ResMut<PanelState>, mut intents: ResMut<Intents>) {
    let claimed = |letter: char| sight.latest.0.hero.as_ref().is_some_and(|h| h.abilities.iter().any(|a| a.key.eq_ignore_ascii_case(&letter)));
    for (key, window, free) in [(KeyCode::Tab, Window::Scoreboard, true), (KeyCode::KeyK, Window::NetWorth, !claimed('k'))] {
        let down = keys.pressed(key) && free && !panels.typing();
        if down != panels.held.contains(&window) {
            if down {
                panels.held.insert(window);
            } else {
                panels.held.remove(&window);
            }
        }
    }
    if panels.typing() {
        return;
    }
    if keys.just_pressed(KeyCode::F4) {
        panels.flip(Window::Shop);
    }
    if keys.just_pressed(KeyCode::Slash) {
        panels.flip(Window::Controls);
    }
    if keys.just_pressed(KeyCode::F9) {
        flip_setting(Toggle::QuestLog, sight.seat.0, &panels, &mut intents);
    }
    let aiming = controls.armed.is_some() || controls.next != NextClick::None;
    if keys.just_pressed(KeyCode::Escape) && !aiming && !panels.open.is_empty() {
        panels.open.clear();
    }
}

fn flip_setting(toggle: Toggle, seat: u8, panels: &PanelState, intents: &mut Intents) {
    intents.0.push(Intent::Rule(setting_action(toggle, !panels.setting(seat, toggle))));
}

pub fn commend_refusal(reason: &str) -> &'static str {
    match reason {
        "notover" => "Commendations open when the match ends",
        "target" => "No such player",
        "self" => "You cannot commend yourself",
        "nohero" => "Both players need a hero to commend",
        "used" => "You have already commended a player this match",
        _ => "refused",
    }
}

fn affordable_run(build: &[i32], shop: &[ShopRow], info: &Info, gold: i64) -> usize {
    let mut left = gold;
    build
        .iter()
        .take_while(|&&index| {
            let Some(row) = shop.iter().find(|row| row.index == index) else { return false };
            left -= info.price(row);
            row.in_reach && row.stock != 0 && left >= 0
        })
        .count()
}

fn hero_order(facts_seat: u8, unit: u32, kind: u8, aux: i32) -> Intent {
    Intent::Give(Order { player: facts_seat, unit, kind, x: 0, y: 0, aux })
}

pub fn item_click(armed: Option<u8>, slot: u8, holds: bool) -> Option<RuleAction> {
    match armed {
        Some(from) if from == slot => Some(RuleAction::Sell { slot }),
        Some(from) => Some(RuleAction::MoveItem { from, to: slot }),
        None if holds && slot == NEUTRAL_SLOT => Some(RuleAction::StashItem { slot }),
        None => None,
    }
}

pub fn armed_item(controls: &Controls) -> Option<u8> {
    match controls.next {
        NextClick::Drop(slot) => Some(slot),
        _ => None,
    }
}

#[derive(SystemParam)]
struct Hands<'w> {
    panels: ResMut<'w, PanelState>,
    controls: ResMut<'w, Controls>,
    selection: ResMut<'w, Selection>,
    intents: ResMut<'w, Intents>,
    notices: ResMut<'w, Notices>,
    area: ResMut<'w, BoardArea>,
    page: ResMut<'w, PageRequest>,
}

fn do_acts(buttons: Query<(&Interaction, &Click), Changed<Interaction>>, keys: Res<ButtonInput<KeyCode>>, sight: Sight, mut hands: Hands) {
    let acts: Vec<UiAct> = buttons.iter().filter(|(i, _)| **i == Interaction::Pressed).map(|(_, click)| click.0.clone()).collect();
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    for act in acts {
        hands.act(act, &sight, alt, ctrl, shift);
    }
}

impl Hands<'_> {
    fn say_refused(&mut self, text: &str) {
        self.notices.say(coloured(text, REFUSED_COLOUR), REFUSED_SECONDS);
    }

    fn sale_refused(&mut self, slot: u8) -> bool {
        let Some(refusal) = self.panels.info.in_slot(slot).map(|held| held.refusal.clone()).filter(|r| !r.is_empty()) else { return false };
        self.say_refused(sale_denied(&refusal));
        true
    }

    fn rule(&mut self, action: RuleAction) {
        self.intents.0.push(Intent::Rule(action));
    }

    fn take_hero(&mut self, sight: &Sight) {
        if let Some(hero) = sight.latest.0.hero.as_ref().filter(|h| h.alive) {
            if !self.selection.0.contains(&hero.unit) {
                self.selection.0 = BTreeSet::from([hero.unit]);
            }
        }
    }

    fn act(&mut self, act: UiAct, sight: &Sight, alt: bool, ctrl: bool, shift: bool) {
        let facts = sight.facts();
        let hud = &sight.latest.0;
        let hero = hud.hero.as_ref().map(|h| h.unit);
        match act {
            UiAct::Toggle(window) => self.panels.flip(window),
            UiAct::Board => self.area.full = !self.area.full,
            UiAct::Cast(slot) => {
                self.take_hero(sight);
                let intents = &mut self.intents.0;
                self.controls.cast(&facts, &self.selection, slot, None, None, intents);
            }
            UiAct::SkillUp(slot) => {
                self.take_hero(sight);
                skill_up(&facts, &self.selection, slot, &mut self.intents.0);
            }
            UiAct::QuickCast(slot) => {
                let Some(quick) = self.controls.quick.get(usize::from(slot)) else { return };
                let value = i32::from(!*quick);
                self.rule(RuleAction::Setting { key: SettingKey::QuickCast(slot), value });
            }
            UiAct::Item(slot) => {
                let holds = hud.hero.as_ref().is_some_and(|h| h.items.iter().any(|i| i.slot == slot));
                if holds && alt {
                    self.rule(RuleAction::Ping { kind: pings::ITEM, x: i64::from(slot), y: 0 });
                } else if holds && ctrl {
                    self.rule(RuleAction::ItemLock { slot });
                } else if holds && shift {
                    self.take_hero(sight);
                    let intents = &mut self.intents.0;
                    self.controls.use_item(&facts, &self.selection, slot, None, intents);
                } else if let Some(action) = item_click(armed_item(&self.controls), slot, holds) {
                    self.controls.next = NextClick::None;
                    let refused = matches!(action, RuleAction::Sell { .. } | RuleAction::StashItem { .. }) && self.sale_refused(slot);
                    if !refused {
                        self.rule(action);
                    }
                } else if holds {
                    self.controls.armed = None;
                    self.controls.next = NextClick::Drop(slot);
                }
            }
            UiAct::Unstash(slot) => self.rule(RuleAction::Unstash { slot }),
            UiAct::StashArmed => {
                if let Some(slot) = armed_item(&self.controls) {
                    self.controls.next = NextClick::None;
                    self.rule(RuleAction::StashItem { slot });
                }
            }
            UiAct::SellArmed => {
                if let Some(slot) = armed_item(&self.controls) {
                    self.controls.next = NextClick::None;
                    if !self.sale_refused(slot) {
                        self.rule(RuleAction::Sell { slot });
                    }
                }
            }
            UiAct::GrabAll => {
                let mut slots: Vec<u8> = self.panels.info.stash().map(|held| held.slot).collect();
                slots.sort_unstable_by(|a, b| b.cmp(a));
                for slot in slots {
                    self.rule(RuleAction::Unstash { slot });
                }
            }
            UiAct::Buy(index) => {
                let Some(row) = hud.shop.iter().find(|row| row.index == index) else { return };
                let offer = self.panels.info.offer(index).cloned();
                if alt {
                    if let Some(offer) = &offer {
                        self.notices.say(coloured(&offer.shortfall(hud.gold, ctrl.then_some(hud.buyback_cost)), GOLD), 5.0);
                    }
                    return;
                }
                let Some(hero) = hero else {
                    self.notices.refuse("noHero");
                    return;
                };
                if row.in_reach {
                    self.intents.0.push(hero_order(facts.seat, hero, ACT_BUY, index));
                } else {
                    let route = offer.map_or_else(|| "outofreach".to_owned(), |offer| offer.route);
                    let text = if route == "outofreach" { sale_denied(&route) } else { shop_denied(&route) };
                    self.say_refused(text);
                }
            }
            UiAct::Pick(index) => self.panels.picked = Some(index),
            UiAct::Pin(index) => {
                if !self.panels.pinned.remove(&index) {
                    self.panels.pinned.insert(index);
                }
            }
            UiAct::Build(index) => {
                let build = &mut self.panels.build;
                match build.iter().position(|&held| held == index) {
                    Some(at) => {
                        build.remove(at);
                    }
                    None => build.push(index),
                }
            }
            UiAct::QuickBuy => {
                let Some(hero) = hero else {
                    self.notices.refuse("noHero");
                    return;
                };
                let run = affordable_run(&self.panels.build, &hud.shop, &self.panels.info, hud.gold);
                if run == 0 {
                    self.notices.refuse("refused");
                }
                let bought: Vec<i32> = self.panels.build.drain(..run).collect();
                self.intents.0.extend(bought.into_iter().map(|index| hero_order(facts.seat, hero, ACT_BUY, index)));
            }
            UiAct::Category(name) => self.panels.category = (!name.is_empty()).then_some(name),
            UiAct::Search => self.panels.focus = Some(TextFocus::Search),
            UiAct::Chat => self.panels.focus = Some(TextFocus::Chat(Channel::Allies)),
            UiAct::Talent { tier, side } => {
                if let Some(hero) = hero {
                    self.rule(RuleAction::Talent { unit: hero as usize, tier, side });
                }
            }
            UiAct::Buyback => self.rule(RuleAction::Buyback),
            UiAct::Glyph => self.rule(RuleAction::Glyph),
            UiAct::Taunt => self.rule(RuleAction::Taunt),
            UiAct::Courier(button) => self.rule(button.action()),
            UiAct::Command(action) => {
                let (selection, intents) = (&mut *self.selection, &mut self.intents.0);
                self.controls.press(action, KeyCode::F24, &facts, selection, None, intents);
            }
            UiAct::Select(unit) => self.selection.0 = BTreeSet::from([unit]),
            UiAct::Page(page) => self.panels.page = page,
            UiAct::Setting(toggle) => flip_setting(toggle, facts.seat, &self.panels, &mut self.intents),
            UiAct::Commend(seat) => {
                self.rule(RuleAction::Commend { seat });
            }
            UiAct::Post(tab) => self.panels.choice.tab = tab,
            UiAct::Compare { side, player } => self.panels.choice.pick_hero(side, player),
            UiAct::TeamView => self.panels.choice.team = true,
            UiAct::ShowPost(shown) => self.panels.post_hidden = !shown,
            UiAct::CloseShown(id) => {
                self.panels.shown.remove(&id);
                if id == "quest_log" && self.panels.setting(facts.seat, Toggle::QuestLog) {
                    flip_setting(Toggle::QuestLog, facts.seat, &self.panels, &mut self.intents);
                }
            }
            UiAct::CloseFight(id) => self.panels.closed_fight = Some(id),
            UiAct::PickHero(_) | UiAct::Mode(_) | UiAct::OtherGame(_) | UiAct::CopyInvite | UiAct::TakeSeat(_) | UiAct::LeaveSeat | UiAct::Ready(_) => {}
            UiAct::PlayAgain => self.page.play_again = true,
            UiAct::NewGame => self.page.new_game = true,
            UiAct::SaveReplay => self.page.save_replay = true,
        }
    }
}

fn scroll_panels(mut wheel: MessageReader<MouseWheel>, mut boxes: Query<(&mut ScrollPosition, &ComputedNode, &Interaction), With<Scrolls>>) {
    let moved: f32 = wheel
        .read()
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y * LINE_PX,
            MouseScrollUnit::Pixel => event.y,
        })
        .sum();
    if moved == 0.0 {
        return;
    }
    for (mut position, node, interaction) in &mut boxes {
        if *interaction != Interaction::None {
            position.0.y = (position.0.y - moved).clamp(0.0, scroll_room(node));
        }
    }
}

fn scroll_room(node: &ComputedNode) -> f32 {
    ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0)
}

fn thumb_share(shown: f32, room: f32) -> f32 {
    (shown / (shown + room)).max(LEAST_THUMB / shown).min(1.0)
}

fn drag_scroll_bars(tracks: Query<(&Interaction, &RelativeCursorPosition, &ScrollTrack)>, mut boxes: Query<(&mut ScrollPosition, &ComputedNode)>) {
    for (interaction, cursor, track) in &tracks {
        let (Interaction::Pressed, Some(at), Ok((mut position, node))) = (*interaction, cursor.normalized, boxes.get_mut(track.0)) else { continue };
        let room = scroll_room(node);
        let share = thumb_share(node.size().y * node.inverse_scale_factor(), room);
        let along = ((at.y + 0.5 - share / 2.0) / (1.0 - share).max(f32::EPSILON)).clamp(0.0, 1.0);
        let wanted = along * room;
        if position.0.y != wanted {
            position.0.y = wanted;
        }
    }
}

type ScrollBox = (Entity, &'static mut ScrollPosition, &'static ComputedNode, Option<&'static ScrollBar>);

fn show_scroll_bars(mut commands: Commands, mut boxes: Query<ScrollBox, With<Scrolls>>, stale: Query<(Entity, &ScrollBar), Without<Scrolls>>, mut nodes: Query<&mut Node>) {
    for (entity, bar) in &stale {
        commands.entity(bar.track).despawn();
        commands.entity(entity).remove::<ScrollBar>();
    }
    for (entity, mut position, node, bar) in &mut boxes {
        let shown = node.size().y * node.inverse_scale_factor();
        let room = scroll_room(node);
        if shown < 1.0 {
            continue;
        }
        if position.0.y > room {
            position.0.y = room;
        }
        if room < 1.0 {
            if let Some(bar) = bar {
                commands.entity(bar.track).despawn();
                commands.entity(entity).remove::<ScrollBar>();
            }
            continue;
        }
        let share = thumb_share(shown, room);
        let thumb = Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(100.0 * (1.0 - share) * position.0.y / room),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0 * share),
            border_radius: BorderRadius::all(Val::Px(SCROLL_BAR_WIDTH / 2.0)),
            ..default()
        };
        if let Some(bar) = bar {
            if let Ok(mut held) = nodes.get_mut(bar.thumb) {
                held.set_if_neq(thumb);
            }
            continue;
        }
        let track = Node { position_type: PositionType::Absolute, top: Val::Px(0.0), right: Val::Px(1.0), width: Val::Px(SCROLL_BAR_WIDTH), height: Val::Percent(100.0), ..default() };
        let track = commands
            .spawn((ScrollTrack(entity), track, BackgroundColor(TRACK_FILL), Interaction::default(), RelativeCursorPosition::default(), IgnoreScroll(BVec2::TRUE), ZIndex(1), ChildOf(entity)))
            .id();
        let thumb = commands.spawn((thumb, BackgroundColor(THUMB_FILL), ChildOf(track))).id();
        commands.entity(entity).insert(ScrollBar { track, thumb });
    }
}

fn light_edges(mut buttons: Query<(&Interaction, &Edge, &mut BorderColor), (With<Click>, Or<(Changed<Interaction>, Changed<Edge>)>)>) {
    for (interaction, edge, mut border) in &mut buttons {
        let colour = if *interaction == Interaction::None { edge.0 } else { HOVER_EDGE };
        border.set_if_neq(BorderColor::all(colour));
    }
}

fn draw_tip(
    mut commands: Commands,
    windows: Query<&bevy::window::Window, With<PrimaryWindow>>,
    tips: Query<(&Interaction, &Tip)>,
    mut boxes: Query<&mut Node, With<TipBox>>,
    mut texts: Query<&mut Text, With<TipText>>,
) {
    let tip = tips.iter().filter(|(i, _)| **i != Interaction::None).map(|(_, tip)| tip.0.as_str()).min_by_key(|text| text.len());
    let place = windows.single().ok().and_then(|w| w.cursor_position().map(|c| (c, w.width(), w.height())));
    let node = match (tip, place) {
        (Some(_), Some((cursor, width, height))) => {
            let left = (cursor.x + 14.0).min(width - TIP_WIDTH - 8.0).max(0.0);
            let mut node = Node { position_type: PositionType::Absolute, left: Val::Px(left), max_width: Val::Px(TIP_WIDTH), padding: UiRect::all(Val::Px(6.0)), ..default() };
            if cursor.y > height / 2.0 {
                node.bottom = Val::Px(height - cursor.y + 10.0);
            } else {
                node.top = Val::Px(cursor.y + 16.0);
            }
            node
        }
        _ => Node { display: Display::None, ..default() },
    };
    if boxes.is_empty() {
        commands.spawn((TipBox, node, BackgroundColor(Color::srgba(0.02, 0.02, 0.03, 0.96)), GlobalZIndex(TIP_LAYER))).with_children(|b| {
            b.spawn((TipText, Text::new(tip.unwrap_or("")), TextFont { font_size: FontSize::Px(BODY), ..default() }, TextColor(PLAIN_COLOUR)));
        });
        return;
    }
    for mut held in &mut boxes {
        held.set_if_neq(node.clone());
    }
    for mut text in &mut texts {
        if let Some(tip) = tip.filter(|tip| *tip != text.0) {
            text.0 = tip.to_owned();
        }
    }
}

#[derive(SystemParam)]
struct Drawn<'w> {
    panels: Res<'w, PanelState>,
    controls: Res<'w, Controls>,
    wheel: Res<'w, PingWheel>,
    selection: Res<'w, Selection>,
    notices: Res<'w, Notices>,
    names: Res<'w, SeatNames>,
    area: Res<'w, BoardArea>,
    state: Res<'w, State<AppState>>,
    outcome: Res<'w, Outcome>,
    seat: Res<'w, LocalSeat>,
}

pub struct Scene<'a> {
    pub hud: &'a HudView,
    pub panels: &'a PanelState,
    pub controls: &'a Controls,
    pub selection: &'a Selection,
    pub notices: &'a Notices,
    pub names: &'a SeatNames,
    pub sight: &'a Sight<'a>,
    pub full: bool,
    pub over: bool,
    pub won: Option<bool>,
    pub seat: u8,
    pub width: f32,
    pub height: f32,
}

type AimLook = (Option<super::controls::Armed>, NextClick, bool, (u32, u32));

fn draw_panels(mut commands: Commands, windows: Query<&bevy::window::Window, With<PrimaryWindow>>, sight: Sight, drawn: Drawn, mut mounts: ResMut<Mounts>, mut last: Local<Option<AimLook>>) {
    let Ok(window) = windows.single() else { return };
    let look = (drawn.controls.armed, drawn.controls.next, drawn.controls.one_hand, (window.width() as u32, window.height() as u32));
    let same_look = last.replace(look) == Some(look);
    let changed = sight.latest.is_changed() || drawn.panels.is_changed() || drawn.wheel.is_changed() || drawn.selection.is_changed() || drawn.notices.is_changed() || drawn.area.is_changed() || drawn.state.is_changed();
    if same_look && !changed {
        return;
    }
    let scene = Scene {
        hud: &sight.latest.0,
        panels: &drawn.panels,
        controls: &drawn.controls,
        selection: &drawn.selection,
        notices: &drawn.notices,
        names: &drawn.names,
        sight: &sight,
        full: drawn.area.full,
        over: *drawn.state.get() == AppState::Over,
        won: drawn.outcome.0,
        seat: drawn.seat.0,
        width: window.width(),
        height: window.height(),
    };
    let results = scene.over && !scene.panels.post_hidden;
    let window_of = |window: Window, build: fn(&Scene) -> Tree| (!results && scene.panels.is_open(window)).then(|| build(&scene));
    let bars = !scene.full && !scene.over;
    let own_bars = bars && !drawn.seat.observes();
    let scoreboard = window_of(Window::Scoreboard, scoreboard_panel);
    let trees = [
        (PanelId::Top, (!scene.over).then(|| if scene.full { super::hud::leave_map_button() } else { super::hud::top_bar(&scene) })),
        (PanelId::Hero, own_bars.then(|| super::hud::hero_bar(&scene))),
        (PanelId::Courier, own_bars.then(|| super::hud::courier_box(&scene))),
        (PanelId::Notices, Some(super::hud::notice_area(&scene, scoreboard.is_some() || results))),
        (PanelId::Fallen, bars.then(|| super::hud::fallen_panel(&scene)).flatten()),
        (PanelId::Aim, super::hud::aim_hint(&scene)),
        (PanelId::Wheel, drawn.wheel.0.as_ref().map(wheel_tree)),
        (PanelId::Shop, window_of(Window::Shop, shop_panel)),
        (PanelId::Skills, window_of(Window::Skills, skills_panel)),
        (PanelId::Scoreboard, scoreboard),
        (PanelId::NetWorth, window_of(Window::NetWorth, net_worth_panel)),
        (PanelId::Settings, window_of(Window::Settings, settings_panel)),
        (PanelId::Controls, window_of(Window::Controls, controls_panel)),
        (PanelId::Shown, (!results && !scene.panels.shown.is_empty()).then(|| shown_panels(&scene))),
        (PanelId::Post, scene.over.then(|| post_panel(&scene))),
    ];
    for (id, tree) in trees {
        mounts.show(&mut commands, id, tree);
    }
}

fn window_frame(title: &str, close: Option<UiAct>, left: f32, top: f32, width: f32, body: Vec<Tree>) -> Tree {
    let mut head = vec![Tree::title(title)];
    if let Some(close) = close {
        head.push(Tree::button("Close", close));
    }
    window_box(Tree::row(8.0, head).node(|n| n.justify_content = JustifyContent::SpaceBetween), left, top, width, body)
}

fn window_box(head: Tree, left: f32, top: f32, width: f32, body: Vec<Tree>) -> Tree {
    Tree::column(6.0, std::iter::once(head).chain(body).collect()).padded(10.0, 8.0).wide(width).placed(left, top).fill(WINDOW_FILL).edge(EDGE).solid()
}

pub fn item_title(name: &str) -> String {
    ui_fill::words(name)
}

pub fn clock(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let whole = seconds.abs();
    format!("{sign}{}:{:02}", whole / 60, whole % 60)
}

fn shop_card(scene: &Scene, row: &ShopRow) -> Tree {
    let info = &scene.panels.info;
    let picked = scene.panels.picked == Some(row.index);
    let price = if row.affordable { GOLD } else { BAD };
    let name = if row.in_reach && row.stock != 0 { PLAIN_COLOUR } else { DIM };
    let card = Tree::column(1.0, vec![Tree::small(item_title(&row.name), name), Tree::small(format!("{}g", info.price(row)), price)])
        .padded(4.0, 3.0)
        .wide(132.0)
        .at_least_high(38.0)
        .fill(CELL_FILL)
        .edge(if picked { ARMED_EDGE } else { EDGE })
        .act(UiAct::Pick(row.index));
    match info.item(row.index) {
        Some(item) => card.tip(item.short_tip()),
        None => card,
    }
}

fn shop_detail(scene: &Scene) -> Tree {
    let shop = &scene.hud.shop;
    let info = &scene.panels.info;
    let Some(row) = scene.panels.picked.and_then(|index| shop.iter().find(|row| row.index == index)) else {
        return Tree::small("select an item to see its recipe", DIM);
    };
    let offer = info.offer(row.index);
    let mut lines = vec![Tree::label(item_title(&row.name)), Tree::small(format!("{}g", info.price(row)), if row.affordable { GOLD } else { BAD })];
    if let (Some(item), Some(offer)) = (info.item(row.index), offer) {
        lines.push(Tree::small(item.tip(offer), PLAIN_COLOUR));
        if !item.sellers.is_empty() {
            lines.push(Tree::small(format!("Sold at {}", item.sellers), DIM));
        }
    }
    if !row.components.is_empty() {
        lines.push(Tree::small("Recipe", DIM));
        let mut trail = vec![row.name.clone()];
        recipe_lines(shop, row, 1, &mut trail, &mut lines);
    }
    let pinned = scene.panels.pinned.contains(&row.index);
    let planned = scene.panels.build.contains(&row.index);
    let buy = Tree::button("Buy", UiAct::Buy(row.index)).fill(if row.affordable && row.in_reach { ACTIVE_FILL } else { CELL_FILL });
    let help = offer.and_then(Offer::buy_tip).unwrap_or("Alt+click tells what is missing, with ctrl for buyback too.");
    lines.push(Tree::wrapped(
        4.0,
        vec![
            buy.tip(help),
            Tree::button(if pinned { "Unpin" } else { "Pin" }, UiAct::Pin(row.index)),
            Tree::button(if planned { "Remove from build" } else { "Add to build" }, UiAct::Build(row.index)),
        ],
    ));
    Tree::column(3.0, lines)
}

fn recipe_lines(shop: &[ShopRow], row: &ShopRow, depth: usize, trail: &mut Vec<String>, out: &mut Vec<Tree>) {
    for part in &row.components {
        let known = shop.iter().find(|other| &other.name == part);
        let cost = known.map_or_else(String::new, |other| format!("  {}g", other.cost));
        let line = Tree::small(format!("{}{cost}", item_title(part)), PLAIN_COLOUR).node(|n| n.margin = UiRect::left(Val::Px(12.0 * depth as f32)));
        out.push(match known {
            Some(other) => line.act(UiAct::Pick(other.index)),
            None => line,
        });
        if let Some(other) = known.filter(|_| !trail.contains(part)) {
            trail.push(part.clone());
            recipe_lines(shop, other, depth + 1, trail, out);
            trail.pop();
        }
    }
}

pub fn shop_matches(info: &Info, row: &ShopRow, category: &str, search: &str) -> bool {
    let wanted = search.trim();
    match info.item(row.index) {
        Some(item) => item.matches(category, wanted) || (item.matches(category, "") && item_title(&row.name).to_lowercase().contains(&wanted.to_lowercase())),
        None => category == ALL_ITEMS && item_title(&row.name).to_lowercase().contains(&wanted.to_lowercase()),
    }
}

pub fn price_bands(shop: &[ShopRow]) -> Vec<&str> {
    let mut bands: Vec<(i64, &str)> = Vec::new();
    for row in shop {
        let cost = if row.cost > 0 { row.cost } else { i64::MAX };
        match bands.iter_mut().find(|band| band.1 == row.group) {
            Some(band) => band.0 = band.0.min(cost),
            None => bands.push((cost, row.group.as_str())),
        }
    }
    bands.sort();
    bands.into_iter().map(|band| band.1).collect()
}

fn search_box(panels: &PanelState) -> Tree {
    let typing = panels.focus == Some(TextFocus::Search);
    let text = match (typing, panels.search.is_empty()) {
        (false, true) => "Search items".to_owned(),
        (true, _) => format!("{}_", panels.search),
        (false, false) => panels.search.clone(),
    };
    let colour = if typing || !panels.search.is_empty() { PLAIN_COLOUR } else { DIM };
    Tree::row(0.0, vec![Tree::text(text, BODY, colour)]).padded(6.0, 3.0).wide(180.0).fill(CELL_FILL).edge(if typing { ARMED_EDGE } else { EDGE }).act(UiAct::Search)
}

fn stash_part(scene: &Scene) -> Tree {
    let mut cells: Vec<Tree> = scene
        .panels
        .info
        .stash()
        .map(|held| {
            let count = if held.count > 1 { format!(" x{}", held.count) } else { String::new() };
            Tree::column(0.0, vec![Tree::small(format!("{}{count}", item_title(&held.name)), if held.refusal.is_empty() { PLAIN_COLOUR } else { DIM })])
                .padded(3.0, 2.0)
                .wide(88.0)
                .at_least_high(30.0)
                .fill(CELL_FILL)
                .edge(EDGE)
                .act(UiAct::Unstash(held.slot))
                .tip(held.tip.clone())
        })
        .collect();
    if cells.is_empty() {
        cells.push(Tree::small("empty", DIM));
    }
    let mut buttons = vec![Tree::button("Grab all", UiAct::GrabAll)];
    if armed_item(scene.controls).is_some() {
        buttons.push(Tree::button("Stash armed item", UiAct::StashArmed).tip("Put the armed item into the stash (at a shop)"));
        buttons.push(Tree::button("Sell", UiAct::SellArmed));
    }
    Tree::column(4.0, vec![Tree::small("stash", DIM), Tree::tiles(3.0, cells), Tree::wrapped(4.0, buttons)])
}

fn shop_panel(scene: &Scene) -> Tree {
    let shop = &scene.hud.shop;
    let panels = scene.panels;
    let info = &panels.info;
    let category = panels.category.as_deref().unwrap_or(ALL_ITEMS);
    let tabs = CATEGORIES.iter().map(|&(name, label)| Tree::button(label, UiAct::Category(name.to_owned())).fill(if name == category { ACTIVE_FILL } else { BUTTON_FILL })).collect();
    let mut goods = Vec::new();
    let pinned: Vec<Tree> = shop.iter().filter(|row| panels.pinned.contains(&row.index)).map(|row| shop_card(scene, row)).collect();
    if !pinned.is_empty() {
        goods.push(Tree::small("Pinned items", DIM));
        goods.push(Tree::tiles(4.0, pinned));
    }
    for name in price_bands(shop) {
        let cards: Vec<Tree> = shop.iter().filter(|row| row.group == name && shop_matches(info, row, category, &panels.search)).map(|row| shop_card(scene, row)).collect();
        if !cards.is_empty() {
            goods.push(Tree::small(name, DIM));
            goods.push(Tree::tiles(4.0, cards));
        }
    }
    let mut plan: Vec<Tree> = panels
        .build
        .iter()
        .filter_map(|&index| shop.iter().find(|row| row.index == index))
        .map(|row| Tree::small(format!("{}  {}g", item_title(&row.name), info.price(row)), GOLD).act(UiAct::Pick(row.index)))
        .collect();
    if plan.is_empty() {
        plan.push(Tree::small("no items in the build yet", DIM));
    } else {
        plan.push(Tree::button("Quick buy", UiAct::QuickBuy));
    }
    let height = (scene.height - 410.0).max(200.0);
    let side = Tree::column(8.0, vec![shop_detail(scene), Tree::small("Build", DIM), Tree::wrapped(6.0, plan), stash_part(scene)]).wide(290.0).scrolling(height);
    let left = Tree::column(4.0, goods).wide(SHOP_COLUMN_WIDTH).scrolling(height);
    let width = SHOP_COLUMN_WIDTH + 290.0 + 32.0;
    let head = Tree::row(6.0, vec![search_box(panels), Tree::text(format!("{} gold", scene.hud.gold), BODY, GOLD)]);
    let body = Tree::row(8.0, vec![left, side]).node(|n| n.align_items = AlignItems::FlexStart);
    let mut parts = vec![head, Tree::wrapped(4.0, tabs), body];
    if !info.shop_note.is_empty() {
        parts.insert(1, Tree::small(info.shop_note.clone(), DIM));
    }
    window_frame("Shop", Some(UiAct::Toggle(Window::Shop)), (scene.width - width - 8.0).max(0.0), 64.0, width, parts)
}

fn skills_panel(scene: &Scene) -> Tree {
    let Some(hero) = &scene.hud.hero else {
        return window_frame("Skills", Some(UiAct::Toggle(Window::Skills)), 8.0, 64.0, 460.0, vec![Tree::label("no skill tree")]);
    };
    let mut body = vec![Tree::label(format!("level {}   points {}", hero.level, hero.skill_points)), Tree::small("Abilities", DIM)];
    for ability in &hero.abilities {
        let quick = scene.controls.quick.get(usize::from(ability.slot)).copied().unwrap_or(false);
        let mut row = vec![
            Tree::text(super::hud::key_name(ability.key), BODY, GOLD).wide(16.0),
            Tree::label(ability.title.clone()).wide(190.0),
            Tree::label(format!("{} / {}", ability.rank, ability.max)).wide(44.0),
        ];
        if ability.learnable && hero.skill_points > 0 {
            row.push(Tree::button("+", UiAct::SkillUp(ability.slot)).fill(ACTIVE_FILL).tip("level up this ability"));
        } else if ability.rank >= ability.max && ability.max > 0 {
            row.push(Tree::small("maxed", DIM));
        }
        if !ability.passive && ability.target != 0 {
            let label = if quick { "Quick cast on" } else { "Quick cast off" };
            row.push(Tree::button(label, UiAct::QuickCast(ability.slot)).fill(if quick { ACTIVE_FILL } else { BUTTON_FILL }).tip("On: press and release this skill's key to cast at the cursor."));
        }
        body.push(Tree::row(6.0, row).tip(ability.text.clone()));
    }
    if !hero.talents.is_empty() {
        body.push(Tree::small("Talents", DIM));
    }
    for talent in hero.talents.iter().rev() {
        let side = |side: u8, text: &str| {
            let taken = talent.taken == Some(side);
            let open = talent.taken.is_none() && hero.level >= talent.level;
            let cell = Tree::row(0.0, vec![Tree::small(text, if taken || open { PLAIN_COLOUR } else { DIM })]).padded(5.0, 4.0).wide(180.0).fill(if taken { ACTIVE_FILL } else { CELL_FILL }).edge(if open { ARMED_EDGE } else { EDGE });
            if open { cell.act(UiAct::Talent { tier: talent.tier, side }).tip("choose this talent") } else { cell }
        };
        body.push(Tree::row(6.0, vec![side(0, &talent.left), Tree::label(talent.level.to_string()).wide(24.0), side(1, &talent.right)]));
    }
    window_frame("Skills", Some(UiAct::Toggle(Window::Skills)), 8.0, 64.0, 460.0, body)
}

fn cell(text: impl Into<String>, width: f32, colour: Color) -> Tree {
    Tree::small(text, colour).wide(width)
}

pub fn side_colour(side: i64) -> Color {
    usize::try_from(side).ok().and_then(|side| seat_colours::SIDE_COLOURS.get(side)).map_or(PLAIN_COLOUR, |&colour| rgb(colour))
}

fn score_table(scene: &Scene) -> Vec<Tree> {
    let table = &scene.panels.info.scores;
    let rows = &scene.hud.scoreboard;
    let widths = |at: usize| match at {
        0 => 116.0,
        1 => 140.0,
        _ => 54.0,
    };
    let line = |cells: Vec<Tree>| Tree::row(4.0, cells).edge(Color::NONE);
    let mut out = Vec::new();
    let mut headers: Vec<Tree> = table.columns.iter().enumerate().map(|(at, name)| cell(name.clone(), widths(at), DIM)).collect();
    headers.push(cell("items", 220.0, DIM));
    out.push(line(headers));
    let mut side = 0;
    let mut of_side: Vec<&ScoreRow> = Vec::new();
    for cells in &table.rows {
        if let [name] = cells.as_slice() {
            side = if post_view::team_name(1) == *name { 1 } else { 0 };
            of_side = rows.iter().filter(|row| i64::from(row.team) == side).collect();
            let kills = scene.hud.kills.get(side as usize).copied().unwrap_or(0);
            out.push(Tree::text(format!("{name}  {kills} kills"), BODY, side_colour(side)));
            continue;
        }
        let shown = cells.first().map_or("", |name| name.trim_end_matches(" *"));
        let row: Option<&ScoreRow> = of_side.iter().copied().find(|row| row.name == shown);
        let status = match row {
            Some(row) if row.left => " (left)".to_owned(),
            Some(row) if row.respawn_s > 0 => format!(" ({}s)", row.respawn_s),
            _ => String::new(),
        };
        let mine = row.is_some_and(|row| row.seat == scene.seat);
        let behind = if mine { OWN_ROW_FILL } else { WINDOW_FILL };
        let colour = row.map_or(PLAIN_COLOUR, |row| readable_on(scene.names.colour(row.seat), behind));
        let mut drawn: Vec<Tree> = cells
            .iter()
            .enumerate()
            .map(|(at, text)| if at == 0 { cell(format!("{shown}{status}"), widths(at), colour) } else { cell(text.clone(), widths(at), PLAIN_COLOUR) })
            .collect();
        let items: Vec<String> = row.iter().flat_map(|row| &row.items).map(|name| item_title(name)).collect();
        drawn.push(cell(items.join(", "), 220.0, DIM));
        out.push(if mine { line(drawn).fill(OWN_ROW_FILL).edge(HOVER_EDGE) } else { line(drawn) });
    }
    out
}

fn said_in_the_window(scene: &Scene) -> Tree {
    let mut said = super::hud::notice_lines(scene.notices, SCORE_NOTICES, BODY);
    said.extend(super::hud::chat_line(scene));
    super::hud::whole_lines(said, SCORE_NOTICES_HEIGHT)
}

fn scoreboard_panel(scene: &Scene) -> Tree {
    let title = Tree::column(4.0, vec![Tree::title("Scoreboard"), Tree::small(scene.panels.info.scores.text.clone(), DIM)]).node(|n| {
        n.width = Val::Px(SCORE_HEAD_WIDTH);
        n.flex_shrink = 0.0;
    });
    let mut head = vec![title, said_in_the_window(scene)];
    if scene.panels.open.contains(&Window::Scoreboard) {
        head.push(Tree::button("Close", UiAct::Toggle(Window::Scoreboard)));
    }
    let width = 1270.0f32.min(scene.width);
    window_box(Tree::row(8.0, head).node(|n| n.align_items = AlignItems::FlexStart), ((scene.width - width) / 2.0).max(0.0), 90.0, width, score_table(scene))
}

fn net_worth_panel(scene: &Scene) -> Tree {
    let totals: Vec<(&String, i64)> = scene.panels.info.worth.rows.iter().filter_map(|row| Some((row.first()?, row.get(1)?.parse().ok()?))).collect();
    let most = totals.iter().map(|total| total.1).max().unwrap_or(0);
    let body = totals
        .into_iter()
        .enumerate()
        .map(|(side, (name, worth))| Tree::row(6.0, vec![cell(name.clone(), 100.0, side_colour(side as i64)), Tree::bar(180.0, 14.0, worth, most, Color::srgb(0.5, 0.4, 0.12), worth.to_string())]))
        .collect();
    let close = scene.panels.open.contains(&Window::NetWorth).then_some(UiAct::Toggle(Window::NetWorth));
    window_frame("Net worth", close, 8.0, 64.0, 320.0, body)
}

fn settings_panel(scene: &Scene) -> Tree {
    let mut body: Vec<Tree> = TOGGLES
        .iter()
        .map(|&(toggle, label)| {
            let on = scene.panels.setting(scene.seat, toggle);
            Tree::row(8.0, vec![Tree::button(if on { "on" } else { "off" }, UiAct::Setting(toggle)).fill(if on { ACTIVE_FILL } else { BUTTON_FILL }).wide(44.0), Tree::label(label)])
        })
        .collect();
    body.push(Tree::small("Quick cast is set per ability in the Skills panel.", DIM));
    body.push(Tree::row(6.0, vec![Tree::button("Save Replay", UiAct::SaveReplay)]));
    window_frame("Settings", Some(UiAct::Toggle(Window::Settings)), ((scene.width - 460.0) / 2.0).max(0.0), 90.0, 460.0, body)
}

const KEY_HELP: [(&str, &str); 25] = [
    ("Right click", "move, or attack the enemy or the worn-down ally under the cursor; shift queues it"),
    ("Left click", "select; shift adds; drag a box; double click takes every unit of that kind"),
    ("A, then click", "attack-move"),
    ("M, then click", "move, whatever stands under the cursor"),
    ("P, then click", "patrol"),
    ("S / H", "stop / hold position"),
    ("Q W E R or the ability's own key", "cast; ctrl with it levels the ability up"),
    ("Z X C V B N or numpad 7 8 4 5 1 2", "use an inventory item; alt with it tells allies its state"),
    ("1 or F1", "select your hero; twice centres on it"),
    ("F8", "select your courier; twice centres on it"),
    ("Courier: E D A R F W G", "home, drop its items, take items, burst, secret shop, ping it, change its look"),
    ("Ctrl+1..9 / 2..9", "set / recall a control group"),
    ("Space", "centre on the selection"),
    ("F", "glyph of fortification"),
    ("O", "full map"),
    ("Tab / K", "scoreboard / net worth while held"),
    ("F4", "shop"),
    ("F9", "credits and contacts"),
    ("Enter / Shift+Enter", "chat to allies / to all; -commands work here"),
    ("Hold alt or ctrl + left button", "ping wheel: let go over a kind; without a move alt pings, ctrl warns, alt+shift is on my way"),
    ("Hold G or V", "the same ping wheel; without a move the key does its usual work"),
    ("Alt+click the map", "ping there; with ctrl a danger ping, with shift on my way"),
    ("Escape", "cancel a cast, then close windows"),
    ("Click an item", "arm it: click it again to sell, another slot to move it, the ground to drop it, an ally to give it"),
    ("Shift / ctrl / alt + click an item", "use it / lock it / tell allies its state"),
];

fn controls_panel(scene: &Scene) -> Tree {
    let body = KEY_HELP.iter().map(|&(keys, does)| Tree::row(8.0, vec![Tree::small(keys, GOLD).wide(220.0), Tree::small(does, PLAIN_COLOUR).wide(380.0)])).collect();
    window_frame("Controls", Some(UiAct::Toggle(Window::Controls)), ((scene.width - 640.0) / 2.0).max(0.0), 70.0, 640.0, body)
}

fn panel_body(panel: &Panel, room: Option<f32>) -> Vec<Tree> {
    let mut body = Vec::new();
    if !panel.text.is_empty() {
        body.push(Tree::spans(coloured(&panel.text, PLAIN_COLOUR), BODY));
    }
    let columns = panel.rows.iter().map(Vec::len).max().unwrap_or(0).max(panel.columns.len()).max(1);
    let width = match room {
        Some(room) => ((room + CELL_GAP) / columns as f32 - CELL_GAP).floor(),
        None if columns > 6 => 78.0,
        None => 150.0,
    };
    let line = |cells: &[String], colour: Color| Tree::row(CELL_GAP, cells.iter().map(|text| Tree::spans(coloured(text, colour), SMALL).wide(width)).collect());
    if !panel.columns.is_empty() {
        body.push(line(&panel.columns, DIM));
    }
    body.extend(panel.rows.iter().map(|row| line(row, PLAIN_COLOUR)));
    body
}

fn shown_boxes(panels: &PanelState, height: f32, width: Option<f32>) -> Vec<Tree> {
    let room = width.map(|width| width - 2.0 * SHOWN_PADDING - 2.0);
    panels
        .shown
        .values()
        .map(|panel| {
            let head = Tree::row(8.0, vec![Tree::spans(coloured(&panel.title, PLAIN_COLOUR), TITLE), Tree::button("Close", UiAct::CloseShown(panel.id.clone()))]).node(|n| n.justify_content = JustifyContent::SpaceBetween);
            let shown = Tree::column(5.0, std::iter::once(head).chain(panel_body(panel, room)).collect()).padded(SHOWN_PADDING, 8.0).fill(PANEL_FILL).edge(EDGE).solid().scrolling(height);
            if let Some(width) = width { shown.wide(width) } else { shown }
        })
        .collect()
}

fn shown_panels(scene: &Scene) -> Tree {
    Tree::column(6.0, shown_boxes(scene.panels, (scene.height - 260.0).max(200.0), None)).placed(8.0, 64.0)
}

fn tone_colour(tone: Tone) -> Color {
    match tone {
        Tone::Plain => PLAIN_COLOUR,
        Tone::Muted => DIM,
        Tone::Strong => Color::WHITE,
        Tone::Accent => GOLD,
        Tone::Me => GOOD,
        Tone::Team(side) => side_colour(side),
    }
}

fn section_cell(shown: &Cell, width: f32) -> Tree {
    let colour = tone_colour(shown.tone);
    let tree = match shown.percent {
        Some(percent) => Tree::bar(width, 14.0, percent, 100, Color::srgb(0.24, 0.32, 0.48), shown.text.clone()),
        None => cell(shown.text.clone(), width, colour),
    };
    if shown.tip.is_empty() { tree } else { tree.tip(shown.tip) }
}

fn commend_button(player: u8, name: &str, commend: Commend) -> Option<Tree> {
    let (label, colour) = match commend {
        Commend::Own => return None,
        Commend::Open => ("Commend", BUTTON_FILL),
        Commend::Given => ("Commended", ACTIVE_FILL),
        Commend::Used => ("Commend", CELL_FILL),
    };
    Some(Tree::button(label, UiAct::Commend(player)).fill(colour).tip(commend.tip(name)).solid())
}

fn graph(title: &str, series: &[(String, i64, Vec<i64>); 2], peak: i64, width: f32) -> Tree {
    let count = series.iter().map(|(.., values)| values.len()).max().unwrap_or(0).max(1) as f32;
    let bar = ((width - GRAPH_NAME_WIDTH - 8.0) / count - GRAPH_BAR_GAP).clamp(1.0, GRAPH_BAR_MAX);
    let lines = series
        .iter()
        .map(|(name, side, values)| {
            let bars = values
                .iter()
                .map(|&value| {
                    let height = (value.max(0) as f32 / peak.max(1) as f32 * GRAPH_HEIGHT).max(1.0);
                    Tree::new(Node { width: Val::Px(bar), height: Val::Px(height), ..default() }, Vec::new()).fill(side_colour(*side))
                })
                .collect();
            let plot = Tree::row(GRAPH_BAR_GAP, bars).node(|n| {
                n.height = Val::Px(GRAPH_HEIGHT);
                n.align_items = AlignItems::FlexEnd;
            });
            Tree::row(8.0, vec![cell(name.clone(), GRAPH_NAME_WIDTH, side_colour(*side)), plot])
        })
        .collect();
    Tree::column(4.0, vec![Tree::text(format!("{title}   highest {peak}"), BODY, GOLD), Tree::column(4.0, lines)])
}

fn section_tree(section: &Section, width: f32) -> Tree {
    match section {
        Section::Text(shown) => Tree::text(shown.text.clone(), BODY, tone_colour(shown.tone)),
        Section::Portraits { side, title, heroes } => {
            let tiles = heroes
                .iter()
                .map(|hero| {
                    let mut lines = vec![Tree::small(hero.name.clone(), side_colour(*side)), Tree::small(format!("Commends {}", hero.received), DIM)];
                    lines.extend(commend_button(hero.player, &hero.name, hero.commend));
                    Tree::column(2.0, lines).padded(6.0, 4.0).wide(150.0).fill(CELL_FILL).edge(EDGE).act(UiAct::Compare { side: *side, player: hero.player })
                })
                .collect();
            Tree::column(4.0, vec![Tree::text(title.clone(), BODY, side_colour(*side)), Tree::wrapped(5.0, tiles).node(|n| n.align_items = AlignItems::Stretch)])
        }
        Section::Grid { columns, first, cells } => {
            let (columns, first) = ((*columns).max(1), (*first).max(1));
            let each = ((width - 40.0) / (columns - 1 + first) as f32 - CELL_GAP).max(40.0);
            let wide = |at: usize| if at == 0 { (each + CELL_GAP) * first as f32 - CELL_GAP } else { each };
            let line = |row: &[Cell]| Tree::row(CELL_GAP, row.iter().enumerate().map(|(at, shown)| section_cell(shown, wide(at))).collect());
            Tree::column(2.0, cells.chunks(columns).map(line).collect())
        }
        Section::Graph { title, series, peak } => graph(title, series, *peak, width),
        Section::TeamViewButton => Tree::button(TEAM_VIEW, UiAct::TeamView).node(|n| n.align_self = AlignSelf::FlexStart),
    }
}

fn verdict(won: Option<bool>) -> (&'static str, Color) {
    match won {
        Some(true) => ("Victory", Color::srgb(0.4, 1.0, 0.5)),
        Some(false) => ("Defeat", Color::srgb(1.0, 0.4, 0.35)),
        None => ("Match over", PLAIN_COLOUR),
    }
}

fn post_panel(scene: &Scene) -> Tree {
    let width = 980.0f32.min(scene.width - 16.0);
    let left = ((scene.width - width) / 2.0).max(0.0);
    let top = RESULT_TOP;
    if scene.panels.post_hidden {
        return Tree::row(0.0, vec![Tree::button("Results", UiAct::ShowPost(true))]).placed(left, top).solid();
    }
    let winner = scene.panels.info.report.as_ref().map(|report| report.winner).or(scene.hud.winner.map(i64::from));
    let (word, colour) = verdict(scene.won);
    let mut head = vec![Tree::text(word, VERDICT, colour)];
    head.extend(winner.map(|side| Tree::text(format!("{} wins", post_view::team_name(side)), TITLE, side_colour(side))));
    let mut head: Vec<Tree> = head.into_iter().map(|part| part.node(|n| n.flex_shrink = 0.0)).collect();
    head.push(said_in_the_window(scene));
    let head = Tree::row(14.0, head);
    let buttons = Tree::row(
        6.0,
        vec![
            Tree::button("Save Replay", UiAct::SaveReplay),
            Tree::button("Play Again", UiAct::PlayAgain),
            Tree::button("New Game", UiAct::NewGame),
            Tree::button("Close", UiAct::ShowPost(false)),
        ],
    );
    let Some(report) = &scene.panels.info.report else {
        let lines = scene.hud.post.iter().map(|line| Tree::spans(coloured(line, PLAIN_COLOUR), BODY)).collect();
        return window_box(head, left, top, width, vec![Tree::column(3.0, lines).scrolling((scene.height - 260.0).max(200.0)), buttons]);
    };
    let choice = &scene.panels.choice;
    let tabs = TABS.iter().map(|&(tab, label)| Tree::button(label, UiAct::Post(tab)).fill(if tab == choice.tab { ACTIVE_FILL } else { BUTTON_FILL })).collect();
    let (graphs, sections): (Vec<Section>, Vec<Section>) = post_view::page(report, choice).into_iter().partition(|section| matches!(section, Section::Graph { .. }));
    let mut page: Vec<Tree> = sections.iter().map(|section| section_tree(section, width)).collect();
    if !graphs.is_empty() {
        let half = (width - 34.0 - GRAPH_GAP) / 2.0;
        page.push(Tree::wrapped(GRAPH_GAP, graphs.iter().map(|section| section_tree(section, half).wide(half)).collect()));
    }
    let page_height = (scene.height - RESULT_AROUND_THE_PAGE).max(200.0);
    let scrolled = Tree::column(6.0, page).scrolling(page_height).node(|n| n.height = Val::Px(page_height));
    window_box(head, left, top, width, vec![Tree::label(post_view::match_length(report)), Tree::row(4.0, tabs), scrolled, buttons])
}

pub const LETTER_WIDTH_PER_SIZE: f32 = 0.6;

pub fn lines_of(text: &str, letters: usize) -> Option<usize> {
    let (mut lines, mut filled) = (1, 0);
    for word in text.split(' ') {
        let length = word.chars().count();
        if length > letters {
            return None;
        }
        if filled > 0 && filled + 1 + length > letters {
            (lines, filled) = (lines + 1, length);
        } else {
            filled += length + usize::from(filled > 0);
        }
    }
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::ability_text::{BOTA_ROWS, ROWS};
    use crate::games::moba::match_stats::{Entry, PLAY_STYLE};
    use crate::shell::chat_view::contrast;
    use crate::games::moba::post_view::Line;
    use crate::shell::match_view::{LatestHud, SeenUnits};
    use crate::shell::seam::{AbilityHud, EngineHandle};
    use crate::shell::ui_test::{drawn_rect, settle, ui_app, StillEngine};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::ecs::world::CommandQueue;

    fn apply(world: &mut World, work: impl FnOnce(&mut Commands)) {
        let mut queue = CommandQueue::default();
        work(&mut Commands::new(&mut queue, world));
        queue.apply(world);
    }

    fn shop_row(index: i32, name: &str, cost: i64) -> ShopRow {
        ShopRow { index, name: name.to_owned(), cost, affordable: true, in_reach: true, stock: -1, group: "attributes".to_owned(), ..Default::default() }
    }

    #[test]
    fn a_changed_line_keeps_its_entity_and_a_dropped_one_goes() {
        let mut world = World::new();
        let tree = |lines: &[&str]| Tree::column(0.0, lines.iter().map(|&line| Tree::label(line)).collect());
        let mut mounts = Mounts::default();
        apply(&mut world, |c| mounts.show(c, PanelId::Top, Some(tree(&["gold 1", "level 1"]))));
        let first = mounts.0[&PanelId::Top].kids[0].entity;
        let second = mounts.0[&PanelId::Top].kids[1].entity;
        apply(&mut world, |c| mounts.show(c, PanelId::Top, Some(tree(&["gold 2"]))));
        assert_eq!(mounts.0[&PanelId::Top].kids[0].entity, first);
        assert_eq!(world.get::<Text>(first).map(|t| t.0.as_str()), Some("gold 2"));
        assert!(world.get_entity(second).is_err());
        apply(&mut world, |c| mounts.show(c, PanelId::Top, None));
        assert!(world.get_entity(first).is_err());
    }

    fn written<T: Component>(world: &World, entity: Entity) -> bool {
        world.entity(entity).get_ref::<T>().is_some_and(|held| held.is_changed())
    }

    #[test]
    fn only_the_part_of_a_line_that_changed_is_written_again() {
        let mut world = World::new();
        let line = |text: &str, colour: Color, tail: &str| Tree::spans(vec![Span { text: text.to_owned(), colour }, Span { text: tail.to_owned(), colour: DIM }], BODY);
        let mut mounts = Mounts::default();
        apply(&mut world, |c| mounts.show(c, PanelId::Top, Some(line("cast", GOOD, "Q"))));
        let entity = mounts.0[&PanelId::Top].entity;
        let tail_of = |world: &World| world.get::<Children>(entity).map(|kids| kids.to_vec()).expect("the second span");
        let tail = tail_of(&world);
        let mut parts = |tree: Tree| {
            world.clear_trackers();
            apply(&mut world, |c| mounts.show(c, PanelId::Top, Some(tree)));
            ([written::<Text>(&world, entity), written::<TextFont>(&world, entity), written::<TextColor>(&world, entity), written::<Node>(&world, entity)], tail_of(&world) == tail)
        };
        assert_eq!(parts(line("cast", GOOD, "Q")), ([false; 4], true));
        assert_eq!(parts(line("cast", BAD, "Q")), ([false, false, true, false], true));
        assert_eq!(parts(line("wait", BAD, "Q")), ([true, false, false, false], true));
        assert_eq!(parts(line("wait", BAD, "W")), ([false; 4], false));
    }

    fn laid_out(trees: Vec<(PanelId, Tree)>) -> (App, Mounts) {
        let mut app = ui_app();
        let mut mounts = Mounts::default();
        for (id, tree) in trees {
            apply(app.world_mut(), |c| mounts.show(c, id, Some(tree)));
        }
        settle(&mut app);
        (app, mounts)
    }

    #[test]
    fn the_draft_box_and_the_chat_lines_leave_the_seats_of_the_lobby_free() {
        let mut notices = Notices::default();
        for at in 0..6 {
            notices.say(coloured(&format!("Line {at}: Crystal Maiden goes to the player in the third seat, who picks again in ten seconds"), PLAIN_COLOUR), 60.0);
        }
        let mut panels = PanelState::default();
        let rows = (0..12).map(|at| ["1", "Radiant", "Ban", "Crystal Maiden"].map(|cell| format!("{cell} {at}")).to_vec()).collect();
        panels.shown.insert("draft".to_owned(), Panel { id: "draft".to_owned(), title: "Captains mode".to_owned(), text: "Radiant bans, 25 seconds left".to_owned(), columns: ["#", "Team", "Action", "Hero"].map(str::to_owned).to_vec(), rows });
        for pack in [Pack::Moba, Pack::Bota] {
            for (drafting, focus) in [(false, None), (true, Some(TextFocus::Chat(Channel::All)))] {
                let mut lobby = Lobby::server().playing(pack);
                lobby.act(LOCAL_PEER, Action::Claim(2)).expect("a free seat");
                lobby.act(LOCAL_PEER, Action::FillBots).expect("bots");
                lobby.local_seat = Some(2);
                let look = LobbyLook { drafting, ..LobbyLook::of(&lobby).inviting(true) };
                panels.focus = focus;
                let trees = vec![(PanelId::Lobby, lobby_panel(&look)), (PanelId::Notices, lobby_notices(&notices, &panels)), (PanelId::Shown, lobby_shown(&panels))];
                let (app, mounts) = laid_out(trees);
                let rect = |entity: Entity| drawn_rect(app.world(), entity);
                let (said, shown, lobby_area) = (rect(mounts.0[&PanelId::Notices].entity), rect(mounts.0[&PanelId::Shown].entity), rect(mounts.0[&PanelId::Lobby].entity));
                let seats = &mounts.0[&PanelId::Lobby].kids.last().expect("the seats").kids;
                assert_eq!(seats.len(), 2);
                for seat_list in seats.iter().map(|side| rect(side.entity)) {
                    assert!(seat_list.height() > 60.0, "{seat_list:?}");
                    assert!(seat_list.intersect(said).is_empty() && seat_list.intersect(shown).is_empty(), "{pack:?}: {seat_list:?} under {said:?} or {shown:?}");
                }
                assert!(lobby_area.intersect(said).is_empty(), "{pack:?}: {lobby_area:?} under {said:?}");
                assert!(said.intersect(shown).is_empty(), "{said:?} under {shown:?}");
                assert!(shown.max.x <= 1280.0 && shown.max.y <= 720.0 && shown.height() > 100.0, "{shown:?}");
            }
        }
    }

    fn texts(mounted: &Mounted) -> Vec<(Entity, f32, String)> {
        let own = mounted.own.spans.as_ref().map(|spans| (mounted.entity, mounted.own.size, head_text(spans).to_owned()));
        own.into_iter().chain(mounted.kids.iter().flat_map(texts)).collect()
    }

    #[test]
    fn the_name_the_level_and_every_number_of_a_hero_stand_on_one_line_each() {
        let hero = crate::shell::seam::HeroHud {
            name: "Keeper of the Light Everlasting".to_owned(),
            level: 25,
            skill_points: 12,
            hp: 12345,
            hp_max: 12345,
            damage: 1250,
            armor: 100,
            speed: 550,
            strength: 250,
            agility: 125,
            intelligence: 175,
            ..Default::default()
        };
        let (app, mounts) = laid_out(vec![(PanelId::Hero, super::super::hud::hero_block(&hero))]);
        let lines = texts(&mounts.0[&PanelId::Hero]);
        assert!(lines.iter().any(|line| line.2 == "level 25"));
        for (entity, size, text) in lines {
            let height = drawn_rect(app.world(), entity).height();
            assert!(height < size * 1.6, "{text} takes {height} pixels at size {size}");
        }
    }

    fn longest_names(pack: Pack, count: usize) -> Vec<String> {
        let mut names: Vec<String> = pack.roster().heroes.iter().map(|kind| hero_title(pack, kind)).collect();
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        names.truncate(count);
        names
    }

    const SIX_ITEMS: [&str; 6] = ["Boots Of Travel", "Black King Bar", "Monkey King Bar", "Scythe Of Vyse", "Heart Of Tarrasque", "Assault Cuirass"];

    fn ended_match(pack: Pack, tab: Tab) -> App {
        let line = |(at, name): (usize, String)| {
            let entry = Entry { player: at as u8, team: at as i64 % 2, name, kills: 28, deaths: 19, assists: 31, last_hits: 412, denies: 38, gold: 31_250, experience: 32_400, damage_dealt: 128_400, damage_taken: 96_310, healing: 21_005, items: 6, item_names: SIX_ITEMS.map(str::to_owned).to_vec(), rating: 10, grade: "A", style: PLAY_STYLE.map(|(key, _)| (key, 60)).to_vec(), ..Default::default() };
            Line { entry, graphs: [0; 4].map(|_| (0..60).collect()), ..Default::default() }
        };
        let mut panels = PanelState::default();
        panels.info.report = Some(Report { winner: 1, seconds: 3000, lines: longest_names(pack, 10).into_iter().enumerate().map(line).collect(), ..Default::default() });
        panels.choice.tab = tab;
        panels.shown.insert("quests".to_owned(), Panel { id: "quests".to_owned(), title: "Quests".to_owned(), rows: vec![vec!["one".to_owned()]], ..Default::default() });
        panels.open.extend([Window::Scoreboard, Window::Shop, Window::NetWorth]);
        page_of(AppState::Over, panels, HudView::default(), Notices::default())
    }

    fn page_of(state: AppState, panels: PanelState, hud: HudView, notices: Notices) -> App {
        let mut app = ui_app();
        app.insert_resource(panels)
            .insert_resource(State::new(state))
            .insert_resource(LocalSeat(0))
            .insert_resource(Outcome(Some(false)))
            .insert_resource(EngineHandle(Box::new(StillEngine)))
            .insert_resource(LatestHud(hud))
            .init_resource::<SeenUnits>()
            .init_resource::<Controls>()
            .init_resource::<PingWheel>()
            .init_resource::<Selection>()
            .insert_resource(notices)
            .init_resource::<SeatNames>()
            .init_resource::<BoardArea>()
            .init_resource::<Mounts>()
            .add_systems(Update, (draw_panels, show_scroll_bars).chain());
        settle(&mut app);
        app
    }

    #[test]
    fn every_tile_of_the_shop_holds_its_whole_name_and_its_price() {
        let names: Vec<String> = crate::games::moba::item_words::NAMES.iter().map(|(id, _)| (*id).to_owned()).collect();
        assert!(["Gauntlets of Strength", "Slippers of Agility", "Belt of Giant Strength", "Circlet of Nobility", "Ring of Regeneration"].iter().all(|long| names.iter().any(|name| item_title(name) == *long)));
        let shop: Vec<ShopRow> = names.iter().enumerate().map(|(at, name)| shop_row(at as i32, name, 5000 + at as i64)).collect();
        let mut panels = PanelState::default();
        panels.flip(Window::Shop);
        panels.info.held = names.iter().take(6).enumerate().map(|(slot, name)| Held { place: STASH.to_owned(), slot: slot as u8, name: name.clone(), count: 2, ..Default::default() }).collect();
        let app = page_of(AppState::Match, panels, HudView { shop, ..HudView::default() }, Notices::default());
        let window = &app.world().resource::<Mounts>().0[&PanelId::Shop];
        let tiles = parts(window, &|act| matches!(act, UiAct::Pick(_) | UiAct::Unstash(_)));
        assert_eq!(tiles.len(), names.len() + 6);
        for tile in tiles {
            let frame = drawn_rect(app.world(), tile.entity).inflate(-1.0);
            let lines: Vec<(Rect, String)> = texts(tile).into_iter().map(|(entity, _, text)| (drawn_rect(app.world(), entity), text)).collect();
            for (at, (line, text)) in lines.iter().enumerate() {
                assert!(frame.inflate(0.5).contains(line.min) && frame.inflate(0.5).contains(line.max), "{text} at {line:?} leaves its tile {frame:?}");
                assert!(lines[at + 1..].iter().all(|(other, _)| line.inflate(-0.5).intersect(*other).is_empty()), "{lines:?}");
            }
        }
    }

    #[test]
    fn the_result_is_the_only_window_until_it_is_closed_and_its_lines_never_cross() {
        for pack in [Pack::Moba, Pack::Bota] {
            for tab in TABS.map(|tab| tab.0) {
                let mut app = ended_match(pack, tab);
                let mounts = app.world().resource::<Mounts>();
                assert_eq!(mounts.0.keys().copied().collect::<Vec<_>>(), [PanelId::Notices, PanelId::Post], "{pack:?}");
                let lines: Vec<(Rect, String)> = texts(&mounts.0[&PanelId::Post]).into_iter().filter(|line| !line.2.is_empty()).map(|(entity, _, text)| (drawn_rect(app.world(), entity), text)).collect();
                assert!(lines.iter().any(|line| line.1 == "Defeat") && lines.iter().any(|line| line.1 == "The Scourge wins"));
                for (at, (one, said)) in lines.iter().enumerate() {
                    assert!(one.min.y >= 0.0 && one.max.y <= 720.0, "{said} is drawn at {one:?}");
                    for (two, other) in &lines[at + 1..] {
                        assert!(one.inflate(-0.5).intersect(*two).is_empty(), "{pack:?}: {said} at {one:?} crosses {other} at {two:?}");
                    }
                }
                app.world_mut().resource_mut::<PanelState>().post_hidden = true;
                settle(&mut app);
                let mounts = app.world().resource::<Mounts>();
                assert!(mounts.0.contains_key(&PanelId::Shown) && mounts.0.contains_key(&PanelId::Scoreboard), "a closed result gives the other windows back");
            }
        }
    }

    fn parts<'a>(mounted: &'a Mounted, wanted: &dyn Fn(&UiAct) -> bool) -> Vec<&'a Mounted> {
        let own = mounted.own.act.as_ref().is_some_and(wanted).then_some(mounted);
        own.into_iter().chain(mounted.kids.iter().flat_map(|kid| parts(kid, wanted))).collect()
    }

    fn scroll_boxes(app: &mut App) -> Vec<(Entity, f32)> {
        let world = app.world_mut();
        world.query_filtered::<(Entity, &ComputedNode), With<Scrolls>>().iter(world).map(|(entity, node)| (entity, scroll_room(node))).collect()
    }

    #[test]
    fn every_page_of_the_result_of_a_full_long_match_fits_a_window_of_1280_by_720() {
        for pack in [Pack::Moba, Pack::Bota] {
            for (tab, label) in TABS {
                let mut app = ended_match(pack, tab);
                let boxes = scroll_boxes(&mut app);
                assert_eq!(boxes.len(), 1);
                assert!(boxes[0].1 < 1.0, "{pack:?}: {label} hides {} pixels", boxes[0].1);
            }
        }
    }

    #[test]
    fn a_box_that_holds_more_than_it_shows_has_a_bar_beside_its_lines_that_follows_the_wheel_and_the_hand() {
        let list = |lines: usize| Tree::column(2.0, (0..lines).map(|at| Tree::label(format!("line {at}")).fill(CELL_FILL)).collect()).wide(200.0).scrolling(150.0);
        let mut app = ui_app();
        let mut mounts = Mounts::default();
        apply(app.world_mut(), |c| mounts.show(c, PanelId::Shown, Some(Tree::row(10.0, vec![list(40), list(3)]))));
        app.add_systems(Update, (drag_scroll_bars, show_scroll_bars).chain());
        settle(&mut app);
        let [long, short] = [0, 1].map(|at| mounts.0[&PanelId::Shown].kids[at].entity);
        assert!(app.world().get::<ScrollBar>(short).is_none(), "a box that shows all it holds has no bar");
        let bar = app.world().get::<ScrollBar>(long).expect("a bar tells that there is more");
        let (track, thumb) = (bar.track, bar.thumb);
        let rect = |app: &App, entity: Entity| drawn_rect(app.world(), entity);
        let (frame, line) = (rect(&app, long), rect(&app, mounts.0[&PanelId::Shown].kids[0].kids[0].entity));
        let start = rect(&app, thumb);
        assert!(frame.inflate(0.5).contains(start.min) && frame.inflate(0.5).contains(start.max) && line.max.x <= start.min.x, "{start:?} in {frame:?} beside {line:?}");
        assert!(start.height() < frame.height() / 2.0 && (start.min.y - frame.min.y).abs() < 1.0);
        app.world_mut().get_mut::<ScrollPosition>(long).expect("it scrolls").0.y = 1.0e6;
        settle(&mut app);
        assert!((rect(&app, thumb).max.y - frame.max.y).abs() < 1.0 && (rect(&app, track).max.y - frame.max.y).abs() < 1.0, "at the end the thumb stands at the end");
        app.world_mut().entity_mut(track).insert((Interaction::Pressed, RelativeCursorPosition { cursor_over: true, normalized: Some(Vec2::new(0.0, -0.5)) }));
        app.world_mut().run_system_once(drag_scroll_bars).expect("the drag runs");
        assert_eq!(app.world().get::<ScrollPosition>(long).map(|position| position.0.y), Some(0.0));
        apply(app.world_mut(), |c| mounts.show(c, PanelId::Shown, Some(Tree::row(10.0, vec![list(4), list(3)]))));
        settle(&mut app);
        assert!(app.world().get::<ScrollBar>(long).is_none() && app.world().get_entity(track).is_err());
    }

    #[test]
    fn messages_are_drawn_in_the_head_of_the_result_and_never_over_its_page() {
        let mut app = ended_match(Pack::Moba, Tab::Overview);
        for at in 0..12 {
            app.world_mut().resource_mut::<Notices>().say(coloured(&format!("Player 1 pwned Player 2's head! line {at}"), PLAIN_COLOUR), 60.0);
        }
        settle(&mut app);
        let mounts = app.world().resource::<Mounts>();
        assert!(!words_of_mounted(&mounts.0[&PanelId::Notices]).contains("line"));
        let head = &mounts.0[&PanelId::Post].kids[0];
        let strip = head.kids.last().expect("the messages");
        assert!(words_of_mounted(strip).contains("line 11"));
        assert_eq!(whole_ones(&app, strip), SCORE_NOTICES);
        let said = drawn_rect(app.world(), strip.entity);
        for (entity, _, text) in head.kids[..2].iter().chain(&mounts.0[&PanelId::Post].kids[1..]).flat_map(texts).filter(|line| !line.2.is_empty()) {
            assert!(drawn_rect(app.world(), entity).intersect(said).is_empty(), "{text} under the messages");
        }
        app.world_mut().resource_mut::<PanelState>().post_hidden = true;
        app.world_mut().resource_mut::<PanelState>().open.clear();
        settle(&mut app);
        assert!(words_of_mounted(&app.world().resource::<Mounts>().0[&PanelId::Notices]).contains("line 11"), "a closed result gives the messages back");
    }

    #[test]
    fn the_buttons_of_the_result_stay_in_place_on_every_tab_and_the_portraits_of_a_side_are_alike() {
        let mut places = Vec::new();
        for (tab, _) in TABS {
            let app = ended_match(Pack::Moba, tab);
            let post = &app.world().resource::<Mounts>().0[&PanelId::Post];
            let close = parts(post, &|act| matches!(act, UiAct::ShowPost(false)));
            places.push(drawn_rect(app.world(), close[0].entity));
            let tiles = parts(post, &|act| matches!(act, UiAct::Compare { side: 0, .. }));
            assert_eq!(tiles.len(), if tab == Tab::Overview { 5 } else { 0 });
            let first = tiles.first().map(|tile| drawn_rect(app.world(), tile.entity));
            for tile in &tiles {
                let (own, first) = (drawn_rect(app.world(), tile.entity), first.expect("a first tile"));
                assert!((own.min.y - first.min.y).abs() < 0.5 && (own.max.y - first.max.y).abs() < 0.5, "{own:?} beside {first:?}");
            }
        }
        assert!(places.iter().all(|place| (place.min - places[0].min).length() < 0.5 && place.max.y <= 720.0), "{places:?}");
    }

    #[test]
    fn the_bars_of_a_graph_fill_a_short_match_and_fit_a_long_one() {
        for (minutes, least) in [(5usize, 120.0f32), (60, 600.0)] {
            let series = [0, 1].map(|side| ("Keeper of the Light".to_owned(), side, vec![7; minutes]));
            let (app, mounts) = laid_out(vec![(PanelId::Post, graph("Gold over time", &series, 7, 932.0))]);
            let lines = &mounts.0[&PanelId::Post].kids[1].kids;
            assert_eq!(lines.len(), 2);
            for line in lines {
                let bars: Vec<Rect> = line.kids[1].kids.iter().map(|bar| drawn_rect(app.world(), bar.entity)).collect();
                let (first, last) = (bars[0], bars[minutes - 1]);
                assert!(last.max.x - first.min.x >= least, "{minutes} minutes take {} pixels", last.max.x - first.min.x);
                assert!(last.max.x - drawn_rect(app.world(), line.entity).min.x <= 932.5, "{minutes} minutes end at {last:?}");
            }
        }
    }

    fn whole_ones(app: &App, strip: &Mounted) -> usize {
        let area = drawn_rect(app.world(), strip.entity);
        let (inside, outside): (Vec<Rect>, Vec<Rect>) = strip.kids.iter().map(|line| drawn_rect(app.world(), line.entity)).partition(|line| line.min.x < area.max.x - 0.5);
        for line in &inside {
            assert!(line.height() > 10.0 && line.min.y >= area.min.y - 0.5 && line.max.y <= area.max.y + 0.5, "a line at {line:?} is cut by {area:?}");
        }
        assert!(outside.iter().all(|line| line.min.x >= area.max.x), "{outside:?} beside {area:?}");
        inside.len()
    }

    #[test]
    fn the_lobby_shows_whole_notices_only_and_the_newest_first() {
        let offer = "Three hero choices are now available at your Circle of Power";
        let long = "Crystal Maiden goes to the player in the third seat, who picks again in ten seconds and may still swap the new hero with a friend on the same side until the match starts";
        for (texts, shown) in [([offer; 3], 3), ([long; 3], 1), ([offer, long, offer], 2), ([long, offer, offer], 2)] {
            let mut notices = Notices::default();
            for text in texts {
                notices.say(coloured(text, PLAIN_COLOUR), 60.0);
            }
            let (app, mounts) = laid_out(vec![(PanelId::Notices, lobby_notices(&notices, &PanelState::default()))]);
            let strip = &mounts.0[&PanelId::Notices].kids[1];
            assert_eq!(strip.kids.len(), 3);
            assert_eq!(whole_ones(&app, strip), shown, "{texts:?}");
            let newest = drawn_rect(app.world(), strip.kids[0].entity);
            assert!((newest.max.y - drawn_rect(app.world(), strip.entity).max.y).abs() < 0.5, "the newest line stands at the bottom: {newest:?}");
        }
    }

    #[test]
    fn every_seat_of_the_lobby_stands_on_one_line_whoever_holds_it() {
        for pack in [Pack::Moba, Pack::Bota] {
            let heroes = pack.roster().heroes.len() as u8;
            let longest = (1..=heroes).max_by_key(|&code| hero_at(pack, code).map_or(0, |kind| hero_label(pack, kind).len())).expect("a hero");
            for (local_seat, drafting, ready) in [(None, false, false), (Some(9), true, true), (Some(9), false, true), (Some(8), false, false)] {
                let mut lobby = Lobby::server().playing(pack);
                lobby.act(LOCAL_PEER, Action::Claim(local_seat.unwrap_or(0))).expect("a free seat");
                lobby.act(LOCAL_PEER, Action::FillBots).expect("bots");
                let look = LobbyLook { local_seat, drafting, turn: Some(9), assigned: [longest; MAX_SEATS], ready: [ready; MAX_SEATS], ..LobbyLook::of(&lobby) };
                let (app, mounts) = laid_out(vec![(PanelId::Lobby, lobby_panel(&look))]);
                for (entity, size, text) in texts(mounts.0[&PanelId::Lobby].kids.last().expect("the seats")) {
                    let height = drawn_rect(app.world(), entity).height();
                    assert!(height < size * 1.6, "{pack:?}: {text} takes {height} pixels");
                }
            }
        }
    }

    #[test]
    fn no_line_of_the_chat_covers_the_scoreboard() {
        let names = longest_names(Pack::Moba, 10);
        let items = SIX_ITEMS.map(str::to_owned).to_vec();
        for held in [Vec::new(), items] {
            let mut rows = Vec::new();
            for side in 0..2i64 {
                rows.push(vec![post_view::team_name(side)]);
                let of_side = names.iter().enumerate().filter(|(at, _)| *at as i64 % 2 == side);
                rows.extend(of_side.map(|(at, hero)| [format!("Player {}", at + 1), hero.clone()].into_iter().chain((0..13).map(|_| "12345".to_owned())).collect::<Vec<String>>()));
            }
            let columns = ["player", "hero", "level", "K", "D", "A", "gold", "net worth", "creeps", "denies", "neutrals", "towers", "streak", "kill gold", "gold lost"].map(str::to_owned).to_vec();
            let scoreboard = (0..10u8).map(|at| ScoreRow { seat: at, team: at % 2, name: format!("Player {}", at + 1), items: held.clone(), ..Default::default() }).collect();
            let mut panels = PanelState { focus: Some(TextFocus::Chat(Channel::Allies)), draft: "wait for me".to_owned(), ..Default::default() };
            panels.info.scores = Panel { id: "scores".to_owned(), text: "Mode: Single Draft".to_owned(), columns, rows, ..Default::default() };
            panels.open.insert(Window::Scoreboard);
            let mut notices = Notices::default();
            for at in 0..12 {
                notices.say(coloured(&format!("[Allies] Player 1: line {at}, good luck everyone"), PLAIN_COLOUR), 60.0);
            }
            let mut app = page_of(AppState::Match, panels, HudView { scoreboard, ..Default::default() }, notices);
            let mounts = app.world().resource::<Mounts>();
            let window = &mounts.0[&PanelId::Scoreboard];
            let strip = &window.kids[0].kids[1];
            assert_eq!(whole_ones(&app, strip), SCORE_NOTICES);
            assert!(words_of_mounted(strip).contains("line 11") && words_of_mounted(strip).contains("wait for me"));
            let said = drawn_rect(app.world(), strip.entity);
            let table: Vec<(Entity, f32, String)> = window.kids[1..].iter().flat_map(texts).filter(|line| !line.2.is_empty()).collect();
            assert!(table.iter().any(|line| line.2 == "Player 10"));
            for (entity, _, text) in &table {
                let drawn = drawn_rect(app.world(), *entity);
                assert!(drawn.intersect(said).is_empty(), "{text} at {drawn:?} under {said:?}");
                assert!(!names.contains(text) || drawn.height() < SMALL * 1.6, "{text} takes {} pixels", drawn.height());
            }
            assert!(!words_of_mounted(&mounts.0[&PanelId::Notices]).contains("line"), "the lines are drawn once, not over the table");
            app.world_mut().resource_mut::<PanelState>().open.clear();
            settle(&mut app);
            assert!(words_of_mounted(&app.world().resource::<Mounts>().0[&PanelId::Notices]).contains("line 11"), "without the table the lines stand over the map again");
        }
    }

    fn words_of_mounted(mounted: &Mounted) -> String {
        texts(mounted).into_iter().map(|line| line.2).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn every_ability_name_of_both_packs_and_its_mana_stay_on_their_own_lines() {
        let names: BTreeSet<&str> = ROWS.iter().chain(&BOTA_ROWS).map(|row| row.name).collect();
        let tile = |(at, name): (usize, &&str)| {
            let ability = AbilityHud { title: (*name).to_owned(), key: 'q', rank: 1, max: 4, mana: 110, passive: at % 5 == 0, ready: true, ..Default::default() };
            super::super::hud::ability_tile(&ability, 500, false, true)
        };
        let (app, mounts) = laid_out(vec![(PanelId::Hero, Tree::wrapped(3.0, names.iter().enumerate().map(tile).collect()).wide(1200.0).placed(0.0, 0.0))]);
        assert_eq!(mounts.0[&PanelId::Hero].kids.len(), names.len());
        for tile in &mounts.0[&PanelId::Hero].kids {
            let frame = drawn_rect(app.world(), tile.entity);
            let lines: Vec<(Rect, String)> = texts(tile).into_iter().map(|(entity, _, text)| (drawn_rect(app.world(), entity), text)).collect();
            assert_eq!(lines.len(), 3);
            for (rect, text) in &lines {
                assert!(frame.contains(rect.min) && frame.contains(rect.max), "{text} at {rect:?} leaves its tile {frame:?}");
            }
            let marks = tile.kids.last().map(|row| drawn_rect(app.world(), row.entity)).expect("the rank marks");
            let (key, title, state) = (&lines[0], &lines[1], &lines[2]);
            assert!(key.0.max.y <= title.0.min.y + 0.5, "{} covers its key", title.1);
            assert!(title.0.max.y <= state.0.min.y + 0.5, "{} at {:?} runs into {} at {:?}", title.1, title.0, state.1, state.0);
            assert!(state.0.height() < SMALL * 1.6 && state.0.max.y <= marks.min.y + 0.5, "{} at {:?} runs into the rank marks at {marks:?}", state.1, state.0);
        }
    }

    fn rows_with_a_fill<'a>(mounted: &'a Mounted, fill: Color, out: &mut Vec<&'a Mounted>) {
        if mounted.own.fill == fill {
            out.push(mounted);
        }
        mounted.kids.iter().for_each(|kid| rows_with_a_fill(kid, fill, out));
    }

    fn colours(mounted: &Mounted) -> Vec<Color> {
        mounted.own.spans.iter().flatten().filter(|span| !span.text.is_empty()).map(|span| span.colour).chain(mounted.kids.iter().flat_map(colours)).collect()
    }

    #[test]
    fn every_players_own_row_of_the_scoreboard_reads_on_its_own_fill() {
        assert_eq!(OWN_ROW_FILL.alpha(), 1.0, "a see-through fill is lighter on the screen than its colour");
        for seat in 0..MAX_SEATS as u8 {
            let side = i64::from(seat % 2);
            let rows = vec![vec![post_view::team_name(side)], [format!("Player {}", seat + 1), "Axe".to_owned()].into_iter().chain((0..13).map(|_| "12".to_owned())).collect()];
            let mut panels = PanelState::default();
            panels.info.scores = Panel { id: "scores".to_owned(), columns: vec!["player".to_owned()], rows, ..Default::default() };
            panels.open.insert(Window::Scoreboard);
            let scoreboard = vec![ScoreRow { seat, team: seat % 2, name: format!("Player {}", seat + 1), items: SIX_ITEMS.map(str::to_owned).to_vec(), ..Default::default() }];
            let mut app = page_of(AppState::Match, panels, HudView { scoreboard, ..Default::default() }, Notices::default());
            app.insert_resource(LocalSeat(seat));
            app.world_mut().resource_mut::<PanelState>().set_changed();
            settle(&mut app);
            let mounts = app.world().resource::<Mounts>();
            let mut own = Vec::new();
            rows_with_a_fill(&mounts.0[&PanelId::Scoreboard], OWN_ROW_FILL, &mut own);
            assert_eq!(own.len(), 1, "player {}", seat + 1);
            let colours = colours(own[0]);
            assert!(colours.len() > 10);
            for colour in colours {
                assert!(contrast(colour, OWN_ROW_FILL) >= 4.5, "player {}: {colour:?} has a contrast of {}", seat + 1, contrast(colour, OWN_ROW_FILL));
            }
        }
    }

    #[test]
    fn a_side_has_the_same_colour_in_a_message_and_on_a_panel() {
        for side in 0..2 {
            let said = coloured(&format!("{}{}|r", seat_colours::SIDE_OPEN[side], post_view::team_name(side as i64)), PLAIN_COLOUR);
            assert_eq!(said[0].colour, side_colour(side as i64));
        }
    }

    #[test]
    fn a_refusal_is_drawn_above_an_open_window() {
        let mut world = World::new();
        let mut notices = Notices::default();
        notices.refuse("outofreach");
        let mut mounts = Mounts::default();
        let line = |notices: &Notices| Tree::column(0.0, super::super::hud::raised_notices(notices));
        apply(&mut world, |c| mounts.show(c, PanelId::Notices, Some(line(&notices))));
        apply(&mut world, |c| mounts.show(c, PanelId::Shop, Some(window_frame("Shop", None, 0.0, 0.0, 100.0, Vec::new()))));
        let layer = |entity: Entity| world.get::<GlobalZIndex>(entity).map(|z| z.0);
        let said = mounts.0[&PanelId::Notices].kids[0].entity;
        assert_eq!(world.get::<Text>(said).map(|t| t.0.as_str()), Some("not near a shop"));
        assert!(layer(said) > layer(mounts.0[&PanelId::Shop].entity));
        assert!(world.get::<Interaction>(said).is_none(), "the line takes no click from the window under it");
    }

    #[test]
    fn an_armed_item_sells_on_its_own_slot_and_moves_to_another() {
        assert!(item_click(None, 2, true).is_none());
        assert!(matches!(item_click(Some(2), 2, true), Some(RuleAction::Sell { slot: 2 })));
        assert!(matches!(item_click(Some(2), 4, false), Some(RuleAction::MoveItem { from: 2, to: 4 })));
        assert!(matches!(item_click(None, NEUTRAL_SLOT, true), Some(RuleAction::StashItem { slot: NEUTRAL_SLOT })));
    }

    #[test]
    fn the_quick_buy_stops_at_the_first_item_the_gold_does_not_cover() {
        let shop = [shop_row(1, "item_a", 300), shop_row(2, "item_b", 400), ShopRow { in_reach: false, ..shop_row(3, "item_c", 10) }];
        let mut info = Info::default();
        assert_eq!(affordable_run(&[1, 2], &shop, &info, 700), 2);
        assert_eq!(affordable_run(&[1, 2], &shop, &info, 699), 1);
        assert_eq!(affordable_run(&[3, 1], &shop, &info, 700), 0);
        info.offers = vec![Offer { index: 2, price: 100, ..Offer::default() }];
        assert_eq!(affordable_run(&[1, 2], &shop, &info, 400), 2, "owned parts lower the price");
    }

    #[test]
    fn the_shop_finds_by_words_and_lists_its_cheapest_band_first() {
        let mut row = shop_row(1, "item_power_treads", 1400);
        let info = Info { items: vec![ItemInfo { index: 1, name: row.name.clone(), category: "attributes".to_owned(), ..ItemInfo::default() }], ..Info::default() };
        assert!(shop_matches(&info, &row, "all", "power tr"));
        assert!(shop_matches(&info, &row, "attributes", ""));
        assert!(!shop_matches(&info, &row, "defence", ""));
        assert_eq!(item_title("item_power_treads"), "Power Treads");
        row.group = "Mid".to_owned();
        let unpriced = ShopRow { group: "Unpriced".to_owned(), ..shop_row(2, "item_x", 0) };
        let cheap = ShopRow { group: "Early".to_owned(), ..shop_row(3, "item_y", 90) };
        assert_eq!(price_bands(&[row, unpriced, cheap]), ["Early", "Mid", "Unpriced"]);
    }

    #[test]
    fn the_held_items_panel_tells_the_stash_from_the_slots() {
        let line = |place: &str, slot: &str, name: &str| [place, slot, name, "1", "", "tip"].map(str::to_owned).to_vec();
        let mut info = Info::default();
        info.take(&Panel { id: moba_hud::INVENTORY.to_owned(), rows: vec![line("main", "0", "item_a"), line("stash", "0", "item_b")], ..Panel::default() });
        assert_eq!(info.in_slot(0).map(|held| held.name.as_str()), Some("item_a"));
        assert_eq!(info.stash().map(|held| held.name.as_str()).collect::<Vec<_>>(), ["item_b"]);
    }

    #[test]
    fn every_draftable_hero_stands_in_exactly_one_attribute_group() {
        for pack in [Pack::Moba, Pack::Bota] {
            let mut shown: Vec<usize> = (1..=3).flat_map(|group| heroes_of(pack, group).map(|(index, _)| index)).collect();
            shown.sort_unstable();
            assert_eq!(shown, (0..pack.roster().heroes.len()).collect::<Vec<_>>(), "{pack:?}");
        }
    }

    fn acts_of(tree: &Tree) -> Vec<UiAct> {
        tree.own.act.iter().cloned().chain(tree.kids.iter().flat_map(acts_of)).collect()
    }

    #[test]
    fn the_lobby_offers_free_heroes_outside_a_draft_and_every_mode_button() {
        let mut lobby = Lobby::server();
        for (peer, seat) in [(LOCAL_PEER, 2), (7, 3)] {
            lobby.act(peer, Action::Claim(seat)).expect("a free seat");
        }
        lobby.local_seat = Some(2);
        let acts = acts_of(&lobby_panel(&LobbyLook::of(&lobby)));
        let free = lobby.pickable(2);
        assert!(!free.is_empty() && free.iter().all(|&hero| acts.contains(&UiAct::PickHero(hero))));
        assert!((0..modes::BUTTONS.len()).all(|at| acts.contains(&UiAct::Mode(at as u8))));
        let taken = lobby.pickable(3)[0];
        lobby.act(7, Action::Pick(taken)).expect("a free hero");
        let acts = acts_of(&lobby_panel(&LobbyLook::of(&lobby)));
        assert!(!acts.contains(&UiAct::PickHero(taken)));
    }

    fn words_of(tree: &Tree) -> String {
        format!("{tree:?}")
    }

    #[test]
    fn every_hero_name_fits_its_button_on_at_most_two_lines() {
        let letters = ((TILE_WIDTH - 2.0 * TILE_PADDING - 2.0) / (SMALL * LETTER_WIDTH_PER_SIZE)) as usize;
        for pack in [Pack::Moba, Pack::Bota] {
            let look = LobbyLook::of(&Lobby::server().playing(pack));
            for (index, kind) in pack.roster().heroes.iter().enumerate() {
                let label = hero_label(pack, kind);
                assert!(lines_of(&label, letters).is_some_and(|lines| lines <= 2), "{label} does not fit {letters} letters a line");
                let node = hero_tile(&look, index, kind).own.node;
                assert!(node.height == Val::Auto && node.overflow == Overflow::visible(), "the button of {label} grows with its name");
            }
        }
    }

    #[test]
    fn a_guest_takes_and_leaves_a_seat_and_says_ready_in_the_lobby() {
        let mut host = Lobby::server();
        host.act(LOCAL_PEER, Action::Claim(0)).expect("a free seat");
        host.act(LOCAL_PEER, Action::FillBots).expect("bots");
        host.act(LOCAL_PEER, Action::Remove(4)).expect("a bot goes");
        let mut guest = Lobby::joiner();
        guest.set_own_peer(7);
        guest.adopt(&host.encode()).expect("the lobby state");
        let acts = |lobby: &Lobby| acts_of(&lobby_panel(&LobbyLook::of(lobby)));
        let offered = acts(&guest);
        assert!(offered.contains(&UiAct::TakeSeat(4)) && offered.contains(&UiAct::TakeSeat(1)), "an open seat and a bot's seat");
        assert!(!offered.contains(&UiAct::TakeSeat(0)) && !offered.contains(&UiAct::LeaveSeat));
        host.act(7, Action::Claim(1)).expect("the seat of a bot");
        guest.adopt(&host.encode()).expect("the lobby state");
        let offered = acts(&guest);
        assert!(offered.contains(&UiAct::LeaveSeat) && offered.contains(&UiAct::Ready(true)));
        assert!(!offered.iter().any(|act| matches!(act, UiAct::TakeSeat(_))));
        host.act(7, Action::Ready(true)).expect("ready");
        guest.adopt(&host.encode()).expect("the lobby state");
        assert!(acts(&guest).contains(&UiAct::Ready(false)));
        assert!(words_of(&lobby_panel(&LobbyLook::of(&host))).contains("1 of 2 ready"));
    }

    #[test]
    fn a_bota_lobby_shows_bota_heroes_by_name_and_a_refused_room_says_why() {
        let mut lobby = Lobby::server().playing(Pack::Bota);
        lobby.act(LOCAL_PEER, Action::Claim(0)).expect("a free seat");
        lobby.local_seat = Some(0);
        let panel = lobby_panel(&LobbyLook::of(&lobby));
        let picks: BTreeSet<u8> = acts_of(&panel).into_iter().filter_map(|act| if let UiAct::PickHero(hero) = act { Some(hero) } else { None }).filter(|&hero| hero != RANDOM_PICK).collect();
        assert_eq!(picks, (0..24).collect::<BTreeSet<u8>>());
        let words = words_of(&panel);
        assert!(words.contains("Neckbeard") && words.contains("Bot Bernard") && words.contains("Grey"));
        assert!(!words.contains("Anti-Mage") && !words.contains("Legion Commander"));
        let mut page = Lobby::joiner();
        assert!(page.adopt(&lobby.encode()).is_err());
        let offers_invite = |lobby: &Lobby, offered: bool| acts_of(&lobby_panel(&LobbyLook::of(lobby).inviting(offered))).contains(&UiAct::CopyInvite);
        assert!(offers_invite(&lobby, true) && offers_invite(&Lobby::joiner(), true), "host and guest can both invite");
        assert!(!offers_invite(&lobby, false), "a page without a room has no link to copy");
        assert!(!offers_invite(&page, true), "a refused page would invite to the wrong game");
        let refused = lobby_panel(&LobbyLook::of(&page));
        assert!(words_of(&refused).contains("cannot join the room"));
        assert!(acts_of(&refused).contains(&UiAct::OtherGame(Pack::Bota)), "the refusal offers the room's game");
        assert!(!acts_of(&panel).iter().any(|act| matches!(act, UiAct::OtherGame(_))));
    }

    #[test]
    fn the_address_of_the_other_game_keeps_the_room_and_names_the_game_once() {
        assert_eq!(query_with_game("?role=joiner&relay=wss%3A%2F%2Fr&room=a&renderer=webgl2", Pack::Bota), "?role=joiner&relay=wss%3A%2F%2Fr&room=a&renderer=webgl2&game=bota");
        assert_eq!(query_with_game("?game=bota&role=joiner&room=a", Pack::Moba), "?role=joiner&room=a&game=moba");
        assert_eq!(query_with_game("", Pack::Bota), "?game=bota");
    }

    #[test]
    fn settings_start_as_the_rules_do_and_follow_what_each_seat_sent() {
        let mut panels = PanelState::default();
        let on: Vec<Toggle> = TOGGLES.iter().map(|row| row.0).filter(|&toggle| panels.setting(0, toggle)).collect();
        assert_eq!(on, [Toggle::AutoAttack, Toggle::BottleAutoPickup, Toggle::AutoDeliver]);
        for (toggle, _) in TOGGLES {
            let wanted = !panels.setting(0, toggle);
            panels.remember(0, &setting_action(toggle, wanted));
            assert_eq!(panels.setting(0, toggle), wanted, "{toggle:?}");
            assert_eq!(panels.setting(1, toggle), !wanted, "{toggle:?}");
        }
        panels.remember(0, &RuleAction::Setting { key: SettingKey::BottleAutoPickup, value: -1 });
        assert!(panels.setting(0, Toggle::BottleAutoPickup));
        panels.remember(0, &RuleAction::Chat(ChatCommand::ShowDeny(false)));
        assert!(!panels.setting(0, Toggle::DenyMarks));
    }
}
