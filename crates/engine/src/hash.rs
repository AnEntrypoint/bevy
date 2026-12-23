use super::digest::attr_bytes;
use super::flow::{pool_bytes, Field, Pool};
use super::slot_reuse::SlotReuse;
use super::world::{EngineWorld, DEFAULT_PERCENT};

#[derive(Clone, Copy, PartialEq)]
enum Reading {
    Recorded,
    Traced,
    Live,
}

struct Fnv {
    h: u64,
    label: String,
    trace: Option<Trace>,
    live: bool,
}

impl Fnv {
    fn new(reading: Reading) -> Fnv {
        Fnv { h: 0xcbf2_9ce4_8422_2325, label: String::new(), trace: (reading == Reading::Traced).then(Vec::new), live: reading == Reading::Live }
    }

    fn at(&mut self, label: &str) {
        if self.trace.is_some() {
            self.label.clear();
            self.label.push_str(label);
        }
    }

    fn bytes(&mut self, b: &[u8]) {
        if let Some(t) = self.trace.as_mut() {
            t.push((self.label.clone(), b.to_vec()));
        }
        if self.live {
            let (whole, rest) = b.as_chunks::<8>();
            self.words(whole.iter().map(|chunk| u64::from_le_bytes(*chunk)));
            if !rest.is_empty() {
                self.words(std::iter::once(rest.iter().rev().fold(0, |word, &byte| word << 8 | u64::from(byte))));
            }
            return;
        }
        self.h = mix(self.h, b);
    }

