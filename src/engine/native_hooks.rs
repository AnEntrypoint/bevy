use super::aggro::TICKS_PER_SECOND;
use super::buckets;
use super::combat::cleave::{cleave as cleave_units, hit_counts};
use super::combat::damage::InflictRules;
use super::combat::death::record_death;
use super::combat::issue;
use super::combat::strike::dist2;
use super::combat::strike_damage::{strike_pct_stealing, StrikeRuntime};
use super::combat::swing::{self, StrikeHook};
use super::fixed;
use super::fog::bump_vision_generation;
use super::groups;
use super::inventory::{change_items, item_stat, smod_add, STAT_TRUE_SIGHT};
use super::movement_step;
use super::orders::dispatch::{self, OrderEffects};
use super::orders::queue;
use super::refusal::Refusal;
use super::spawn::{self, SpawnHooks};
use super::spell::{S_ATTACK_BONUS, S_DAMAGE, S_HEALTH_REGEN, TMOD_SLOTS};
use super::spell_effects::EffectRuntime;
use super::status::{self, DEATH_PREVENTION, REVEALED};
use super::tick::TickHooks;
use super::world::{EngineWorld, ABILITY_SLOTS, INV_SLOTS};

const RANGED_REACH_MILLI: i32 = 3125;

pub struct NativeHooks;

fn unit_detected(w: &EngineWorld, player: u8, unit: usize) -> bool {
    status::status_left(w, unit, REVEALED) > 0
        || (0..w.n).any(|k| {
            if w.alive[k] == 0 || !w.shares_sight(player, w.player[k]) {
                return false;
            }
            let radius = w
                .cat
                .unit_ext
                .get(w.type_of[k] as usize)
                .map_or(0, |e| e.detector_radius)
                .max(item_stat(w, k, STAT_TRUE_SIGHT));
            if radius <= 0 {
                return false;
            }
            let reach = i64::from(fixed::from_milli(radius));
            dist2(w.pos_x[k], w.pos_y[k], w.pos_x[unit], w.pos_y[unit]) <= reach * reach
        })
}

fn visible_to(w: &EngineWorld, player: u8, unit: usize) -> bool {
    w.visible(player, unit, &|q: u8, j: usize| unit_detected(w, q, j))
}

fn mechanic_keep_pct(w: &EngineWorld, j: usize) -> i32 {
    if w.ticks < w.aggro.invuln_until.get(j).copied().unwrap_or(0) {
        0
    } else {
        100 - i32::from(w.aggro.reduce_pct.get(j).copied().unwrap_or(0))
    }
}

fn strike_hit_rules(w: &EngineWorld, j: usize) -> InflictRules {
    InflictRules {
        invulnerable: status::invulnerable(w, j),
        illusion_in_pct: status::is_illusion(w, j).then_some(w.spell.ill_in[j]),
        channel_interrupts: w.spell.damage_interrupts,
        death_prevention: status::status_left(w, j, DEATH_PREVENTION) > 0,
        heavy_hit_min: w.spell.heavy_hit_min,
        mechanic_keep_pct: mechanic_keep_pct(w, j),
    }
}

fn inflict_unit(w: &mut EngineWorld, victim: usize, dmg: i32, attacker: i32) {
    let rules = strike_hit_rules(w, victim);
    let out = w.inflict(victim, dmg, attacker, rules);
    if out.interrupt {
        w.interrupt_channel(victim);
    }
    if out.died && !status::is_illusion(w, victim) {
        record_death(w, victim, attacker);
        w.hold_dead(victim);
        groups::group_died(w, victim);
    }
}

fn collect_found(w: &EngineWorld, x: i32, y: i32, rad: i32, out: &mut [u32]) -> usize {
    let found = w.collect_units(x, y, rad);
    let count = found.len().min(out.len());
    for (slot, unit) in out.iter_mut().zip(found) {
        *slot = unit as u32;
    }
    count
}

fn unit_regen_per_tick(w: &EngineWorld, unit: usize) -> i32 {
    let per_second_milli = i64::from(status::stat(w, unit, S_HEALTH_REGEN)) * i64::from(fixed::ONE);
    (per_second_milli / (100 * i64::from(TICKS_PER_SECOND))) as i32
}

