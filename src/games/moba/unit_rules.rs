use jayzee_engine::fixed::ONE;
use jayzee_engine::status::stat;
use jayzee_engine::world::EngineWorld;

use super::externals::blind_miss;
use super::game::{Death, Game};
use super::rules::Record;
use super::turn_rates::turn_rate;
use super::{modes, runes, speed_lock, waves};

const MAGIC_RESIST: usize = 11;
const DAMAGE_REDUCTION: usize = 30;
const REDUCED_RESPONSE: i32 = 1;
const IMMUNE_RESPONSE: i32 = 2;
const MAX: i64 = 2_147_483_647;
const MAX_POINTS: i64 = 120;
const EASY_TOWER_TAKES_PCT: i64 = 150;
const BLINDED_MISS: &str = "miss_q16";

struct Bounds {
    armour_per_point: i64,
    speed_min: i64,
    speed_max: i64,
    speed_point: i64,
    melee_range: i64,
    reduced_pct: i64,
    easy: bool,
}

struct Terms {
    armour: i64,
    magic: i64,
    damage: i64,
    response: i64,
    floor: i64,
    cap: i64,
    miss: i64,
}

fn tdiv(a: i64, b: i64) -> i64 {
    a / b
}

fn armour_scale(armour: i64, k: i64) -> i64 {
    let one = i64::from(ONE);
    let decay = one - k;
    if armour >= 0 {
        let ka = (k * armour).div_euclid(one);
        return one - tdiv(ka * one, one + ka);
    }
    let depth = -armour;
    let whole = depth.div_euclid(one);
    let part = depth.rem_euclid(one);
    let mut power = one;
    for _ in 0..whole.min(MAX_POINTS) {
        power = (power * decay).div_euclid(one);
    }
    power = (power * (one - (k * part).div_euclid(one))).div_euclid(one);
    2 * one - power
}

fn eff_armour(w: &EngineWorld, u: usize) -> i64 {
    let one = i64::from(ONE);
    let hundredths = i64::from(stat(w, u, jayzee_engine::spell::S_ARMOR_X100)) * one / 100;
    i64::from(w.armor[u]).wrapping_add(i64::from(jayzee_engine::fixed::from_int(stat(w, u, jayzee_engine::spell::S_ARMOR)))).wrapping_add(hundredths)
}

fn magic_base(w: &EngineWorld, u: usize) -> i64 {
    i64::from(w.attributed.kind_def(w.type_of[u]).map_or(0, |def| def.magic_resist))
}

fn magic_keep(w: &EngineWorld, u: usize) -> i64 {
    tdiv((100 - magic_base(w, u)) * (100 - i64::from(stat(w, u, MAGIC_RESIST))), 100)
}

fn is_tower(kind: &str) -> bool {
    matches!(kind, "tower" | "tower_t2" | "tower_t3" | "tower_t4")
}

fn damage_keep(g: &Game, u: usize, easy: bool) -> i64 {
    let reduction = i64::from(stat(g.w, u, DAMAGE_REDUCTION)).clamp(-100, 100);
    let keep = 100 - reduction;
    if easy && is_tower(&g.unit_kind(u)) { keep * EASY_TOWER_TAKES_PCT / 100 } else { keep }
}

fn response_keep(w: &EngineWorld, u: usize, reduced_pct: i64) -> i64 {
    match i32::from(w.response[u]) {
        IMMUNE_RESPONSE => 0,
        REDUCED_RESPONSE => reduced_pct,
        _ => 100,
    }
}

fn data_miss(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.unit_ext.get(k)).map_or(0, |e| i64::from(e.miss_chance))
}

fn type_speed_milli(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map_or(0, |def| i64::from(def.speed))
}

fn speed_bounds(g: &Game, u: usize, b: &Bounds) -> (i64, i64) {
    let own = i64::from(g.w.speed[u]);
    if own <= 0 {
        return (0, MAX);
    }
    if let Some(held) = runes::haste_speed(g, u).or_else(|| speed_lock::speed(g, u)) {
        return (held, held);
    }
    let type_base = tdiv(type_speed_milli(g.w, u) * i64::from(ONE), 1000);
    ((b.speed_min * b.speed_point).min(own), (b.speed_max * b.speed_point).max(type_base))
}

fn miss_of(g: &Game, u: usize, melee_range: i64) -> i64 {
    let own = if i64::from(g.w.range_q[u]) <= melee_range { 0 } else { data_miss(g.w, u) };
    own.max(blind_miss(g.w, u)).max(g.counter(u, BLINDED_MISS))
}

