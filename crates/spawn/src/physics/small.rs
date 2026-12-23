use bevy::math::{DMat3, DVec3};

pub type Six = [f64; 6];
pub type Block = [Six; 6];

pub const NONE: Six = [0.0; 6];
pub const EMPTY: Block = [NONE; 6];

pub fn six(line: DVec3, turn: DVec3) -> Six {
    [line.x, line.y, line.z, turn.x, turn.y, turn.z]
}

pub fn line(v: &Six) -> DVec3 {
    DVec3::new(v[0], v[1], v[2])
}

pub fn turn(v: &Six) -> DVec3 {
    DVec3::new(v[3], v[4], v[5])
}

pub fn dot(a: &Six, b: &Six) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] + a[4] * b[4] + a[5] * b[5]
}

pub fn add(to: &mut Six, by: &Six, times: f64) {
    for k in 0..6 {
        to[k] += by[k] * times;
    }
}

pub fn times(m: &Block, v: &Six) -> Six {
    std::array::from_fn(|k| dot(&m[k], v))
}

pub fn gives(mass: DVec3, inertia: DMat3) -> Block {
    let mut m = EMPTY;
    for k in 0..3 {
        m[k][k] = mass[k];
        for n in 0..3 {
            m[3 + k][3 + n] = inertia.col(n)[k];
        }
    }
    m
}

pub fn inverse(m: &Block, rows: usize) -> Block {
    let most = (0..rows).fold(0.0f64, |most, k| most.max(m[k][k]));
    let least = most * 1e-11;
    let mut root = EMPTY;
    let mut share = NONE;
    for i in 0..rows {
        for j in 0..=i {
            let mut left = m[i][j];
            for k in 0..j {
                left -= root[i][k] * root[j][k];
            }
            if i != j {
                root[i][j] = left * share[j];
            } else if left > least {
                root[i][i] = left.sqrt();
                share[i] = 1.0 / root[i][i];
            }
        }
    }
    let mut under = EMPTY;
    for j in 0..rows {
        under[j][j] = share[j];
        for i in j + 1..rows {
            let mut sum = 0.0;
            for k in j..i {
                sum -= root[i][k] * under[k][j];
            }
            under[i][j] = sum * share[i];
        }
    }
    let mut out = EMPTY;
    for i in 0..rows {
        for j in 0..=i {
            let sum = (i..rows).map(|k| under[k][i] * under[k][j]).sum();
            out[i][j] = sum;
            out[j][i] = sum;
        }
    }
    out
}

pub fn across(n: DVec3) -> (DVec3, DVec3) {
    let u = if n.x * n.x > 0.33 {
        DVec3::new(n.y, -n.x, 0.0)
    } else {
        DVec3::new(0.0, n.z, -n.y)
    }
    .normalize();
    (u, n.cross(u))
}
