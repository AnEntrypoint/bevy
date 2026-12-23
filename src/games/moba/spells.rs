use std::collections::BTreeMap;

use jayzee_engine::replay_commands::Command;

use super::game::{milli, CastRequest, Game};
use super::{item_forms, spell_lib, trees};

const RING_DIRECTIONS: [(i64, i64); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
const RING_STEPS: i64 = 6;
const SWAP_CLEAR_UNITS: i64 = 300;

const ABILITY_SLOTS: usize = 8;
const STAT_ATTACK_SPEED: usize = 12;
const STAT_CDR: usize = 20;

const ENDS_CHANNEL: i64 = 1;
const PIERCES_IMMUNITY: i64 = 2;
const NO_RESIST: i64 = 4;
const RECORDS_SOURCE: i64 = 8;
const SETS_SPEED: i64 = 16;
const BLOCKS_PROCS: i64 = 32;
const BASE_PERCENT: i64 = 100;

const OBSERVER_KIND: usize = 18;
const OBSERVER_LIFE: i64 = 5760;
const SENTRY_KIND: usize = 19;
const SENTRY_LIFE: i64 = 6720;

const IMAGE_DISTANCE_MILLI: i64 = 1600;
const IMAGE_DIRECTIONS: [(i64, i64); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)];
const SPIRIT_LANCE_IMAGE_LIFE: [i64; 4] = [56, 80, 104, 128];
const JUXTAPOSE: &str = "phantom_lancer_juxtapose";
const JUXTAPOSE_TALENT_BIT: i64 = 128;
const JUXTAPOSE_TAKEN_PCT: i64 = 600;
const JUXTAPOSE_TALENT_REDUCTION_PCT: i64 = 70;

const TARGET_NONE: i64 = 0;
const TARGET_UNIT: i64 = 1;
const TARGET_UNIT_OR_POINT: i64 = 3;
const FLAG_PASSIVE: i64 = 1;
const FLAG_PIERCE: i64 = 16;
const FLAG_ALLY_ONLY: i64 = 256;
const FLAG_ENEMY_ONLY: i64 = 512;

const RAW_PER_REFERENCE_UNIT: i64 = 1024;
const MARKER_ABILITY: &str = "marker";
pub(super) const LIVING_ARMOR_STRUCTURES: [&str; 8] = [
    "tower", "tower_t2", "tower_t3", "tower_t4", "barracks_melee", "barracks_ranged", "barracks_melee_scourge", "barracks_ranged_scourge",
];

const KELENS_DAGGER: &str = "item_blink";
const KELENS_DAGGER_LOCK_TICKS: i64 = 48;
const ALCHEMIST_SCEPTER: &str = "item_ultimate_scepter_alchemist";

const COMPLETED_CHANNEL_TICKS_LEFT_MAX: i64 = 2;

pub struct ParkedCast {
    pub slot: usize,
    pub index: usize,
    pub target: Option<usize>,
    pub kind: i64,
    pub x: i64,
    pub y: i64,
}

pub struct Teleport {
    pub receiver: usize,
    pub channel_ticks_left: i64,
}

#[derive(Default)]
pub struct State {
    pub parked: BTreeMap<usize, ParkedCast>,
    pub last_slot: BTreeMap<usize, usize>,
    pub teleports: BTreeMap<usize, Teleport>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { parked, last_slot, teleports } = self;
        last_slot.remove(&unit);
        parked.retain(|&caster, cast| caster != unit && cast.target != Some(unit));
        teleports.retain(|&rider, teleport| rider != unit && teleport.receiver != unit);
    }
}

struct Images {
    count: usize,
    life: i64,
    dealt_pct: i64,
    taken_pct: i64,
}

struct Retarget {
    radius: i64,
    enemy: bool,
    heroes: bool,
    structures: bool,
    kinds: &'static [&'static str],
    excludes_marked: bool,
}

pub fn by_rank(table: &[i64], rank: i64) -> i64 {
    let top = table.len() as i64;
    usize::try_from(rank.clamp(1, top.max(1)) - 1).ok().and_then(|at| table.get(at)).copied().unwrap_or(0)
}

