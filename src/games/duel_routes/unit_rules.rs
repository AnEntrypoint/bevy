use replay::Command;
use sim::Sim;

const ONE: i64 = 65536;
const MAX: i64 = 2_147_483_647;
const MAGIC_RESIST: usize = 11;
const DAMAGE_REDUCTION: usize = 30;
const REDUCED_RESPONSE: i64 = 1;
const IMMUNE_RESPONSE: i64 = 2;

pub struct UnitRules {
    k: i64,
    speed_max: i64,
    speed_min: i64,
    speed_point: i64,
    melee: i64,
    reduced_pct: i64,
}

fn rule(sim: &Sim, key: &str) -> i64 {
    i64::from(sim.rule(key).unwrap_or_else(|| panic!("rule missing from the pack's rules file: {key}")))
}

fn tdiv(a: i64, b: i64) -> i64 {
    let q = a.abs() / b.abs();
    if (a < 0) != (b < 0) {
        -q
    } else {
        q
    }
}

fn from_milli(m: i64) -> i64 {
    tdiv(m * ONE, 1000)
}

impl UnitRules {
    pub fn load(sim: &Sim) -> Self {
        Self {
            k: rule(sim, "armour_per_point_q16"),
            speed_max: rule(sim, "move_speed_max"),
            speed_min: rule(sim, "move_speed_min"),
            speed_point: rule(sim, "speed_point_q16"),
            melee: rule(sim, "melee_range_q16"),
            reduced_pct: rule(sim, "reduced_response_pct"),
        }
    }

    fn armour_scale(&self, armour: i64) -> i64 {
        let ka = (self.k * armour).div_euclid(ONE);
        ONE - tdiv(ka * ONE, ONE + ka.abs())
    }

    fn response_keep(&self, sim: &Sim, u: usize) -> i64 {
        match i64::from(sim.response_of(u)) {
            IMMUNE_RESPONSE => 0,
            REDUCED_RESPONSE => self.reduced_pct,
            _ => 100,
        }
    }

    fn speed_bounds(&self, sim: &Sim, u: usize) -> (i64, i64) {
        let own = i64::from(sim.base_speed_of(u));
        if own <= 0 {
            return (0, MAX);
        }
        let type_base = from_milli(i64::from(sim.type_speed_milli(u)));
        (
            (self.speed_min * self.speed_point).min(own),
            (self.speed_max * self.speed_point).max(type_base),
        )
    }

    pub fn on_tick(&self, sim: &mut Sim, out: &mut Vec<Command>) {
        for u in 0..sim.count() {
            if !sim.alive(u) {
                continue;
            }
            let scale = self.armour_scale(i64::from(sim.eff_armour_of(u)));
            sim.set_armour_scale(u, scale as i32);
            out.push(Command::SetArmourScale { unit: u, scale: scale as i32 });

            let base = i64::from(sim.magic_base_of(u));
            let bonus = i64::from(sim.stat(u, MAGIC_RESIST));
            let magic = tdiv((100 - base) * (100 - bonus), 100) as i32;
            sim.set_magic_keep(u, magic);
            out.push(Command::SetMagicKeep { unit: u, pct: magic });

            let reduction = i64::from(sim.stat(u, DAMAGE_REDUCTION)).clamp(-100, 100);
            let damage = (100 - reduction) as i32;
            sim.set_damage_keep(u, damage);
            out.push(Command::SetDamageKeep { unit: u, pct: damage });

            let response = self.response_keep(sim, u) as i32;
            sim.set_response_keep(u, response);
            out.push(Command::SetResponseKeep { unit: u, pct: response });

            let (floor, cap) = self.speed_bounds(sim, u);
            sim.set_speed_bounds(u, floor as i32, cap as i32);
            out.push(Command::SetSpeedBounds { unit: u, floor: floor as i32, cap: cap as i32 });

            let (_, range) = sim.weapon(u);
            let chance = if i64::from(range) <= self.melee { 0 } else { i64::from(sim.data_miss_chance(u)) } as i32;
            sim.set_miss_chance(u, chance);
            out.push(Command::SetMissChance { unit: u, chance });
        }
    }
}
