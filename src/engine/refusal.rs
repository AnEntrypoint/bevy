#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoTarget,
    Stunned,
    InvalidOrderTarget,
    InvalidOrderKind,
    NoSlot,
    Cooldown,
    OffGrid,
    DuplicateProp,
    NoProp,
    NoItem,
    NoSpawnSlot,
    InventoryFull,
}
