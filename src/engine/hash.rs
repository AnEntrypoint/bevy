use super::digest::attr_bytes;
use super::world::{EngineWorld, DEFAULT_PERCENT};

struct Fnv(u64);

impl Fnv {
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn i32s(&mut self, v: &[i32]) {
        for x in v {
            self.bytes(&x.to_le_bytes());
        }
    }
    fn u32s(&mut self, v: &[u32]) {
        for x in v {
            self.bytes(&x.to_le_bytes());
        }
    }
    fn u64s(&mut self, v: &[u64]) {
        for x in v {
            self.bytes(&x.to_le_bytes());
        }
    }
    fn u16s(&mut self, v: &[u16]) {
        for x in v {
            self.bytes(&x.to_le_bytes());
        }
    }
}

pub struct ObstacleHash {
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub h: i32,
    pub prop: i32,
    pub until: u32,
    pub alive: bool,
    pub temp: bool,
}

pub struct HashExtra<'a> {
    pub pool: &'a [u8],
    pub researched: &'a [u8],
    pub dests_id: &'a [u8],
    pub dests_step: &'a [u8],
    pub log_len: usize,
    pub log_dropped: u64,
    pub log_tick: &'a [u32],
    pub log_unit: &'a [i32],
    pub log_kind: &'a [u8],
    pub log_x: &'a [i32],
    pub log_y: &'a [i32],
    pub move_tree_half: i32,
    pub move_tree_regrow: u32,
    pub tree_guard: i32,
    pub obstacles: &'a [ObstacleHash],
    pub refusal_code: u8,
}

