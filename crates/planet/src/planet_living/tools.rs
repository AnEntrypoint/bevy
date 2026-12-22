use super::chart::{Chart, Fine};
use super::ground::GroundPastEdges;
use super::lying;
use super::shapes::{Breeze, Drawn, PlanetShapes, Sight, WoodFace, carried_m};
use std::collections::BTreeSet;
use bevy::math::DVec3;
use jayzee_world::breakage::{Broken, PieceQ};
use jayzee_world::event::Act;
use jayzee_world::place::{BodyKey, Ground, Shape, Shapes, Spot};
use jayzee_world::state::{LivingWorld, is_soft, soft_chunk};
use jayzee_world::walk::edge;
use std::f64::consts::TAU;

pub const REACH_M: f64 = 3.6;
pub const DOUSE_REACH_M: f64 = 6.0;
pub const SWING_MS: f64 = 420.0;
const GROUND_STEP_M: f64 = 0.06;
const BISECTIONS: u32 = 12;
const HOLLOW_STEP_M: f64 = 0.012;
const HOLLOW_MAX_M: f64 = 0.9;
const LONG_MM: f64 = 1_000_000.0;
const DIG_RADIUS_MM: u16 = 420;
const DIG_DEPTH_MM: i16 = 160;
const CHOP_ENERGY: u8 = 60;
const CHART_STRETCH: f64 = 1.45;
const STANDING_ROOT_MM: i32 = 3_000;
const CLEAR_MARGIN_MM: i32 = 600;
const EDGE_SLIP_MM: f64 = 300.0;
const PLUMB: i32 = 4_096;
const LIGHT_RADIUS_MM: u16 = 350;
const LIGHT_POWER: u8 = 255;
const DOUSE_RADIUS_MM: u16 = 900;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Dig,
    Chop,
    Light,
    Douse,
}

pub const TOOLS: [Tool; 4] = [Tool::Dig, Tool::Chop, Tool::Light, Tool::Douse];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub body: BodyKey,
    pub point: [i32; 3],
    pub direction: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub at: Fine,
    pub metres: f64,
    pub contact: Option<Contact>,
}

#[derive(Clone, Copy, Debug)]
struct Ray {
    from: [f64; 3],
    along: [f64; 3],
}

impl Ray {
    fn at(&self, s: f64) -> [f64; 3] {
        [0, 1, 2].map(|k| self.from[k] + self.along[k] * s)
    }

    fn between(from: [i32; 3], to: [i32; 3], long: f64) -> Ray {
        let from = from.map(f64::from);
        Ray { from, along: [0, 1, 2].map(|k| (f64::from(to[k]) - from[k]) / long) }
    }
}

