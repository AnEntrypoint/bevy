use crate::engine::world::EngineWorld;

pub fn haste_speed(_w: &EngineWorld, _u: usize) -> Option<i64> {
    None
}

pub fn speed_lock(_w: &EngineWorld, _u: usize) -> Option<i64> {
    None
}

pub fn blind_miss(w: &EngineWorld, u: usize) -> i64 {
    if w.counter(u, "blind_until") > i64::from(w.ticks) {
        BLIND_MISS_Q16
    } else {
        0
    }
}

const BLIND_MISS_Q16: i64 = 11141;

pub fn blinded_miss(_w: &EngineWorld, _u: usize) -> i64 {
    0
}

pub fn turn_rate(w: &EngineWorld, u: usize) -> i64 {
    let Some(def) = usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)) else { return 0 };
    let name = w.cat.name(def.name);
    super::turn_rates::TURN_RATES.iter().find(|(n, _)| *n == name).map_or(0, |(_, rate)| *rate)
}

pub fn easy_mode_tower(_w: &EngineWorld, _u: usize) -> bool {
    false
}
