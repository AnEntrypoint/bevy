#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    #[default]
    Unset = 0,
    NoSlot = 1,
    Cooldown = 2,
    Energy = 3,
    NoTarget = 4,
    UnseenTarget = 5,
    TargetFilter = 6,
    NoSpawnSlot = 7,
    NoTeleport = 8,
    NoMissileSlot = 9,
    EffectUnsupported = 10,
    CalldownNested = 11,
    NoHealerSlot = 12,
    MoveRange = 13,
    InvalidOrderKind = 14,
    InvalidOrderTarget = 15,
    CannotAfford = 16,
    NoTrain = 17,
    InvalidPlayer = 18,
    InvalidTeam = 19,
    InvalidCell = 20,
    ActionUnsupported = 21,
    CameraUnsupported = 22,
    SoundUnsupported = 23,
    UiPanelUnsupported = 24,
    ChatUnsupported = 25,
    UpgradeRefused = 26,
    CellFull = 27,
    CapacityBlocked = 28,
    Prerequisite = 29,
    ResearchBusy = 30,
    TransportFull = 31,
    Channelling = 32,
    OffGrid = 33,
    NoProp = 34,
    DuplicateProp = 35,
    TrainBusy = 36,
    NotLearned = 37,
    NoSkillTree = 38,
    NoSkillPoint = 39,
    SkillMaxed = 40,
    LevelGate = 41,
    NoItem = 42,
    OutOfReach = 43,
    InventoryFull = 44,
    MissingComponent = 45,
    Stunned = 46,
    Silenced = 47,
    Rooted = 48,
    Passive = 49,
    SpellImmune = 50,
    Muted = 51,
    Unpawnable = 52,
    Consumable = 53,
    Locked = 54,
}

pub const REFUSAL_KINDS: usize = 55;

pub const ALL_REFUSALS: [Refusal; REFUSAL_KINDS] = [
    Refusal::Unset,
    Refusal::NoSlot,
    Refusal::Cooldown,
    Refusal::Energy,
    Refusal::NoTarget,
    Refusal::UnseenTarget,
    Refusal::TargetFilter,
    Refusal::NoSpawnSlot,
    Refusal::NoTeleport,
    Refusal::NoMissileSlot,
    Refusal::EffectUnsupported,
    Refusal::CalldownNested,
    Refusal::NoHealerSlot,
    Refusal::MoveRange,
    Refusal::InvalidOrderKind,
    Refusal::InvalidOrderTarget,
    Refusal::CannotAfford,
    Refusal::NoTrain,
    Refusal::InvalidPlayer,
    Refusal::InvalidTeam,
    Refusal::InvalidCell,
    Refusal::ActionUnsupported,
    Refusal::CameraUnsupported,
    Refusal::SoundUnsupported,
    Refusal::UiPanelUnsupported,
    Refusal::ChatUnsupported,
    Refusal::UpgradeRefused,
    Refusal::CellFull,
    Refusal::CapacityBlocked,
    Refusal::Prerequisite,
    Refusal::ResearchBusy,
    Refusal::TransportFull,
    Refusal::Channelling,
    Refusal::OffGrid,
    Refusal::NoProp,
    Refusal::DuplicateProp,
    Refusal::TrainBusy,
    Refusal::NotLearned,
    Refusal::NoSkillTree,
    Refusal::NoSkillPoint,
    Refusal::SkillMaxed,
    Refusal::LevelGate,
    Refusal::NoItem,
    Refusal::OutOfReach,
    Refusal::InventoryFull,
    Refusal::MissingComponent,
    Refusal::Stunned,
    Refusal::Silenced,
    Refusal::Rooted,
    Refusal::Passive,
    Refusal::SpellImmune,
    Refusal::Muted,
    Refusal::Unpawnable,
    Refusal::Consumable,
    Refusal::Locked,
];

impl Refusal {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Refusal> {
        ALL_REFUSALS.get(usize::from(code)).copied()
    }
}
impl super::world::EngineWorld {
    pub fn refuse(&mut self, refusal: Refusal) {
        self.stats.casts_refused += 1;
        self.stats.refused_by[usize::from(refusal.code())] += 1;
        self.stats.last_refusal = refusal;
    }

    pub fn reject(&mut self, refusal: Refusal) -> Refusal {
        self.refuse(refusal);
        refusal
    }
}
#[cfg(test)]
mod tests {
    use super::{Refusal, ALL_REFUSALS, REFUSAL_KINDS};

    #[test]
    fn the_sim_has_fifty_five_refusals_numbered_from_unset() {
        assert_eq!(REFUSAL_KINDS, 55);
        assert_eq!(ALL_REFUSALS.len(), 55);
        assert_eq!(Refusal::Unset.code(), 0);
        assert_eq!(Refusal::Locked.code(), 54);
        assert_eq!(Refusal::default(), Refusal::Unset);
    }

    #[test]
    fn every_refusal_code_round_trips_and_is_its_position() {
        for (position, refusal) in ALL_REFUSALS.iter().enumerate() {
            assert_eq!(usize::from(refusal.code()), position);
            assert_eq!(Refusal::from_code(refusal.code()), Some(*refusal));
        }
        assert_eq!(Refusal::from_code(55), None);
    }
}