impl Tool {
    pub fn of(index: usize) -> Tool {
        TOOLS.get(index).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn reach_m(self) -> f64 {
        if self == Tool::Douse { DOUSE_REACH_M } else { REACH_M }
    }

    pub fn act(self, aim: &Aim, heap: bool) -> Option<Act> {
        let spot = aim.at.spot();
        match self {
            Tool::Dig => aim.contact.is_none().then_some(Act::Dig { at: spot.place, radius_mm: DIG_RADIUS_MM, depth_mm: if heap { -DIG_DEPTH_MM } else { DIG_DEPTH_MM } }),
            Tool::Chop => {
                let contact = aim.contact?;
                let long = contact.direction.iter().map(|part| part * part).sum::<f64>().sqrt().max(1e-9);
                Some(Act::Strike {
                    body: contact.body,
                    point: contact.point.map(|part| part.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
                    direction: contact.direction.map(|part| libm::round(part / long * 127.0) as i8),
                    energy: CHOP_ENERGY,
                })
            }
            Tool::Light => aim.contact.filter(|contact| !is_soft(contact.body)).map(|_| Act::Ignite { at: spot, radius_mm: LIGHT_RADIUS_MM, power: LIGHT_POWER }),
            Tool::Douse => Some(Act::Douse { at: spot, radius_mm: DOUSE_RADIUS_MM }),
        }
    }

    pub fn miss(self) -> &'static str {
        match self {
            Tool::Dig => "Nothing to dig here. Aim at the ground close to you.",
            Tool::Chop => "Nothing to chop here. Aim at something solid or soft close to you.",
            Tool::Light => "Nothing to light here. Aim at a tree close to you.",
            Tool::Douse => "Nothing to douse here.",
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn crossing(ray: &Ray, [a, b, c]: [[f64; 3]; 3]) -> Option<(f64, [f64; 3])> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let p = cross(ray.along, ac);
    let determinant = dot(ab, p);
    if determinant.abs() < 1e-9 {
        return None;
    }
    let s = sub(ray.from, a);
    let u = dot(s, p) / determinant;
    let q = cross(s, ab);
    let v = dot(ray.along, q) / determinant;
    let at = dot(ac, q) / determinant;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at >= 0.0).then_some((at, [1.0 - u - v, u, v]))
}

fn unturned(yaw_q16: i32, [x, y, z]: [f64; 3]) -> [f64; 3] {
    let turn = f64::from(yaw_q16) * TAU / 65_536.0;
    let (s, c) = (libm::sin(turn), libm::cos(turn));
    [x * c - z * s, y, z * c + x * s]
}

fn rounded(point: [f64; 3]) -> [i32; 3] {
    point.map(|part| libm::floor(part.clamp(-LONG_MM, LONG_MM) + 0.5) as i32)
}

fn plus(a: [f64; 3], b: [f64; 3], share: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| a[k] + b[k] * share)
}

fn nearest_on([a, b, c]: [[f64; 3]; 3], p: [f64; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let normal = cross(ab, ac);
    let area2 = dot(normal, normal);
    if area2 > 1e-9 {
        let v = dot(cross(ap, ac), normal) / area2;
        let w = dot(cross(ab, ap), normal) / area2;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
            return plus(plus(a, ab, v), ac, w);
        }
    }
    let sides = [(a, b), (b, c), (c, a)].map(|(from, to)| {
        let side = sub(to, from);
        let share = (dot(sub(p, from), side) / dot(side, side).max(1e-9)).clamp(0.0, 1.0);
        plus(from, side, share)
    });
    let away = |at: &[f64; 3]| dot(sub(*at, p), sub(*at, p));
    sides.into_iter().min_by(|one, other| away(one).total_cmp(&away(other))).unwrap_or(a)
}

fn settled(shape: &Shape, point: [f64; 3]) -> [f64; 3] {
    let away = |at: &[f64; 3]| dot(sub(*at, point), sub(*at, point));
    let faces = shape.triangles.iter().filter(|triangle| !triangle.leaf).map(|triangle| nearest_on(triangle.corners.map(|corner| corner.map(f64::from)), point));
    faces.min_by(|one, other| away(one).total_cmp(&away(other))).unwrap_or(point)
}

#[derive(Clone, Copy, Debug)]
struct Met {
    metres: f64,
    unbent: [f64; 3],
    inside: Ray,
}

impl Met {
    fn point(&self) -> [f64; 3] {
        plus(self.inside.at(self.metres), self.unbent, 1.0)
    }
}

fn wood(drawn: &Drawn, steady: f64, is_broken: bool, ray: &Ray, reach_m: f64, solid: impl Fn([i32; 3], bool) -> bool) -> Option<Met> {
    let entry = |face: &WoodFace| {
        let carried = face.heights_m.map(|height| carried_m(height) * steady);
        let (metres, shares) = crossing(ray, [0, 1, 2].map(|k| plus(face.corners[k], drawn.push_mm_per_m, carried[k])))?;
        let bent = (0..3).map(|k| shares[k] * carried[k]).sum::<f64>();
        (metres <= reach_m).then(|| Met { metres, unbent: drawn.push_mm_per_m.map(|push| -push * bent), inside: *ray })
    };
    let mut entries: Vec<Met> = drawn.wood.iter().filter_map(entry).collect();
    entries.sort_by(|a, b| a.metres.total_cmp(&b.metres));
    if !is_broken {
        return entries.first().copied();
    }
    entries.into_iter().find_map(|entry| {
        let steps = (HOLLOW_MAX_M / HOLLOW_STEP_M) as u32;
        (0..=steps)
            .map(|step| (step == 0, Met { metres: entry.metres + f64::from(step) * HOLLOW_STEP_M, ..entry }))
            .take_while(|(_, met)| met.metres <= reach_m)
            .find(|(skin, met)| solid(rounded(met.point()), *skin))
            .map(|(_, met)| met)
    })
}

fn steady(pose: &PieceQ) -> f64 {
    let upright = f64::from(pose.swung([0, PLUMB, 0])[1]) / f64::from(PLUMB);
    (upright * 3.0 - 2.0).clamp(0.0, 1.0)
}

fn on_body(shape: &Shape, drawn: &Drawn, broken: Option<&Broken>, tick: u64, ray: &Ray, reach_m: f64) -> Option<Met> {
    let Some(broken) = broken else {
        return wood(drawn, 1.0, false, ray, reach_m, |_, _| true);
    };
    let ends = [rounded(ray.at(0.0)), rounded(ray.at(reach_m))];
    let hits = broken.pieces().iter().filter_map(|piece| {
        let pose = Broken::pose(piece, shape, tick);
        let [from, to] = ends.map(|end| pose.unapply(end));
        let local = Ray::between(from, to, reach_m);
        let whole = |point: [i32; 3]| broken.regions().iter().all(|region| region.cell_at(point).is_none());
        let solid = |point: [i32; 3], skin: bool| piece.keeps(point) && !broken.carved_at(point) && (skin || broken.solid_at(point) || whole(point));
        wood(drawn, steady(&pose), true, &local, reach_m, solid)
    });
    hits.min_by(|a, b| a.metres.total_cmp(&b.metres))
}

fn on_ground(world: &LivingWorld, ground: &dyn Ground, eye: Fine, ray: &Ray, reach_m: f64) -> Option<f64> {
    let under = |s: f64| {
        let [u, height, v] = ray.at(s);
        let place = Fine { face: eye.face, u: eye.u + u, v: eye.v + v, height: 0.0 }.spot().place;
        eye.height + height <= f64::from(world.sand.height_mm(ground, place))
    };
    let steps = (reach_m / GROUND_STEP_M).ceil() as u32;
    let hit = (1..=steps).map(|step| f64::from(step) * GROUND_STEP_M).find(|s| under(*s))?;
    let (mut above, mut below) = (hit - GROUND_STEP_M, hit);
    for _ in 0..BISECTIONS {
        let middle = (above + below) * 0.5;
        if under(middle) { below = middle } else { above = middle }
    }
    Some(below)
}

fn on_own_face(chart: &Chart, face: u8, met: Fine) -> Fine {
    if met.face == face {
        return met;
    }
    let span = f64::from(chart.face_span_mm());
    let seen = chart.locate_on(face, chart.world(met));
    let held = Fine { u: seen.u.clamp(0.0, span), v: seen.v.clamp(0.0, span), ..seen };
    let slip = (held.u - seen.u).abs().max((held.v - seen.v).abs());
    if slip <= EDGE_SLIP_MM { held } else { met }
}

pub fn nearer(chart: &Chart, eye: Fine, gaze: DVec3, hard: Option<Aim>, soft: Option<(BodyKey, [i16; 3], f64)>) -> Option<Aim> {
    let Some((body, point, metres)) = soft.filter(|soft| hard.is_none_or(|hard| soft.2 < hard.metres)) else { return hard };
    let met = chart.world(eye) + gaze * metres;
    let at = chart.locate(met);
    let face = soft_chunk(body).map_or(at.face, |chunk| chunk.face);
    let direction = chart.chart_offset(chart.locate_on(face, met), gaze);
    Some(Aim { at, metres, contact: Some(Contact { body, point: point.map(i32::from), direction }) })
}

pub fn aim(chart: &Chart, world: &LivingWorld, ground: &dyn Ground, shapes: &PlanetShapes, breeze: &Breeze, eye: Fine, gaze: DVec3, reach_m: f64) -> Option<Aim> {
    let ray = Ray { from: [0.0; 3], along: chart.chart_offset(eye, gaze) };
    let at = |s: f64| {
        let [u, height, v] = ray.at(s);
        chart.at_home(eye.moved(u, v).raised(height))
    };
    let floor = on_ground(world, &GroundPastEdges { ground, sand: &world.sand }, eye, &ray, reach_m);
    let mut best = floor.map(|metres| Aim { at: at(metres), metres, contact: None });
    let middle = at(reach_m * 0.5).spot();
    let half_mm = (reach_m * 500.0 * CHART_STRETCH) as i32;
    let mut views = vec![middle];
    views.extend(edge::neighbours(middle.place, lying::LYING_MAX_MM).into_iter().map(|place| Spot { place, ..middle }));
    let mut bodies: BTreeSet<BodyKey> = views.iter().flat_map(|view| shapes.near(view.place, half_mm + STANDING_ROOT_MM)).collect();
    bodies.extend(lying::known_about(world, middle.place).into_iter().filter(|body| world.is_broken(*body)));
    bodies.retain(|body| !views.iter().all(|view| world.is_clear_of(*body, shapes, *view, half_mm + CLEAR_MARGIN_MM)));
    let stands = chart.world(eye);
    for body in bodies {
        let Some(shape) = shapes.shape(body) else { continue };
        let root = Fine::of(shape.root);
        let eye = chart.locate_on(root.face, stands);
        let from = unturned(shape.yaw_q16, [eye.u - root.u, eye.height - root.height, eye.v - root.v]);
        let local = Ray { from, along: unturned(shape.yaw_q16, chart.chart_offset(eye, gaze)) };
        let limit = best.map_or(reach_m, |best| best.metres);
        let held = world.broken(body);
        let broken = held.as_deref().filter(|broken| !broken.regions().is_empty());
        let sight = broken.is_none().then_some(Sight { from: stands, along: gaze, reach_m: limit });
        let Some(drawn) = shapes.drawn(body, breeze, sight) else { continue };
        if let Some(met) = on_body(&shape, &drawn, broken, world.clock.tick, &local, limit) {
            let unbent = met.point();
            let point = if broken.is_some() { unbent } else { settled(&shape, unbent) };
            let [du, rise, dv] = sub(point, met.inside.at(met.metres));
            let contact = Contact { body, point: rounded(point), direction: met.inside.along };
            let at = chart.at_home(on_own_face(chart, root.face, at(met.metres)).moved(du, dv).raised(rise));
            best = Some(Aim { at, metres: met.metres, contact: Some(contact) });
        }
    }
    best
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    pub tool: Tool,
    pub works: u8,
    swung_ms: Option<f64>,
}

impl Hand {
    pub fn swing(&mut self, now_ms: f64) -> bool {
        if self.swung_ms.is_some_and(|swung| now_ms - swung < SWING_MS) {
            return false;
        }
        self.swung_ms = Some(now_ms);
        self.works = self.works.wrapping_add(1);
        true
    }