fn terms_of(g: &Game, u: usize, b: &Bounds) -> Terms {
    let (floor, cap) = speed_bounds(g, u, b);
    Terms {
        armour: armour_scale(eff_armour(g.w, u), b.armour_per_point),
        magic: magic_keep(g.w, u),
        damage: damage_keep(g, u, b.easy),
        response: response_keep(g.w, u, b.reduced_pct),
        floor,
        cap,
        miss: miss_of(g, u, b.melee_range),
    }
}

fn apply_turn_rate(g: &mut Game, unit: usize, rec: &mut Record) {
    let rate = turn_rate(g.r.pack, waves::ruled_kind(g.r.live, &g.unit_kind(unit)));
    if rate > 0 {
        g.set_turn_rate(unit, rate);
    }
    rec.turn = true;
}

pub fn on_spawned(g: &mut Game, unit: usize) {
    let mut rec = Record::default();
    apply_turn_rate(g, unit, &mut rec);
    g.r.applied.insert(unit, rec);
}

pub fn on_died(g: &mut Game, d: &Death) {
    g.r.applied.remove(&d.victim);
}

fn apply_changes(g: &mut Game, unit: usize, rec: &mut Record, now: &Terms) {
    if rec.armour != Some(now.armour) {
        rec.armour = Some(now.armour);
        g.set_armour_scale(unit, now.armour);
    }
    if rec.magic != Some(now.magic) {
        rec.magic = Some(now.magic);
        g.set_magic_keep(unit, now.magic);
    }
    if rec.damage != Some(now.damage) {
        rec.damage = Some(now.damage);
        g.set_damage_keep(unit, now.damage);
    }
    if rec.response != Some(now.response) {
        rec.response = Some(now.response);
        g.set_response_keep(unit, now.response);
    }
    if rec.floor != Some(now.floor) || rec.cap != Some(now.cap) {
        rec.floor = Some(now.floor);
        rec.cap = Some(now.cap);
        g.set_speed_bounds(unit, now.floor, now.cap);
    }
    if rec.miss != Some(now.miss) {
        rec.miss = Some(now.miss);
        g.set_miss_chance(unit, now.miss);
    }
}

pub fn on_tick(g: &mut Game) {
    let bounds = Bounds {
        armour_per_point: g.rule("armour_per_point_q16"),
        speed_min: g.rule("move_speed_min"),
        speed_max: g.rule("move_speed_max"),
        speed_point: g.rule("speed_point_q16"),
        melee_range: g.rule("melee_range_q16"),
        reduced_pct: g.rule("reduced_response_pct"),
        easy: modes::has(g, "em"),
    };
    let mut applied = std::mem::take(&mut g.r.applied);
    for unit in 0..g.unit_count() {
        if !g.alive(unit) {
            continue;
        }
        let rec = applied.entry(unit).or_default();
        if !rec.turn {
            apply_turn_rate(g, unit, rec);
        }
        let now = terms_of(g, unit, &bounds);
        apply_changes(g, unit, rec, &now);
    }
    g.r.applied = applied;
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::super::{modes, speed_lock};
    use super::{on_tick, BLINDED_MISS};

    #[test]
    fn easy_mode_towers_take_half_again_the_damage_and_other_units_do_not() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let (tower, hero) = (fixture::of_kind(&w, "tower", 0)[0], fixture::hero(&w, 0));
        let mut g = Game { w: &mut w, r: &mut r };
        on_tick(&mut g);
        let (tower_keep, hero_keep) = (g.r.applied[&tower].damage, g.r.applied[&hero].damage);
        modes::set_codes(&mut g, &["em"]).expect("easy mode is supported");
        on_tick(&mut g);
        assert_eq!(g.r.applied[&tower].damage, tower_keep.map(|keep| keep * 3 / 2));
        assert_eq!(g.r.applied[&hero].damage, hero_keep);
    }

    #[test]
    fn a_speed_lock_pins_both_bounds_and_a_blinded_unit_misses() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        on_tick(&mut g);
        let free = (g.r.applied[&hero].floor, g.r.applied[&hero].cap);
        assert_ne!(free.0, free.1);
        let until = g.ticks() + 1;
        speed_lock::hold(&mut g, hero, 550, until);
        g.set_counter(hero, BLINDED_MISS, 30_000);
        on_tick(&mut g);
        let rec = &g.r.applied[&hero];
        assert_eq!((rec.floor, rec.cap, rec.miss), (Some(35_200), Some(35_200), Some(30_000)));
        g.w.ticks = until as u32;
        on_tick(&mut g);
        assert_eq!((g.r.applied[&hero].floor, g.r.applied[&hero].cap), free);
    }
}
