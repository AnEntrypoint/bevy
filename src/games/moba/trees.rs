use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::fixed;
use jayzee_engine::grid::TREE;
use jayzee_engine::world::EngineWorld;

use super::game::{direction, Game, TreeRow, TICKS, WHOLE};
use super::modes;
use super::trees_data::TREES;

const WAR3_UNIT: i64 = WHOLE / 64;
const GUARD_UNITS: i64 = 175;
const MOVE_CLEAR_MIN_UNITS: i64 = 75;
const REGROW_S: f64 = 300.0;
const REGROW_FIRST_S: f64 = 450.0;
const REGROW_FIRST_DEATHS: i64 = 20;
const PICK_UNITS: i64 = 48;
const WARD_PICK_UNITS: i64 = 64;
const WARD_DAMAGE: i64 = 500;
const DAMAGE_PHYSICAL: i64 = 1;
const DAMAGE_MAGICAL: i64 = 2;
const SQUARE_REACH: f64 = 1.4143;
const SWEEP_EVERY: i64 = TICKS / 4;

pub const TELEPORT_CLEAR_UNITS: i64 = 240;
pub const SWAP_CLEAR_UNITS: i64 = 300;

const SPROUT_RADIUS: i64 = 150;
const SPROUT_HALF: i64 = 64;
const SPROUT_BASE_S: i64 = 2;
const BRANCH_HALF: i64 = 64;
const BRANCH_S: f64 = 10.0;
const FISSURE_STEP: i64 = 60;
const FISSURE_ROCKS: i64 = 24;
const FISSURE_HALF: i64 = 32;
const FISSURE_S: f64 = 8.0;
const SHARD_AHEAD: i64 = 50;
const SHARD_RADIUS: i64 = 200;
const SHARD_HALF: i64 = 128;
const SHARD_S: f64 = 7.0;
const SHARD_ARC: [(f64, f64); 5] = [
    (1.0, 0.0),
    (0.766044443118978, 0.6427876096865393),
    (0.766044443118978, -0.6427876096865393),
    (0.17364817766693041, 0.984807753012208),
    (0.17364817766693041, -0.984807753012208),
];
const DIAGONAL: f64 = std::f64::consts::FRAC_1_SQRT_2;
const RING8: [(f64, f64); 8] = [
    (1.0, 0.0),
    (DIAGONAL, DIAGONAL),
    (0.0, 1.0),
    (-DIAGONAL, DIAGONAL),
    (-1.0, 0.0),
    (-DIAGONAL, -DIAGONAL),
    (0.0, -1.0),
    (DIAGONAL, -DIAGONAL),
];

const CHAIN_BASE: i64 = 600;
const CHAIN_PER_LEVEL: i64 = 200;
const CHAIN_LINK: i64 = 50;
const CHAIN_REACH: i64 = 90;
const CHAIN_HIT_UNITS: i64 = 250;
const CHAIN_DAMAGE_BASE: i64 = 60;
const CHAIN_DAMAGE_PER_LEVEL: i64 = 40;
const LENS_ITEM: &str = "aether_lens";
const LENS_CHAIN_BONUS: i64 = 250;

pub struct Cutter {
    pub heal: Option<i64>,
    pub ward_heal: Option<i64>,
    pub heal_seconds: i64,
}

pub const CUTTERS: &[(&str, Cutter)] = &[
    ("item_tango", Cutter { heal: Some(115), ward_heal: Some(230), heal_seconds: 16 }),
    ("item_quelling_blade", Cutter { heal: None, ward_heal: None, heal_seconds: 0 }),
];

#[derive(Clone, Copy)]
struct Healing {
    per_tick: i64,
    until: i64,
}

#[derive(Default)]
pub struct State {
    registered: bool,
    deaths: i64,
    healing: BTreeMap<usize, Healing>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { registered: _, deaths: _, healing } = self;
        healing.remove(&unit);
    }
}

fn units_q16(war3_units: i64) -> i64 {
    war3_units * WAR3_UNIT
}

fn square_reach(half: i64) -> i64 {
    (half as f64 * SQUARE_REACH).ceil() as i64
}

