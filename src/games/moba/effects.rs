use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::{HitRecord, LaunchRecord};

use super::game::{Death, Fx, Game, PLAYERS, TICKS, WHOLE};
use super::{ability_fx, buff_fx};

const BUFF_AURA_BASE_TENTHS: i64 = 12;
const BUFF_SWEEP_UNITS: usize = 16;
const CHAIN_REACH: i64 = 6 * WHOLE;
const PLAIN_SCHOOL: &str = "spell";
const FALLBACK_SCHOOL: &str = "arcane";
const SCHOOLS: [&str; 12] = ["fire", "frost", "lightning", "nature", "shadow", "holy", "arcane", "poison", "blood", "earth", "wind", "physical"];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Seen {
    level: i64,
    alive: bool,
    xp: i64,
}

#[derive(Default)]
pub struct State {
    heroes: Vec<usize>,
    counted_units: usize,
    seen: BTreeMap<usize, Seen>,
    buffs: BTreeMap<usize, Vec<(i64, i64)>>,
    buff_cursor: usize,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { heroes, counted_units: _, seen, buffs, buff_cursor: _ } = self;
        seen.remove(&unit);
        buffs.remove(&unit);
        heroes.retain(|&hero| hero != unit);
    }
}

fn state<'g>(g: &'g mut Game<'_>) -> &'g mut State {
    &mut g.r.m.effects
}

fn whole_points(q16: i64) -> i64 {
    (q16 + WHOLE / 2).div_euclid(WHOLE)
}

fn aura_scale(radius_tenths: i64) -> i64 {
    (radius_tenths * 1000 + BUFF_AURA_BASE_TENTHS / 2).div_euclid(BUFF_AURA_BASE_TENTHS)
}

fn seconds(millis: i64) -> f64 {
    millis as f64 / 1000.0
}

fn fx(kind: &str, colour: &str) -> Fx {
    Fx { kind: kind.to_owned(), colour: colour.to_owned(), ..Fx::default() }
}

fn emit_buff_aura(g: &mut Game, holder: usize, name: &str, school: &str, radius_tenths: i64, millis: i64) {
    g.effect(Fx { target: Some(holder), text: name.to_owned(), radius: aura_scale(radius_tenths), seconds: seconds(millis), ..fx("fx_aura", school) });
}

fn buff_aura(g: &mut Game, caster: usize, ability: &str) {
    let Some(aura) = buff_fx::aura_for(ability) else { return };
    let holder = g.cast_target(caster).unwrap_or(caster);
    let radius = buff_fx::look(aura.kind).map_or(BUFF_AURA_BASE_TENTHS, |look| look.radius_tenths);
    emit_buff_aura(g, holder, aura.kind, aura.school, radius, aura.millis);
}

fn scan_buffs(g: &mut Game, unit: usize) {
    let now = g.unit_buffs(unit);
    if now.is_empty() {
        state(g).buffs.remove(&unit);
        return;
    }
    let before = state(g).buffs.remove(&unit).unwrap_or_default();
    for &(kind, left) in &now {
        let was = before.iter().rev().find(|row| row.0 == kind).map(|row| row.1);
        if left > 0 && was.is_none_or(|was| left > was) {
            let name = format!("behaviour_{kind}");
            let (school, radius) = buff_fx::look(&name).map_or((PLAIN_SCHOOL, BUFF_AURA_BASE_TENTHS), |look| (look.school, look.radius_tenths));
            emit_buff_aura(g, unit, &name, school, radius, left * 1000 / TICKS);
        }
    }
    state(g).buffs.insert(unit, now);
}

fn sweep_buffs(g: &mut Game) {
    let count = g.unit_count();
    let start = state(g).buff_cursor;
    let start = if start >= count { 0 } else { start };
    let stop = (start + BUFF_SWEEP_UNITS).min(count);
    for unit in start..stop {
        scan_buffs(g, unit);
    }
    state(g).buff_cursor = stop;
}

