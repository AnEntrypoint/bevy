pub mod edge;

use crate::breakage::fixed::{to_local, turned};
use crate::breakage::{Broken, PieceQ};
use crate::flood;
use crate::place::{BodyKey, Ground, Place, Shape, Shapes, Spot};
use crate::sand::OFF_FACE_MM;
use crate::state::LivingWorld;
use edge::Lens;

pub const RADIUS_MM: i32 = 220;
pub const KNEE_MM: i32 = 280;
pub const EYE_MM: i32 = 1550;
pub const TALL_MM: i32 = 1700;
pub const WALK_MM_S: i32 = 3000;
pub const SWIM_MM_S: i32 = 1300;
pub const FLOAT_MM: i32 = 1350;
pub const JUMP_MM_S: i32 = 3000;
const WADE_MM: i32 = 1250;
const AFLOAT_MM: i32 = 900;
const GRAVITY_MM_S: i32 = 613;
const FALL_MAX_MM_S: i32 = 20_000;
const SINK_MAX_MM_S: i32 = 1500;
const SLIDE_MM_S: i32 = 400;
const TICKS: i32 = 16;
const SUBSTEP_MM: i32 = 100;
const PROBE_MM: i32 = 250;
const CLIMB_TENTHS: i32 = 12;
const STANDING_REACH_MM: i32 = 3000;
pub const LYING_REACH_MM: i32 = 30_000;
const CULL_SLACK_MM: i32 = 16;
const BODY_MARGIN_MM: i32 = RADIUS_MM + 40;
const HEIGHT_MARGIN_MM: i32 = 1600;
const SKIN_MM: i32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walker {
    pub spot: Spot,
    pub velocity: [i32; 3],
    pub yaw_q16: i32,
    pub grounded: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub along: [i32; 2],
    pub yaw_q16: i32,
    pub jump: bool,
}

type Solid = [[i32; 3]; 3];

fn length(x: i32, z: i32) -> i32 {
    (i64::from(x) * i64::from(x) + i64::from(z) * i64::from(z)).isqrt() as i32
}

fn approach(from: i32, to: i32, share: i32) -> i32 {
    let gap = to - from;
    if gap.abs() <= share { to } else { from + gap / share }
}

fn heading(wish: &Wish) -> [i32; 2] {
    let [u, v] = wish.along.map(|a| a.clamp(-1024, 1024));
    let long = length(u, v);
    if long > 1024 { [u * 1024 / long, v * 1024 / long] } else { [u, v] }
}

fn slab(solid: &Solid, low: i32, high: i32) -> ([[i32; 2]; 5], usize) {
    let mut points = [[0; 3]; 5];
    points[..3].copy_from_slice(solid);
    let mut count = 3;
    for (limit, side) in [(low, 1), (high, -1)] {
        let mut kept = [[0; 3]; 5];
        let mut size = 0;
        for k in 0..count {
            let (a, b) = (points[k], points[(k + 1) % count]);
            let (da, db) = ((a[1] - limit) * side, (b[1] - limit) * side);
            if da >= 0 {
                kept[size] = a;
                size += 1;
            }
            if (da >= 0) != (db >= 0) {
                let cut = |axis: usize| a[axis] + (i64::from(b[axis] - a[axis]) * i64::from(da) / i64::from(da - db)) as i32;
                kept[size] = [cut(0), limit, cut(2)];
                size += 1;
            }
        }
        points = kept;
        count = size;
    }
    (points.map(|p| [p[0], p[2]]), count)
}

fn turn_of(a: [i32; 2], b: [i32; 2], p: [i32; 2]) -> i64 {
    i64::from(b[0] - a[0]) * i64::from(p[1] - a[1]) - i64::from(b[1] - a[1]) * i64::from(p[0] - a[0])
}

fn covers(points: &[[i32; 2]], p: [i32; 2]) -> bool {
    let (mut left, mut right) = (false, false);
    for (k, &a) in points.iter().enumerate() {
        let side = turn_of(a, points[(k + 1) % points.len()], p);
        left |= side > 0;
        right |= side < 0;
    }
    left != right
}