fn cutter(name: &str) -> Option<&'static Cutter> {
    CUTTERS.iter().find(|(ability, _)| *ability == name).map(|(_, cutter)| cutter)
}

pub fn is_cutter(name: &str) -> bool {
    cutter(name).is_some()
}

pub fn regrow_seconds(g: &Game) -> f64 {
    if modes::has(g, "x") && g.r.m.trees.deaths < REGROW_FIRST_DEATHS { REGROW_FIRST_S } else { REGROW_S }
}

pub fn ensure(g: &mut Game) {
    if g.r.m.trees.registered {
        return;
    }
    g.r.m.trees.registered = true;
    g.set_tree_guard(units_q16(GUARD_UNITS));
    let seconds = regrow_seconds(g);
    g.set_move_tree_rule(units_q16(MOVE_CLEAR_MIN_UNITS), seconds);
    if g.tree_count() > 0 {
        return;
    }
    for row in &TREES {
        let [x, y, w, h, prop] = row.map(i64::from);
        g.tree_add(x, y, w, h, prop);
    }
}

pub fn clear_lane_points(w: &mut EngineWorld) {
    let points: Vec<(i32, i32)> = w.cat.routes.iter().flat_map(|route| route.points.iter()).map(|&(x, y)| (fixed::from_milli(x), fixed::from_milli(y))).collect();
    for (x, y) in points {
        for id in w.trees_near(x, y, 0) {
            let _ = w.kill_tree(id, 0);
        }
    }
}

pub fn kill(g: &mut Game, id: u32) -> bool {
    let seconds = regrow_seconds(g);
    if !g.tree_kill(id, seconds) {
        return false;
    }
    g.r.m.trees.deaths += 1;
    true
}

fn meets_square(tree: &TreeRow, x: f64, y: f64, half: i64) -> bool {
    let half = half as f64;
    let edge = |cells: i64| (cells * WHOLE) as f64;
    edge(tree.x) <= x + half && edge(tree.x + tree.w) >= x - half && edge(tree.y) <= y + half && edge(tree.y + tree.h) >= y - half
}

pub fn clear_square(g: &mut Game, x: i64, y: i64, units: i64) -> usize {
    let half = units_q16(units);
    let mut cleared = 0;
    for id in g.trees_near(x, y, square_reach(half)) {
        let met = g.tree_info(id).is_some_and(|tree| meets_square(&tree, x as f64, y as f64, half));
        if met && kill(g, id) {
            cleared += 1;
        }
    }
    cleared
}

pub fn clear_under(g: &mut Game, unit: usize, units: i64) -> usize {
    let (x, y) = g.position(unit);
    clear_square(g, x, y, units)
}

pub fn nearest(g: &Game, x: i64, y: i64, reach_units: i64) -> Option<u32> {
    let mut best: Option<(u32, i64)> = None;
    for id in g.trees_near(x, y, units_q16(reach_units)) {
        let Some(tree) = g.tree_info(id) else { continue };
        let dx = (2 * tree.x + tree.w) * (WHOLE / 2) - x;
        let dy = (2 * tree.y + tree.h) * (WHOLE / 2) - y;
        let far = dx * dx + dy * dy;
        if best.is_none_or(|(_, nearest)| far < nearest) {
            best = Some((id, far));
        }
    }
    best.map(|(id, _)| id)
}

pub fn blocker(g: &mut Game, x: f64, y: f64, half_units: i64, seconds: f64) -> Option<u32> {
    let half = units_q16(half_units) as f64;
    let cell = |v: f64| (v / WHOLE as f64).floor() as i64;
    let (x0, x1) = (cell(x - half), cell(x + half - 1.0));
    let (y0, y1) = (cell(y - half), cell(y + half - 1.0));
    g.blocker_add(x0, y0, x1 - x0 + 1, y1 - y0 + 1, seconds)
}