fn generic_cast(g: &mut Game, caster: usize) {
    g.effect(Fx { source: Some(caster), ..fx("cast_ring", PLAIN_SCHOOL) });
    g.effect(Fx { source: Some(caster), ..fx("cast_burst", PLAIN_SCHOOL) });
    if let Some(target) = g.cast_target(caster) {
        g.effect(Fx { source: Some(caster), target: Some(target), ..fx("spell_orb", PLAIN_SCHOOL) });
    } else {
        let (x, y) = g.cast_point(caster);
        g.effect(Fx { x, y, ..fx("area_ring", PLAIN_SCHOOL) });
        g.effect(Fx { x, y, ..fx("cast_burst", PLAIN_SCHOOL) });
    }
}

fn team_of(g: &Game, unit: usize) -> Option<i64> {
    let player = g.owner(unit);
    (player < PLAYERS).then(|| g.team(player))
}

fn next_link(g: &Game, from: usize, visited: &BTreeSet<usize>, team: Option<i64>) -> Option<usize> {
    let (x, y) = g.position(from);
    g.units_near(x, y, CHAIN_REACH).into_iter().find(|&near| !visited.contains(&near) && g.alive(near) && team_of(g, near) != team)
}

fn chain_beams(g: &mut Game, caster: usize, aimed: Option<usize>, look: &Fx, hits: i64) {
    let team = team_of(g, caster);
    let mut visited = BTreeSet::from([caster]);
    let mut from = caster;
    let mut target = aimed;
    let struck = format!("fx_hit_{}", look.colour);
    for _ in 0..hits {
        let Some(linked) = target else {
            g.effect(Fx { kind: "fx_beam".to_owned(), source: Some(from), ..look.clone() });
            return;
        };
        g.effect(Fx { kind: "fx_beam".to_owned(), x: 0, y: 0, source: Some(from), target: Some(linked), ..look.clone() });
        g.effect(Fx { kind: struck.clone(), x: 0, y: 0, target: Some(linked), ..look.clone() });
        visited.insert(linked);
        from = linked;
        target = next_link(g, from, &visited, team);
    }
}

fn cast_kind(form: &str) -> &'static str {
    match form {
        "nova" | "zone" | "column" | "summon" => "fx_cast_nova",
        "orbit" | "spiral" => "fx_cast_spiral",
        _ => "fx_cast_ring",
    }
}

fn signed_cast(g: &mut Game, caster: usize, signature: &ability_fx::AbilityFx) {
    let school = if SCHOOLS.contains(&signature.school) { signature.school } else { FALLBACK_SCHOOL };
    let plain = Fx { radius: signature.size, ..fx("", school) };
    let lasting = seconds(signature.dur);
    let target = g.cast_target(caster);
    let (x, y) = g.cast_point(caster);
    let look = Fx { x, y, ..plain.clone() };
    let source = Some(caster);
    let hit_kind = format!("fx_hit_{school}");
    g.effect(Fx { kind: cast_kind(signature.form).to_owned(), source, ..plain.clone() });
    match signature.form {
        "bolt" => g.effect(Fx { kind: format!("fx_bolt_{school}"), source, target, ..look }),
        "beam" => {
            g.effect(Fx { kind: "fx_beam".to_owned(), source, target, ..look.clone() });
            g.effect(Fx { kind: hit_kind, target, ..look });
        }
        "chain" => chain_beams(g, caster, target, &look, signature.hits),
        "nova" | "zone" | "column" | "summon" => {
            let ground = match signature.form {
                "nova" => "fx_nova",
                "zone" => "fx_zone",
                _ => "fx_column",
            };
            g.effect(Fx { kind: ground.to_owned(), seconds: lasting, ..look.clone() });
            g.effect(Fx { kind: hit_kind, ..look });
        }
        "aura" => g.effect(Fx { kind: "fx_aura".to_owned(), source, target, seconds: lasting, ..plain }),
        "cone" => {
            g.effect(Fx { kind: "fx_cone".to_owned(), source, target, ..look.clone() });
            g.effect(Fx { kind: hit_kind, ..look });
        }
        "blink" => {
            let (from_x, from_y) = g.position(caster);
            g.effect(Fx { kind: "fx_flash".to_owned(), x: from_x, y: from_y, ..plain });
            g.effect(Fx { kind: "fx_flash".to_owned(), ..look });
        }
        "orbit" => g.effect(Fx { kind: "fx_orbit".to_owned(), source, seconds: lasting, ..plain }),
        "spiral" => g.effect(Fx { kind: "fx_spiral".to_owned(), source, seconds: lasting, ..plain }),
        _ => {}
    }
}

