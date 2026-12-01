use super::world::EngineWorld;

pub const FULL_TURN: i32 = 65536;
pub const FACE_TOLERANCE: i32 = FULL_TURN / 32;
const ATAN: [i32; 16] = [8192, 4836, 2555, 1297, 651, 326, 163, 81, 41, 20, 10, 5, 3, 1, 1, 0];

pub fn angle_of(dx: i64, dy: i64) -> Option<i32> {
    if dx == 0 && dy == 0 {
        return None;
    }
    let (mut x, mut y) = (dx.abs(), dy.abs());
    let mut a = 0i32;
    for (k, step) in ATAN.iter().enumerate() {
        if y >= 0 {
            let (nx, ny) = (x + (y >> k), y - (x >> k));
            x = nx;
            y = ny;
            a += step;
        } else {
            let (nx, ny) = (x - (y >> k), y + (x >> k));
            x = nx;
            y = ny;
            a -= step;
        }
    }
    let quarter = a.clamp(0, FULL_TURN / 4);
    let angle = match (dx < 0, dy < 0) {
        (false, false) => quarter,
        (true, false) => FULL_TURN / 2 - quarter,
        (true, true) => FULL_TURN / 2 + quarter,
        (false, true) => FULL_TURN - quarter,
    };
    Some(angle.rem_euclid(FULL_TURN))
}

pub fn angle_diff(to: i32, from: i32) -> i32 {
    let d = (to - from).rem_euclid(FULL_TURN);
    if d >= FULL_TURN / 2 { d - FULL_TURN } else { d }
}

pub fn turn_toward(w: &mut EngineWorld, i: usize, target: i32) {
    let step = w.turn_step[i];
    let diff = angle_diff(target, w.heading[i]);
    w.heading[i] = if step == 0 || diff.abs() <= step {
        target.rem_euclid(FULL_TURN)
    } else {
        (w.heading[i] + diff.signum() * step).rem_euclid(FULL_TURN)
    };
}

pub fn face_target(w: &mut EngineWorld, i: usize, j: usize) -> bool {
    if w.turn_step[i] == 0 {
        return true;
    }
    let (dx, dy) = (i64::from(w.pos_x[j]) - i64::from(w.pos_x[i]), i64::from(w.pos_y[j]) - i64::from(w.pos_y[i]));
    let Some(bearing) = angle_of(dx, dy) else {
        return true;
    };
    turn_toward(w, i, bearing);
    angle_diff(bearing, w.heading[i]).abs() <= FACE_TOLERANCE
}

pub fn face_move(w: &mut EngineWorld, i: usize, px: i32, py: i32) {
    if w.turn_step[i] == 0 {
        return;
    }
    let (dx, dy) = (i64::from(w.pos_x[i]) - i64::from(px), i64::from(w.pos_y[i]) - i64::from(py));
    if let Some(bearing) = angle_of(dx, dy) {
        turn_toward(w, i, bearing);
    }
}