fn revive_unit_at(w: &mut EngineWorld, i: usize, x: i32, y: i32) -> bool {
    let kind = w.type_of[i] as u32;
    let player = w.player[i];
    let (xp, kills, deaths, credits) = (w.xp_total[i], w.unit_kills[i], w.unit_deaths[i], w.unit_credits[i]);
    let rank_span = i * ABILITY_SLOTS..(i + 1) * ABILITY_SLOTS;
    let ranks = w.abil_rank[rank_span.clone()].to_vec();
    let upgrades = w.spell.upg[i];
    let slots = i * INV_SLOTS..(i + 1) * INV_SLOTS;
    let inventory: Vec<_> = slots.clone().map(|k| (w.inv_kind[k], w.inv_count[k])).collect();
    let stash: Vec<_> = slots.clone().map(|k| (w.stash_kind[k], w.stash_count[k])).collect();
    let cooldowns: Vec<_> = slots.clone().map(|k| w.item_cd[k]).collect();
    if !spawn::spawn_at(w, &mut NativeHooks, i, kind, player, x, y) {
        return false;
    }
    let attributed = w.is_attributed(i);
    change_items(w, i, attributed, move |w| {
        for (k, (kind, count)) in slots.clone().zip(inventory) {
            w.inv_kind[k] = kind;
            w.inv_count[k] = count;
        }
        for (k, (kind, count)) in slots.clone().zip(stash) {
            w.stash_kind[k] = kind;
            w.stash_count[k] = count;
        }
        for (k, cd) in slots.zip(cooldowns) {
            w.item_cd[k] = cd;
        }
    });
    w.abil_rank[rank_span].copy_from_slice(&ranks);
    w.spell.upg[i] = upgrades;
    w.refresh_passives(i);
    w.xp_total[i] = xp;
    w.unit_kills[i] = kills;
    w.unit_deaths[i] = deaths;
    w.unit_credits[i] = credits;
    w.finish_revive(i);
    true
}

impl TickHooks for NativeHooks {
    fn rebucket(&mut self, w: &mut EngineWorld) {
        buckets::rebucket(w);
    }

    fn refresh_vision(&mut self, w: &mut EngineWorld) {
        w.stats.vision_refreshes += 1;
        bump_vision_generation();
        let divisor = w.attributed.rule("night_sight_divisor").unwrap_or(1).max(1);
        w.vision_refresh(divisor);
    }

    fn tick_obstacles(&mut self, w: &mut EngineWorld) {
        w.tick_obstacles();
    }

    fn tick_respawns(&mut self, w: &mut EngineWorld) {
        for i in 0..w.n {
            if w.attributed.waiting[i] != 0 && w.ticks >= w.attributed.respawn_at[i] {
                let (x, y) = (w.attributed.home_x[i], w.attributed.home_y[i]);
                revive_unit_at(w, i, x, y);
            }
            if w.is_attributed(i) && w.unit_live(i) {
                w.regen_mana(i);
            }
        }
    }

    fn spawn_at(&mut self, w: &mut EngineWorld, unit: usize, kind: u32, player: u8, x: i32, y: i32) -> bool {
        spawn::spawn_at(w, self, unit, kind, player, x, y)
    }

    fn tick_spells(&mut self, w: &mut EngineWorld) {
        w.tick_spells(&mut EffectRuntime { unhandled: Vec::new() });
    }

    fn advance_order_queue(&mut self, w: &mut EngineWorld) {
        queue::advance_order_queue(
            w,
            |w, unit, kind, x, y| dispatch::issue_order_kind(w, &mut NativeHooks, unit, kind, x, y).is_ok(),
            |w, unit, target| dispatch::order_attack_or_approach(w, &mut NativeHooks, unit, target).is_ok(),
        );
    }

    fn fire_triggers(&mut self, w: &mut EngineWorld, unit: usize) {
        w.fire_triggers(unit);
    }

    fn tick_swing(&mut self, w: &mut EngineWorld, unit: usize) {
        swing::tick_swing(w, self, unit);
    }

    fn regen_health(&mut self, w: &mut EngineWorld, unit: usize) {
        let extra = unit_regen_per_tick(w, unit);
        w.regen_health(unit, extra);
    }

    fn tick_channel(&mut self, w: &mut EngineWorld, unit: usize) {
        w.tick_channel(unit, &mut EffectRuntime { unhandled: Vec::new() });
    }

    fn separate(&mut self, w: &mut EngineWorld, unit: usize) {
        w.separate(unit);
    }

    fn move_unit(&mut self, w: &mut EngineWorld, unit: usize, before: (i32, i32, i32, i32)) {
        movement_step::step_movement(w, self, unit, before);
    }

