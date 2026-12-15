use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::bots::BotWorld;
use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::{camps, chase, clock, early_speed, item_forms, march, protection, targeting, unit_rules, waves, hero_stats, xp_share};

pub const TICKS_PER_SECOND: i64 = 16;

pub fn rule(w: &EngineWorld, key: &str) -> i64 {
    i64::from(w.attributed.rule(key).unwrap_or_else(|| panic!("rule missing from the scenario's rules file: {key}")))
}

#[derive(Clone, Default)]
pub struct Record {
    pub turn: bool,
    pub armour: Option<i64>,
    pub magic: Option<i64>,
    pub damage: Option<i64>,
    pub response: Option<i64>,
    pub floor: Option<i64>,
    pub cap: Option<i64>,
    pub miss: Option<i64>,
}

#[derive(Default)]
pub struct MobaRules {
    pub issued: Vec<String>,
    pub store_log: Vec<String>,
    pub stock: super::store::StockBook,
    pub applied: BTreeMap<usize, Record>,
    pub seen: BTreeSet<usize>,
    pub unported: Vec<String>,
    pub forms: item_forms::State,
    pub queued: Vec<Command>,
    pub waves: waves::State,
    pub camps_ready: bool,
    pub neutral: super::camps::State,
    pub economy_open: bool,
    pub protection: protection::State,
    pub early_next: usize,
    pub upgraded: BTreeMap<usize, i64>,
    pub upgraded_level: Option<i64>,
    pub redirect: super::redirect::State,
    pub chase: chase::State,
    pub prev_hp: BTreeMap<usize, i32>,
    pub died_at: BTreeMap<usize, i64>,
    pub hero_bonus: BTreeMap<(usize, usize), i32>,
    pub picked_at: BTreeMap<usize, i64>,
}

impl MobaRules {
    pub fn emit(&mut self, w: &mut EngineWorld, cmd: Command) {
        self.issued.push(cmd.encode());
        cmd.apply(w);
    }

    pub fn on_spawned(&mut self, w: &mut EngineWorld, unit: usize) {
        item_forms::track(self, w, unit);
        waves::register(self, w, unit);
        let mut rec = Record::default();
        unit_rules::apply_turn_rate(self, w, unit, &mut rec);
        self.applied.insert(unit, rec);
    }

    pub fn on_died(&mut self, unit: usize, now: i64) {
        self.applied.remove(&unit);
        self.died_at.insert(unit, now);
        self.redirect.seen.insert(unit, -1);
    }

    pub fn observe(&mut self, w: &mut EngineWorld) {
        let now: BTreeSet<usize> = (0..w.n).filter(|&u| w.alive[u] != 0).collect();
        let gone: Vec<usize> = self.seen.difference(&now).copied().collect();
        let now_ticks = i64::from(w.ticks);
        for u in gone {
            self.emit(w, Command::RollBounty { unit: u });
            if w.is_hero(u) {
                item_forms::drop_death_items(w, u);
            }
            let killer = w.killer.get(u).copied().unwrap_or(-1);
            xp_share::on_death(w, u, killer);
            self.on_died(u, now_ticks);
        }
        let fresh: Vec<usize> = now.difference(&self.seen).copied().collect();
        for u in fresh {
            self.on_spawned(w, u);
        }
        self.seen = now;
    }

    fn attacked_units(&mut self, w: &EngineWorld) -> Vec<usize> {
        let mut out = Vec::new();
        for u in 0..w.n {
            let hp = w.hp[u];
            if let Some(&prev) = self.prev_hp.get(&u) {
                if hp < prev && w.alive[u] != 0 {
                    out.push(u);
                }
            }
            self.prev_hp.insert(u, hp);
        }
        out
    }

    pub fn on_tick(&mut self, w: &mut EngineWorld) {
        let store = super::store::on_tick(w, &mut self.stock);
        if !store.is_empty() {
            self.store_log = store;
        }
        self.issued.clear();
        if !self.economy_open {
            self.economy_open = true;
            w.open_economy();
        }
        for hit in w.take_hits() {
            if hit.attacker >= 0 {
                targeting::on_hit(self, w, hit.attacker as usize, hit.victim as usize);
            }
        }
        self.observe(w);
        hero_stats::apply(w, &mut self.hero_bonus);
        let attacked = self.attacked_units(w);
        for u in attacked {
            targeting::on_attacked(self, w, u);
        }
        for cmd in std::mem::take(&mut self.queued) {
            if let Command::AttackMove { unit, .. } = &cmd {
                if (*unit as usize) >= w.n || w.alive[*unit as usize] == 0 {
                    continue;
                }
            }
            self.emit(w, cmd);
        }
        waves::fire_timers(self, w);
        camps::on_tick(self, w);
        clock::on_tick(self, w);
        early_speed::on_tick(self, w);
        item_forms::on_tick(self, w);
        chase::on_tick(self, w);
        protection::on_tick(self, w);
        targeting::on_tick(self, w);
        march::on_tick(self, w);
        unit_rules::on_tick(self, w);
    }
}