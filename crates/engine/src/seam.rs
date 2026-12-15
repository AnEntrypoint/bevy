use crate::bots::{BotCmd, Bots};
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
        BotCmd::SkillUp { unit, slot } => Order { player, unit: unit as u32, kind: ACT_SKILL, x: i32::from(slot), y: 0, aux: 0 },
    }
}

pub fn bot_orders_from(world: &EngineWorld, bots: &mut Bots, ticks: u32) -> Vec<Order> {
    bots.tick(world, ticks)
        .iter()
        .filter_map(|cmd| {
            let unit = match *cmd {
                BotCmd::Order { unit, .. } | BotCmd::Attack { unit, .. } | BotCmd::Cast { unit, .. } | BotCmd::UseItem { unit, .. } | BotCmd::Buy { unit, .. } | BotCmd::SkillUp { unit, .. } => unit,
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
    fn status(&self, _seat: PlayerId) -> String {
        String::new()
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
    fn draft_heroes(&mut self, _seats: &[PlayerId]) {}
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