    fn note_idle(&mut self, w: &mut EngineWorld, unit: usize) {
        w.note_idle(unit);
    }

    fn attack(&mut self, w: &mut EngineWorld, unit: usize) {
        let walking = movement_step::walking(w, unit);
        issue::attack(w, self, unit, walking);
    }

    fn fire_destroyed(&mut self, w: &mut EngineWorld) {
        w.fire_destroyed();
    }
}

impl OrderEffects for NativeHooks {
    fn interrupt_channel(&mut self, w: &mut EngineWorld, unit: usize) {
        w.interrupt_channel(unit);
    }

    fn record(&mut self, w: &mut EngineWorld, unit: usize) {
        if !w.in_tick {
            let (tick, kind, x, y) = (w.ticks, w.order_kind[unit], w.tgt_x[unit], w.tgt_y[unit]);
            w.logs.record_order(tick, unit as i32, kind, x, y);
        }
    }

    fn visible(&self, w: &EngineWorld, player_of: u8, unit: usize) -> bool {
        visible_to(w, player_of, unit)
    }

    fn order_attack(&mut self, w: &mut EngineWorld, unit: usize, target: usize) -> Result<(), Refusal> {
        issue::order_attack(w, self, unit, target).map_err(|refusal| match refusal {
            issue::Refusal::NoTarget => super::refusal::Refusal::NoTarget,
            issue::Refusal::Stunned => super::refusal::Refusal::Stunned,
            issue::Refusal::InvalidOrderTarget => super::refusal::Refusal::InvalidOrderTarget,
            issue::Refusal::Cooldown => super::refusal::Refusal::Cooldown,
        })
    }

    fn strikes_on_move(&self, w: &EngineWorld, unit: usize) -> bool {
        issue::strikes_on_move(w, unit)
    }

    fn interrupt_for_move(&mut self, w: &mut EngineWorld, unit: usize) {
        swing::interrupt_for_move(w, unit);
    }
}

impl SpawnHooks for NativeHooks {
    fn refresh_passives(&mut self, w: &mut EngineWorld, unit: usize) {
        w.refresh_passives(unit);
    }
}

impl StrikeHook for NativeHooks {
    fn strike(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize) {
        strike_pct_stealing(w, self, attacker, victim, 100, 0);
    }

    fn sees(&self, w: &EngineWorld, attacker: usize, victim: usize) -> (bool, bool) {
        let player = w.player[attacker];
        (visible_to(w, player, victim), unit_detected(w, player, victim))
    }
}

impl StrikeRuntime for NativeHooks {
    fn eff_damage(&self, w: &EngineWorld, attacker: usize) -> i32 {
        w.damage[attacker].wrapping_add(fixed::from_int(status::stat(w, attacker, S_DAMAGE)))
    }

    fn is_attributed(&self, w: &EngineWorld, unit: usize) -> bool {
        w.is_attributed(unit)
    }

    fn is_ranged(&self, w: &EngineWorld, unit: usize) -> bool {
        w.range_q[unit] >= fixed::from_milli(RANGED_REACH_MILLI)
    }

    fn inflict(&mut self, w: &mut EngineWorld, victim: usize, dmg: i32, attacker: i32) {
        inflict_unit(w, victim, dmg, attacker);
    }

    fn heal(&mut self, w: &mut EngineWorld, unit: usize, amount: i32) {
        w.heal_unit(unit, amount);
    }

    fn apply_status(&mut self, w: &mut EngineWorld, unit: usize, kind: usize, ticks: i32, mul: i32) {
        w.apply_status(unit, kind, ticks, mul);
    }

    fn hit_procs(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize) {
        hit_counts(w, attacker, victim);
    }

    fn cleave(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize, raw: i32) {
        cleave_units(w, attacker, victim, raw, collect_found, inflict_unit);
    }

    fn clear_attack_bonus(&mut self, w: &mut EngineWorld, attacker: usize) {
        for k in attacker * TMOD_SLOTS..(attacker + 1) * TMOD_SLOTS {
            if w.spell.tmod_code[k] != S_ATTACK_BONUS as i32 {
                continue;
            }
            let amount = w.spell.tmod_amt[k];
            smod_add(w, attacker, S_ATTACK_BONUS, -amount);
            w.spell.tmod_code[k] = -1;
            w.spell.tmod_left[k] = 0;
        }
    }
}