pub fn on_load(g: &mut Game) {
    g.set_status_flags("stun", ENDS_CHANNEL + BLOCKS_PROCS);
    g.set_status_flags("hex", ENDS_CHANNEL + SETS_SPEED);
    g.set_status_flags("taunt", RECORDS_SOURCE);
    g.set_status_flags("invisibility", PIERCES_IMMUNITY + NO_RESIST);
    g.set_status_flags("revealed", PIERCES_IMMUNITY + NO_RESIST);
    let cooldown_cap = g.rule("cdr_cap_pct");
    let (slowest, fastest) = (g.rule("attack_speed_min_pct"), g.rule("attack_speed_max_pct"));
    g.set_stat_bounds(STAT_CDR, 0, cooldown_cap);
    g.set_stat_bounds(STAT_ATTACK_SPEED, slowest - BASE_PERCENT, fastest - BASE_PERCENT);
}

fn held(g: &Game, unit: usize, status: &str) -> bool {
    g.status_left(unit, status) > 0
}

fn place_ward(g: &mut Game, caster: usize, kind: usize, life: i64, item: &str) {
    let (x, y) = g.cast_point(caster);
    let Some(ward) = g.timed_spawn(caster, kind, life, x, y) else { return };
    for slot in 0..ABILITY_SLOTS {
        let rank = g.skill_rank(caster, slot);
        g.set_skill_rank(ward, slot, rank);
    }
    if let Some(row) = g.unit_items(caster).into_iter().find(|row| row.name == item) {
        g.consume_item_charge(caster, row.slot);
    }
}

fn land_beside(g: &mut Game, caster: usize, receiver: usize) -> bool {
    let (x, y) = g.position(receiver);
    trees::clear_square(g, x, y, trees::TELEPORT_CLEAR_UNITS);
    for step in 1..=RING_STEPS {
        for (dx, dy) in RING_DIRECTIONS {
            if g.teleport(caster, x + dx * step, y + dy * step) {
                return true;
            }
        }
    }
    false
}

fn spawn_images(g: &mut Game, caster: usize, images: &Images) {
    let (x, y) = g.position(caster);
    let distance = milli(IMAGE_DISTANCE_MILLI);
    for (dx, dy) in IMAGE_DIRECTIONS.into_iter().cycle().take(images.count) {
        g.spawn_image(caster, x + dx * distance, y + dy * distance, images.life, images.dealt_pct, images.taken_pct);
    }
}

fn cast_rank(g: &Game, caster: usize) -> i64 {
    g.r.m.spells.last_slot.get(&caster).map_or(1, |&slot| g.skill_rank(caster, slot).max(1))
}

fn town_portal(g: &mut Game, caster: usize) {
    let Some(receiver) = g.cast_target(caster) else { return };
    let channel_ticks_left = g.channel_left(caster);
    g.r.m.spells.teleports.insert(caster, Teleport { receiver, channel_ticks_left });
}

fn sprout(g: &mut Game, caster: usize) {
    let (x, y) = match g.cast_target(caster) {
        Some(target) if g.alive(target) => g.position(target),
        _ => g.cast_point(caster),
    };
    let rank = cast_rank(g, caster);
    trees::sprout(g, x, y, rank);
}

fn repel(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster) else { return };
    if g.alive(target) {
        spell_lib::dispel_negative(g, target);
        g.clear_timed_mods(target, 0);
    }
}

fn nether_swap(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster) else { return };
    if !g.alive(target) {
        return;
    }
    let (cx, cy) = g.position(caster);
    let (tx, ty) = g.position(target);
    trees::clear_square(g, cx, cy, SWAP_CLEAR_UNITS);
    trees::clear_square(g, tx, ty, SWAP_CLEAR_UNITS);
    if g.teleport(caster, tx, ty) && !g.teleport(target, cx, cy) {
        g.teleport(caster, cx, cy);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        "item_tpscroll" | "item_travel_boots" | "item_travel_boots_2" => town_portal(g, caster),
        "furion_sprout" => sprout(g, caster),
        "item_branches" => {
            let (x, y) = g.cast_point(caster);
            trees::branch(g, x, y);
        }
        "earthshaker_fissure" => {
            trees::fissure(g, caster);
        }
        "tusk_ice_shards" => {
            let (x, y) = g.cast_point(caster);
            trees::ice_shards(g, caster, x, y);
        }
        "shredder_timber_chain" => {
            let (x, y) = g.cast_point(caster);
            let rank = cast_rank(g, caster);
            trees::chain(g, caster, x, y, rank);
        }
        "place_observer" => place_ward(g, caster, OBSERVER_KIND, OBSERVER_LIFE, "ward_observer"),
        "place_sentry" => place_ward(g, caster, SENTRY_KIND, SENTRY_LIFE, "ward_sentry"),
        "item_manta" => spawn_images(g, caster, &Images { count: 2, life: 320, dealt_pct: 33, taken_pct: 350 }),
        "item_manta_ranged" => spawn_images(g, caster, &Images { count: 2, life: 320, dealt_pct: 28, taken_pct: 400 }),
        "phantom_lancer_spirit_lance" => {
            let life = by_rank(&SPIRIT_LANCE_IMAGE_LIFE, cast_rank(g, caster));
            spawn_images(g, caster, &Images { count: 1, life, dealt_pct: 15, taken_pct: 400 });
        }
        "omniknight_repel" => repel(g, caster),
        "vengefulspirit_nether_swap" => nether_swap(g, caster),
        _ if trees::is_cutter(ability) => {
            trees::cut(g, caster, ability);
        }
        _ => {}
    }
}

