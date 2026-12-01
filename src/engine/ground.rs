use super::fixed;
use super::data::reader::CELL_MILLI;
use super::refusal::Refusal;
use super::world::EngineWorld;

pub const MAX_GROUND_ITEMS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundItem {
    pub id: u32,
    pub kind: u32,
    pub count: u32,
    pub x: i32,
    pub y: i32,
    pub owner: u8,
}

#[derive(Clone, Debug, Default)]
pub struct GroundState {
    pub items: Vec<GroundItem>,
    pub next: u32,
}

pub fn place_ground_item(w: &mut EngineWorld, item: usize, count: u32, x: i32, y: i32) -> Result<u32, Refusal> {
    if item >= w.cat.items.len() || count == 0 {
        return Err(Refusal::NoItem);
    }
    push_ground(w, item as u32 + 1, count, x, y, 0)
}

pub fn push_ground(w: &mut EngineWorld, kind: u32, count: u32, x: i32, y: i32, owner: u8) -> Result<u32, Refusal> {
    let width = fixed::from_milli(w.grid.w as i32 * CELL_MILLI as i32);
    let height = fixed::from_milli(w.grid.h as i32 * CELL_MILLI as i32);
    if x < 0 || y < 0 || x >= width || y >= height {
        return Err(Refusal::OffGrid);
    }
    if w.ground.items.len() >= MAX_GROUND_ITEMS {
        return Err(Refusal::NoSpawnSlot);
    }
    let id = w.ground.next;
    w.ground.next = w.ground.next.wrapping_add(1);
    w.ground.items.push(GroundItem { id, kind, count, x, y, owner });
    Ok(id)
}

pub fn remove_ground_item(w: &mut EngineWorld, id: u32) -> Result<GroundItem, Refusal> {
    match w.ground.items.iter().position(|g| g.id == id) {
        Some(k) => Ok(w.ground.items.remove(k)),
        None => Err(Refusal::NoItem),
    }
}

pub fn set_ground_item_count(w: &mut EngineWorld, id: u32, count: u32) -> Result<(), Refusal> {
    let Some(k) = w.ground.items.iter().position(|g| g.id == id) else {
        return Err(Refusal::NoItem);
    };
    if count == 0 {
        w.ground.items.remove(k);
    } else {
        w.ground.items[k].count = count;
    }
    Ok(())
}
