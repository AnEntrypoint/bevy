use crate::engine::data::types::Unit;
use crate::engine::world::EngineWorld;

pub struct Info {
    pub index: usize,
    pub name: String,
    pub worker: bool,
    pub structure: bool,
    pub flying: bool,
    pub product: Option<usize>,
    pub cost: i32,
    pub gas: i32,
    pub build_ticks: i32,
    pub capacity: i64,
    pub capacity_provided: i64,
    pub radius_q16: i64,
    pub rally_x_q16: i64,
    pub rally_y_q16: i64,
    pub size: i64,
    pub transport: i64,
    pub resource: u8,
}

pub fn def_of(w: &EngineWorld, kind: usize) -> Option<&Unit> {
    w.cat.units.get(kind)
}

pub fn of_kind(w: &EngineWorld, kind: usize) -> Option<Info> {
    let def = def_of(w, kind)?;
    let ext = w.cat.unit_ext.get(kind).copied().unwrap_or_default();
    let product = def.product_index().filter(|&p| p < w.cat.units.len());
    Some(Info {
        index: kind,
        name: w.cat.name(def.name).to_owned(),
        worker: def.is_worker(),
        structure: def.is_structure(),
        flying: def.is_air(),
        product,
        cost: def.resource_a,
        gas: def.gas,
        build_ticks: def.build_ticks,
        capacity: i64::from(def.capacity),
        capacity_provided: i64::from(ext.capacity_provided),
        radius_q16: i64::from(def.radius) * 65_536 / 1000,
        rally_x_q16: i64::from(ext.rally_x) * 65_536 / 1000,
        rally_y_q16: i64::from(ext.rally_y) * 65_536 / 1000,
        size: i64::from(ext.size),
        transport: i64::from(ext.transport),
        resource: def.resource_kind,
    })
}

pub fn of_unit(w: &EngineWorld, u: usize) -> Option<Info> {
    usize::try_from(w.type_of[u]).ok().and_then(|k| of_kind(w, k))
}
