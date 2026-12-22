use std::f64::consts::SQRT_2;

pub type Vec3 = [f64; 3];
pub type Quat = [f64; 4];

pub const NONE: Quat = [0.0, 0.0, 0.0, 1.0];
const STEPS: f64 = 511.0;

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scaled(a: Vec3, by: f64) -> Vec3 {
    a.map(|c| c * by)
}

pub fn length(a: Vec3) -> f64 {
    libm::sqrt(dot(a, a))
}

pub fn unit(a: Vec3) -> Vec3 {
    let size = length(a);
    if size > 0.0 { scaled(a, 1.0 / size) } else { [0.0; 3] }
}

pub fn product(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub fn back(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

pub fn turned(q: Quat, v: Vec3) -> Vec3 {
    let axis = [q[0], q[1], q[2]];
    let twice = scaled(cross(axis, v), 2.0);
    add(add(v, scaled(twice, q[3])), cross(axis, twice))
}

pub fn turned_back(q: Quat, v: Vec3) -> Vec3 {
    turned(back(q), v)
}

pub fn normal(q: Quat) -> Quat {
    let size = libm::sqrt(q.iter().map(|c| c * c).sum());
    if size > 1e-9 { q.map(|c| c / size) } else { NONE }
}

pub fn of_vector(v: Vec3) -> Quat {
    let angle = length(v);
    if angle < 1e-9 {
        return NONE;
    }
    let [x, y, z] = scaled(v, libm::sin(angle / 2.0) / angle);
    [x, y, z, libm::cos(angle / 2.0)]
}

pub fn between(from: Vec3, to: Vec3) -> Quat {
    let [x, y, z] = cross(from, to);
    normal([x, y, z, 1.0 + dot(from, to)])
}

pub fn from_axes(x: Vec3, y: Vec3, z: Vec3) -> Quat {
    let trace = x[0] + y[1] + z[2];
    normal(if trace > 0.0 {
        [y[2] - z[1], z[0] - x[2], x[1] - y[0], 1.0 + trace]
    } else if x[0] >= y[1] && x[0] >= z[2] {
        [1.0 + x[0] - y[1] - z[2], y[0] + x[1], z[0] + x[2], y[2] - z[1]]
    } else if y[1] >= z[2] {
        [y[0] + x[1], 1.0 + y[1] - x[0] - z[2], z[1] + y[2], z[0] - x[2]]
    } else {
        [z[0] + x[2], z[1] + y[2], 1.0 + z[2] - x[0] - y[1], x[1] - y[0]]
    })
}

pub fn angle(a: Quat, b: Quat) -> f64 {
    let [x, y, z, w] = product(a, back(b));
    2.0 * libm::atan2(length([x, y, z]), w.abs())
}

pub fn shared(q: Quat, share: f64) -> Quat {
    let q = if q[3] < 0.0 { q.map(|c| -c) } else { q };
    let axis = [q[0], q[1], q[2]];
    let half = libm::atan2(length(axis), q[3]);
    of_vector(scaled(unit(axis), 2.0 * half * share))
}

pub fn pack(q: Quat) -> u32 {
    let q = normal(q);
    let most = (0..4).fold(0, |best, k| if q[k].abs() > q[best].abs() { k } else { best });
    let sign = if q[most] < 0.0 { -1.0 } else { 1.0 };
    let rest = (0..4).filter(|k| *k != most);
    rest.fold(most as u32, |packed, k| {
        let step = libm::floor(q[k] * sign * SQRT_2 * STEPS + 0.5).clamp(-STEPS, STEPS) as i32 + 512;
        packed << 10 | step as u32
    })
}

pub fn unpack(packed: u32) -> Quat {
    let most = (packed >> 30) as usize;
    let mut q = [0.0; 4];
    let rest = (0..4).filter(|k| *k != most);
    for (k, shift) in rest.zip([20, 10, 0]) {
        q[k] = (f64::from(packed >> shift & 1023) - 512.0) / (SQRT_2 * STEPS);
    }
    q[most] = libm::sqrt((1.0 - q.iter().map(|c| c * c).sum::<f64>()).max(0.0));
    normal(q)
}
