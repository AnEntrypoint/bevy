use avian3d::parry::{
    bounding_volume::Aabb,
    shape::{SharedShape, Triangle},
};
use bevy::math::{DQuat, DVec3};

const ROUNDS: usize = 24;
const NEAR: f64 = 1e-5;

#[derive(Clone, Copy, Debug)]
pub struct Rod {
    pub a: DVec3,
    pub b: DVec3,
    pub r: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Meets {
    pub at: f64,
    pub normal: DVec3,
    pub place: DVec3,
}

impl Rod {
    pub fn of(shape: &SharedShape, at: DVec3, turn: DQuat) -> Option<Self> {
        if let Some(ball) = shape.as_ball() {
            return Some(Self { a: at, b: at, r: ball.radius.into() });
        }
        let rod = shape.as_capsule()?;
        Some(Self { a: at + turn * rod.segment.a.as_dvec3(), b: at + turn * rod.segment.b.as_dvec3(), r: rod.radius.into() })
    }

    fn within(&self, at: DVec3, turn: DQuat) -> Self {
        let back = turn.conjugate();
        Self { a: back * (self.a - at), b: back * (self.b - at), r: self.r }
    }

    fn area(&self, way: DVec3, more: f64) -> Aabb {
        let (c, d) = (self.a + way, self.b + way);
        let more = DVec3::splat(self.r + more);
        Aabb::new((self.a.min(self.b).min(c).min(d) - more).as_vec3(), (self.a.max(self.b).max(c).max(d) + more).as_vec3())
    }
}

fn on_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let all = 1.0 / (va + vb + vc);
    a + ab * (vb * all) + ac * (vc * all)
}

fn on_lines(p: DVec3, q: DVec3, a: DVec3, b: DVec3) -> (DVec3, DVec3) {
    let (u, v, w) = (q - p, b - a, p - a);
    let (uu, vv, vw) = (u.length_squared(), v.length_squared(), v.dot(w));
    if uu < 1e-18 {
        return (p, a + v * (vw / vv.max(1e-18)).clamp(0.0, 1.0));
    }
    let uw = u.dot(w);
    let uv = u.dot(v);
    let both = uu * vv - uv * uv;
    let mut s = if both > 1e-12 * uu * vv { ((uv * vw - uw * vv) / both).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (uv * s + vw) / vv.max(1e-18);
    if t < 0.0 {
        t = 0.0;
        s = (-uw / uu).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((uv - uw) / uu).clamp(0.0, 1.0);
    }
    (p + u * s, a + v * t)
}

fn apart(p: DVec3, q: DVec3, of: [DVec3; 3], normal: DVec3) -> (DVec3, DVec3) {
    let (hp, hq) = (normal.dot(p - of[0]), normal.dot(q - of[0]));
    if hp * hq < 0.0 {
        let through = p + (q - p) * (hp / (hp - hq));
        if on_triangle(through, of).distance_squared(through) < 1e-16 {
            return (through, through);
        }
    }
    let mut best = (p, on_triangle(p, of));
    let mut least = best.0.distance_squared(best.1);
    let mut take = |one: (DVec3, DVec3)| {
        let far = one.0.distance_squared(one.1);
        if far < least {
            least = far;
            best = one;
        }
    };
    if p != q {
        take((q, on_triangle(q, of)));
        for k in 0..3 {
            take(on_lines(p, q, of[k], of[(k + 1) % 3]));
        }
    }
    best
}

fn meets_triangle(rod: &Rod, way: DVec3, most: f64, gap: f64, of: [DVec3; 3]) -> Option<Meets> {
    let normal = (of[1] - of[0]).cross(of[2] - of[0]).normalize_or_zero();
    if normal == DVec3::ZERO {
        return None;
    }
    let (ha, hb) = (normal.dot(rod.a - of[0]), normal.dot(rod.b - of[0]));
    let (low, high, goes, reach) = (ha.min(hb), ha.max(hb), normal.dot(way) * most, rod.r + gap);
    if low > reach && low + goes > reach || high < -reach && high + goes < -reach {
        return None;
    }
    let mut at = 0.0;
    let mut found = None;
    for _ in 0..ROUNDS {
        let (x, y) = apart(rod.a + way * at, rod.b + way * at, of, normal);
        let far = x.distance(y);
        let out = if far > 1e-9 { (x - y) / far } else { normal * (ha + hb).signum() };
        let closes = -out.dot(way);
        if closes <= NEAR {
            return None;
        }
        found = Some(Meets { at, normal: out, place: y });
        let left = far - reach;
        if left <= NEAR {
            break;
        }
        at += left / closes;
        if at > most {
            return None;
        }
    }
    found
}

fn corners(of: &Triangle) -> [DVec3; 3] {
    [of.a.as_dvec3(), of.b.as_dvec3(), of.c.as_dvec3()]
}

pub fn sweep(rod: &Rod, way: DVec3, most: f64, gap: f64, shape: &SharedShape, at: DVec3, turn: DQuat) -> Option<Option<Meets>> {
    let own = rod.within(at, turn);
    let along = turn.conjugate() * way;
    let mut best: Option<Meets> = None;
    let mut take = |of: [DVec3; 3]| {
        let most = best.map_or(most, |b| b.at);
        if let Some(one) = meets_triangle(&own, along, most, gap, of) {
            if best.is_none_or(|b| one.at < b.at || one.at == b.at && one.normal.dot(along) < b.normal.dot(along)) {
                best = Some(one);
            }
        }
    };
    if let Some(field) = shape.as_heightfield() {
        field.map_elements_in_local_aabb(&own.area(along * most, gap + 0.01), &mut |_, one: &Triangle| take(corners(one)));
    } else if let Some(mesh) = shape.as_trimesh() {
        for one in mesh.bvh().intersect_aabb(&own.area(along * most, gap + 0.01)) {
            take(corners(&mesh.triangle(one)));
        }
    } else {
        let half = shape.as_cuboid()?.half_extents.as_dvec3();
        let (low, high) = (own.a.min(own.b), own.a.max(own.b));
        if !(low.cmpgt(half).any() || high.cmplt(-half).any()) {
            return None;
        }
        for k in 0..3 {
            for side in [1.0, -1.0] {
                if (own.a[k] * side).max(own.b[k] * side) <= half[k] {
                    continue;
                }
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                let corner = |i: f64, j: f64| {
                    let mut p = DVec3::ZERO;
                    p[k] = half[k] * side;
                    p[u] = half[u] * i;
                    p[v] = half[v] * j;
                    p
                };
                let of = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
                take([of[0], of[1], of[2]]);
                take([of[0], of[2], of[3]]);
            }
        }
    }
    Some(best.map(|one| Meets { at: one.at, normal: turn * one.normal, place: at + turn * one.place }))
}
