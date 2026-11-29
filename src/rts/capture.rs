pub const FIT_PITCH: f64 = 0.7;
pub const FIT_MIN_HEIGHT_PX: f64 = 24.0;
pub const FIT_UNIT_HEIGHT: f64 = 1.0;
pub const FIT_MAX_DISTANCE: f64 = 200.0;
pub const FIT_MAX_HEIGHT_PX: f64 = 96.0;
pub const LANE_REACH: f64 = 4.0;
pub const FOV_Y: f64 = 70.0 * std::f64::consts::PI / 180.0;
pub const NEAR: f64 = 0.1;
pub const FAR: f64 = 2000.0;
const NEAR_PER_DISTANCE: f64 = 0.02;
const SEARCH_STEPS: usize = 40;
pub const VIEWPORT_CSS: (f64, f64) = (1280.0, 720.0);
pub const DEVICE_SCALE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub distance: f64,
    pub fov_y: f64,
    pub near: f64,
    pub far: f64,
}

impl Camera {
    pub fn orbit(target: [f64; 3], distance: f64, pitch: f64) -> Self {
        Self { target, yaw: 0.0, pitch, distance, fov_y: FOV_Y, near: NEAR, far: FAR }
    }

    pub fn eye(&self) -> [f64; 3] {
        let cp = self.pitch.cos();
        [
            self.target[0] + self.distance * cp * self.yaw.sin(),
            self.target[1] + self.distance * self.pitch.sin(),
            self.target[2] + self.distance * cp * self.yaw.cos(),
        ]
    }

    pub fn near_of(&self) -> f64 {
        self.near.max(self.distance * NEAR_PER_DISTANCE)
    }

    pub fn view_projection(&self, aspect: f64) -> [f64; 16] {
        multiply(&perspective(self.fov_y, aspect, self.near_of(), self.far), &look_at(self.eye(), self.target, [0.0, 1.0, 0.0]))
    }
}

fn perspective(fov_y: f64, aspect: f64, near: f64, far: f64) -> [f64; 16] {
    let f = 1.0 / (fov_y / 2.0).tan();
    let nf = 1.0 / (near - far);
    [f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, (far + near) * nf, -1.0, 0.0, 0.0, 2.0 * far * near * nf, 0.0]
}

fn look_at(eye: [f64; 3], target: [f64; 3], up: [f64; 3]) -> [f64; 16] {
    let z = normalize(sub(eye, target));
    let x = normalize(cross(up, z));
    let y = cross(z, x);
    [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0]
}

fn multiply(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(a: [f64; 3]) -> [f64; 3] {
    let length = dot(a, a).sqrt();
    [a[0] / length, a[1] / length, a[2] / length]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub id: usize,
    pub x: f64,
    pub z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub id: usize,
    pub inside: bool,
    pub height_px: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub distance: f64,
    pub target: [f64; 3],
    pub rows: Vec<Row>,
}

pub fn lane_units(units: &[Unit], lane_z: Option<f64>) -> Vec<Unit> {
    units.iter().copied().filter(|unit| lane_z.is_none_or(|z| (unit.z - z).abs() <= LANE_REACH)).collect()
}

fn project(camera: &Camera, aspect: f64, x: f64, y: f64, z: f64) -> Option<(f64, f64, bool)> {
    let m = camera.view_projection(aspect);
    let cw = m[3] * x + m[7] * y + m[11] * z + m[15];
    let cx = (m[0] * x + m[4] * y + m[8] * z + m[12]) / cw;
    let cy = (m[1] * x + m[5] * y + m[9] * z + m[13]) / cw;
    let (width, height) = (VIEWPORT_CSS.0 * DEVICE_SCALE, VIEWPORT_CSS.1 * DEVICE_SCALE);
    Some(((cx * 0.5 + 0.5) * width, (0.5 - cy * 0.5) * height, cw > 0.0))
}

fn inside(point: Option<(f64, f64, bool)>) -> bool {
    point.is_some_and(|(px, py, front)| {
        let (width, height) = (VIEWPORT_CSS.0 * DEVICE_SCALE, VIEWPORT_CSS.1 * DEVICE_SCALE);
        front && px >= 0.0 && px <= width && py >= 0.0 && py <= height
    })
}

fn aspect() -> f64 {
    VIEWPORT_CSS.0 / VIEWPORT_CSS.1
}

pub fn capture_fit(units: &[Unit]) -> Result<Fit, String> {
    if units.is_empty() {
        return Err("capture: no units".to_string());
    }
    let count = units.len() as f64;
    let target = [units.iter().map(|u| u.x).sum::<f64>() / count, 0.0, units.iter().map(|u| u.z).sum::<f64>() / count];
    let aim = |distance: f64| Camera::orbit(target, distance, FIT_PITCH);
    let framed = |distance: f64| {
        let camera = aim(distance);
        units.iter().all(|u| inside(project(&camera, aspect(), u.x, 0.0, u.z)) && inside(project(&camera, aspect(), u.x, FIT_UNIT_HEIGHT, u.z)))
    };
    if !framed(FIT_MAX_DISTANCE) {
        return Err(format!("capture check failed: units not all in frame even at distance {FIT_MAX_DISTANCE}"));
    }
    let (mut lo, mut hi) = (1.0, FIT_MAX_DISTANCE);
    for _ in 0..SEARCH_STEPS {
        let mid = (lo + hi) / 2.0;
        if framed(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let rows_at = |distance: f64| -> Vec<Row> {
        let camera = aim(distance);
        units
            .iter()
            .map(|u| {
                let base = project(&camera, aspect(), u.x, 0.0, u.z);
                let top = project(&camera, aspect(), u.x, FIT_UNIT_HEIGHT, u.z);
                let height_px = match (base, top) {
                    (Some((_, by, _)), Some((_, ty, _))) => (by - ty).abs().round(),
                    _ => 0.0,
                };
                Row { id: u.id, inside: inside(base) && inside(top), height_px }
            })
            .collect()
    };
    let mut distance = hi;
    let mut rows = rows_at(distance);
    let tallest = rows.iter().map(|r| r.height_px).fold(0.0_f64, f64::max);
    if tallest > FIT_MAX_HEIGHT_PX {
        distance = distance * tallest / FIT_MAX_HEIGHT_PX;
        rows = rows_at(distance);
    }
    if let Some(bad) = rows.iter().find(|r| !r.inside || r.height_px < FIT_MIN_HEIGHT_PX) {
        return Err(format!("capture check failed: unit {} inside {} height {}px", bad.id, bad.inside, bad.height_px));
    }
    Ok(Fit { distance, target, rows })
}
