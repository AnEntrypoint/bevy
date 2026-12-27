use super::grid::Grid;
use super::data::reader::{Catalog, NameLists};
use super::data::types::{DEFAULT_FACING_DEG, Ability, Behaviour, Channel, DamageFactor, Econ, Effect, Item, Name, Placement, Prereq, Prop, Regen, Research, Skill, Start, Tune, Unit, UnitExt};
use super::spell::{AbilityExt, Mod, Scaled};
use super::waypoints::Route;

struct Canon(Vec<u8>);

impl Canon {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    fn len(&mut self, n: usize) {
        self.u64(n as u64);
    }
    fn name(&mut self, n: Name) {
        self.u32(n.offset);
        self.u16(n.len);
    }
    fn i32s(&mut self, v: &[i32]) {
        self.len(v.len());
        for &x in v {
            self.i32(x);
        }
    }
    fn u32s(&mut self, v: &[u32]) {
        self.len(v.len());
        for &x in v {
            self.u32(x);
        }
    }
    fn u16s(&mut self, v: &[u16]) {
        self.len(v.len());
        for &x in v {
            self.u16(x);
        }
    }
    fn strings(&mut self, v: &[String]) {
        self.len(v.len());
        for s in v {
            self.len(s.len());
            self.0.extend_from_slice(s.as_bytes());
        }
    }
}

fn put_names(c: &mut Canon, n: &NameLists) {
    c.strings(&n.stat_names);
    c.strings(&n.effect_kinds);
    c.strings(&n.filter_names);
    c.strings(&n.mod_conds);
    c.strings(&n.prop_kinds);
}

fn put_effect(c: &mut Canon, e: &Effect) {
    c.u16(e.kind);
    c.i32(e.p0);
    c.i32(e.p1);
    c.i32(e.p2);
    c.i32(e.p3);
}

fn put_skill(c: &mut Canon, s: &Option<Skill>) {
    match s {
        None => c.u8(0),
        Some(s) => {
            c.u8(1);
            c.bool(s.ultimate);
            c.u8(s.max_rank);
            for table in [&s.gates, &s.damage, &s.cooldown, &s.energy] {
                for &v in table.iter() {
                    c.i32(v);
                }
            }
        }
    }
}

fn put_ability(c: &mut Canon, a: &Ability) {
    c.name(a.name);
    c.u16(a.flags);
    c.i32(a.cooldown);
    c.i32(a.energy);
    c.u8(a.target);
    c.u8(a.effect_count);
    c.u32(a.effect_first);
    c.i32(a.projectile_speed);
    c.i32(a.initial_cooldown);
    c.u16(a.filter);
    put_skill(c, &a.skill);
}

fn put_unit(c: &mut Canon, u: &Unit) {
    c.name(u.name);
    c.name(u.model);
    c.u16(u.flags);
    c.i32(u.health);
    c.i32(u.speed);
    c.i32(u.radius);
    c.i32(u.resource_a);
    c.i32(u.gas);
    c.i32(u.build_ticks);
    c.u32(u.abil_first);
    c.u16(u.abil_count);
    c.u16(u.capacity);
    c.u32(u.filter);
    c.i32(u.shield);
    c.i32(u.armor);
    c.i32(u.weapon_damage);
    c.i32(u.weapon_range);
    c.i32(u.weapon_period);
    c.i32(u.sight);
    c.u16(u.product);
    c.u8(u.response);
    c.u8(u.resource_kind);
    c.i32(u.harvest_amount);
}

fn put_item(c: &mut Canon, it: &Item) {
    c.name(it.name);
    c.i32(it.cost);
    for &s in it.stats.iter() {
        c.i32(s);
    }
    c.u16(it.ability);
    c.u16(it.aura);
    for &k in it.components.iter() {
        c.u16(k);
    }
    c.u16(it.flags);
    c.u8(it.tier);
    c.u8(it.tags);
    c.u16(it.charges);
    c.u16(it.stack_max);
    c.u8(it.stock_max);
    c.u8(it.stock_initial);
    c.u16(it.stock_time_s);
    c.u16(it.stock_start_s);
}