fn throws_missiles(g: &Game, unit: usize) -> bool {
    g.w.type_of.get(unit).and_then(|&kind| g.w.cat.unit_ext.get(kind as usize)).is_some_and(|ext| ext.missile_speed > 0)
}

fn missile_flight_seconds(g: &Game, launch: &LaunchRecord) -> f64 {
    let (ax, ay) = g.position(launch.attacker as usize);
    let (bx, by) = g.position(launch.victim as usize);
    let cells = ((ax - bx) as f64).hypot((ay - by) as f64) / WHOLE as f64;
    let cells_per_second = f64::from(launch.missile_speed) * 1024.0 / WHOLE as f64;
    cells / cells_per_second
}

pub fn on_launch(g: &mut Game, launch: &LaunchRecord) {
    let seconds = missile_flight_seconds(g, launch);
    g.effect(Fx { source: Some(launch.attacker as usize), target: Some(launch.victim as usize), seconds, ..fx("attack_arrow", "missile") });
}

fn refresh_heroes(g: &mut Game) {
    let made = g.units_made();
    if made != state(g).counted_units {
        let heroes = (0..g.unit_count()).filter(|&unit| g.is_hero(unit)).collect();
        let state = state(g);
        state.heroes = heroes;
        state.counted_units = made;
    }
}