pub fn on_proc(g: &mut Game, caster: usize, ability: &str) {
    if ability != JUXTAPOSE {
        return;
    }
    let talent = g.upgrade_bits(caster) & JUXTAPOSE_TALENT_BIT != 0;
    let taken_pct = JUXTAPOSE_TAKEN_PCT - if talent { JUXTAPOSE_TALENT_REDUCTION_PCT } else { 0 };
    spawn_images(g, caster, &Images { count: 1, life: 128, dealt_pct: 15, taken_pct });
}

fn aimed_unit(g: &Game, kind: i64, target: Option<usize>) -> bool {
    kind == TARGET_UNIT || (kind == TARGET_UNIT_OR_POINT && target.is_some_and(|unit| g.alive(unit)))
}

fn retarget_rule(ability: &str) -> Option<Retarget> {
    match ability {
        "zuus_lightning_bolt" => Some(Retarget { radius: 350, enemy: true, heroes: true, structures: false, kinds: &[], excludes_marked: false }),
        "treant_living_armor" => {
            Some(Retarget { radius: 9999, enemy: false, heroes: true, structures: false, kinds: &LIVING_ARMOR_STRUCTURES, excludes_marked: true })
        }
        "abyssal_underlord_dark_rift" => {
            Some(Retarget { radius: 4000, enemy: false, heroes: false, structures: true, kinds: &[], excludes_marked: false })
        }
        _ => None,
    }
}

fn retarget_fits(g: &Game, caster: usize, rule: &Retarget, unit: usize) -> bool {
    if !g.alive(unit) || g.hostile(g.owner(caster), g.owner(unit)) != rule.enemy {
        return false;
    }
    let fits = (rule.heroes && g.is_attributed(unit))
        || (rule.structures && g.is_structure(unit))
        || (!rule.kinds.is_empty() && rule.kinds.contains(&g.unit_kind(unit).as_str()));
    fits && !(rule.excludes_marked && g.slot_of(unit, MARKER_ABILITY).is_some()) && (!rule.enemy || g.visible_to(caster, unit))
}

fn ground_retarget(g: &Game, caster: usize, rule: &Retarget, x: i64, y: i64) -> Option<usize> {
    let mut best: Option<(i64, usize)> = None;
    for unit in g.units_near(x, y, rule.radius * RAW_PER_REFERENCE_UNIT) {
        if !retarget_fits(g, caster, rule, unit) {
            continue;
        }
        let (ux, uy) = g.position(unit);
        let (dx, dy) = (ux - x, uy - y);
        let found = (dx * dx + dy * dy, unit);
        if best.is_none_or(|nearest| found < nearest) {
            best = Some(found);
        }
    }
    best.map(|(_, unit)| unit)
}

fn silenced(g: &Game, req: &CastRequest) -> bool {
    if req.item { held(g, req.unit, "mute") } else { held(g, req.unit, "silence") || held(g, req.unit, "hex") }
}

fn unit_refuses(g: &Game, caster: usize, target: usize, filter: i64, flags: i64) -> bool {
    if !g.visible_to(caster, target) || !g.meets_filter(target, filter) || held(g, target, "invulnerable") {
        return true;
    }
    let hostile = g.hostile(g.owner(caster), g.owner(target));
    (flags & FLAG_ALLY_ONLY != 0 && hostile)
        || (flags & FLAG_ENEMY_ONLY != 0 && !hostile)
        || (flags & FLAG_PIERCE == 0 && hostile && held(g, target, "spell_immunity"))
}

