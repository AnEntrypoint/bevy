pub const MAIN_SLOTS: usize = 6;
pub const BACKPACK_SLOTS: usize = 3;
pub const NEUTRAL_SLOT: usize = MAIN_SLOTS + BACKPACK_SLOTS;
pub const INV_SLOTS: usize = NEUTRAL_SLOT + 1;
pub const STASH_SLOTS: usize = NEUTRAL_SLOT;

pub const ITEM_COMPONENTS: usize = 6;
pub const ITEM_STAT_COUNT: usize = 48;
pub const ITEM_FLAG_CONSUMABLE: u16 = 1;
pub const ITEM_FLAG_NEUTRAL: u16 = 2;
pub const ITEM_FLAG_NO_DROP: u16 = 32;
pub const ITEM_FLAG_MASK: u16 = 63;
pub const NEUTRAL_TIERS: u8 = 5;

pub const FILTER_MASSIVE: u32 = 1 << 8;
pub const STAT_SLOT_0: usize = 0;
pub const STAT_DAMAGE: usize = 1;
