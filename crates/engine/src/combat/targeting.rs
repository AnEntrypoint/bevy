use super::super::world::{EngineWorld, MAX_PLAYERS};

pub const LAYER_GROUND: u8 = 1;
pub const LAYER_AIR: u8 = 2;

pub fn hostile(w: &EngineWorld, a: u8, b: u8) -> bool {
    if a == b {
        return false;
    }
    let (ai, bi) = (a as usize, b as usize);
    if ai >= MAX_PLAYERS || bi >= MAX_PLAYERS {
        return true;
    }
    let same_team = w.team[ai] == w.team[bi];
    let allied = w.alliance[ai] & (1 << bi) != 0;
    !(same_team || allied)
}

pub fn layer_of(w: &EngineWorld, i: usize) -> u8 {
    if w.flying[i] != 0 { LAYER_AIR } else { LAYER_GROUND }
}

pub fn hidden(w: &EngineWorld, j: usize) -> bool {
    w.cat.unit_ext.get(w.type_of[j] as usize).is_some_and(|e| e.cloak & 1 != 0)
}

pub fn targetable(w: &EngineWorld, j: usize, detected: bool) -> bool {
    !hidden(w, j) || detected
}

pub fn can_target(w: &EngineWorld, i: usize, j: usize, visible: bool, detected: bool) -> bool {
    i != j
        && i < w.n
        && j < w.n
        && w.alive[j] != 0
        && hostile(w, w.player[i], w.player[j])
        && (w.targets[i] & layer_of(w, j)) != 0
        && visible
        && targetable(w, j, detected)
}

pub fn deniable_by(w: &EngineWorld, player: u8, j: usize) -> bool {
    if j >= w.n || w.alive[j] == 0 || hostile(w, player, w.player[j]) {
        return false;
    }
    let pct = w.cat.unit_ext.get(w.type_of[j] as usize).map_or(0, |e| i64::from(e.deny_pct));
    (w.hp[j] as i64) * 100 < pct * (w.hp_max[j] as i64)
}

pub fn denies(w: &EngineWorld, i: usize, j: usize) -> bool {
    i != j && i < w.n && deniable_by(w, w.player[i], j) && (w.targets[i] & layer_of(w, j)) != 0
}