pub fn on_cast_request(g: &mut Game, req: &CastRequest) -> bool {
    let caster = req.unit;
    let ability: &str = req.ability.as_ref();
    let Some(info) = g.ability_info(req.index) else { return true };
    if ability == ALCHEMIST_SCEPTER && !item_forms::can_bless(g, caster, req.target) {
        return false;
    }
    if ability == KELENS_DAGGER && g.heavy_hit_age(caster).is_some_and(|age| age <= KELENS_DAGGER_LOCK_TICKS) {
        return false;
    }
    if info.flags & FLAG_PASSIVE != 0 || g.channel_left(caster) > 0 || held(g, caster, "stun") || silenced(g, req) {
        return false;
    }
    let aimed = aimed_unit(g, info.target, req.target);
    if info.target == TARGET_UNIT_OR_POINT && !req.item && !aimed {
        if let Some(rule) = retarget_rule(ability) {
            if let Some(found) = ground_retarget(g, caster, &rule, req.x, req.y) {
                g.cmd_cast(caster, req.slot, Some(found), req.x, req.y);
            }
            return false;
        }
    }
    if !trees::can_cut(g, ability, req.x, req.y) {
        return false;
    }
    let (mut tx, mut ty) = (req.x, req.y);
    if aimed {
        let Some(target) = req.target.filter(|&unit| g.alive(unit)) else { return true };
        if unit_refuses(g, caster, target, info.filter, info.flags) {
            return false;
        }
        (tx, ty) = g.position(target);
    }
    if info.target != TARGET_NONE && !g.cast_in_range(caster, req.index, tx, ty) {
        if !req.item {
            let parked = ParkedCast { slot: req.slot, index: req.index, target: req.target, kind: info.target, x: req.x, y: req.y };
            g.r.m.spells.parked.insert(caster, parked);
            g.cmd_order(caster, tx, ty);
        }
        return false;
    }
    g.r.m.spells.parked.remove(&caster);
    g.r.m.spells.last_slot.insert(caster, req.slot);
    true
}

pub fn forget_parked(g: &mut Game, orderer: u8, caster: usize) {
    if !g.is_computer(orderer) && g.r.m.spells.parked.remove(&caster).is_some() {
        g.r.queued.retain(|cmd| !matches!(cmd, Command::Order { unit, .. } if *unit == caster));
    }
}

fn walk_parked_casts(g: &mut Game) {
    if g.r.m.spells.parked.is_empty() {
        return;
    }
    for (caster, parked) in std::mem::take(&mut g.r.m.spells.parked) {
        let target = parked.target.filter(|&unit| g.alive(unit));
        let lost = parked.kind == TARGET_UNIT && target.is_none();
        if lost || !g.alive(caster) || held(g, caster, "stun") || held(g, caster, "hex") {
            continue;
        }
        let (tx, ty) = match target {
            Some(unit) if aimed_unit(g, parked.kind, target) => g.position(unit),
            _ => (parked.x, parked.y),
        };
        if g.cast_in_range(caster, parked.index, tx, ty) {
            g.cmd_cast(caster, parked.slot, target, tx, ty);
        } else {
            g.cmd_order(caster, tx, ty);
            g.r.m.spells.parked.insert(caster, parked);
        }
    }
}

fn land_finished_channels(g: &mut Game) {
    if g.r.m.spells.teleports.is_empty() {
        return;
    }
    let mut waiting = BTreeMap::new();
    for (caster, mut teleport) in std::mem::take(&mut g.r.m.spells.teleports) {
        teleport.channel_ticks_left -= 1;
        if !g.alive(caster) {
            continue;
        }
        if g.channel_left(caster) > 0 {
            waiting.insert(caster, teleport);
        } else if teleport.channel_ticks_left <= COMPLETED_CHANNEL_TICKS_LEFT_MAX && g.alive(teleport.receiver) {
            land_beside(g, caster, teleport.receiver);
        }
    }
    g.r.m.spells.teleports = waiting;
}

pub fn on_tick(g: &mut Game) {
    walk_parked_casts(g);
    land_finished_channels(g);
}

#[cfg(test)]
pub(crate) mod field {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::fixed::{from_int, to_int};
    use jayzee_engine::hits::HitRecord;
    use jayzee_engine::spell::S_HEALTH;
    use jayzee_engine::world::EngineWorld;

    use crate::games::moba::game::{Game, WHOLE};
    use crate::games::moba::rules::{MobaRules, Pack};
    use crate::games::moba::witness;
    use crate::shell::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const OPENING_TICKS: usize = 200;
    const SEARCH_CELLS: i32 = 12;

