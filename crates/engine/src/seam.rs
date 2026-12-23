use crate::bots::{BotCmd, Bots};
use crate::draft_data::{Roster, MOBA_ROSTER};
use crate::world::EngineWorld;

pub type PlayerId = u8;

pub const MAX_SEATS: usize = 10;

pub const ORDER_MOVE: u8 = 0;
pub const ORDER_STOP: u8 = 1;
pub const ORDER_ATTACK_MOVE: u8 = 2;
pub const ORDER_HOLD: u8 = 4;
pub const ACT_ATTACK: u8 = 10;
pub const ACT_CAST: u8 = 11;
pub const ACT_ITEM: u8 = 12;
pub const ACT_ITEM_POINT: u8 = 13;
pub const ACT_BUY: u8 = 14;
pub const ACT_SKILL: u8 = 15;
pub const ACT_RULE: u8 = 20;
pub const RULE_TAG_BITS: u32 = 8;
pub const RULE_SELL: i32 = 3;
pub const ACT_CAST_POINT: u8 = 21;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fx {
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub source: Option<usize>,
    pub target: Option<usize>,
    pub text: String,
    pub colour: String,
    pub radius: i64,
    pub seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OutEvent {
    Message { to: Option<u8>, text: String, seconds: f64 },
    Sound { to: Option<u8>, name: String, at: Option<(i64, i64)> },
    Effect(Fx),
    Event { name: String, player: Option<u8>, x: i64, y: i64, text: String },
    Camera { player: u8, x: i64, y: i64, zoom: f64, seconds: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OneHandAim {
    pub target: Option<u32>,
    pub x: f32,
    pub y: f32,
    pub cursor_first: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbilityHud {
    pub slot: u8,
    pub name: String,
    pub title: String,
    pub text: String,
    pub key: char,
    pub rank: i64,
    pub max: i64,
    pub cooldown_s: f32,
    pub mana: i64,
    pub target: u8,
    pub passive: bool,
    pub learnable: bool,
    pub ready: bool,
    pub one_hand: Option<OneHandAim>,
    pub range: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemHud {
    pub slot: u8,
    pub name: String,
    pub count: i64,
    pub cooldown_s: f32,
    pub target: u8,
    pub locked: bool,
    pub one_hand: Option<OneHandAim>,
    pub range: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FightHud {
    pub id: u32,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalentHud {
    pub tier: u8,
    pub level: i64,
    pub left: String,
    pub right: String,
    pub taken: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeroHud {
    pub unit: u32,
    pub name: String,
    pub level: i64,
    pub xp: i64,
    pub xp_from: i64,
    pub xp_to: i64,
    pub hp: i64,
    pub hp_max: i64,
    pub mana: i64,
    pub mana_max: i64,
    pub damage: i64,
    pub armor: i64,
    pub speed: i64,
    pub strength: i64,
    pub agility: i64,
    pub intelligence: i64,
    pub alive: bool,
    pub hidden: bool,
    pub respawn_s: i64,
    pub skill_points: i64,
    pub abilities: Vec<AbilityHud>,
    pub items: Vec<ItemHud>,
    pub talents: Vec<TalentHud>,
    pub statuses: Vec<(String, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CourierHud {
    pub unit: u32,
    pub alive: bool,
    pub respawn_s: i64,
    pub items: Vec<ItemHud>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShopRow {
    pub index: i32,
    pub name: String,
    pub cost: i64,
    pub affordable: bool,
    pub in_reach: bool,
    pub stock: i64,
    pub components: Vec<String>,
    pub group: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreRow {
    pub seat: u8,
    pub team: u8,
    pub name: String,
    pub hero: String,
    pub level: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub last_hits: i64,
    pub denies: i64,
    pub gold: i64,
    pub respawn_s: i64,
    pub items: Vec<String>,
    pub left: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudView {
    pub tick: u32,
    pub clock_s: i64,
    pub night: bool,
    pub hero: Option<HeroHud>,
    pub gold: i64,
    pub reliable: i64,
    pub buyback_cost: i64,
    pub buyback_ready: bool,
    pub buyback_wait_s: i64,
    pub glyph_left_s: i64,
    pub courier: Option<CourierHud>,
    pub shop: Vec<ShopRow>,
    pub scoreboard: Vec<ScoreRow>,
    pub kills: [i64; 2],
    pub winner: Option<u8>,
    pub fight: Option<FightHud>,
    pub recap: Vec<String>,
    pub post: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatKind {
    Empty,
    Human,
    Bot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub kind: SeatKind,
    pub peer: u32,
}

impl Seat {
    pub const EMPTY: Seat = Seat { kind: SeatKind::Empty, peer: 0 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub player: PlayerId,
    pub unit: u32,
    pub kind: u8,
    pub x: i32,
    pub y: i32,
    pub aux: i32,
}

impl Order {
    pub fn new(player: PlayerId, unit: u32, kind: u8, x: i32, y: i32) -> Order {
        Order { player, unit, kind, x, y, aux: 0 }
    }
}

pub fn command_to_order(cmd: &BotCmd, player: PlayerId) -> Order {
    match *cmd {
        BotCmd::Order { unit, x, y } => Order { player, unit: unit as u32, kind: ORDER_MOVE, x, y, aux: 0 },
        BotCmd::Attack { unit, target } => Order { player, unit: unit as u32, kind: ACT_ATTACK, x: 0, y: 0, aux: target as i32 },
        BotCmd::Cast { unit, slot, target } => Order { player, unit: unit as u32, kind: ACT_CAST, x: i32::from(slot), y: 0, aux: target.map_or(-1, |t| t as i32) },
        BotCmd::UseItem { unit, slot, target: Some(t), .. } => Order { player, unit: unit as u32, kind: ACT_ITEM, x: i32::from(slot), y: 0, aux: t as i32 },
        BotCmd::UseItem { unit, slot, target: None, x, y } => Order { player, unit: unit as u32, kind: ACT_ITEM_POINT, x, y, aux: i32::from(slot) },
        BotCmd::Buy { unit, item } => Order { player, unit: unit as u32, kind: ACT_BUY, x: 0, y: 0, aux: item as i32 },
        BotCmd::Sell { unit, slot } => Order { player, unit: unit as u32, kind: ACT_RULE, x: 0, y: 0, aux: i32::from(slot) << RULE_TAG_BITS | RULE_SELL },
        BotCmd::SkillUp { unit, slot } => Order { player, unit: unit as u32, kind: ACT_SKILL, x: i32::from(slot), y: 0, aux: 0 },
    }
}

pub fn bot_orders_from(world: &EngineWorld, bots: &mut Bots, ticks: u32) -> Vec<Order> {
    bots.tick(world, ticks)
        .iter()
        .filter_map(|cmd| {
            let unit = match *cmd {
                BotCmd::Order { unit, .. } | BotCmd::Attack { unit, .. } | BotCmd::Cast { unit, .. } | BotCmd::UseItem { unit, .. } | BotCmd::Buy { unit, .. } | BotCmd::Sell { unit, .. } | BotCmd::SkillUp { unit, .. } => unit,
            };
            let player = *world.player.get(unit)?;
            Some(command_to_order(cmd, player))
        })
        .collect()
}

pub struct UnitView {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub owner: PlayerId,
    pub kind: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneUnit<'a> {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub heading: Option<f32>,
    pub owner: PlayerId,
    pub hp: i32,
    pub hp_max: i32,
    pub scale: f32,
    pub model: &'a str,
    pub swinging: Option<Swinging>,
    pub casting: Option<Casting>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swinging {
    pub started: u32,
    pub windup: u32,
    pub backswing: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Casting {
    pub started: u32,
    pub ticks: u32,
    pub channelled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Terrain {
    pub w: usize,
    pub h: usize,
    pub flags: Vec<u8>,
    pub heights: Vec<u8>,
    pub tiles: Vec<u8>,
    pub height_step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderState {
    pub kind: u8,
    pub tx: i32,
    pub ty: i32,
    pub routed: bool,
    pub attacking: bool,
    pub blocked: bool,
}

pub trait Engine: Send + Sync + 'static {
    fn order_of(&self, _unit: u32) -> Option<OrderState> {
        None
    }
    fn scene_units(&self) -> Vec<SceneUnit<'_>> {
        Vec::new()
    }
    fn take_out(&mut self) -> Vec<OutEvent> {
        Vec::new()
    }
    fn hud(&self, _seat: PlayerId) -> HudView {
        HudView::default()
    }
    fn is_visible(&self, _seat: PlayerId, _unit: u32) -> bool {
        true
    }
    fn is_deniable(&self, _seat: PlayerId, _unit: u32) -> bool {
        false
    }
    fn status(&self, _seat: PlayerId) -> String {
        String::new()
    }
    fn map_size(&self) -> (usize, usize) {
        (0, 0)
    }
    fn cell_flags(&self) -> &[u8] {
        &[]
    }
    fn terrain(&self) -> Terrain {
        Terrain::default()
    }
    fn is_structure(&self, _unit: u32) -> bool {
        false
    }
    fn is_mobile(&self, unit: u32) -> bool {
        !self.is_structure(unit)
    }
    fn hp_max(&self, _unit: u32) -> i32 {
        0
    }
    fn roster(&self) -> &'static Roster {
        &MOBA_ROSTER
    }
    fn draft_heroes(&mut self, _seats: &[PlayerId]) {}
    fn seat_computers(&mut self, _seats: &[PlayerId]) {}
    fn open_match(&mut self, _codes: &[&str], _calls: i64, _debts: &[(PlayerId, i64)]) -> Result<(), &'static str> {
        Ok(())
    }
    fn seat_hero(&mut self, _seat: PlayerId, _hero: &str) -> bool {
        false
    }
    fn team_of(&self, player: PlayerId) -> u8 {
        player
    }
    fn retire_other_teams(&mut self, _team: u8) {}
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String>;
    fn tick_number(&self) -> u32;
    fn hash(&self) -> u64;
    fn owner_of(&self, unit: u32) -> Option<PlayerId>;
    fn view(&self, player: PlayerId) -> Vec<UnitView>;
    fn units_of(&self, player: PlayerId) -> Vec<u32>;
    fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order>;
}

#[derive(bevy::prelude::Resource)]
pub struct EngineHandle(pub Box<dyn Engine>);

impl EngineHandle {
    pub fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order> {
        self.0.bot_orders(bots, ticks)
    }
}
