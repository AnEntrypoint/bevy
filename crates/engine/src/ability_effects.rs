use super::combat::strike::dist2;
use super::combat::targeting::hostile;
use super::data::reader::EFFECT_STAT;
use super::data::types::{FILTER_AIR, FILTER_STRUCTURE};
use super::fixed;
use super::movement::isqrt;
use super::refusal::Refusal;
use super::spell::{FLAG_PASSIVE_STATS, FLAG_PIERCE, K_AOE, K_IF_KILL};
use super::world::EngineWorld;

const EFFECT_DAMAGE: u16 = 0;
const EFFECT_HEAL: u16 = 1;
const EFFECT_TIMED_SPAWN: u16 = 17;
const AOE_TEAM: i32 = 3;
const AOE_AT_CASTER: i32 = 4;
const AOE_LINE: i32 = 8;
const AOE_CASTER_ONLY: i32 = 16;
const AOE_LAND_ONLY: i32 = 32;
const AOE_FILTER_MASK: u32 = 0xFFF;
const AOE_MELEE_ONLY: u32 = 1 << 12;
const AOE_RANGED_ONLY: u32 = 1 << 13;
const AOE_LOW_LIFE_ONLY: u32 = 1 << 14;
const AOE_OWNED_ONLY: u32 = 1 << 15;
const AOE_NON_ATTRIBUTED_ONLY: u32 = 1 << 29;
const AOE_ATTRIBUTED_ONLY: u32 = 1 << 30;
const AOE_LOW_LIFE_DIVISOR: i64 = 5;
const RANGED_REACH_MILLI: i32 = 3125;

impl EngineWorld {
    pub fn is_ranged(&self, i: usize) -> bool {
        self.range_q.get(i).is_some_and(|&reach| reach >= fixed::from_milli(RANGED_REACH_MILLI))
    }

    pub fn apply_effects(&mut self, caster: usize, ai: usize, tx: i32, ty: i32, target: i32) {
        if caster >= self.n || self.alive[caster] == 0 {
            self.refuse(Refusal::NoTarget);
            return;
        }
        let Some(ability) = self.cat.abilities.get(ai).copied() else { return };
        let filter = u32::from(ability.filter);
        let aimed = ability.target != 0 && target >= 0 && (target as usize) < self.n;
        let receiver = if aimed { target } else { caster as i32 };
        let mut amount = ability.skill.and_then(|skill| self.rank_amount(caster, ai, skill));
        let (was_ai, was_pierce) = (self.spell.cur_ai, self.spell.pierce);
        let flags = self.ext_of(ai).flags;
        self.spell.cur_ai = ai as i32;
        self.spell.pierce = flags & FLAG_PIERCE != 0;
        let count = usize::from(ability.effect_count);
        let mut k = 0;
        while k < count {
            let mut eff = self.resolved_effect(caster, ai, k);
            self.spell.cur_eff = k as i32;
            if eff.kind == EFFECT_DAMAGE || eff.kind == EFFECT_HEAL {
                if let Some(scaled) = amount.take() {
                    eff.p0 = scaled;
                }
            }
            match eff.kind {
                EFFECT_STAT if flags & FLAG_PASSIVE_STATS != 0 => {}
                K_AOE => {
                    self.aoe_effects(caster, ai, filter, k, tx, ty);
                    k += eff.p2.max(0) as usize;
                }
                K_IF_KILL if !self.spell.kill_flag => k += eff.p0.max(0) as usize,
                K_IF_KILL => {}
                EFFECT_TIMED_SPAWN if ability.target == 0 => {
                    let (cx, cy) = (self.pos_x[caster], self.pos_y[caster]);
                    self.apply_effect(caster, filter, eff, cx, cy, receiver, true);
                }
                _ => self.apply_effect(caster, filter, eff, tx, ty, receiver, true),
            }
            k += 1;
        }
        self.spell.cur_ai = was_ai;
        self.spell.pierce = was_pierce;
    }