    pub struct Field {
        pub w: EngineWorld,
        pub r: MobaRules,
        pub caster: usize,
        pub foe: usize,
    }

    fn hero_of(w: &EngineWorld, player: u8) -> usize {
        (0..w.n).find(|&u| w.alive[u] != 0 && w.is_attributed(u) && w.player[u] == player).expect("a seated hero")
    }

    fn walkable_cells(w: &EngineWorld, x: i32, y: i32) -> Vec<(i32, i32)> {
        let one = WHOLE as i32;
        let (cx, cy) = (x / one, y / one);
        let mut cells: Vec<(i32, i32)> = (-SEARCH_CELLS..=SEARCH_CELLS)
            .flat_map(|dy| (-SEARCH_CELLS..=SEARCH_CELLS).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| w.grid.walkable(cx + dx, cy + dy))
            .collect();
        cells.sort_by_key(|&(dx, dy)| (dx * dx + dy * dy, dy, dx));
        cells.into_iter().map(|(dx, dy)| ((cx + dx) * one + one / 2, (cy + dy) * one + one / 2)).collect()
    }

    impl Field {
        pub fn duel() -> Self {
            Self::of("sven", "axe")
        }

        pub fn of(hero: &str, enemy: &str) -> Self {
            Self::seated(Pack::Moba, IMAGE, RULES, hero, enemy)
        }

        pub fn in_pack(pack: Pack, hero: &str, enemy: &str) -> Self {
            let data = match pack {
                Pack::Moba => &witness::MOBA,
                Pack::Bota => &witness::BOTA,
            };
            Self::seated(pack, data.image, data.rules, hero, enemy)
        }

        fn seated(pack: Pack, image: &[u8], rules: &str, hero: &str, enemy: &str) -> Self {
            let mut w = load_native(image, rules, 1024).expect("the pack loads");
            for _ in 0..OPENING_TICKS {
                Engine::tick(&mut w, &[]).expect("tick");
            }
            assert!(Engine::seat_hero(&mut w, 0, hero), "{hero} is seated");
            assert!(Engine::seat_hero(&mut w, 1, enemy), "{enemy} is seated");
            w.set_fog(false);
            let (caster, foe) = (hero_of(&w, 0), hero_of(&w, 1));
            let cells = walkable_cells(&w, w.pos_x[caster], w.pos_y[caster]);
            assert!(w.set_position(caster, cells[0].0, cells[0].1));
            assert!(w.set_position(foe, cells[1].0, cells[1].1));
            let mut r = MobaRules::default();
            r.pack = pack;
            Self { w, r, caster, foe }
        }

        pub fn game(&mut self) -> Game<'_> {
            Game { w: &mut self.w, r: &mut self.r }
        }

        pub fn teach(&mut self, unit: usize, ability: &str, rank: u8) {
            let held = self.game().slot_of(unit, ability);
            let slot = held.unwrap_or(0);
            if held.is_none() {
                assert!(self.w.give_ability(unit, slot, ability), "the catalogue has {ability}");
            }
            assert_eq!(self.w.set_skill_rank(unit, slot, rank), Some(rank), "{ability} takes rank {rank}");
        }

        pub fn learn(&mut self, ability: &str, rank: u8) {
            self.teach(self.caster, ability, rank);
        }

        pub fn toughen(&mut self, unit: usize) {
            const LIFE: i32 = 2000;
            if self.w.is_attributed(unit) {
                self.w.add_stat_bonus(unit, S_HEALTH, 0);
                let own = to_int(self.w.hp_max[unit]);
                self.w.add_stat_bonus(unit, S_HEALTH, LIFE - own);
            }
            assert!(self.w.set_health(unit, from_int(LIFE), from_int(LIFE)), "the unit is alive");
        }

        pub fn heal_to_full(&mut self, unit: usize) {
            self.w.hp[unit] = self.w.hp_max[unit];
        }

