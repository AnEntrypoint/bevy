pub type PlayerId = u8;

pub const MAX_SEATS: usize = 10;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitView {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub owner: PlayerId,
    pub kind: u8,
}

pub trait Engine: Send + Sync + 'static {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String>;
    fn tick_number(&self) -> u32;
    fn hash(&self) -> u64;
    fn owner_of(&self, unit: u32) -> Option<PlayerId>;
    fn view(&self, player: PlayerId) -> Vec<UnitView>;
    fn units_of(&self, player: PlayerId) -> Vec<u32>;
    fn bot_orders(&mut self, seat: PlayerId) -> Vec<Order>;
}

#[derive(bevy::prelude::Resource)]
pub struct EngineHandle(pub Box<dyn Engine>);