    pub fn progress(&self, now_ms: f64) -> Option<f64> {
        let share = (now_ms - self.swung_ms?) / SWING_MS;
        (0.0..1.0).contains(&share).then_some(share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_living::shapes::tests::{CHART, calm, one_tree};
    use crate::planet_living::lying::tests::felled;
    use jayzee_world::event::WorldEvent;
    use jayzee_world::material::DRIFTWOOD;
    use jayzee_world::place::{Place, Triangle};
    use jayzee_world::state::{SOFT_TAG, is_sane};
    use jayzee_world::wind::WindQ;

    const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };

    struct Flat;

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            2000
        }
    }

    fn look(world: &LivingWorld, shapes: &PlanetShapes, from: Place, toward: Place, drop_mm: i32) -> Option<Aim> {
        let eye = Fine::of(Spot { place: from, height_mm: 3550 });
        let gaze = CHART.world_offset(eye, [f64::from(toward.u - from.u), f64::from(-drop_mm), f64::from(toward.v - from.v)]).normalize();
        aim(&CHART, world, &Flat, shapes, &calm(), eye, gaze, REACH_M)
    }

    #[test]
    fn a_look_down_meets_the_ground_and_a_look_up_meets_nothing() {
        let world = LivingWorld::new(1);
        let (shapes, _) = one_tree(HERE.moved(500_000, 0), 2000);
        let down = look(&world, &shapes, HERE, HERE.moved(1000, 0), 1550).unwrap();
        assert!((down.at.u - f64::from(HERE.u + 1000)).abs() < 5.0 && (down.at.height - 2000.0).abs() < 5.0, "{down:?}");
        assert_eq!(look(&world, &shapes, HERE, HERE.moved(1000, 0), -900), None);
    }