        pub fn attack(&self, dealt: i64) -> HitRecord {
            HitRecord { attacker: self.caster as i32, victim: self.foe as u32, dealt: (dealt * WHOLE) as i32, attack: true }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::field::Field;
    use super::*;
    use crate::games::moba::game::WHOLE;
    use jayzee_engine::status::{status_flag, HEX, INVISIBLE, STUN};

    const STORM_BOLT: &str = "sven_storm_bolt";

    fn storm_bolt(f: &mut Field) -> CastRequest {
        f.learn(STORM_BOLT, 1);
        let (caster, foe) = (f.caster, f.foe);
        let g = f.game();
        let slot = g.slot_of(caster, STORM_BOLT).expect("sven has storm bolt");
        let index = g.ability_index(STORM_BOLT).expect("the catalogue has storm bolt");
        let (x, y) = g.position(foe);
        CastRequest { unit: caster, slot, ability: STORM_BOLT.to_owned(), index, target: Some(foe), x, y, item: false }
    }

    #[test]
    fn a_rank_picks_its_table_entry_and_is_held_inside_the_table() {
        let table = [10, 20, 30];
        assert_eq!([0, 1, 3, 9].map(|rank| by_rank(&table, rank)), [10, 10, 30, 30]);
    }

    #[test]
    fn loading_sets_the_status_flags_and_the_stat_bounds() {
        let mut f = Field::duel();
        on_load(&mut f.game());
        assert_eq!(status_flag(&f.w, HEX), 17);
        assert_eq!(status_flag(&f.w, STUN), 33);
        assert_eq!(status_flag(&f.w, INVISIBLE), 6);
        let cap = f.game().rule("cdr_cap_pct") as i32;
        assert_eq!(f.w.spell.stat_bounds[2 * STAT_CDR..2 * STAT_CDR + 2], [0, cap]);
    }

    #[test]
    fn a_cast_out_of_range_walks_to_its_target_and_is_asked_again_in_range() {
        let mut f = Field::duel();
        let request = storm_bolt(&mut f);
        let (caster, foe) = (f.caster, f.foe);
        assert!(on_cast_request(&mut f.game(), &request), "a target in range is allowed");
        let (near_x, near_y) = (f.w.pos_x[foe], f.w.pos_y[foe]);
        let far = if near_x > 100 * WHOLE as i32 { -60 } else { 60 };
        assert!(f.w.set_position(foe, near_x + far * WHOLE as i32, near_y));
        assert!(!on_cast_request(&mut f.game(), &request), "a target out of range waits");
        assert!(f.r.m.spells.parked.contains_key(&caster));
        on_tick(&mut f.game());
        assert!(f.r.m.spells.parked.contains_key(&caster), "the cast waits while the target is far");
        assert!(f.w.set_position(foe, near_x, near_y));
        on_tick(&mut f.game());
        assert!(f.r.m.spells.parked.is_empty(), "the cast is sent once the target is in range");
    }

    #[test]
    fn a_stunned_or_silenced_caster_and_an_immune_target_refuse_the_cast() {
        for status in ["stun", "silence", "hex"] {
            let mut f = Field::duel();
            let request = storm_bolt(&mut f);
            f.game().apply_status(request.unit, status, 10);
            assert!(!on_cast_request(&mut f.game(), &request), "{status} refuses the cast");
        }
        let mut f = Field::duel();
        let request = storm_bolt(&mut f);
        let foe = f.foe;
        f.game().apply_status(foe, "spell_immunity", 10);
        assert!(!on_cast_request(&mut f.game(), &request));
    }

    #[test]
    fn juxtapose_makes_one_image_and_its_talent_lowers_the_damage_the_image_takes() {
        let mut f = Field::duel();
        let caster = f.caster;
        let taken = |f: &Field| -> Vec<i32> { f.w.spell.ill_in.iter().copied().filter(|&pct| pct != 0).collect() };
        assert!(taken(&f).is_empty());
        on_proc(&mut f.game(), caster, JUXTAPOSE);
        assert_eq!(taken(&f), [600]);
        f.game().set_upgrade_bit(caster, 7, true);
        on_proc(&mut f.game(), caster, JUXTAPOSE);
        assert_eq!(taken(&f), [600, 530]);
    }

    #[test]
    fn a_completed_town_portal_lands_beside_its_receiver_and_an_interrupted_one_does_not() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        let start = f.game().position(caster);
        f.r.m.spells.teleports.insert(caster, Teleport { receiver: foe, channel_ticks_left: 20 });
        on_tick(&mut f.game());
        assert_eq!(f.game().position(caster), start, "the channel broke early");
        f.r.m.spells.teleports.insert(caster, Teleport { receiver: foe, channel_ticks_left: 1 });
        on_tick(&mut f.game());
        let (x, y) = f.game().position(foe);
        assert_eq!(f.game().position(caster), (x + 1000, y));
        assert!(f.r.m.spells.teleports.is_empty());
    }
}
