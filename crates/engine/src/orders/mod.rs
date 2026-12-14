pub mod dispatch;
pub mod memory;
pub mod queue;

pub const ORDER_MOVE: u8 = 0;
pub const ORDER_STOP: u8 = 1;
pub const ORDER_ATTACK_MOVE: u8 = 2;
pub const ORDER_PATROL: u8 = 3;
pub const ORDER_HOLD: u8 = 4;
pub const ORDER_FOLLOW: u8 = 5;