    #[test]
    fn a_dug_hole_is_met_below_the_old_ground() {
        let mut world = LivingWorld::new(1);
        let (shapes, _) = one_tree(HERE.moved(500_000, 0), 2000);
        for _ in 0..3 {
            world.sand.dig(&Flat, HERE.moved(1000, 0), 600, 300);
        }
        let hole = look(&world, &shapes, HERE, HERE.moved(1000, 0), 1700).unwrap();
        assert!(hole.at.height < 1700.0, "{hole:?}");
    }

    #[test]
    fn a_trunk_in_front_of_the_ground_is_struck_at_its_face() {
        let world = LivingWorld::new(1);
        let (shapes, key) = one_tree(HERE, 2000);
        let from = HERE.moved(0, -2000);
        let seen = look(&world, &shapes, from, HERE, 600).unwrap();
        let contact = seen.contact.expect("the trunk");
        assert_eq!(contact.body, key);
        assert!((seen.metres - 2.0).abs() < 0.35, "{}", seen.metres);
        let Some(Act::Strike { body, direction, point, .. }) = Tool::Chop.act(&seen, false) else { panic!("a strike") };
        assert_eq!(body, key);
        assert!(direction[2] > 100, "{direction:?}");
        assert!(point[1] > 500 && point[1] < 1500, "{point:?}");
        assert_eq!(Tool::Dig.act(&seen, false), None);
    }