fn nearest(points: &[[i32; 2]], p: [i32; 2]) -> ([i32; 2], i64) {
    let mut best = (p, i64::MAX);
    for (k, &a) in points.iter().enumerate() {
        let b = points[(k + 1) % points.len()];
        let (du, dv) = (i64::from(b[0] - a[0]), i64::from(b[1] - a[1]));
        let whole = du * du + dv * dv;
        let part = (du * i64::from(p[0] - a[0]) + dv * i64::from(p[1] - a[1])).clamp(0, whole);
        let share = |d: i64| if whole == 0 { 0 } else { (d * part / whole) as i32 };
        let on = [a[0] + share(du), a[1] + share(dv)];
        let (gu, gv) = (i64::from(p[0] - on[0]), i64::from(p[1] - on[1]));
        let gap = gu * gu + gv * gv;
        if gap < best.1 {
            best = (on, gap);
        }
    }
    best
}

fn overlap(solids: &[Solid], p: [i32; 2], feet: i32) -> (i32, Option<[i32; 2]>) {
    let mut worst = (0, None);
    for solid in solids {
        let outside = |axis: usize, at: i32| solid.iter().all(|c| c[axis] > at + RADIUS_MM) || solid.iter().all(|c| c[axis] < at - RADIUS_MM);
        if outside(0, p[0]) || outside(2, p[1]) {
            continue;
        }
        let (points, count) = slab(solid, feet + KNEE_MM, feet + TALL_MM);
        if count == 0 {
            continue;
        }
        let points = &points[..count];
        if covers(points, p) {
            return (RADIUS_MM, None);
        }
        let (on, gap) = nearest(points, p);
        let depth = RADIUS_MM - gap.isqrt().min(i64::from(RADIUS_MM)) as i32;
        if depth > worst.0 {
            worst = (depth, (gap > 0).then_some(on));
        }
    }
    worst
}

fn pushed(solids: &[Solid], mut p: [i32; 2], feet: i32) -> ([i32; 2], i32) {
    for _ in 0..4 {
        let (depth, from) = overlap(solids, p, feet);
        let Some(on) = from else { return (p, depth) };
        let (gu, gv) = (p[0] - on[0], p[1] - on[1]);
        let gap = length(gu, gv).max(1);
        p = [on[0] + gu * (RADIUS_MM + SKIN_MM) / gap, on[1] + gv * (RADIUS_MM + SKIN_MM) / gap];
    }
    (p, overlap(solids, p, feet).0)
}

fn tread(solids: &[Solid], p: [i32; 2], feet: i32) -> Option<i32> {
    let mut top = None;
    for solid in solids {
        let [a, b, c] = solid.map(|q| [q[0], q[2]]);
        let whole = turn_of(a, b, c);
        if whole == 0 || !covers(&[a, b, c], p) {
            continue;
        }
        let (wa, wb, wc) = (turn_of(b, c, p), turn_of(c, a, p), turn_of(a, b, p));
        let height = ((wa * i64::from(solid[0][1]) + wb * i64::from(solid[1][1]) + wc * i64::from(solid[2][1])) / whole) as i32;
        if height <= feet + KNEE_MM {
            top = top.max(Some(height));
        }
    }
    top
}

struct View {
    here: Spot,
    back: Option<Lens>,
}

fn views(start: Spot) -> Vec<View> {
    let across = |place: Place| View { here: Spot { place, ..start }, back: Lens::new(place, start.place.face) };
    let beyond = edge::neighbours(start.place, LYING_REACH_MM).into_iter().map(across).filter(|view| view.back.is_some());
    std::iter::once(View { here: start, back: None }).chain(beyond).collect()
}

fn cull_mm(reach: i32) -> i32 {
    length(length(reach, reach), TALL_MM / 2 + HEIGHT_MARGIN_MM) + CULL_SLACK_MM
}

