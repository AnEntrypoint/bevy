use std::collections::BTreeMap;

use crate::worldfolder::{parse_things, Room, Thing, WorldError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Num,
    Bool,
    Vec3,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f32),
    Bool(bool),
    Vec3([f32; 3]),
    Text(String),
}

pub fn builtin_schema() -> BTreeMap<&'static str, Kind> {
    BTreeMap::from([
        ("at", Kind::Vec3),
        ("size", Kind::Num),
        ("rotation", Kind::Num),
        ("color", Kind::Text),
        ("velocity", Kind::Vec3),
        ("ends", Kind::Num),
        ("camera", Kind::Bool),
        ("player", Kind::Bool),
        ("place", Kind::Text),
        ("scope", Kind::Text),
        ("owner", Kind::Text),
        ("held", Kind::Bool),
    ])
}

pub fn parse_value(kind: Kind, raw: &str) -> Result<Value, String> {
    match kind {
        Kind::Num => raw.trim().parse::<f32>().map(Value::Num).map_err(|_| format!("not a number: {raw}")),
        Kind::Bool => match raw.trim() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(format!("not a bool: {raw}")),
        },
        Kind::Vec3 => {
            let parts = raw
                .split(',')
                .map(|p| p.trim().parse::<f32>())
                .collect::<Result<Vec<f32>, _>>()
                .map_err(|_| format!("not a vector: {raw}"))?;
            match parts.as_slice() {
                [x, y, z] => Ok(Value::Vec3([*x, *y, *z])),
                _ => Err(format!("a vector needs three parts: {raw}")),
            }
        }
        Kind::Text => Ok(Value::Text(raw.to_owned())),
    }
}

pub fn typed(thing: &Thing) -> Result<BTreeMap<String, Value>, String> {
    let schema = builtin_schema();
    thing
        .props
        .iter()
        .map(|(k, raw)| {
            let kind = schema.get(k.as_str()).copied().unwrap_or(Kind::Text);
            parse_value(kind, raw).map(|v| (k.clone(), v)).map_err(|e| format!("{}: {e}", thing.id))
        })
        .collect()
}

pub fn apply_starts(thing: &mut Thing, starts: &[(&str, &str)]) {
    for (k, v) in starts {
        thing.props.entry((*k).to_owned()).or_insert_with(|| (*v).to_owned());
    }
}

pub fn tool_list(world_yml: &str) -> Vec<String> {
    let mut in_tools = false;
    let mut out = Vec::new();
    for raw in world_yml.lines() {
        let trimmed = raw.trim();
        if trimmed == "tools:" {
            in_tools = true;
            continue;
        }
        if in_tools {
            if let Some(name) = trimmed.strip_prefix("- ") {
                out.push(name.trim().to_owned());
            } else if !trimmed.is_empty() && !raw.starts_with(' ') {
                in_tools = false;
            }
        }
    }
    out
}

fn vec_prop(t: &Thing, key: &str) -> [f32; 3] {
    match t.props.get(key).and_then(|raw| parse_value(Kind::Vec3, raw).ok()) {
        Some(Value::Vec3(v)) => v,
        _ => [0.0; 3],
    }
}

fn set_vec(t: &mut Thing, key: &str, v: [f32; 3]) {
    t.props.insert(key.to_owned(), format!("{},{},{}", v[0], v[1], v[2]));
}

pub type Tool = fn(&mut Thing, u64);

fn gravity(t: &mut Thing, _tick: u64) {
    if t.props.contains_key("velocity") {
        let mut v = vec_prop(t, "velocity");
        v[1] -= 0.5;
        set_vec(t, "velocity", v);
    }
}

fn drift(t: &mut Thing, _tick: u64) {
    if t.props.contains_key("at") && t.props.contains_key("velocity") {
        let v = vec_prop(t, "velocity");
        let p = vec_prop(t, "at");
        set_vec(t, "at", [p[0] + v[0], p[1] + v[1], p[2] + v[2]]);
    }
}

pub fn registry() -> BTreeMap<&'static str, Tool> {
    BTreeMap::from([("gravity", gravity as Tool), ("drift", drift as Tool)])
}