    #[test]
    fn a_trunk_and_the_ground_past_a_face_edge_are_met_on_their_own_face() {
        let world = LivingWorld::new(1);
        let root = Place { face: 4, u: 1_000, v: 52_000_000 };
        let (shapes, key) = one_tree(root, 2000);
        let from = edge::neighbours(root.moved(-2_000, 0), 0)[0];
        let eye = Fine::of(Spot { place: from, height_mm: 3550 });
        let toward = CHART.world(Fine::of(Spot { place: root, height_mm: 2900 })) - CHART.world(eye);
        let struck = aim(&CHART, &world, &Flat, &shapes, &calm(), eye, toward.normalize(), REACH_M).unwrap();
        assert_eq!(struck.contact.map(|contact| contact.body), Some(key));
        let beside = CHART.world(Fine::of(Spot { place: root.moved(0, 1_500), height_mm: 2000 })) - CHART.world(eye);
        let ground = aim(&CHART, &world, &Flat, &shapes, &calm(), eye, beside.normalize(), REACH_M).unwrap();
        assert_eq!((ground.contact, ground.at.face), (None, 4));
        assert!(ground.at.spot().place.distance2(&root.moved(0, 1_500)) < 400, "{ground:?}");
    }

    #[test]
    fn a_soft_thing_is_struck_by_the_ordinary_strike_only_when_it_is_the_nearest() {
        let chunk = HERE.chunk();
        let body = BodyKey(SOFT_TAG << 56 | u64::from(chunk.face) << 48 | (chunk.i as u64) << 32 | (chunk.j as u64) << 16 | 2);
        let eye = Fine::of(Spot { place: HERE, height_mm: 3_550 });
        let gaze = CHART.world_offset(eye, [0.0, 0.0, 1_000.0]).normalize();
        let soft = Some((body, [10, 900, -40], 2.0));
        let wall = |metres| Some(Aim { at: eye, metres, contact: None });
        let struck = nearer(&CHART, eye, gaze, wall(2.5), soft).unwrap();
        let act = Tool::Chop.act(&struck, false).unwrap();
        let Act::Strike { body: hit, point, direction, .. } = act else { panic!("a strike") };
        assert_eq!((hit, point), (body, [10, 900, -40]));
        assert!(is_sane(&act) && direction[2] > 120, "{direction:?}");
        assert!((CHART.world(struck.at) - CHART.world(eye)).length() > 1.99);
        assert_eq!((Tool::Light.act(&struck, false), Tool::Dig.act(&struck, false)), (None, None));
        assert_eq!(nearer(&CHART, eye, gaze, wall(1.5), soft), wall(1.5));
        assert_eq!(nearer(&CHART, eye, gaze, None, None), None);
    }

    #[test]
    fn a_lying_trunk_is_met_where_it_lies_and_is_not_decoded_from_afar() {
        let (mut world, shapes, body) = felled();
        for _ in 0..400 {
            world.step(&[], &Flat, &shapes);
        }
        assert_eq!(world.resting(), 1);
        let before = world.decodes();
        for step in 0..30 {
            let from = HERE.moved(15_000, step * 100);
            assert_eq!(look(&world, &shapes, from, from.moved(1_000, 0), 1_550).unwrap().contact, None);
        }
        assert_eq!(world.decodes(), before);
        let struck = (0..24).filter(|heading| {
            let turn = f64::from(*heading) * TAU / 24.0;
            let ring = |mm: f64| HERE.moved((libm::cos(turn) * mm) as i32, (libm::sin(turn) * mm) as i32);
            look(&world, &shapes, ring(4_000.0), ring(4_800.0), 1_400).and_then(|aim| aim.contact).is_some_and(|contact| contact.body == body)
        });
        let count = struck.count();
        assert!((1..=8).contains(&count), "{count} of 24 looks met the trunk");
    }