    fn aoe_effects(&mut self, caster: usize, ai: usize, filter: u32, first: usize, tx: i32, ty: i32) {
        let eff = self.resolved_effect(caster, ai, first);
        let inner = eff.p2.max(0) as usize;
        let at_caster = (self.pos_x[caster], self.pos_y[caster]);
        if eff.p1 & AOE_CASTER_ONLY != 0 {
            for e in first + 1..=first + inner {
                let nested = self.resolved_effect(caster, ai, e);
                self.spell.cur_eff = e as i32;
                self.apply_effect(caster, filter, nested, self.pos_x[caster], self.pos_y[caster], caster as i32, true);
            }
            return;
        }
        let centre = if eff.p1 & AOE_AT_CASTER != 0 { at_caster } else { (tx, ty) };
        let picked = self.aoe_units(caster, ai, eff.p0, eff.p1, eff.p3 as u32, centre, (tx, ty));
        let outer_origin = self.spell.aoe_origin.replace(centre);
        for j in picked {
            if self.alive[j] == 0 {
                continue;
            }
            self.spell.kill_flag = false;
            let (jx, jy) = (self.pos_x[j], self.pos_y[j]);
            for e in first + 1..=first + inner {
                let nested = self.resolved_effect(caster, ai, e);
                self.spell.cur_eff = e as i32;
                self.apply_effect(caster, filter, nested, jx, jy, j as i32, true);
            }
        }
        self.spell.aoe_origin = outer_origin;
    }

    fn aoe_units(&self, caster: usize, ai: usize, width: i32, shape: i32, rules: u32, centre: (i32, i32), aim: (i32, i32)) -> Vec<usize> {
        let p = self.player[caster];
        let (sx, sy) = (self.pos_x[caster], self.pos_y[caster]);
        let line = shape & AOE_LINE != 0;
        let reach = fixed::from_milli(self.cast_range_of(caster, ai) + self.ext_of(ai).line_extra);
        let half = fixed::from_milli(width);
        let found = if line { self.collect_units(sx, sy, reach) } else { self.collect_units(centre.0, centre.1, half) };
        let wanted = rules & AOE_FILTER_MASK;
        let cap = ((rules >> 16) & 0xFF) as usize;
        let taper = i128::from((rules >> 24) & 31);
        let has = |bit: u32| rules & bit != 0;
        let (lx, ly) = (i64::from(aim.0.wrapping_sub(sx)), i64::from(aim.1.wrapping_sub(sy)));
        let len = i128::from(isqrt(lx * lx + ly * ly).max(1));
        let (reach, half) = (i128::from(reach), i128::from(half));
        let mut picked: Vec<(usize, i64)> = Vec::with_capacity(found.len());
        for j in found {
            let friend = !hostile(self, p, self.player[j]);
            let team_ok = match shape & AOE_TEAM {
                0 => !friend,
                1 => friend,
                2 => friend && j != caster,
                _ => true,
            };
            let kind_ok = if wanted == 0 { self.filter[j] & FILTER_STRUCTURE == 0 } else { self.filter[j] & wanted == wanted };
            let airborne = self.filter[j] & FILTER_AIR != 0;
            let ranged = self.is_ranged(j);
            let attributed = self.is_attributed(j);
            let low_life = i64::from(self.hp[j]) * AOE_LOW_LIFE_DIVISOR < i64::from(self.hp_max[j]);
            if !team_ok
                || !kind_ok
                || (shape & AOE_LAND_ONLY != 0 && airborne)
                || (has(AOE_OWNED_ONLY) && self.player[j] != p)
                || (has(AOE_NON_ATTRIBUTED_ONLY) && attributed)
                || self.turned_away(caster, j)
                || (has(AOE_ATTRIBUTED_ONLY) && !attributed)
                || (has(AOE_MELEE_ONLY) && ranged)
                || (has(AOE_RANGED_ONLY) && !ranged)
                || (has(AOE_LOW_LIFE_ONLY) && !low_life)
            {
                continue;
            }
            if line {
                let (wx, wy) = (i128::from(self.pos_x[j] - sx), i128::from(self.pos_y[j] - sy));
                let along = (wx * i128::from(lx) + wy * i128::from(ly)) / len;
                let across = (wx * i128::from(ly) - wy * i128::from(lx)).abs() / len;
                let side = if taper == 0 { half } else { half - half * (32 - taper) / 32 * along.clamp(0, reach) / reach.max(1) };
                if along < 0 || along > reach || across > side + i128::from(self.radius[j]) {
                    continue;
                }
            }
            picked.push((j, dist2(self.pos_x[j], self.pos_y[j], centre.0, centre.1)));
        }
        if cap > 0 && picked.len() > cap {
            picked.sort_by_key(|&(_, d)| d);
            picked.truncate(cap);
        }
        picked.into_iter().map(|(j, _)| j).collect()
    }
}
