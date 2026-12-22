use jayzee_engine::world::EngineWorld;

const BLIND_MISS_Q16: i64 = 11141;

pub fn blind_miss(w: &EngineWorld, u: usize) -> i64 {
    if w.counter(u, "blind_until") > i64::from(w.ticks) {
        BLIND_MISS_Q16
    } else {
        0
    }
}