fn collect(broken: Option<&Broken>, shape: &Shape, view: &View, tick: u64, reach: i32, found: &mut Vec<Solid>) {
    let Some([x, y, z]) = to_local(shape, view.here) else { return };
    let low = [x - reach, y - HEIGHT_MARGIN_MM, z - reach];
    let high = [x + reach, y + TALL_MM + HEIGHT_MARGIN_MM, z + reach];
    let poses = broken.map(|b| b.poses(tick)).unwrap_or_default();
    let centre = [x, y + TALL_MM / 2, z];
    let centres = if poses.is_empty() { vec![centre] } else { poses.iter().map(|pose| pose.unapply(centre)).collect() };
    let around = cull_mm(reach);
    let may_meet = |corners: &[[i32; 3]; 3]| {
        let meets = |c: &[i32; 3], k: usize| corners.iter().any(|p| p[k] >= c[k] - around) && corners.iter().any(|p| p[k] <= c[k] + around);
        centres.iter().any(|c| (0..3).all(|k| meets(c, k)))
    };
    for triangle in shape.triangles.iter().filter(|t| !t.leaf && may_meet(&t.corners)) {
        let mut corners = triangle.corners;
        let middle = [0, 1, 2].map(|k| (corners[0][k] + corners[1][k] + corners[2][k]) / 3);
        if let Some(broken) = broken.filter(|_| poses.iter().any(|p| *p != PieceQ::STILL)) {
            corners = corners.map(|corner| poses[broken.piece_at(middle)].apply(corner));
        }
        let apart = (0..3).any(|k| corners.iter().all(|c| c[k] < low[k]) || corners.iter().all(|c| c[k] > high[k]));
        if apart || broken.is_some_and(|b| b.carved_at(middle)) {
            continue;
        }
        found.push(corners.map(|corner| {
            let away = turned(shape.yaw_q16, [corner[0] - x, corner[2] - z]);
            let [u, v] = view.back.map_or(away, |lens| lens.carry(away));
            [u, corner[1] - y, v]
        }));
    }
}

fn solids_near(world: &LivingWorld, shapes: &dyn Shapes, start: Spot, travel: i32) -> Vec<Solid> {
    let views = views(start);
    let mut bodies = Vec::new();
    for view in &views {
        bodies.extend(shapes.near(view.here.place, STANDING_REACH_MM));
    }
    let reach = i64::from(LYING_REACH_MM);
    let about = |root: Place| views.iter().any(|view| view.here.place.distance2(&root) <= reach * reach);
    bodies.extend(world.bodies().filter(|(body, root)| about(*root) && world.has_fallen(*body)).map(|(body, _)| body));
    bodies.sort_unstable();
    bodies.dedup();
    let reach = 2 * (BODY_MARGIN_MM + travel);
    let middle = |here: Spot| Spot { height_mm: here.height_mm + TALL_MM / 2, ..here };
    let clear = |body: BodyKey| views.iter().all(|view| world.is_clear_of(body, shapes, middle(view.here), cull_mm(reach)));
    let mut found = Vec::new();
    for body in bodies {
        if clear(body) {
            continue;
        }
        let Some(shape) = shapes.shape(body) else { continue };
        if let Some(view) = views.iter().find(|view| view.here.place.face == shape.root.place.face) {
            collect(world.broken(body).as_deref(), &shape, view, world.clock.tick, reach, &mut found);
        }
    }
    found
}

struct Path<'a> {
    world: &'a LivingWorld,
    ground: &'a dyn Ground,
    start: Spot,
    solids: Vec<Solid>,
}

struct Footing {
    at: [i32; 2],
    stand: i32,
}

impl Path<'_> {
    fn place(&self, p: [i32; 2]) -> Place {
        self.start.place.moved(p[0], p[1])
    }

    fn floor(&self, p: [i32; 2]) -> Option<i32> {
        match self.world.sand.height_mm(self.ground, self.place(p)) {
            OFF_FACE_MM => None,
            height => Some(height - self.start.height_mm),
        }
    }

    fn enter(&self, from: [i32; 2], to: [i32; 2], feet: i32, walking: bool) -> Option<Footing> {
        let (at, depth) = pushed(&self.solids, to, feet);
        if depth > SKIN_MM && depth > overlap(&self.solids, from, feet).0 {
            return None;
        }
        let floor = self.floor(at)?;
        let stand = tread(&self.solids, at, feet).map_or(floor, |top| top.max(floor));
        let rise = stand - feet;
        if rise > KNEE_MM {
            return None;
        }
        let run = length(at[0] - from[0], at[1] - from[1]);
        if walking && stand == floor && rise * 10 > run * CLIMB_TENTHS + 40 {
            let beyond = |axis: usize| at[axis] + (at[axis] - from[axis]) * PROBE_MM / run.max(1);
            if self.floor([beyond(0), beyond(1)]).is_none_or(|top| top > stand + 60) {
                return None;
            }
        }
        Some(Footing { at, stand })
    }

    fn downhill(&self, p: [i32; 2], here: i32) -> [i32; 2] {
        let half = PROBE_MM / 2;
        let side = |du: i32, dv: i32| self.floor([p[0] + du, p[1] + dv]).unwrap_or(here);
        let (u, v) = (side(-half, 0) - side(half, 0), side(0, -half) - side(0, half));
        let steep = length(u, v);
        if steep * 10 <= PROBE_MM * CLIMB_TENTHS { [0, 0] } else { [u * SLIDE_MM_S / steep, v * SLIDE_MM_S / steep] }
    }
}