    fn bar(low: [i32; 3], high: [i32; 3]) -> Vec<Triangle> {
        let at = |n: usize| [0, 1, 2].map(|k| if n >> k & 1 == 1 { high[k] } else { low[k] });
        let sides = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).map(|t| Triangle { corners: t.map(at), leaf: false }).collect()
    }

    #[test]
    fn a_trunk_beside_its_cut_limb_is_met_at_its_own_face() {
        let triangles: Vec<Triangle> = bar([-1200, 0, -100], [1200, 200, 100]).into_iter().chain(bar([-100, 60, 130], [200, 130, 190])).collect();
        let shape = Shape { material: DRIFTWOOD, root: Spot { place: HERE, height_mm: 2000 }, yaw_q16: 0, triangles: triangles.into() };
        let mut broken = Broken::new(BodyKey(7), DRIFTWOOD);
        let blow = broken.strike(&shape, None, [50, 130, 160], [0, -127, 0], 60, 0, WindQ::default()).expect("the limb");
        assert!(blow.removed > 0 && broken.regions()[0].cell_at([50, 190, 50]).is_some(), "the grid of the limb does not reach the trunk");
        let ray = Ray::between([50, 1500, 50], [50, -100, 50], 1.6);
        let wood = shape.triangles.iter().map(|triangle| WoodFace { corners: triangle.corners.map(|corner| corner.map(f64::from)), heights_m: [0.0; 3] }).collect();
        let drawn = Drawn { wood, push_mm_per_m: [0.0; 3] };
        let metres = on_body(&shape, &drawn, Some(&broken), 0, &ray, 1.6).expect("the trunk").metres;
        assert!((metres - 1.3).abs() < 0.02, "{metres}");
    }

    #[test]
    fn a_torch_held_just_past_an_edge_acts_on_the_face_its_trunk_grows_on() {
        let past = |mm: i32| CHART.at_home(Fine { face: 4, u: f64::from(-mm), v: 52_000_000.0, height: 2_500.0 });
        let held = on_own_face(&CHART, 4, past(120));
        assert!(held.face == 4 && held.u == 0.0 && (held.v - 52_000_000.0).abs() < 3.0, "{held:?}");
        assert!(CHART.contains(held.spot().place));
        assert_eq!(on_own_face(&CHART, 4, past(2_000)), past(2_000));
    }

    #[test]
    fn a_tree_behind_the_ground_point_is_not_struck() {
        let world = LivingWorld::new(1);
        let (shapes, _) = one_tree(HERE.moved(0, 1500), 2000);
        let seen = look(&world, &shapes, HERE.moved(0, -1000), HERE, 1550).unwrap();
        assert_eq!(seen.contact, None);
        assert!(matches!(Tool::Dig.act(&seen, true), Some(Act::Dig { depth_mm, .. }) if depth_mm < 0));
    }

    #[test]
    fn every_tool_act_fits_the_wire() {
        let world = LivingWorld::new(1);
        let (shapes, _) = one_tree(HERE, 2000);
        let seen = look(&world, &shapes, HERE.moved(0, -2000), HERE, 600).unwrap();
        for tool in [Tool::Chop, Tool::Light, Tool::Douse] {
            assert!(jayzee_world::state::is_sane(&tool.act(&seen, false).unwrap()));
            let event = WorldEvent { tick: 1, actor: 2, seq: 3, act: tool.act(&seen, false).unwrap() };
            let mut bytes = Vec::new();
            event.encode(&mut bytes);
            assert_eq!(WorldEvent::decode(&mut bytes.as_slice()), Some(event));
        }
    }

    #[test]
    fn a_held_button_swings_once_per_swing() {
        let mut hand = Hand::default();
        let swings = (0..100).filter(|step| hand.swing(f64::from(*step) * 21.0)).count();
        assert_eq!(swings, 5);
        assert_eq!(hand.works, 5);
    }
}
