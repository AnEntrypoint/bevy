use super::data::types::Prop;
use super::data::reader::CELL_MILLI;
use super::refusal::Refusal;
use super::world::EngineWorld;

pub fn place_prop(w: &mut EngineWorld, d: Prop) -> Result<(), Refusal> {
    let width = w.grid.w as i64 * CELL_MILLI as i64;
    let height = w.grid.h as i64 * CELL_MILLI as i64;
    if d.kind as usize >= w.cat.names.prop_kinds.len()
        || !(0..1000).contains(&d.rotation)
        || d.x < 0
        || d.y < 0
        || d.x as i64 >= width
        || d.y as i64 >= height
    {
        return Err(Refusal::OffGrid);
    }
    if w.props.iter().any(|e| e.id == d.id) {
        return Err(Refusal::DuplicateProp);
    }
    w.props.push(d);
    Ok(())
}

pub fn remove_prop(w: &mut EngineWorld, id: u32) -> Result<Prop, Refusal> {
    match w.props.iter().position(|e| e.id == id) {
        Some(k) => Ok(w.props.remove(k)),
        None => Err(Refusal::NoProp),
    }
}