pub fn step(walker: &mut Walker, wish: Wish, world: &LivingWorld, ground: &dyn Ground, shapes: &dyn Shapes) {
    walker.yaw_q16 = wish.yaw_q16 & 0xffff;
    let start = walker.spot;
    let mut path = Path { world, ground, start, solids: Vec::new() };
    let Some(bed) = path.floor([0, 0]) else {
        walker.velocity = [0; 3];
        return;
    };
    let surface = flood::surface_mm(world, ground, start.place).map(|s| s - start.height_mm);
    let deep = surface.unwrap_or(0).max(0);
    let lifts_at = if walker.grounded { WADE_MM } else { AFLOAT_MM };
    let afloat = deep >= lifts_at && deep - bed >= AFLOAT_MM;
    let mut walking = walker.grounded && !afloat;

    let [along_u, along_v] = heading(&wish);
    let mut speed = if afloat { SWIM_MM_S } else { WALK_MM_S - (WALK_MM_S - SWIM_MM_S) * deep.min(WADE_MM) / WADE_MM };
    if walking {
        let ahead = path.floor([along_u * PROBE_MM / 1024, along_v * PROBE_MM / 1024]).unwrap_or(bed);
        speed = speed * PROBE_MM / (PROBE_MM + (ahead - bed).clamp(0, PROBE_MM * 2));
    }
    let share = if walking { 2 } else if afloat { 6 } else { 12 };
    let [mut vu, mut vy, mut vv] = walker.velocity;
    vu = approach(vu, along_u * speed / 1024, share);
    vv = approach(vv, along_v * speed / 1024, share);
    if afloat {
        vy = ((deep - FLOAT_MM) * 8).clamp(-SINK_MAX_MM_S, SINK_MAX_MM_S);
    } else if walking {
        let [slide_u, slide_v] = path.downhill([0, 0], bed);
        vu += slide_u;
        vv += slide_v;
        vy = 0;
        if wish.jump {
            vy = JUMP_MM_S;
            walking = false;
        }
    } else {
        vy = (vy - GRAVITY_MM_S).max(if deep > 0 { -SINK_MAX_MM_S } else { -FALL_MAX_MM_S });
    }

    let (du, dv) = (vu / TICKS, vv / TICKS);
    let travel = length(du, dv);
    path.solids = solids_near(world, shapes, start, travel);
    let steps = ((travel + SUBSTEP_MM - 1) / SUBSTEP_MM).max(1);
    let (mut at, mut feet, mut stand) = ([0, 0], if walking { bed.max(0) } else { 0 }, bed);
    for k in 1..=steps {
        let (mu, mv) = (du * k / steps - du * (k - 1) / steps, dv * k / steps - dv * (k - 1) / steps);
        let tries = if mu != 0 && mv != 0 { vec![(mu, mv), (mu, 0), (0, mv)] } else { vec![(mu, mv)] };
        let found = tries.into_iter().find_map(|(u, v)| path.enter(at, [at[0] + u, at[1] + v], feet, walking).map(|footing| (footing, u, v)));
        let Some((footing, taken_u, taken_v)) = found else {
            (vu, vv) = (0, 0);
            break;
        };
        if taken_u != mu {
            vu = 0;
        }
        if taken_v != mv {
            vv = 0;
        }
        at = footing.at;
        stand = footing.stand;
        if walking {
            if stand < feet - KNEE_MM {
                walking = false;
            } else {
                feet = stand;
            }
        }
        if vu == 0 && vv == 0 {
            break;
        }
    }
    if !walking {
        feet += vy / TICKS;
        if feet <= stand {
            feet = stand;
            if vy <= 0 {
                vy = 0;
                walking = true;
            }
        }
    }
    walker.spot = Spot { place: path.place(at), height_mm: start.height_mm + feet };
    walker.velocity = [vu, vy, vv];
    walker.grounded = walking;
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::breakage::fixed::QUARTER;
    use crate::breakage::tests::tube;
    use crate::event::{Act, WorldEvent};
    use crate::material;
    use crate::place::{BodyKey, Triangle};
    use crate::sand::Sand;

    struct Flat(i32);

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            self.0
        }
    }

    struct Bank {
        rise: i32,
        run: i32,
    }

    impl Ground for Bank {
        fn height_mm(&self, at: Place) -> i32 {
            5000 + (at.u - 20_000).clamp(0, 4000) * self.rise / self.run
        }
    }

    struct Ledge(i32);

    impl Ground for Ledge {
        fn height_mm(&self, at: Place) -> i32 {
            if at.u < 21_000 { 5000 } else { 5000 + self.0 }
        }
    }

    struct Bodies(Vec<Shape>);

    impl Shapes for Bodies {
        fn shape(&self, body: BodyKey) -> Option<Shape> {
            self.0.get(body.0 as usize).cloned()
        }

        fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
            let reach = i64::from(radius_mm) * i64::from(radius_mm);
            (0..self.0.len()).filter(|&k| self.0[k].root.place.distance2(&at) <= reach).map(|k| BodyKey(k as u64)).collect()
        }
    }

    const EAST: Wish = Wish { along: [1024, 0], yaw_q16: 0, jump: false };

    fn at(u: i32) -> Place {
        Place { face: 0, u, v: 20_000 }
    }

    fn standing(ground: &dyn Ground, u: i32) -> Walker {
        Walker { spot: Spot { place: at(u), height_mm: ground.height_mm(at(u)) }, grounded: true, ..Walker::default() }
    }

    fn post(centre: Place, height_mm: i32, half: i32, low: i32, tall: i32, yaw_q16: i32) -> Shape {
        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let mut triangles = Vec::new();
        for k in 0..4 {
            let ([ax, az], [bx, bz]) = (corners[k], corners[(k + 1) % 4]);
            triangles.push(Triangle { corners: [[ax, low, az], [bx, low, bz], [bx, tall, bz]], leaf: false });
            triangles.push(Triangle { corners: [[ax, low, az], [bx, tall, bz], [ax, tall, az]], leaf: false });
        }
        for cap in [[0, 1, 2], [0, 2, 3]] {
            triangles.push(Triangle { corners: cap.map(|k: usize| [corners[k][0], tall, corners[k][1]]), leaf: false });
        }
        Shape { material: 0, root: Spot { place: centre, height_mm }, yaw_q16, triangles: Arc::from(triangles) }
    }

    fn walk(walker: &mut Walker, wish: Wish, ticks: usize, world: &LivingWorld, ground: &dyn Ground, shapes: &dyn Shapes) {
        for _ in 0..ticks {
            step(walker, wish, world, ground, shapes);
        }
    }

    #[test]
    fn a_walker_covers_three_metres_a_second_in_any_direction() {
        let (world, ground, none) = (LivingWorld::new(1), Flat(5000), Bodies(Vec::new()));
        for along in [[1024, 0], [0, -1024], [724, 724], [5000, 5000]] {
            let mut walker = standing(&ground, 20_000);
            walk(&mut walker, Wish { along, ..EAST }, 48, &world, &ground, &none);
            let gone = walker.spot.place.distance2(&at(20_000)).isqrt();
            assert!((8400..=9050).contains(&gone), "{along:?}: {gone} mm");
            assert!(walker.grounded && walker.spot.height_mm == 5000);
        }
    }

    #[test]
    fn walking_follows_a_dug_hole_down_and_up_again() {
        let (mut world, ground, none) = (LivingWorld::new(1), Flat(5000), Bodies(Vec::new()));
        for _ in 0..3 {
            world.sand.dig(&ground, at(23_000), 1500, 900);
        }
        while !world.sand.at_rest() {
            world.sand.settle(&ground);
        }
        let mut walker = standing(&ground, 20_000);
        let mut lowest = i32::MAX;
        for _ in 0..80 {
            step(&mut walker, EAST, &world, &ground, &none);
            assert!(walker.grounded);
            assert_eq!(walker.spot.height_mm, world.sand.height_mm(&ground, walker.spot.place));
            lowest = lowest.min(walker.spot.height_mm);
        }
        assert!(lowest < 4500, "only went down to {lowest}");
        assert!(walker.spot.place.u > 26_000, "stuck at {}", walker.spot.place.u);
        assert_eq!(walker.spot.height_mm, 5000);
    }

    #[test]
    fn a_gentle_bank_slows_a_steep_one_and_a_wall_stop() {
        let (world, none) = (LivingWorld::new(1), Bodies(Vec::new()));
        let reach = |ground: &dyn Ground| {
            let mut walker = standing(ground, 19_500);
            walk(&mut walker, EAST, 32, &world, ground, &none);
            walker.spot.place.u
        };
        let (flat, gentle, steep) = (reach(&Flat(5000)), reach(&Bank { rise: 1, run: 2 }), reach(&Bank { rise: 3, run: 1 }));
        assert!(gentle < flat - 800 && gentle > 21_500, "{gentle} against {flat}");
        assert!(steep < 20_200, "{steep}");
        assert!(reach(&Ledge(250)) > 23_000, "a knee high step is climbed");
        assert!(reach(&Ledge(400)) < 21_010, "a higher one is a wall");
    }

    #[test]
    fn a_step_off_a_cliff_falls_and_lands() {
        let (world, ground, none) = (LivingWorld::new(1), Ledge(-3000), Bodies(Vec::new()));
        let mut walker = standing(&ground, 20_800);
        walk(&mut walker, EAST, 5, &world, &ground, &none);
        assert!(!walker.grounded && walker.velocity[1] < 0);
        walk(&mut walker, EAST, 30, &world, &ground, &none);
        assert!(walker.grounded);
        assert_eq!(walker.spot.height_mm, 2000);
    }

    #[test]
    fn a_jump_leaves_the_ground_and_returns() {
        let (world, ground, none) = (LivingWorld::new(1), Flat(5000), Bodies(Vec::new()));
        let mut walker = standing(&ground, 20_000);
        step(&mut walker, Wish { jump: true, along: [0, 0], yaw_q16: 0 }, &world, &ground, &none);
        let mut top = 0;
        for _ in 0..20 {
            step(&mut walker, Wish::default(), &world, &ground, &none);
            top = top.max(walker.spot.height_mm - 5000);
        }
        assert!((300..700).contains(&top), "{top}");
        assert!(walker.grounded && walker.spot.height_mm == 5000);
    }

    #[test]
    fn a_standing_trunk_blocks_head_on_and_lets_a_glancing_walker_slide_past() {
        let world = LivingWorld::new(1);
        let ground = Flat(5000);
        for yaw_q16 in [0, 8192, 20_000] {
            let bodies = Bodies(vec![post(at(22_000), 5000, 200, -300, 6000, yaw_q16)]);
            let mut walker = standing(&ground, 20_000);
            for _ in 0..64 {
                step(&mut walker, EAST, &world, &ground, &bodies);
                let gap = walker.spot.place.distance2(&at(22_000)).isqrt();
                assert!(gap >= i64::from(200 + RADIUS_MM - 4), "{gap} mm from the middle of the trunk");
            }
            let mut glancing = standing(&ground, 20_000);
            glancing.spot.place.v += 330;
            walk(&mut glancing, EAST, 64, &world, &ground, &bodies);
            assert!(glancing.spot.place.u > 24_000, "yaw {yaw_q16}: stuck at {}", glancing.spot.place.u);
        }
    }

    #[test]
    fn a_trunk_rooted_past_any_face_edge_blocks_like_one_on_the_same_face() {
        let (world, ground, span) = (LivingWorld::new(1), Flat(5000), edge::span_mm());
        for face in 0..6 {
            for (u, v, along) in [
                (span - 1500, span / 3, [1024, 0]),
                (1500, span / 3, [-1024, 0]),
                (span / 3, span - 1500, [0, 1024]),
                (span / 3, 1500, [0, -1024]),
            ] {
                let place = Place { face, u, v };
                let trunk = place.moved(along[0] * 1800 / 1024, along[1] * 1800 / 1024);
                let root = edge::neighbours(trunk, 0)[0];
                assert_ne!(root.face, face);
                let bodies = Bodies(vec![post(root, 5000, 200, -300, 6000, 0)]);
                let mut walker = Walker { spot: Spot { place, height_mm: 5000 }, grounded: true, ..Walker::default() };
                walk(&mut walker, Wish { along, ..EAST }, 48, &world, &ground, &bodies);
                let gap = walker.spot.place.distance2(&trunk).isqrt();
                assert!((410..700).contains(&gap), "face {face} going {along:?}: {gap} mm from the trunk");
            }
        }
    }

    const LONGEST_PINE_MM: i32 = 23_600;

    struct Felled {
        world: LivingWorld,
        bodies: Bodies,
        root: Place,
    }

    impl Felled {
        fn at(root: Place, yaw_q16: i32) -> Felled {
            let triangles = Arc::from(tube(150, LONGEST_PINE_MM, 24, 80));
            let bodies = Bodies(vec![Shape { material: material::PINE, root: Spot { place: root, height_mm: 5000 }, yaw_q16, triangles }]);
            let mut world = LivingWorld::new(5);
            for tick in 0..900u64 {
                let blow = (tick / 8) as i16;
                let point = [((blow * 7) % 5 - 2) * 8, 1000 + ((blow * 3) % 5 - 2) * 8, -150];
                let act = Act::Strike { body: BodyKey(0), point, direction: [0, 0, 127], energy: 60 };
                let event = WorldEvent { tick, actor: 1, seq: tick as u32, act };
                let struck = tick % 8 == 0 && !world.has_fallen(BodyKey(0));
                world.step(if struck { std::slice::from_ref(&event) } else { &[] }, &Flat(5000), &bodies);
            }
            let felled = Felled { world, bodies, root };
            assert!(felled.world.has_fallen(BodyKey(0)), "the pine never fell");
            assert!(!felled.world.broken(BodyKey(0)).unwrap().moving(felled.world.clock.tick), "the pine is still falling");
            felled
        }

        fn along(&self, height_mm: i32) -> Place {
            let broken = self.world.broken(BodyKey(0)).unwrap();
            let pose = broken.poses(self.world.clock.tick)[broken.piece_at([0, LONGEST_PINE_MM - 300, 0])];
            pose.spot(&self.bodies.0[0], [0, height_mm, 0]).place
        }

        fn meets_a_walker_crossing(&self, over: Place) -> (u8, bool) {
            let (du, dv) = (over.u - self.root.u, over.v - self.root.v);
            let long = length(du, dv);
            let side = [-dv, du].map(|mm| (i64::from(mm) * 1024 / i64::from(long)) as i32);
            let from = over.moved(-side[0] * 2000 / 1024, -side[1] * 2000 / 1024);
            let home = edge::neighbours(from, 0).first().and_then(|home| Lens::new(from, home.face));
            let (place, along) = home.map_or((from, side), |lens| (lens.at, lens.carry(side)));
            let mut walker = Walker { spot: Spot { place, height_mm: 5000 }, grounded: true, ..Walker::default() };
            let mut top = 0;
            for _ in 0..24 {
                step(&mut walker, Wish { along, ..EAST }, &self.world, &Flat(5000), &self.bodies);
                top = top.max(walker.spot.height_mm - 5000);
            }
            let gone = walker.spot.place.distance2(&place).isqrt();
            (place.face, top > 100 || gone < 3000)
        }
    }

    #[test]
    fn the_longest_pine_is_met_at_its_tip_and_not_past_it() {
        let felled = Felled::at(Place { face: 0, u: 30_000_000, v: 40_000_000 }, 3000);
        let tip = felled.along(LONGEST_PINE_MM - 300);
        assert!(felled.root.distance2(&tip) > 22_000 * 22_000, "the tip lies at {tip:?}");
        for height_mm in [8_000, 15_000, 17_000, 20_000, LONGEST_PINE_MM - 300] {
            assert_eq!(felled.meets_a_walker_crossing(felled.along(height_mm)), (0, true), "{height_mm} mm up the pine");
        }
        assert_eq!(felled.meets_a_walker_crossing(felled.along(LONGEST_PINE_MM + 1500)), (0, false));
    }

    #[test]
    fn the_longest_pine_lying_over_a_face_edge_is_met_on_both_sides() {
        let span = edge::span_mm();
        for (back_mm, own_side_mm) in [(12_000, 9_000), (22_000, 19_000)] {
            let root = Place { face: 0, u: span - back_mm, v: span / 3 };
            let felled = (0..4).map(|k| Felled::at(root, k * QUARTER)).max_by_key(|felled| felled.along(LONGEST_PINE_MM).u).unwrap();
            let tip = felled.along(LONGEST_PINE_MM - 300);
            assert!(tip.u > span + 600, "the tip lies {} mm past the edge", tip.u - span);
            let next = edge::neighbours(tip, 0)[0].face;
            assert_ne!(next, 0);
            assert_eq!(felled.meets_a_walker_crossing(felled.along(own_side_mm)), (0, true), "on the side of the root");
            assert_eq!(felled.meets_a_walker_crossing(tip), (next, true), "at the tip");
            assert_eq!(felled.meets_a_walker_crossing(felled.along(LONGEST_PINE_MM + 1500)), (next, false), "past the tip");
        }
    }

    #[test]
    fn a_low_log_is_stepped_over_and_a_branch_overhead_is_walked_under() {
        let world = LivingWorld::new(1);
        let ground = Flat(5000);
        let bodies = Bodies(vec![post(at(21_500), 5000, 300, -50, 200, 0), post(at(23_500), 5000, 300, 2300, 2600, 0)]);
        let mut walker = standing(&ground, 20_000);
        let mut top = 0;
        for _ in 0..48 {
            step(&mut walker, EAST, &world, &ground, &bodies);
            top = top.max(walker.spot.height_mm - 5000);
        }
        assert_eq!(top, 200);
        assert!(walker.spot.place.u > 25_000);
        assert_eq!(walker.spot.height_mm, 5000);
    }

    #[test]
    fn leaves_do_not_block() {
        let world = LivingWorld::new(1);
        let ground = Flat(5000);
        let mut shape = post(at(22_000), 5000, 300, 0, 3000, 0);
        shape.triangles = shape.triangles.iter().map(|t| Triangle { leaf: true, ..*t }).collect();
        let mut walker = standing(&ground, 20_000);
        walk(&mut walker, EAST, 48, &world, &ground, &Bodies(vec![shape]));
        assert!(walker.spot.place.u > 28_000);
    }

    #[test]
    fn deep_water_carries_a_swimmer_at_the_chin() {
        let (world, ground, none) = (LivingWorld::new(1), Flat(-9000), Bodies(Vec::new()));
        let mut walker = Walker { spot: Spot { place: at(20_000), height_mm: 1500 }, ..Walker::default() };
        walk(&mut walker, Wish::default(), 80, &world, &ground, &none);
        for _ in 0..80 {
            step(&mut walker, EAST, &world, &ground, &none);
            let deep = flood::surface_mm(&world, &ground, walker.spot.place).unwrap() - walker.spot.height_mm;
            assert!((FLOAT_MM - 600..=FLOAT_MM + 600).contains(&deep), "{deep} mm under");
        }
        let gone = walker.spot.place.u - 20_000;
        assert!((4000..=6600).contains(&gone), "{gone}");
    }

    #[test]
    fn a_replay_of_the_same_wishes_ends_in_the_same_state() {
        let ground = Bank { rise: 1, run: 3 };
        let mut world = LivingWorld::new(7);
        world.sand.dig(&ground, at(21_000), 900, 800);
        let bodies = Bodies(vec![post(at(23_000), 5900, 180, -500, 5000, 3000)]);
        let run = || {
            let mut walker = standing(&ground, 20_000);
            for k in 0..200 {
                let wish = Wish { along: [900, (k * 37) % 1500 - 700], yaw_q16: k * 999, jump: k % 40 == 0 };
                step(&mut walker, wish, &world, &ground, &bodies);
            }
            walker
        };
        assert_eq!(run(), run());
        assert_ne!(run().spot.place, at(20_000));
        assert_eq!(world.sand, {
            let mut sand = Sand::new();
            sand.dig(&ground, at(21_000), 900, 800);
            sand
        });
    }
}
