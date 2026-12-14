use super::world::EngineWorld;

const HIT_CAP: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitRecord {
    pub attacker: i32,
    pub victim: u32,
    pub dealt: i32,
    pub attack: bool,
}

impl EngineWorld {
    pub fn log_hit(&mut self, attacker: i32, victim: usize, dealt: i32) {
        if dealt > 0 && self.hits.len() < HIT_CAP {
            self.hits.push(HitRecord { attacker, victim: victim as u32, dealt, attack: self.spell.attack_hit });
        }
    }

    pub fn take_hits(&mut self) -> Vec<HitRecord> {
        std::mem::take(&mut self.hits)
    }
}
