use super::combat::credit::rand_below;
use super::draft_data::Roster;
use super::load::enroll_attributed;
use super::spawn::{spawn_for, SpawnHooks};
use super::world::EngineWorld;

pub fn hero_kind(w: &EngineWorld, hero: &str) -> Option<u32> {
    w.cat.unit_index(hero).map(|k| k as u32)
}

pub fn seat_has_hero(w: &EngineWorld, player: u8) -> bool {
    (0..w.n).any(|i| w.alive[i] != 0 && w.player[i] == player && w.attributed.is_attributed.get(i).copied() == Some(1))
}

pub fn free_heroes(roster: &Roster, taken: &[&str]) -> Vec<&'static str> {
    roster.drafted().iter().copied().filter(|h| !taken.contains(h)).collect()
}

pub fn random_free_hero(w: &mut EngineWorld, taken: &[&str]) -> Option<&'static str> {
    let free = free_heroes(Roster::of(&w.cat), taken);
    if free.is_empty() {
        return None;
    }
    let pick = rand_below(&mut w.rng, free.len() as u32) as usize;
    Some(free[pick])
}

pub fn seat_pick(w: &mut EngineWorld, hooks: &mut impl SpawnHooks, player: u8, hero: &str) -> Option<usize> {
    if seat_has_hero(w, player) {
        return None;
    }
    let kind = hero_kind(w, hero)?;
    let start = w.cat.starts.iter().copied().find(|s| s.player == player)?;
    let unit = spawn_for(w, hooks, player, kind, start.x, start.y)?;
    enroll_attributed(w, unit, start.x, start.y);
    Some(unit)
}
