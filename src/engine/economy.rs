use super::combat::credit::roll_bounty;
use super::data::types::UnitExt;
use super::world::{EngineWorld, MAX_PLAYERS};

pub const KIND_MINERAL: u8 = 1;
pub const KIND_GEYSER: u8 = 2;

impl EngineWorld {
    pub fn open_economy(&mut self) {
        let econ = self.cat.econ;
        for p in 0..MAX_PLAYERS {
            self.resource_a[p] = econ.opening_resource_a;
            self.resource_b[p] = econ.opening_gas;
        }
    }

    pub fn node_amount(&self, kind: u8) -> i32 {
        match kind {
            KIND_MINERAL => self.cat.econ.resource_a_per_patch,
            KIND_GEYSER => self.cat.econ.gas_per_geyser,
            _ => 0,
        }
    }

    pub fn gold(&self, player: u8) -> i32 {
        self.resource_a.get(usize::from(player)).copied().unwrap_or(0)
    }

    pub fn gas(&self, player: u8) -> i32 {
        self.resource_b.get(usize::from(player)).copied().unwrap_or(0)
    }

    pub fn add_resources(&mut self, player: u8, gold: i32, gas: i32) {
        let p = usize::from(player);
        if p < MAX_PLAYERS {
            self.resource_a[p] += gold;
            self.resource_b[p] += gas;
        }
    }

    pub fn can_afford(&self, player: u8, gold: i32, gas: i32) -> bool {
        self.gold(player) >= gold && self.gas(player) >= gas
    }

    pub fn debit(&mut self, player: u8, gold: i32, gas: i32) -> Result<(), &'static str> {
        if !self.can_afford(player, gold, gas) {
            return Err("cannot afford");
        }
        self.add_resources(player, -gold, -gas);
        Ok(())
    }

    pub fn payout_bounty(&mut self, killer_player: u8, ext: &UnitExt) -> i32 {
        let amount = roll_bounty(ext, &mut self.rng);
        self.add_resources(killer_player, amount, 0);
        amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mineral_and_geyser_kinds_are_the_sims() {
        assert_eq!(KIND_MINERAL, 1);
        assert_eq!(KIND_GEYSER, 2);
    }
}