pub fn sprout(g: &mut Game, x: i64, y: i64, rank: i64) {
    let ring = units_q16(SPROUT_RADIUS) as f64;
    let seconds = (SPROUT_BASE_S + rank) as f64;
    for (dx, dy) in RING8 {
        blocker(g, x as f64 + dx * ring, y as f64 + dy * ring, SPROUT_HALF, seconds);
    }
}

pub fn branch(g: &mut Game, x: i64, y: i64) -> Option<u32> {
    blocker(g, x as f64, y as f64, BRANCH_HALF, BRANCH_S)
}

pub fn fissure(g: &mut Game, caster: usize) {
    let (x, y) = g.cast_point(caster);
    fissure_toward(g, caster, x, y);
}

pub fn fissure_toward(g: &mut Game, caster: usize, x: i64, y: i64) {
    let (cx, cy) = g.position(caster);
    let (dx, dy) = direction(cx, cy, x, y);
    let step = units_q16(FISSURE_STEP) as f64;
    for rock in 1..=FISSURE_ROCKS {
        let along = rock as f64;
        blocker(g, cx as f64 + dx * step * along, cy as f64 + dy * step * along, FISSURE_HALF, FISSURE_S);
    }
}

pub fn ice_shards(g: &mut Game, caster: usize, x: i64, y: i64) {
    let (cx, cy) = g.position(caster);
    let (dx, dy) = direction(cx, cy, x, y);
    let (ahead, radius) = (units_q16(SHARD_AHEAD) as f64, units_q16(SHARD_RADIUS) as f64);
    let (ax, ay) = (x as f64 + dx * ahead, y as f64 + dy * ahead);
    for (cos, sin) in SHARD_ARC {
        let (rx, ry) = (dx * cos - dy * sin, dx * sin + dy * cos);
        blocker(g, ax + rx * radius, ay + ry * radius, SHARD_HALF, SHARD_S);
    }
}

struct ChainLine {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
}

impl ChainLine {
    fn at(&self, link: i64) -> (f64, f64) {
        let step = units_q16(CHAIN_LINK) as f64;
        (self.x + self.dx * step * link as f64, self.y + self.dy * step * link as f64)
    }

    fn cell_at(&self, link: i64) -> (i64, i64) {
        let (x, y) = self.at(link);
        (x.floor() as i64, y.floor() as i64)
    }
}

fn chain_catch(g: &Game, line: &ChainLine, last: i64) -> Option<i64> {
    let reach = units_q16(CHAIN_REACH);
    (1..=last).find(|&link| {
        let (x, y) = line.at(link);
        let (near_x, near_y) = line.cell_at(link);
        g.trees_near(near_x, near_y, square_reach(reach))
            .into_iter()
            .any(|id| g.tree_info(id).is_some_and(|tree| meets_square(&tree, x, y, reach)))
    })
}

fn chain_hits(g: &mut Game, caster: usize, line: &ChainLine, found: i64, rank: i64) {
    let owner = g.owner(caster);
    let radius = units_q16(CHAIN_HIT_UNITS);
    let amount = CHAIN_DAMAGE_BASE + CHAIN_DAMAGE_PER_LEVEL * rank;
    let mut hit = BTreeSet::new();
    for link in 0..=found {
        let (x, y) = line.cell_at(link);
        for unit in g.units_near(x, y, radius) {
            if !hit.contains(&unit) && g.alive(unit) && !g.is_structure(unit) && g.hostile(owner, g.owner(unit)) {
                hit.insert(unit);
                g.spell_damage(caster, unit, amount, DAMAGE_MAGICAL);
            }
        }
    }
}

pub fn chain(g: &mut Game, caster: usize, x: i64, y: i64, rank: i64) -> bool {
    let (cx, cy) = g.position(caster);
    let (dx, dy) = direction(cx, cy, x, y);
    let line = ChainLine { x: cx as f64, y: cy as f64, dx, dy };
    let lens = g.unit_items(caster).iter().any(|row| row.name == LENS_ITEM);
    let range = CHAIN_BASE + CHAIN_PER_LEVEL * rank + if lens { LENS_CHAIN_BONUS } else { 0 };
    let Some(found) = chain_catch(g, &line, range / CHAIN_LINK) else { return false };
    chain_hits(g, caster, &line, found, rank);
    for link in (1..=found).rev() {
        let (px, py) = line.cell_at(link);
        clear_square(g, px, py, CHAIN_REACH);
        if g.teleport(caster, px, py) {
            return true;
        }
    }
    false
}