fn put_mod(c: &mut Canon, m: &Mod) {
    c.bool(m.used);
    c.u8(m.cond);
    c.u8(m.effect);
    c.u8(m.param);
    c.u8(m.mode);
    c.i32(m.delta);
}

fn put_scaled(c: &mut Canon, s: &Scaled) {
    c.bool(s.used);
    c.u8(s.effect);
    c.u8(s.param);
    for &v in s.values.iter() {
        c.i32(v);
    }
}

fn put_ext(c: &mut Canon, e: &AbilityExt) {
    c.u16(e.flags);
    c.u16(e.cast_point);
    c.i32(e.period);
    c.i32(e.cast_range);
    c.i32(e.chance);
    c.i32(e.scatter_min);
    c.i32(e.scatter_max);
    c.i32(e.charges);
    c.i32(e.charge_restore);
    c.i32(e.break_range);
    c.i32(e.line_extra);
    for s in e.scaled.iter() {
        put_scaled(c, s);
    }
    for m in e.mods.iter() {
        put_mod(c, m);
    }
}

fn put_unit_ext(c: &mut Canon, e: &UnitExt) {
    c.u16(e.capacity_provided);
    c.u16(e.transport);
    c.u8(e.size);
    c.u8(e.damage_type);
    c.u8(e.cloak);
    c.i32(e.detector_radius);
    c.i32(e.miss_chance);
    c.i32(e.burrow_ticks);
    c.i32(e.rally_x);
    c.i32(e.rally_y);
    c.i32(e.bounty);
    c.u8(e.deny_pct);
    c.u8(e.deny_xp_pct);
    c.bool(e.player_controlled);
    c.bool(e.melee);
    c.bool(e.form);
    c.i32(e.xp_bounty);
    c.i32(e.assist_radius);
    c.u32(e.acquire);
    c.i32(e.night_sight);
    c.u16(e.attack_point);
    c.u16(e.missile_speed);
    c.i32(e.bounty_min);
    c.i32(e.bounty_max);
    c.u16(e.attack_backswing);
    c.bool(e.missile_homing);
    c.u8(e.missile_arc);
}

fn put_tune(c: &mut Canon, t: &Tune) {
    c.u8(t.structure_scan_cells);
    c.u8(t.teleport_ring_points);
    c.u8(t.teleport_ring_steps);
    c.u64(t.best_only);
    c.u32s(&t.xp_curve);
}

fn put_econ(c: &mut Canon, e: &Econ) {
    c.u8(e.workers_per_mineral);
    c.u8(e.workers_per_extractor);
    c.u8(e.patches_per_base);
    c.u8(e.extractors_per_base);
    c.i32(e.gas_per_trip);
    c.i32(e.opening_resource_a);
    c.i32(e.opening_gas);
    c.u16(e.opening_workers);
    c.u16(e.capacity_base);
    c.u16(e.capacity_max);
    c.i32(e.resource_a_per_patch);
    c.i32(e.gas_per_geyser);
}

fn put_route(c: &mut Canon, r: &Route) {
    c.u16(r.player);
    c.u16(r.id);
    c.len(r.points.len());
    for &(x, y) in &r.points {
        c.i32(x);
        c.i32(y);
    }
}

