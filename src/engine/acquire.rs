use super::data::reader::Catalog;
use super::world::EngineWorld;

const MILLI_PER_GAME_NUM: i64 = 125;
const MILLI_PER_GAME_DEN: i64 = 8;

pub fn acquire_milli(game: i32) -> i32 {
    (game as i64 * MILLI_PER_GAME_NUM / MILLI_PER_GAME_DEN) as i32
}

pub fn per_kind(cat: &Catalog) -> Vec<i32> {
    cat.unit_ext.iter().map(|ext| acquire_milli(ext.acquire as i32)).collect()
}

pub fn acquire_of(w: &EngineWorld, i: usize) -> i32 {
    w.acquire.get(w.type_of[i] as usize).copied().unwrap_or(0)
}

pub fn set_acquire(w: &mut EngineWorld, name: &str, game: u32) -> Result<usize, &'static str> {
    let k = w.cat.unit_index(name).ok_or("unknown unit")?;
    w.cat.unit_ext[k].acquire = game;
    w.acquire[k] = acquire_milli(game as i32);
    Ok(k)
}