pub fn state_hash(w: &EngineWorld, x: &HashExtra) -> u64 {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    h.u64s(&[w.cat_digest, w.cap as u64]);
    h.bytes(&[u8::from(w.abil_on), u8::from(w.fog)]);
    h.bytes(x.pool);
    h.u64s(&[w.n as u64, w.head as u64, w.ticks as u64]);
    h.bytes(&[u8::from(w.night)]);
    h.u32s(&w.day_cycle);
    h.u64s(&[w.rng]);
    h.u64s(&[x.log_len as u64, x.log_dropped]);
    h.u32s(&x.log_tick[..x.log_len]);
    h.i32s(&x.log_unit[..x.log_len]);
    h.bytes(&x.log_kind[..x.log_len]);
    h.i32s(&x.log_x[..x.log_len]);
    h.i32s(&x.log_y[..x.log_len]);
    let s = &w.spell;
    for table in [
        &s.upg, &s.smod, &s.applied, &s.tmod_code, &s.tmod_amt, &s.tmod_left, &s.tmod_key, &s.dot_src, &s.dot_key,
        &s.dot_amt, &s.dot_period, &s.dot_left, &s.dot_next, &s.dot_type, &s.zone_left, &s.zone_caster, &s.zone_ai,
        &s.zone_x, &s.zone_y, &s.zone_period, &s.zone_next, &s.zone_delay, &s.zone_rank, &s.zone_follow, &s.charge_n,
        &s.charge_t, &s.chain_left, &s.chain_caster, &s.chain_cur, &s.chain_prev, &s.chain_dmg, &s.chain_radius,
        &s.chain_type, &s.chain_wait, &s.chain_delay, &s.ill_out, &s.ill_in, &s.taunter, &s.hex_speed, &s.hits_taken,
        &s.hits_made, &s.status_flags, &s.stat_bounds, &s.disp_left, &s.disp_vx, &s.disp_vy, &s.blind_pct,
    ] {
        h.i32s(table);
    }
    h.u32s(&w.last_hit);
    h.u32s(&w.bash_ready);
    h.u32s(&w.inv_kind);
    h.u32s(&w.inv_count);
    h.u32s(&w.stash_kind);
    h.u32s(&w.stash_count);
    h.i32s(&w.item_cd);
    h.bytes(&w.inv_owner);
    h.u32s(&w.xp_total);
    h.u32s(&w.xp_curve);
    h.u32s(&w.unit_kills);
    h.u32s(&w.unit_deaths);
    h.u32s(&w.unit_credits);
    h.i32s(&w.hitters.id);
    h.u32s(&w.hitters.tick);
    h.bytes(x.dests_id);
    h.bytes(x.dests_step);
    h.i32s(&w.aggro.target);
    h.u32s(&w.aggro.until);
    h.u32s(&w.aggro.invuln_until);
    h.bytes(&w.aggro.reduce_pct);
    h.i32s(&w.aggro.heal);
    h.i32s(&w.chase.target);
    h.bytes(&w.chase.ret_kind);
    h.i32s(&w.chase.ret_x);
    h.i32s(&w.chase.ret_y);
    h.u32s(&w.expiry.expires);
    h.bytes(&w.order_memory.set);
    h.i32s(&w.order_memory.x);
    h.i32s(&w.order_memory.y);
    h.bytes(&w.order_queue.len);
    h.bytes(&w.order_queue.kind);
    h.i32s(&w.order_queue.x);
    h.i32s(&w.order_queue.y);
    h.i32s(&w.order_queue.target);
    h.bytes(&w.groups.member);
    h.i32s(&w.groups.anchor_x);
    h.i32s(&w.groups.anchor_y);
    h.bytes(&w.groups.waiting);
    h.u32s(&w.groups.revive_at);
    h.i32s(&w.groups.heading);
    h.bytes(&w.grid.flags);
    h.bytes(&w.grid.tiles);
    h.u64s(&[w.props.len() as u64]);
    for d in &w.props {
        h.u32s(&[d.id]);
        h.bytes(&d.kind.to_le_bytes());
        h.i32s(&[d.x, d.y, d.rotation]);
    }
    if w.item_lock_until.iter().any(|&t| t != 0) {
        h.u32s(&w.item_lock_until);
        h.u32s(&w.item_lock_kind);
    }
    if w.block_until.iter().any(|&t| t != 0) {
        h.u32s(&w.block_until);
    }
    let live: Vec<(&(usize, String), &i64)> = w.counters.iter().filter(|(_, v)| **v != 0).collect();
    if !live.is_empty() {
        h.u64s(&[live.len() as u64]);
        for ((unit, name), value) in live {
            h.u64s(&[*unit as u64, *value as u64]);
            h.bytes(name.as_bytes());
        }
    }
    if w.ground.next != 0 {
        h.u64s(&[w.ground.items.len() as u64, u64::from(w.ground.next)]);
        for g in &w.ground.items {
            h.u32s(&[g.id, g.kind, g.count, u32::from(g.owner)]);
            h.i32s(&[g.x, g.y]);
        }
    }
    if w.xp_rate.iter().any(|&r| r != DEFAULT_PERCENT) {
        h.u16s(&w.xp_rate);
    }
    if w.unit_scale.iter().any(|&s| s != DEFAULT_PERCENT) {
        h.u16s(&w.unit_scale);
    }
    if w.hold_fire.iter().any(|&f| f != 0) {
        h.bytes(&w.hold_fire);
    }
    if w.strike_on_move.iter().any(|&f| f != 0) {
        h.bytes(&w.strike_on_move);
    }
    if w.turn_step.iter().any(|&t| t != 0) {
        h.i32s(&w.turn_step);
        h.i32s(&w.heading);
    }
    if x.move_tree_half >= 0 {
        h.i32s(&[x.move_tree_half]);
        h.u32s(&[x.move_tree_regrow]);
    }
    if !x.obstacles.is_empty() {
        h.u64s(&[x.obstacles.len() as u64]);
        h.i32s(&[x.tree_guard]);
        for o in x.obstacles {
            h.i32s(&[o.x0, o.y0, o.w, o.h, o.prop]);
            h.u32s(&[o.until]);
            h.bytes(&[u8::from(o.alive), u8::from(o.temp)]);
        }
    }
    h.bytes(&w.grid.heights);
    h.i32s(&[w.grid.height_step]);
    h.i32s(&w.pos_x);
    h.i32s(&w.pos_y);
    h.i32s(&w.vel_x);
    h.i32s(&w.vel_y);
    h.i32s(&w.tgt_x);
    h.i32s(&w.tgt_y);
    h.i32s(&w.hp);
    h.i32s(&w.hp_max);
    h.i32s(&w.radius);
    h.i32s(&w.speed);
    h.i32s(&w.damage);
    h.i32s(&w.armor);
    h.i32s(&w.range_q);
    h.i32s(&w.range_sq);
    h.i32s(&w.period);
    h.i32s(&w.cooldown);
    h.i32s(&w.shield);
    h.i32s(&w.shield_max);
    h.i32s(&w.shield_timed);
    h.u32s(&w.shield_until);
    h.u32s(&w.shield_lock);
    h.u32s(&w.heavy_hit);
    h.i32s(&w.sight_cells);
    h.bytes(&w.player);
    h.bytes(&w.alive);
    h.i32s(&w.type_of);
    h.u32s(&w.filter);
    h.bytes(&w.response);
    h.bytes(&w.flying);
    h.bytes(&w.targets);
    h.bytes(&w.kind);
    h.bytes(&w.blocked);
    h.bytes(&w.routed);
    h.bytes(&w.order_kind);
    h.i32s(&w.patrol_x);
    h.i32s(&w.patrol_y);
    h.i32s(&w.follow_target);
    h.i32s(&w.amount);
    h.i32s(&w.resource_a);
    h.i32s(&w.resource_b);
    h.i32s(&w.abil_idx);
    h.i32s(&w.abil_cd);
    h.bytes(&w.abil_rank);
    h.i32s(&w.energy);
    h.u32s(&w.changed_at);
    h.bytes(&w.trig_hit);
    h.bytes(&w.trig_spawn);
    h.bytes(&w.trig_idle);
    h.bytes(&w.trig_death);
    h.bytes(&w.trig_ready);
    h.i32s(&[w.winner]);
    h.i32s(&w.buff_kind);
    h.i32s(&w.buff_left);
    h.bytes(&w.aura_player);
    h.i32s(&w.aura_left);
    h.i32s(&w.aura_timer);
    h.i32s(&w.aura_period);
    h.i32s(&w.aura_amt);
    h.i32s(&w.aura_rad);
    h.i32s(&w.aura_x);
    h.i32s(&w.aura_y);
    h.i32s(&w.aura_target);
    h.i32s(&w.aura_caster);
    let m = &w.missiles;
    h.bytes(&m.alive);
    h.i32s(&m.timer);
    h.i32s(&m.caster);
    h.i32s(&m.ability);
    h.i32s(&m.target);
    h.i32s(&m.x);
    h.i32s(&m.y);
    h.bytes(&w.vis);
    h.i32s(&w.channel_left);
    h.i32s(&w.channel_ai);
    h.i32s(&w.channel_x);
    h.i32s(&w.channel_y);
    h.i32s(&w.channel_target);
    h.i32s(&w.status_left);
    h.i32s(&w.slow_mul);
    h.bytes(&w.seen);
    h.i32s(&w.seen_x);
    h.i32s(&w.seen_y);
    h.bytes(&w.has_seer.map(u8::from));
    h.bytes(&w.team);
    for a in w.alliance {
        h.bytes(&a.to_le_bytes());
    }
    for v in w.vision {
        h.bytes(&v.to_le_bytes());
    }
    h.bytes(&w.controller);
    h.bytes(&w.attributed.is_attributed);
    if w.class_override.iter().any(|&c| c >= 0) {
        let bytes: Vec<u8> = w.class_override.iter().map(|&c| c as u8).collect();
        h.bytes(&bytes);
    }
    if w.hold_override.iter().any(|&c| c >= 0) {
        let bytes: Vec<u8> = w.hold_override.iter().map(|&c| c as u8).collect();
        h.bytes(&bytes);
    }
    if w.strike_target.iter().any(|&c| c >= 0) {
        h.i32s(&w.strike_target);
    }
    if w.attack_order.iter().any(|&c| c >= 0) {
        h.i32s(&w.attack_order);
    }
    let swing_busy = w.swing_left.iter().any(|&t| t > 0) || w.swing.point.iter().chain(w.swing.recover.iter()).any(|&t| t > 0);
    if swing_busy {
        h.i32s(&w.swing_target);
        h.i32s(&w.swing_left);
        for table in [&w.swing.point, &w.swing.recover, &w.swing.mx, &w.swing.my, &w.swing.tx, &w.swing.ty] {
            h.i32s(table);
        }
    }
    h.i32s(&w.armour_scale);
    h.i32s(&w.speed_floor);
    h.i32s(&w.speed_cap);
    h.i32s(&w.miss_chance);
    h.i32s(&w.magic_keep);
    h.i32s(&w.damage_keep);
    h.i32s(&w.response_keep);
    h.bytes(x.researched);
    h.i32s(&w.attributed.home_x);
    h.i32s(&w.attributed.home_y);
    h.bytes(&w.attributed.waiting);
    h.u32s(&w.attributed.respawn_at);
    h.i32s(&w.attributed.gold);
    h.i32s(&w.attributed.mana_max);
    h.bytes(&attr_bytes(&w.attributed.rules, &w.attributed.defs));
    let st = &w.stats;
    h.u64s(&[
        st.deaths as u64,
        st.vision_refreshes as u64,
        st.casts as u64,
        st.casts_refused as u64,
        st.missiles_lost as u64,
        st.ability_damage as u32 as u64,
        st.buffs_dropped as u64,
        st.summoned as u64,
    ]);
    for c in st.refused_by {
        h.u64s(&[c as u64]);
    }
    h.bytes(&[x.refusal_code]);
    h.0
}