pub fn catalog_bytes(cat: &Catalog, grid: &Grid) -> Vec<u8> {
    let mut c = Canon(Vec::new());
    put_names(&mut c, &cat.names);
    c.len(cat.strs.len());
    c.0.extend_from_slice(&cat.strs);
    c.len(cat.items.len());
    for it in &cat.items {
        put_item(&mut c, it);
    }
    c.len(cat.effects.len());
    for e in &cat.effects {
        put_effect(&mut c, e);
    }
    c.len(cat.abilities.len());
    for a in &cat.abilities {
        put_ability(&mut c, a);
    }
    c.u16s(&cat.uabl);
    c.len(cat.units.len());
    for u in &cat.units {
        put_unit(&mut c, u);
    }
    c.len(cat.behaviours.len());
    for b in &cat.behaviours {
        let Behaviour { name, trigger, action, param, ability } = *b;
        c.name(name);
        c.u8(trigger);
        c.u8(action);
        c.i32(param);
        c.u16(ability);
    }
    c.len(cat.placements.len());
    for p in &cat.placements {
        let Placement { unit, player, x, y, facing } = *p;
        c.u64(unit as u64);
        c.u8(player);
        c.i32(x);
        c.i32(y);
        if facing != DEFAULT_FACING_DEG {
            c.u16(facing);
        }
    }
    c.len(cat.regen.len());
    for r in &cat.regen {
        let Regen { shield_per_tick, delay, hp_per_tick } = *r;
        c.i32(shield_per_tick);
        c.i32(delay);
        c.i32(hp_per_tick);
    }
    c.u32(cat.limit);
    c.len(cat.starts.len());
    for s in &cat.starts {
        let Start { player, team, x, y } = *s;
        c.u8(player);
        c.u8(team);
        c.i32(x);
        c.i32(y);
    }
    put_econ(&mut c, &cat.econ);
    put_tune(&mut c, &cat.tune);
    c.len(cat.unit_ext.len());
    for e in &cat.unit_ext {
        put_unit_ext(&mut c, e);
    }
    c.len(cat.channels.len());
    for ch in &cat.channels {
        let Channel { channelled, duration } = *ch;
        c.bool(channelled);
        c.i32(duration);
    }
    c.len(cat.ext.len());
    for e in &cat.ext {
        put_ext(&mut c, e);
    }
    c.len(cat.research.len());
    for r in &cat.research {
        let Research { name, building, time, resource_a, gas, effect, applies_mask, to_new } = *r;
        c.name(name);
        c.u16(building);
        c.i32(time);
        c.i32(resource_a);
        c.i32(gas);
        c.u32(effect);
        c.u32(applies_mask);
        c.bool(to_new);
    }
    c.len(cat.prereqs.len());
    for p in &cat.prereqs {
        let Prereq { target_kind, requirement_kind, target, requirement } = *p;
        c.u8(target_kind);
        c.u8(requirement_kind);
        c.u16(target);
        c.u16(requirement);
    }
    c.len(cat.damage_factors.len());
    for d in &cat.damage_factors {
        let DamageFactor { damage_type, size, factor } = *d;
        c.u8(damage_type);
        c.u8(size);
        c.i32(factor);
    }
    c.len(cat.props.len());
    for p in &cat.props {
        let Prop { id, kind, x, y, rotation, scale } = *p;
        c.u32(id);
        c.u16(kind);
        c.i32(x);
        c.i32(y);
        c.i32(rotation);
        c.i32(scale);
    }
    c.len(cat.routes.len());
    for r in &cat.routes {
        put_route(&mut c, r);
    }
    c.i32s(&grid.heights.iter().map(|&h| i32::from(h)).collect::<Vec<_>>());
    c.i32(grid.height_step);
    c.0
}

pub fn catalog_digest(cat: &Catalog, grid: &Grid) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in catalog_bytes(cat, grid).iter() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn attr_bytes(rules: &super::attributes::AttrRules, defs: &[Option<super::attributes::AttrDef>]) -> Vec<u8> {
    let mut c = Canon(Vec::new());
    c.bool(rules.aggro_priority);
    c.bool(rules.channel_damage_interrupt);
    c.i32(rules.aggro_hold_s);
    c.i32(rules.waypoint_reach_milli);
    c.len(defs.len());
    for d in defs {
        match d {
            None => c.u8(0),
            Some(d) => {
                c.u8(1);
                c.u8(d.primary);
                for &v in d.base.iter().chain(d.gain.iter()) {
                    c.i32(v);
                }
                for v in [d.mana, d.mana_regen, d.hp_regen, d.armor, d.magic_resist, d.bat, d.damage] {
                    c.i32(v);
                }
            }
        }
    }
    c.0
}

#[cfg(test)]
mod tests {
    use super::catalog_digest;
    use crate::data::reader;

    const DUEL: &[u8] = include_bytes!("../../../testdata/duel-routes/duel-routes.osdt");

    #[test]
    fn the_catalog_digest_of_the_committed_image_is_stable_across_loads() {
        let (cat_a, grid_a) = reader::parse(DUEL).expect("the committed image loads");
        let (cat_b, grid_b) = reader::parse(DUEL).expect("the committed image loads");
        assert_eq!(catalog_digest(&cat_a, &grid_a), catalog_digest(&cat_b, &grid_b));
    }
}