pub fn run_step(things: &mut BTreeMap<String, Thing>, tools: &[String], tick: u64) -> Result<(), String> {
    let reg = registry();
    for name in tools {
        let tool = reg.get(name.as_str()).ok_or_else(|| format!("unknown tool {name}"))?;
        for thing in things.values_mut() {
            tool(thing, tick);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Place {
    pub fn contains(&self, at: [f32; 3]) -> bool {
        (0..3).all(|i| at[i] >= self.min[i] && at[i] <= self.max[i])
    }
}

pub fn things_in(things: &BTreeMap<String, Thing>, place: &Place) -> Vec<String> {
    things
        .values()
        .filter(|t| t.props.contains_key("at") && place.contains(vec_prop(t, "at")))
        .map(|t| t.id.clone())
        .collect()
}

pub fn scope_of(t: &Thing) -> &str {
    t.props.get("scope").map(String::as_str).unwrap_or("shared")
}

pub fn visible_to(t: &Thing, player: &str) -> bool {
    match scope_of(t) {
        "shared" => true,
        "player" | "private" => t.props.get("owner").map(String::as_str) == Some(player),
        _ => false,
    }
}

pub fn view_for(things: &BTreeMap<String, Thing>, player: &str) -> Vec<String> {
    things.values().filter(|t| visible_to(t, player)).map(|t| t.id.clone()).collect()
}

pub fn build_room(template: &str, max_players: usize) -> Result<Room, WorldError> {
    parse_things(template)?;
    Ok(Room::new(template, max_players))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "thing crate\n  at = 1,0,0\n  velocity = 0,2,0\n  scope = shared\nend\n\nthing coin\n  at = 9,0,0\n  scope = private\n  owner = ana\nend\n\nthing note\n  at = 2,0,0\n  scope = player\n  owner = ben\nend\n";

    fn things() -> BTreeMap<String, Thing> {
        parse_things(WORLD).unwrap()
    }

    #[test]
    fn typed_props_follow_the_builtin_schema() {
        let t = things();
        let typed_crate = typed(&t["crate"]).unwrap();
        assert_eq!(typed_crate["velocity"], Value::Vec3([0.0, 2.0, 0.0]));
        let mut bad = t["crate"].clone();
        bad.props.insert("size".to_owned(), "big".to_owned());
        assert!(typed(&bad).is_err());
        assert_eq!(parse_value(Kind::Bool, "true"), Ok(Value::Bool(true)));
        assert!(parse_value(Kind::Vec3, "1,2").is_err());
    }

    #[test]
    fn starts_fill_only_the_missing_properties() {
        let mut t = things().remove("crate").unwrap();
        apply_starts(&mut t, &[("size", "1"), ("color", "grey")]);
        assert_eq!(t.props["size"], "1");
        assert_eq!(t.props["color"], "grey");
        assert_eq!(t.props["at"], "1,0,0", "existing values are kept");
    }

    #[test]
    fn the_tool_list_is_read_in_order_and_the_step_runs_it_in_that_order() {
        let yml = "name: demo\ntools:\n  - drift\n  - gravity\nengine: 7\n";
        assert_eq!(tool_list(yml), vec!["drift".to_owned(), "gravity".to_owned()]);
        let mut a = things();
        run_step(&mut a, &["drift".to_owned(), "gravity".to_owned()], 1).unwrap();
        let mut b = things();
        run_step(&mut b, &["gravity".to_owned(), "drift".to_owned()], 1).unwrap();
        assert_ne!(a["crate"].props["at"], b["crate"].props["at"], "the order of tools changes the result");
        assert_eq!(a["crate"].props["at"], "1,2,0");
        assert_eq!(b["crate"].props["at"], "1,1.5,0");
        assert!(run_step(&mut a, &["teleport".to_owned()], 2).is_err());
    }

    #[test]
    fn places_hold_the_things_whose_at_is_inside_their_space() {
        let t = things();
        let room = Place { name: "hall".to_owned(), min: [0.0, -1.0, -1.0], max: [5.0, 1.0, 1.0] };
        assert_eq!(things_in(&t, &room), vec!["crate".to_owned(), "note".to_owned()]);
        assert!(!room.contains([6.0, 0.0, 0.0]));
    }

    #[test]
    fn per_player_and_private_blocks_are_seen_only_by_their_owner() {
        let t = things();
        assert_eq!(view_for(&t, "ana"), vec!["coin".to_owned(), "crate".to_owned()]);
        assert_eq!(view_for(&t, "ben"), vec!["crate".to_owned(), "note".to_owned()]);
        assert!(!visible_to(&t["coin"], "ben"));
    }

    #[test]
    fn a_build_room_is_made_from_a_valid_template_and_keeps_its_limit() {
        let mut room = build_room(WORLD, 2).expect("template parses");
        room.join("ana").unwrap();
        room.join("ben").unwrap();
        assert!(room.join("cy").is_err());
        assert!(build_room("thing x\n", 2).is_err());
    }
}
