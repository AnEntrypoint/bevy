use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot(pub u32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Velocity {
    pub x: i32,
    pub y: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub x: i32,
    pub y: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Owner(pub u8);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kind(pub u32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Radius(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub hp: i32,
    pub max: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Alive;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flying;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blocked(pub u8);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routed(pub u8);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OrderKind(pub u8);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Train {
    pub kind: u32,
    pub left: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrainHold;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResearchJob {
    pub research: u16,
    pub left: i32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributed {
    pub home: Position,
    pub waiting: bool,
    pub respawn_at: u32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gold(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Energy(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ManaMax(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Armor(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Damage(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Period(pub i32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shield {
    pub cur: i32,
    pub max: i32,
    pub timed: i32,
    pub until: u32,
    pub lock: u32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Defence {
    pub armour_scale: i32,
    pub miss_chance: i32,
    pub magic_keep: i32,
    pub damage_keep: i32,
    pub response_keep: i32,
    pub response: u8,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LastHit(pub u32);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeavyHit(pub u32);

#[derive(Resource, Default, Debug)]
pub struct UnitTable {
    pub slots: Vec<Entity>,
    pub cap: usize,
}

impl UnitTable {
    pub fn with_cap(cap: usize) -> Self {
        Self { slots: Vec::with_capacity(cap), cap }
    }

    pub fn head(&self) -> usize {
        self.slots.len()
    }

    pub fn entity(&self, index: usize) -> Option<Entity> {
        self.slots.get(index).copied()
    }

    pub fn push(&mut self, entity: Entity) -> Option<usize> {
        if self.slots.len() >= self.cap {
            return None;
        }
        self.slots.push(entity);
        Some(self.slots.len() - 1)
    }
}