fn is_ward(kind: &str) -> bool {
    matches!(kind, "observer_ward" | "sentry_ward")
}

fn ward_within(g: &Game, x: i64, y: i64, enemy_of: Option<u8>) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for unit in g.units_near(x, y, units_q16(WARD_PICK_UNITS)) {
        if !g.alive(unit) || !is_ward(&g.unit_kind(unit)) || enemy_of.is_some_and(|owner| !g.hostile(owner, g.owner(unit))) {
            continue;
        }
        let (ux, uy) = g.position(unit);
        let far = (ux - x) * (ux - x) + (uy - y) * (uy - y);
        if best.is_none_or(|(_, nearest)| far < nearest) {
            best = Some((unit, far));
        }
    }
    best.map(|(unit, _)| unit)
}

pub fn can_cut(g: &Game, name: &str, x: i64, y: i64) -> bool {
    !is_cutter(name) || nearest(g, x, y, PICK_UNITS).is_some() || ward_within(g, x, y, None).is_some()
}

fn start_healing(g: &mut Game, caster: usize, amount: i64, seconds: i64) {
    let ticks = seconds * TICKS;
    let healing = Healing { per_tick: amount * WHOLE / ticks, until: g.ticks() + ticks };
    g.r.m.trees.healing.insert(caster, healing);
}

pub fn cut(g: &mut Game, caster: usize, name: &str) -> bool {
    let Some(cutter) = cutter(name) else { return false };
    let (x, y) = g.cast_point(caster);
    if let Some(ward) = ward_within(g, x, y, Some(g.owner(caster))) {
        let killed = g.spell_damage(caster, ward, WARD_DAMAGE, DAMAGE_PHYSICAL);
        if let Some(amount) = cutter.ward_heal.filter(|_| killed) {
            start_healing(g, caster, amount, cutter.heal_seconds);
        }
        return true;
    }
    let Some(id) = nearest(g, x, y, PICK_UNITS) else { return false };
    if !kill(g, id) {
        return false;
    }
    if let Some(amount) = cutter.heal {
        start_healing(g, caster, amount, cutter.heal_seconds);
    }
    true
}

fn heal_step(g: &mut Game) {
    if g.r.m.trees.healing.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut healing = std::mem::take(&mut g.r.m.trees.healing);
    healing.retain(|&unit, heal| {
        if now >= heal.until || !g.alive(unit) {
            return false;
        }
        let healed = g.hp(unit) + heal.per_tick;
        g.set_hp(unit, healed);
        true
    });
    g.r.m.trees.healing = healing;
}

fn stands_on_tree_cell(g: &Game, x: i64, y: i64) -> bool {
    let grid = &g.w.grid;
    let (Ok(cx), Ok(cy)) = (usize::try_from(x.div_euclid(WHOLE)), usize::try_from(y.div_euclid(WHOLE))) else { return false };
    cx < grid.w && cy < grid.h && grid.flags[cy * grid.w + cx] & TREE != 0
}

fn release_stuck(g: &mut Game) {
    if g.ticks() % SWEEP_EVERY != 0 {
        return;
    }
    for unit in 0..g.unit_count() {
        if !g.alive(unit) {
            continue;
        }
        let (x, y) = g.position(unit);
        if !stands_on_tree_cell(g, x, y) {
            continue;
        }
        for id in g.trees_near(x, y, 0) {
            let Some(tree) = g.tree_info(id) else { continue };
            let inside_x = x > tree.x * WHOLE && x < (tree.x + tree.w) * WHOLE;
            let inside_y = y > tree.y * WHOLE && y < (tree.y + tree.h) * WHOLE;
            if inside_x && inside_y {
                kill(g, id);
            }
        }
    }
}

pub fn on_load(g: &mut Game) {
    ensure(g);
}