    fn words(&mut self, words: impl Iterator<Item = u64>) {
        self.h = words.fold(self.h, |h, word| (h.rotate_left(23) ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }

    fn i32s(&mut self, v: &[i32]) {
        if self.live {
            let (pairs, rest) = v.as_chunks::<2>();
            self.words(pairs.iter().map(|&[low, high]| u64::from(high as u32) << 32 | u64::from(low as u32)));
            self.words(rest.iter().map(|&x| u64::from(x as u32)));
        } else if self.trace.is_some() {
            for x in v {
                self.bytes(&x.to_le_bytes());
            }
        } else {
            self.h = v.iter().fold(self.h, |h, x| mix(h, &x.to_le_bytes()));
        }
    }

    fn u32s(&mut self, v: &[u32]) {
        if self.live {
            let (pairs, rest) = v.as_chunks::<2>();
            self.words(pairs.iter().map(|&[low, high]| u64::from(high) << 32 | u64::from(low)));
            self.words(rest.iter().map(|&x| u64::from(x)));
        } else if self.trace.is_some() {
            for x in v {
                self.bytes(&x.to_le_bytes());
            }
        } else {
            self.h = v.iter().fold(self.h, |h, x| mix(h, &x.to_le_bytes()));
        }
    }

    fn u64s(&mut self, v: &[u64]) {
        if self.live {
            self.words(v.iter().copied());
        } else if self.trace.is_some() {
            for x in v {
                self.bytes(&x.to_le_bytes());
            }
        } else {
            self.h = v.iter().fold(self.h, |h, x| mix(h, &x.to_le_bytes()));
        }
    }

    fn u16s(&mut self, v: &[u16]) {
        if self.live {
            self.words(v.iter().map(|&x| u64::from(x)));
        } else if self.trace.is_some() {
            for x in v {
                self.bytes(&x.to_le_bytes());
            }
        } else {
            self.h = v.iter().fold(self.h, |h, x| mix(h, &x.to_le_bytes()));
        }
    }
}

#[inline(always)]
fn mix(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn hash_list(h: &mut Fnv, v: &[u32]) {
    h.u64s(&[v.len() as u64]);
    h.u32s(v);
}

fn hash_field(h: &mut Fnv, f: &Field) {
    h.i32s(&[f.goal_x, f.goal_y, f.want_x, f.want_y, f.b]);
    h.bytes(&[u8::from(f.building), u8::from(f.ready)]);
    if h.live {
        h.u64s(&[f.cur.len() as u64, f.n1.len() as u64, f.n2.len() as u64]);
        return;
    }
    h.i32s(&f.dist);
    h.bytes(&f.dir);
    h.bytes(&f.dir_next);
    h.bytes(&f.settled);
    hash_list(h, &f.cur);
    hash_list(h, &f.n1);
    hash_list(h, &f.n2);
}

fn hash_pool(h: &mut Fnv, p: &Pool) {
    if h.trace.is_some() {
        h.bytes(&pool_bytes(p));
        return;
    }
    h.u64s(&[p.owner.len() as u64, p.round as u64]);
    h.u32s(&[p.tick_no]);
    h.u64s(&[p.budget as u64]);
    h.i32s(&p.owner);
    h.i32s(&p.want_x);
    h.i32s(&p.want_y);
    for &d in &p.dirty {
        h.bytes(&[u8::from(d)]);
    }
    h.u32s(&p.age);
    h.u32s(&p.seen);
    for field in &p.fields {
        h.bytes(&[u8::from(field.is_some())]);
        if let Some(field) = field {
            hash_field(h, field);
        }
    }
}

fn hash_slots(h: &mut Fnv, slots: &SlotReuse) {
    h.u32s(&slots.dead_since);
    h.bytes(&slots.vacant);
    hash_list(h, &slots.free.iter().copied().collect::<Vec<u32>>());
    hash_list(h, &slots.taken_over);
    h.u32s(&[slots.reused]);
}

pub type Trace = Vec<(String, Vec<u8>)>;

fn walk_state(w: &EngineWorld, reading: Reading) -> (u64, Trace) {
    let mut h = Fnv::new(reading);
    h.at("cat_digest_cap_as_u64");
    h.u64s(&[w.cat_digest, w.cap as u64]);
    h.at("abil_on_as_u8_fog_as_u8");
    h.bytes(&[u8::from(w.abil_on), u8::from(w.fog)]);
    h.at("pool");
    hash_pool(&mut h, &w.paths);
    h.at("n_as_u64_head_as_u64_ticks_as_u64");
    h.u64s(&[w.n as u64, w.head as u64, w.ticks as u64]);
    h.at("night_as_u8");
    h.bytes(&[u8::from(w.night)]);
    h.at("day_cycle");
    h.u32s(&w.day_cycle);
    h.at("rng");
    h.u64s(&[w.rng]);
    let log = &w.logs;
    h.at("log_len_as_u64_log_dropped");
    h.u64s(&[log.order_len as u64, log.order_dropped]);
    h.at("log_tick_log_len");
    h.u32s(&log.order_tick[..log.order_len]);
    h.at("log_unit_log_len");
    h.i32s(&log.order_unit[..log.order_len]);
    h.at("log_kind_log_len");
    h.bytes(&log.order_kind[..log.order_len]);
    h.at("log_x_log_len");
    h.i32s(&log.order_x[..log.order_len]);
    h.at("log_y_log_len");
    h.i32s(&log.order_y[..log.order_len]);
    let s = &w.spell;
    for (name, table) in [
        ("upg", &s.upg), ("smod", &s.smod), ("applied", &s.applied), ("tmod_code", &s.tmod_code), ("tmod_amt", &s.tmod_amt), ("tmod_left", &s.tmod_left), ("tmod_key", &s.tmod_key), ("dot_src", &s.dot_src), ("dot_key", &s.dot_key), ("dot_amt", &s.dot_amt), ("dot_period", &s.dot_period), ("dot_left", &s.dot_left), ("dot_next", &s.dot_next), ("dot_type", &s.dot_type), ("zone_left", &s.zone_left), ("zone_caster", &s.zone_caster), ("zone_ai", &s.zone_ai), ("zone_x", &s.zone_x), ("zone_y", &s.zone_y), ("zone_period", &s.zone_period), ("zone_next", &s.zone_next), ("zone_delay", &s.zone_delay), ("zone_rank", &s.zone_rank), ("zone_follow", &s.zone_follow), ("charge_n", &s.charge_n), ("charge_t", &s.charge_t), ("chain_left", &s.chain_left), ("chain_caster", &s.chain_caster), ("chain_cur", &s.chain_cur), ("chain_prev", &s.chain_prev), ("chain_dmg", &s.chain_dmg), ("chain_radius", &s.chain_radius), ("chain_type", &s.chain_type), ("chain_wait", &s.chain_wait), ("chain_delay", &s.chain_delay), ("ill_out", &s.ill_out), ("ill_in", &s.ill_in), ("taunter", &s.taunter), ("hex_speed", &s.hex_speed), ("hits_taken", &s.hits_taken), ("hits_made", &s.hits_made), ("status_flags", &s.status_flags), ("stat_bounds", &s.stat_bounds), ("disp_left", &s.disp_left), ("disp_vx", &s.disp_vx), ("disp_vy", &s.disp_vy), ("blind_pct", &s.blind_pct),
    ] {
        h.at(name);
        h.i32s(table);
    }
    h.at("last_hit");
    h.u32s(&w.last_hit);
    h.at("bash_ready");
    h.u32s(&w.bash_ready);
    h.at("inv_kind");
    h.u32s(&w.inv_kind);
    h.at("inv_count");
    h.u32s(&w.inv_count);
    h.at("stash_kind");
    h.u32s(&w.stash_kind);
    h.at("stash_count");
    h.u32s(&w.stash_count);
    h.at("item_cd");
    h.i32s(&w.item_cd);
    h.at("inv_owner");
    h.bytes(&w.inv_owner);
    h.at("xp_total");
    h.u32s(&w.xp_total);
    h.at("xp_curve");
    h.u32s(&w.xp_curve);
    h.at("unit_kills");
    h.u32s(&w.unit_kills);
    h.at("unit_deaths");
    h.u32s(&w.unit_deaths);
    h.at("unit_credits");
    h.u32s(&w.unit_credits);
    h.at("hitter_id");
    h.i32s(&w.hitters.id);
    h.at("hitter_tick");
    h.u32s(&w.hitters.tick);
    h.at("dests_id");
    h.bytes(&w.dest_id);
    h.at("dests_step");
    h.bytes(&w.dest_step);
    h.at("aggro_target");
    h.i32s(&w.aggro.target);
    h.at("aggro_until");
    h.u32s(&w.aggro.until);
    h.at("aggro_invuln_until");
    h.u32s(&w.aggro.invuln_until);
    h.at("aggro_reduce_pct");
    h.bytes(&w.aggro.reduce_pct);
    h.at("aggro_heal");
    h.i32s(&w.aggro.heal);
    h.at("chase_target");
    h.i32s(&w.chase.target);
    h.at("chase_ret_kind");
    h.bytes(&w.chase.ret_kind);
    h.at("chase_ret_x");
    h.i32s(&w.chase.ret_x);
    h.at("chase_ret_y");
    h.i32s(&w.chase.ret_y);
    h.at("expiry_expires");
    h.u32s(&w.expiry.expires);
    h.at("order_memory_set");
    h.bytes(&w.order_memory.set);
    h.at("order_memory_x");
    h.i32s(&w.order_memory.x);
    h.at("order_memory_y");
    h.i32s(&w.order_memory.y);
    h.at("order_queue_len");
    h.bytes(&w.order_queue.len);
    h.at("order_queue_kind");
    h.bytes(&w.order_queue.kind);
    h.at("order_queue_x");
    h.i32s(&w.order_queue.x);
    h.at("order_queue_y");
    h.i32s(&w.order_queue.y);
    h.at("order_queue_target");
    h.i32s(&w.order_queue.target);
    h.at("groups_member");
    h.bytes(&w.groups.member);
    h.at("groups_anchor_x");
    h.i32s(&w.groups.anchor_x);
    h.at("groups_anchor_y");
    h.i32s(&w.groups.anchor_y);
    h.at("groups_waiting");
    h.bytes(&w.groups.waiting);
    h.at("groups_revive_at");
    h.u32s(&w.groups.revive_at);
    h.at("groups_heading");
    h.i32s(&w.groups.heading);
    h.at("grid_flags");
    h.bytes(&w.grid.flags);
    h.at("grid_tiles");
    h.bytes(&w.grid.tiles);
    h.at("props_len_as_u64");
    h.u64s(&[w.props.len() as u64]);
    for d in &w.props {
        h.at("d_id");
        h.u32s(&[d.id]);
        h.at("d_kind_to_le_bytes");
        h.bytes(&d.kind.to_le_bytes());
        h.at("d_x_d_y_d_rotation");
        h.i32s(&[d.x, d.y, d.rotation]);
    }
    if w.item_lock_until.iter().any(|&t| t != 0) {
        h.at("item_lock_until");
        h.u32s(&w.item_lock_until);
        h.at("item_lock_kind");
        h.u32s(&w.item_lock_kind);
    }
    if w.block_until.iter().any(|&t| t != 0) {
        h.at("block_until");
        h.u32s(&w.block_until);
    }
    let live: Vec<(&(usize, String), &i64)> = w.counters.iter().filter(|(_, v)| **v != 0).collect();
    if !live.is_empty() {
        h.at("live_len_as_u64");
        h.u64s(&[live.len() as u64]);
        for ((unit, name), value) in live {
            h.at("unit_as_u64_value_as_u64");
            h.u64s(&[*unit as u64, *value as u64]);
            h.at("name_as_bytes");
            h.bytes(name.as_bytes());
        }
    }
    if w.ground.next != 0 {
        h.at("ground_len_as_u64_ground_next_as_u64");
        h.u64s(&[w.ground.items.len() as u64, u64::from(w.ground.next)]);
        for g in &w.ground.items {
            h.at("g_id_g_kind_g_count_u32_from_g_owner");
            h.u32s(&[g.id, g.kind, g.count, u32::from(g.owner)]);
            h.at("g_x_g_y");
            h.i32s(&[g.x, g.y]);
        }
    }
    if w.xp_rate.iter().any(|&r| r != DEFAULT_PERCENT) {
        h.at("xp_rate");
        h.u16s(&w.xp_rate);
    }
    if w.unit_scale.iter().any(|&s| s != DEFAULT_PERCENT) {
        h.at("unit_scale");
        h.u16s(&w.unit_scale);
    }
    if w.hold_fire.iter().any(|&f| f != 0) {
        h.at("hold_fire");
        h.bytes(&w.hold_fire);
    }
    if w.strike_on_move.iter().any(|&f| f != 0) {
        h.at("strike_on_move");
        h.bytes(&w.strike_on_move);
    }
    if w.turn_step.iter().any(|&t| t != 0) {
        h.at("turn_step");
        h.i32s(&w.turn_step);
        h.at("heading");
        h.i32s(&w.heading);
    }
    if w.move_tree_half >= 0 {
        h.at("move_tree_half");
        h.i32s(&[w.move_tree_half]);
        h.at("move_tree_regrow");
        h.u32s(&[w.move_tree_regrow]);
    }
    if !w.obstacles.is_empty() {
        h.at("obstacles_len_as_u64");
        h.u64s(&[w.obstacles.len() as u64]);
        h.at("tree_guard");
        h.i32s(&[w.tree_guard]);
        for o in &w.obstacles {
            h.at("o_x0_o_y0_o_w_o_h_o_prop");
            h.i32s(&[o.x0, o.y0, o.w, o.h, o.prop]);
            h.at("o_until");
            h.u32s(&[o.until]);
            h.at("o_alive_as_u8_o_temp_as_u8");
            h.bytes(&[u8::from(o.alive), u8::from(o.temp)]);
        }
    }
    h.at("grid_heights");
    h.bytes(&w.grid.heights);
    h.at("grid_height_step");
    h.i32s(&[w.grid.height_step]);
    h.at("pos_x");
    h.i32s(&w.pos_x);
    h.at("pos_y");
    h.i32s(&w.pos_y);
    h.at("vel_x");
    h.i32s(&w.vel_x);
    h.at("vel_y");
    h.i32s(&w.vel_y);
    h.at("tgt_x");
    h.i32s(&w.tgt_x);
    h.at("tgt_y");
    h.i32s(&w.tgt_y);
    h.at("hp");
    h.i32s(&w.hp);
    h.at("hp_max");
    h.i32s(&w.hp_max);
    h.at("radius");
    h.i32s(&w.radius);
    h.at("speed");
    h.i32s(&w.speed);
    h.at("damage");
    h.i32s(&w.damage);
    h.at("armor");
    h.i32s(&w.armor);
    h.at("range_q");
    h.i32s(&w.range_q);
    h.at("range_sq");
    h.i32s(&w.range_sq);
    h.at("period");
    h.i32s(&w.period);
    h.at("cooldown");
    h.i32s(&w.cooldown);
    h.at("shield");
    h.i32s(&w.shield);
    h.at("shield_max");
    h.i32s(&w.shield_max);
    h.at("shield_timed");
    h.i32s(&w.shield_timed);
    h.at("shield_until");
    h.u32s(&w.shield_until);
    h.at("shield_lock");
    h.u32s(&w.shield_lock);
    h.at("heavy_hit");
    h.u32s(&w.heavy_hit);
    h.at("sight_cells");
    h.i32s(&w.sight_cells);
    h.at("player");
    h.bytes(&w.player);
    h.at("alive");
    h.bytes(&w.alive);
    h.at("type_of");
    h.i32s(&w.type_of);
    h.at("filter");
    h.u32s(&w.filter);
    h.at("response");
    h.bytes(&w.response);
    h.at("flying");
    h.bytes(&w.flying);
    h.at("targets");
    h.bytes(&w.targets);
    h.at("kind");
    h.bytes(&w.kind);
    h.at("blocked");
    h.bytes(&w.blocked);
    h.at("routed");
    h.bytes(&w.routed);
    h.at("order_kind");
    h.bytes(&w.order_kind);
    h.at("patrol_x");
    h.i32s(&w.patrol_x);
    h.at("patrol_y");
    h.i32s(&w.patrol_y);
    h.at("follow_target");
    h.i32s(&w.follow_target);
    h.at("amount");
    h.i32s(&w.amount);
    h.at("resource_a");
    h.i32s(&w.resource_a);
    h.at("resource_b");
    h.i32s(&w.resource_b);
    h.at("abil_idx");
    h.i32s(&w.abil_idx);
    h.at("abil_cd");
    h.i32s(&w.abil_cd);
    h.at("abil_rank");
    h.bytes(&w.abil_rank);
    h.at("energy");
    h.i32s(&w.energy);
    h.at("changed_at");
    h.u32s(&w.changed_at);
    h.at("trig_hit");
    h.bytes(&w.trig_hit);
    h.at("trig_spawn");
    h.bytes(&w.trig_spawn);
    h.at("trig_idle");
    h.bytes(&w.trig_idle);
    h.at("trig_death");
    h.bytes(&w.trig_death);
    h.at("trig_ready");
    h.bytes(&w.trig_ready);
    h.at("std_slice_from_ref_winner");
    h.i32s(&[w.winner]);
    h.at("buff_kind");
    h.i32s(&w.buff_kind);
    h.at("buff_left");
    h.i32s(&w.buff_left);
    h.at("aura_player");
    h.bytes(&w.aura_player);
    h.at("aura_left");
    h.i32s(&w.aura_left);
    h.at("aura_timer");
    h.i32s(&w.aura_timer);
    h.at("aura_period");
    h.i32s(&w.aura_period);
    h.at("aura_amt");
    h.i32s(&w.aura_amt);
    h.at("aura_rad");
    h.i32s(&w.aura_rad);
    h.at("aura_x");
    h.i32s(&w.aura_x);
    h.at("aura_y");
    h.i32s(&w.aura_y);
    h.at("aura_target");
    h.i32s(&w.aura_target);
    h.at("aura_caster");
    h.i32s(&w.aura_caster);
    let m = &w.missiles;
    h.at("m_alive");
    h.bytes(&m.alive);
    h.at("m_timer");
    h.i32s(&m.timer);
    h.at("m_caster");
    h.i32s(&m.caster);
    h.at("m_ability");
    h.i32s(&m.ability);
    h.at("m_target");
    h.i32s(&m.target);
    h.at("m_x");
    h.i32s(&m.x);
    h.at("m_y");
    h.i32s(&m.y);
    h.at("vis");
    h.bytes(&w.vis);
    h.at("channel_left");
    h.i32s(&w.channel_left);
    h.at("channel_ai");
    h.i32s(&w.channel_ai);
    h.at("channel_x");
    h.i32s(&w.channel_x);
    h.at("channel_y");
    h.i32s(&w.channel_y);
    h.at("channel_target");
    h.i32s(&w.channel_target);
    h.at("status_left");
    h.i32s(&w.status_left);
    h.at("slow_mul");
    h.i32s(&w.slow_mul);
    h.at("seen");
    h.bytes(&w.seen);
    h.at("seen_x");
    h.i32s(&w.seen_x);
    h.at("seen_y");
    h.i32s(&w.seen_y);
    h.at("has_seer_map_b_b_as_u8");
    h.bytes(&w.has_seer.map(u8::from));
    h.at("team");
    h.bytes(&w.team);
    for a in w.alliance {
        h.at("a_to_le_bytes");
        h.bytes(&a.to_le_bytes());
    }
    for v in w.vision {
        h.at("v_to_le_bytes");
        h.bytes(&v.to_le_bytes());
    }
    h.at("controller");
    h.bytes(&w.controller);
    h.at("attributed_is_attributed");
    h.bytes(&w.attributed.is_attributed);
    if w.class_override.iter().any(|&c| c >= 0) {
        let bytes: Vec<u8> = w.class_override.iter().map(|&c| c as u8).collect();
        h.at("bytes");
        h.bytes(&bytes);
    }
    if w.hold_override.iter().any(|&c| c >= 0) {
        let bytes: Vec<u8> = w.hold_override.iter().map(|&c| c as u8).collect();
        h.at("bytes");
        h.bytes(&bytes);
    }
    if w.strike_target.iter().any(|&c| c >= 0) {
        h.at("strike_target");
        h.i32s(&w.strike_target);
    }
    if w.attack_order.iter().any(|&c| c >= 0) {
        h.at("attack_order");
        h.i32s(&w.attack_order);
    }
    let swing_busy = w.swing_left.iter().any(|&t| t > 0) || w.swing.point.iter().chain(w.swing.recover.iter()).any(|&t| t > 0);
    if swing_busy {
        h.at("swing_target");
        h.i32s(&w.swing_target);
        h.at("swing_left");
        h.i32s(&w.swing_left);
        for table in [&w.swing.point, &w.swing.recover, &w.swing.mx, &w.swing.my, &w.swing.tx, &w.swing.ty] {
            h.at("table");
            h.i32s(table);
        }
    }
    h.at("armour_scale");
    h.i32s(&w.armour_scale);
    h.at("speed_floor");
    h.i32s(&w.speed_floor);
    h.at("speed_cap");
    h.i32s(&w.speed_cap);
    h.at("miss_chance");
    h.i32s(&w.miss_chance);
    h.at("magic_keep");
    h.i32s(&w.magic_keep);
    h.at("damage_keep");
    h.i32s(&w.damage_keep);
    h.at("response_keep");
    h.i32s(&w.response_keep);
    h.at("researched");
    h.bytes(&w.researched);
    h.at("attributed_home_x");
    h.i32s(&w.attributed.home_x);
    h.at("attributed_home_y");
    h.i32s(&w.attributed.home_y);
    h.at("attributed_waiting");
    h.bytes(&w.attributed.waiting);
    h.at("attributed_respawn_at");
    h.u32s(&w.attributed.respawn_at);
    h.at("attributed_gold");
    h.i32s(&w.attributed.gold);
    h.at("attributed_mana_max");
    h.i32s(&w.attributed.mana_max);
    h.at("crate_digest_attr_bytes_attributed_rules");
    h.bytes(&attr_bytes(&w.attributed.rules, &w.attributed.defs));
    let st = &w.stats;
    h.at("anon");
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
        h.at("c_as_u64");
        h.u64s(&[c as u64]);
    }
    h.at("stats_last_refusal_as_u8");
    h.bytes(&[w.stats.last_refusal.code()]);
    if h.live {
        hash_slots(&mut h, &w.slots);
    }
    (h.h, h.trace.take().unwrap_or_default())
}

pub fn state_hash(w: &EngineWorld) -> u64 {
    walk_state(w, Reading::Recorded).0
}

pub fn live_hash(w: &EngineWorld) -> u64 {
    walk_state(w, Reading::Live).0
}

pub fn state_hash_trace(w: &EngineWorld) -> Trace {
    walk_state(w, Reading::Traced).1
}

#[cfg(test)]
mod trace_tests {
    use super::state_hash_trace;
    use crate::adapter::{apply_replay_command, load_native};
    use crate::replay::Recording;
    use crate::seam::Engine;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    #[ignore]
    fn write_the_bevy_start_trace() {
        let scenario = std::env::var("SCENARIO").unwrap_or_else(|_| "duel-routes".to_owned());
        let root = format!("{}/../../testdata/{scenario}", env!("CARGO_MANIFEST_DIR"));
        let image = std::fs::read(format!("{root}/{scenario}.osdt")).expect("the image");
        let rules = std::fs::read_to_string(format!("{root}/attr_rules.txt")).expect("the rules");
        let steps: u32 = std::env::var("TRACE_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        let max_units: usize = std::env::var("MAX_UNITS").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
        let mut w = load_native(&image, &rules, max_units).expect("load the duel");
        if steps > 0 {
            let text = std::fs::read_to_string(format!("{root}/{scenario}.replay")).expect("the replay");
            let rec = Recording::parse(&text).expect("parse the replay");
            let mut commands = rec.commands.iter().peekable();
            for _ in 0..steps {
                let now = w.tick_number();
                while let Some(cmd) = commands.peek() {
                    if cmd.tick != now {
                        break;
                    }
                    apply_replay_command(&mut w, &cmd.tokens).expect("apply the command");
                    commands.next();
                }
                Engine::tick(&mut w, &[]).expect("tick");
            }
        }
        let mut out = String::new();
        for (label, bytes) in state_hash_trace(&w) {
            out.push_str(&format!("{label}\t{}\n", hex(&bytes)));
        }
        let path = std::env::var("TRACE_OUT").expect("set TRACE_OUT to the output file");
        std::fs::write(path, out).expect("write the trace");
    }
}

#[cfg(test)]
mod live_hash_tests {
    use super::{live_hash, state_hash};
    use crate::adapter::load_native;
    use crate::seam::Engine;
    use crate::world::EngineWorld;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    fn world() -> EngineWorld {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..4 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        w
    }

    #[test]
    fn the_live_hash_sees_every_change_the_recorded_hash_sees_outside_the_path_arrays() {
        let changes: [(&str, fn(&mut EngineWorld)); 10] = [
            ("a position", |w| w.pos_x[7] ^= 1),
            ("the last unit slot", |w| *w.pos_y.last_mut().expect("units") ^= 1),
            ("health", |w| w.hp[3] ^= 1 << 30),
            ("a grid cell", |w| *w.grid.flags.last_mut().expect("cells") ^= 1),
            ("one byte of the owners", |w| w.player[9] ^= 1),
            ("an item", |w| w.inv_kind[1] ^= 1),
            ("gold", |w| w.attributed.gold[0] ^= 1),
            ("the random state", |w| w.rng ^= 1),
            ("a wanted path", |w| w.paths.want_x[0] ^= 1),
            ("a prop", |w| w.props[0].rotation ^= 1),
        ];
        let (live, recorded) = (live_hash(&world()), state_hash(&world()));
        assert_eq!((live, recorded), (live_hash(&world()), state_hash(&world())));
        assert_ne!(live, recorded);
        let mut w = world();
        for (what, change) in changes {
            change(&mut w);
            assert_ne!(live_hash(&w), live, "{what}");
            assert_ne!(state_hash(&w), recorded, "{what}");
            change(&mut w);
            assert_eq!(live_hash(&w), live, "{what} put back");
        }
    }
}

#[cfg(test)]
mod pool_hash_tests {
    use super::*;

    fn little_endian_words(bytes: &[u8]) -> u64 {
        let mut h = Fnv::new(Reading::Live);
        h.words(bytes.chunks(8).map(|chunk| chunk.iter().rev().fold(0, |word, &byte| word << 8 | u64::from(byte))));
        h.h
    }

    #[test]
    fn the_live_hash_reads_every_slice_as_little_endian_words() {
        for length in 0..20usize {
            let bytes: Vec<u8> = (0..length).map(|at| (at * 37 + 129) as u8).collect();
            let mut h = Fnv::new(Reading::Live);
            h.bytes(&bytes);
            assert_eq!(h.h, little_endian_words(&bytes), "{length} bytes");
            let numbers: Vec<i32> = (0..length).map(|at| (at as i32 * 77_777_777).wrapping_mul(if at % 2 == 0 { -1 } else { 1 })).collect();
            let unsigned: Vec<u32> = numbers.iter().map(|&x| x as u32).collect();
            let written: Vec<u8> = numbers.iter().flat_map(|x| x.to_le_bytes()).collect();
            let (mut signed, mut plain) = (Fnv::new(Reading::Live), Fnv::new(Reading::Live));
            signed.i32s(&numbers);
            plain.u32s(&unsigned);
            assert_eq!((signed.h, plain.h), (little_endian_words(&written), little_endian_words(&written)), "{length} numbers");
        }
    }

    #[test]
    fn the_streamed_pool_hash_equals_the_hash_of_the_serialized_pool() {
        let mut pool = Pool::new(8, 8, 4);
        pool.fields[1] = Some(Field::new(8, 8));
        let mut streamed = Fnv::new(Reading::Recorded);
        hash_pool(&mut streamed, &pool);
        let mut serialized = Fnv::new(Reading::Recorded);
        serialized.bytes(&pool_bytes(&pool));
        assert_eq!(streamed.h, serialized.h);
    }
}
