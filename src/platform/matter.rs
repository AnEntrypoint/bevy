#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matter {
    pub density: f32,
    pub hardness: f32,
    pub keeps_sound: bool,
    pub rings: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    pub center: [f32; 3],
    pub radius: f32,
    pub passable: bool,
    pub matter: Matter,
    pub carrier: Option<(String, [f32; 3])>,
}

pub fn position_of(bodies: &[Body], name: &str) -> Option<[f32; 3]> {
    position_within(bodies, name, 0)
}

fn position_within(bodies: &[Body], name: &str, depth: usize) -> Option<[f32; 3]> {
    if depth > 8 {
        return None;
    }
    let body = bodies.iter().find(|b| b.name == name)?;
    match &body.carrier {
        None => Some(body.center),
        Some((carrier, offset)) => {
            let base = position_within(bodies, carrier, depth + 1)?;
            Some([base[0] + offset[0], base[1] + offset[1], base[2] + offset[2]])
        }
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn first_solid_hit<'a>(bodies: &'a [Body], origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<&'a Body> {
    let mut best: Option<(f32, &Body)> = None;
    for body in bodies.iter().filter(|b| !b.passable) {
        let Some(center) = position_of(bodies, &body.name) else { continue };
        let to = [center[0] - origin[0], center[1] - origin[1], center[2] - origin[2]];
        let t = dot(to, dir);
        if t < 0.0 || t > max {
            continue;
        }
        let closest = [origin[0] + dir[0] * t - center[0], origin[1] + dir[1] * t - center[1], origin[2] + dir[2] * t - center[2]];
        if dot(closest, closest) <= body.radius * body.radius && best.map_or(true, |(bt, _)| t < bt) {
            best = Some((t, body));
        }
    }
    best.map(|(_, b)| b)
}

pub fn rings_on_hit(matter: Matter, speed: f32) -> bool {
    matter.rings && matter.hardness * speed > 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    const STONE: Matter = Matter { density: 2.5, hardness: 0.9, keeps_sound: true, rings: true };
    const GLASS: Matter = Matter { density: 2.5, hardness: 0.8, keeps_sound: false, rings: true };

    fn body(name: &str, center: [f32; 3], passable: bool, matter: Matter) -> Body {
        Body { name: name.to_owned(), center, radius: 1.0, passable, matter, carrier: None }
    }

    #[test]
    fn a_ray_passes_a_passable_thing_and_stops_at_a_solid_one() {
        let bodies = vec![body("mist", [5.0, 0.0, 0.0], true, GLASS), body("wall", [10.0, 0.0, 0.0], false, STONE)];
        let hit = first_solid_hit(&bodies, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 50.0).expect("hits the wall");
        assert_eq!(hit.name, "wall");
        assert!(first_solid_hit(&bodies[..1], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 50.0).is_none());
    }

    #[test]
    fn a_worn_item_follows_its_moving_carrier() {
        let mut bodies = vec![body("hero", [0.0, 0.0, 0.0], false, STONE)];
        bodies.push(Body { name: "shield".to_owned(), center: [0.0; 3], radius: 0.5, passable: true, matter: STONE, carrier: Some(("hero".to_owned(), [0.0, 1.0, 0.0])) });
        assert_eq!(position_of(&bodies, "shield"), Some([0.0, 1.0, 0.0]));
        bodies[0].center = [4.0, 0.0, 2.0];
        assert_eq!(position_of(&bodies, "shield"), Some([4.0, 1.0, 2.0]));
    }

    #[test]
    fn matter_rings_only_when_hard_enough_at_speed() {
        assert!(rings_on_hit(STONE, 1.0));
        assert!(!rings_on_hit(STONE, 0.0));
        assert!(!rings_on_hit(Matter { rings: false, ..STONE }, 9.0));
    }
}
