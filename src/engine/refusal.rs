#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refusal {
    #[default]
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