fn announce_hero_changes(g: &mut Game, hero: usize) {
    let before = state(g).seen.get(&hero).copied();
    let xp = g.xp(hero);
    let alive = g.alive(hero);
    let level = match before {
        Some(seen) if seen.xp == xp => seen.level,
        _ => g.level_of(hero),
    };
    let now = Seen { level, alive, xp };
    if before == Some(now) {
        return;
    }
    state(g).seen.insert(hero, now);
    let Some(before) = before else { return };
    if level > before.level {
        g.effect(Fx { target: Some(hero), ..fx("level_ring", "level") });
        g.effect(Fx { target: Some(hero), ..fx("level_burst", "level") });
        g.effect(Fx { target: Some(hero), ..fx("level_up", "") });
    }
    if alive && !before.alive {
        g.effect(Fx { target: Some(hero), ..fx("respawn_ring", "respawn") });
        g.effect(Fx { target: Some(hero), ..fx("respawn_burst", "respawn") });
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    let text = format!("-{}", whole_points(i64::from(hit.dealt)));
    g.effect(Fx { target: Some(victim), text, ..fx("damage_text", "") });
    g.effect(Fx { target: Some(victim), ..fx("hit_flash", "") });
    let Some(attacker) = usize::try_from(hit.attacker).ok().filter(|&attacker| attacker != victim) else { return };
    if !throws_missiles(g, attacker) {
        g.effect(Fx { source: Some(attacker), target: Some(victim), ..fx("melee_hit", "missile") });
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    buff_aura(g, caster, ability);
    match ability_fx::of(ability) {
        Some(signature) => signed_cast(g, caster, signature),
        None => generic_cast(g, caster),
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    g.effect(Fx { target: Some(d.victim), ..fx("kill_burst", "kill") });
}

pub fn on_tick(g: &mut Game) {
    sweep_buffs(g);
    refresh_heroes(g);
    let heroes = std::mem::take(&mut state(g).heroes);
    for &hero in &heroes {
        announce_hero_changes(g, hero);
    }
    state(g).heroes = heroes;
}

#[cfg(test)]
mod tests {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::world::EngineWorld;

    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::rules::MobaRules;
    use crate::games::moba::witness::MOBA;

    const PLAYER: u8 = 0;

    fn with_game(run: impl FnOnce(&mut Game)) {
        let mut world: EngineWorld = load_native(MOBA.image, MOBA.rules, 1024).expect("moba loads");
        let mut rules = MobaRules::default();
        run(&mut Game { w: &mut world, r: &mut rules });
    }

    fn hero(g: &mut Game, cells: i64) -> usize {
        hero_of_kind(g, "axe", cells)
    }

    fn hero_of_kind(g: &mut Game, kind: &str, cells: i64) -> usize {
        let (x, y) = g.w.base_of(PLAYER).expect("the player has a base");
        let (x, y) = (i64::from(x) + cells * WHOLE, i64::from(y));
        let unit = g.spawn(PLAYER, kind, x, y).expect("the hero spawns");
        g.enroll(unit, x, y);
        unit
    }

    fn shown(g: &mut Game) -> Vec<Fx> {
        std::mem::take(&mut g.r.out).into_iter().filter_map(|out| if let Out::Effect(fx) = out { Some(fx) } else { None }).collect()
    }

    fn kinds(effects: &[Fx]) -> Vec<&str> {
        effects.iter().map(|fx| fx.kind.as_str()).collect()
    }

    #[test]
    fn a_hit_shows_its_rounded_damage_and_a_melee_burst_only_from_a_unit_without_missiles() {
        with_game(|g| {
            let attacker = hero(g, 3);
            let (near, far) = (hero(g, 4), hero(g, 9));
            let shooter = hero_of_kind(g, "sniper", 5);
            shown(g);
            let mut hit = HitRecord { attacker: attacker as i32, victim: near as u32, dealt: (WHOLE * 5 / 2) as i32, attack: true };
            on_hit(g, &hit);
            let effects = shown(g);
            assert_eq!(kinds(&effects), ["damage_text", "hit_flash", "melee_hit"]);
            assert_eq!(effects[0].text, "-3");
            hit.victim = far as u32;
            on_hit(g, &hit);
            assert_eq!(kinds(&shown(g)), ["damage_text", "hit_flash", "melee_hit"]);
            hit.attacker = shooter as i32;
            on_hit(g, &hit);
            assert_eq!(kinds(&shown(g)), ["damage_text", "hit_flash"]);
        });
    }

    #[test]
    fn a_cast_shows_the_school_and_form_of_its_signature_and_a_plain_ring_without_one() {
        with_game(|g| {
            let caster = hero(g, 3);
            shown(g);
            on_cast(g, caster, "wisp_spirits");
            let effects = shown(g);
            assert_eq!(kinds(&effects), ["fx_cast_nova", "fx_nova", "fx_hit_nature"]);
            assert_eq!((effects[1].radius, effects[1].seconds), (1078, 0.812));
            on_cast(g, caster, "no_such_ability");
            assert_eq!(kinds(&shown(g))[..2], ["cast_ring", "cast_burst"]);
        });
    }

    #[test]
    fn a_hero_that_comes_back_to_life_shows_its_respawn_once() {
        with_game(|g| {
            let unit = hero(g, 3);
            on_tick(g);
            shown(g);
            if let Some(seen) = state(g).seen.get_mut(&unit) {
                seen.alive = false;
            }
            on_tick(g);
            assert!(kinds(&shown(g)).contains(&"respawn_ring"));
            on_tick(g);
            assert!(!kinds(&shown(g)).contains(&"respawn_ring"));
        });
    }

    #[test]
    fn aura_scale_is_a_thousand_at_the_base_radius() {
        assert_eq!(aura_scale(BUFF_AURA_BASE_TENTHS), 1000);
        assert_eq!(aura_scale(9), 750);
    }
}