pub fn on_tick(g: &mut Game) {
    ensure(g);
    heal_step(g);
    release_stuck(g);
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::trees_data::TREE_ROWS;
    use super::super::units::fixture;
    use super::*;

    const FIRST_TREE: (i64, i64) = (116 * WHOLE, 159 * WHOLE);

    fn living_blockers(g: &Game) -> usize {
        g.w.obstacles.iter().filter(|o| o.temp && o.alive).count()
    }

    #[test]
    fn the_map_is_planted_once_and_a_felled_tree_grows_back_after_five_minutes() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        on_load(&mut g);
        g.w.ticks = 1;
        on_tick(&mut g);
        assert_eq!(g.tree_count() as usize, TREE_ROWS);
        let (x, y) = FIRST_TREE;
        assert!(can_cut(&g, "item_tango", x, y));
        let id = nearest(&g, x, y, PICK_UNITS).expect("the first tree of the map");
        let now = g.ticks();
        assert!(kill(&mut g, id));
        assert!(!kill(&mut g, id));
        let felled = g.w.obstacles[id as usize];
        assert!(!felled.alive);
        assert_eq!(i64::from(felled.until), now + 300 * TICKS);
        assert!(!can_cut(&g, "item_tango", x, y));
        assert!(can_cut(&g, "earthshaker_fissure", x, y), "only a cutter needs a tree");
    }

    #[test]
    fn extended_mode_grows_the_first_twenty_trees_back_later() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        on_load(&mut g);
        assert_eq!(regrow_seconds(&g), 300.0);
        modes::set_codes(&mut g, &["x", "cd"]).expect("extended captains draft");
        for id in 0..20 {
            assert_eq!(regrow_seconds(&g), 450.0);
            assert!(kill(&mut g, id));
        }
        assert_eq!(regrow_seconds(&g), 300.0);
    }

    #[test]
    fn a_sprout_is_a_ring_of_eight_blockers_and_a_fissure_a_line_of_twenty_four() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        w.pos_x[hero] = 100 * 65_536;
        w.pos_y[hero] = 100 * 65_536;
        let mut g = Game { w: &mut w, r: &mut r };
        sprout(&mut g, 150 * WHOLE, 150 * WHOLE, 4);
        assert_eq!(living_blockers(&g), 8);
        assert!(g.w.obstacles.iter().filter(|o| o.temp).all(|o| i64::from(o.until) == i64::from(g.w.ticks) + 6 * TICKS));
        fissure_toward(&mut g, hero, 120 * WHOLE, 110 * WHOLE);
        assert_eq!(living_blockers(&g), 32);
    }

    #[test]
    fn a_tango_heals_a_little_every_tick_for_sixteen_seconds() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        w.hp[hero] = 100 * 65_536;
        let mut g = Game { w: &mut w, r: &mut r };
        on_load(&mut g);
        start_healing(&mut g, hero, 115, 16);
        let before = g.hp(hero);
        heal_step(&mut g);
        assert_eq!(g.hp(hero) - before, 115 * WHOLE / 256);
        g.w.ticks += 256;
        heal_step(&mut g);
        assert_eq!(g.hp(hero) - before, 115 * WHOLE / 256);
        assert!(g.r.m.trees.healing.is_empty());
    }

    #[test]
    fn a_unit_caught_inside_a_tree_fells_it() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        w.pos_x[hero] = FIRST_TREE.0 as i32;
        w.pos_y[hero] = FIRST_TREE.1 as i32;
        w.ticks = 4 * TICKS as u32 + 1;
        let mut g = Game { w: &mut w, r: &mut r };
        on_tick(&mut g);
        let (x, y) = FIRST_TREE;
        let id = nearest(&g, x, y, PICK_UNITS).expect("the tree around the hero");
        assert!(stands_on_tree_cell(&g, x, y));
        g.w.ticks = 5 * TICKS as u32;
        on_tick(&mut g);
        assert!(!g.w.obstacles[id as usize].alive);
        assert!(!stands_on_tree_cell(&g, x, y));
    }
}
