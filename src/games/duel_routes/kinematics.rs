use std::sync::Arc;

use sim::fixed::{self, HALF, ONE, SHIFT};
use sim::{FaceSeam, KinView, KinematicSeams, Sim, UnitSeam, ORDER_ATTACK_MOVE, ORDER_MOVE, ORDER_STOP};

pub fn steer(v: &mut KinView, i: usize) {
    let (px, py) = v.pos(i);
    let (tx0, ty0) = v.tgt(i);
    let dx = tx0.wrapping_sub(px);
    let dy = ty0.wrapping_sub(py);
    let cx = KinView::cell_of(px);
    let cy = KinView::cell_of(py);
    let speed = v.effective_speed(i);
    let mut vx = 0i32;
    let mut vy = 0i32;
    let mut routed = false;
    let remaining2 = dx as i64 * dx as i64 + dy as i64 * dy as i64;
    let hand_attack_move = v.order_kind(i) == ORDER_ATTACK_MOVE && v.dest_id(i) == 0;
    let field = v.cur_field().filter(|_| !(hand_attack_move && remaining2 <= speed as i64 * speed as i64));
    if let Some(slot) = field {
        if let Some((fx, fy)) = v.field_dir(slot, cx, cy) {
            vx = fixed::mul(fx, speed);
            vy = fixed::mul(fy, speed);
            routed = true;
        }
    }
    if !routed {
        let d2 = dx as i64 * dx as i64 + dy as i64 * dy as i64;
        if d2 > (ONE as i64 * ONE as i64) / 64 {
            let dist = KinView::isqrt64(d2);
            let snap_clear = (v.is_flying(i) || (v.walkable(KinView::cell_of(tx0), cy) && v.walkable(cx, KinView::cell_of(ty0))))
                && !v.friendly_footprint_at(i, tx0, ty0);
            if dist > 0 && dist <= speed as i64 {
                if snap_clear && v.order_kind(i) != ORDER_STOP {
                    vx = dx;
                    vy = dy;
                } else {
                    v.set_tgt(i, px, py);
                    if v.order_kind(i) == ORDER_MOVE && v.attack_order(i) < 0 {
                        v.set_order_kind(i, ORDER_STOP);
                    }
                }
            } else if dist > 0 {
                vx = ((dx as i64 * speed as i64) / dist) as i32;
                vy = ((dy as i64 * speed as i64) / dist) as i32;
            }
        }
    }
    if v.is_blocked(i) {
        let (mid_x, mid_y) = (fixed::from_int(cx) + HALF, fixed::from_int(cy) + HALF);
        let (qx, qy) = v.pos(i);
        vx = vx.wrapping_add(mid_x.wrapping_sub(qx));
        vy = vy.wrapping_add(mid_y.wrapping_sub(qy));
    }
    let (sx, sy) = v.separation(i);
    vx = vx.wrapping_add(sx);
    vy = vy.wrapping_add(sy);
    let vmag2 = vx as i64 * vx as i64 + vy as i64 * vy as i64;
    let sp = speed as i64;
    if vmag2 > sp * sp {
        let mut denom = fixed::sqrt((vmag2 >> SHIFT) as i32) as i64;
        if denom <= 0 {
            denom = 1;
        }
        let scale = (sp * ONE as i64 / denom) as i32;
        vx = ((vx as i64 * scale as i64) >> SHIFT) as i32;
        vy = ((vy as i64 * scale as i64) >> SHIFT) as i32;
    }
    v.set_vel(i, vx, vy);
}

pub fn integrate(v: &mut KinView, i: usize) {
    if v.rooted(i) {
        v.set_vel(i, 0, 0);
        return;
    }
    let (px, py) = v.pos(i);
    let (vx, vy) = v.vel(i);
    let (gw, gh) = v.grid_size();
    let nx = px.wrapping_add(vx).clamp(0, fixed::from_int(gw - 1));
    let ny = py.wrapping_add(vy).clamp(0, fixed::from_int(gh - 1));
    if v.is_flying(i) {
        v.set_pos(i, nx, ny);
        v.set_blocked(i, false);
        return;
    }
    let radius = v.radius(i);
    let (ox, oy) = (px, py);
    let (mut cx, mut cy) = (px, py);
    let (mut velx, mut vely) = (vx, vy);
    let mut refused = false;
    if v.walkable(KinView::cell_of(nx), KinView::cell_of(cy)) && v.clearance_kept(radius, ox, oy, nx, cy) {
        cx = nx;
    } else {
        velx = 0;
        refused = true;
    }
    if v.walkable(KinView::cell_of(cx), KinView::cell_of(ny)) && v.clearance_kept(radius, cx, oy, cx, ny) {
        cy = ny;
    } else {
        vely = 0;
        refused = true;
    }
    v.set_pos(i, cx, cy);
    let entered = (KinView::cell_of(cx), KinView::cell_of(cy));
    if entered != (KinView::cell_of(ox), KinView::cell_of(oy)) && !v.cell_has_room(cx, cy) {
        v.set_pos(i, ox, oy);
        velx = 0;
        vely = 0;
        v.refuse_cell_full();
        refused = true;
    }
    v.set_vel(i, velx, vely);
    v.set_blocked(i, refused);
}

pub fn face_move(v: &mut KinView, i: usize, px: i32, py: i32) {
    if v.turn_step(i) == 0 {
        return;
    }
    let (x, y) = v.pos(i);
    let dx = i64::from(x) - i64::from(px);
    let dy = i64::from(y) - i64::from(py);
    if let Some(bearing) = KinView::bearing_of(dx, dy) {
        v.turn_toward(i, bearing);
    }
}

pub fn seams() -> KinematicSeams {
    let mut seams = KinematicSeams { steer: None, integrate: None, face_move: None, route_for: None, walk_waypoint: None };
    install_kinematics(&mut seams);
    super::pathing::install(&mut seams);
    seams
}

fn install_kinematics(seams: &mut KinematicSeams) {
    let steer_seam: UnitSeam = Arc::new(|sim: &mut Sim, i: usize| steer(&mut sim.kin(), i));
    let integrate_seam: UnitSeam = Arc::new(|sim: &mut Sim, i: usize| integrate(&mut sim.kin(), i));
    let face_seam: FaceSeam = Arc::new(|sim: &mut Sim, i: usize, px: i32, py: i32| face_move(&mut sim.kin(), i, px, py));
    seams.steer = Some(steer_seam);
    seams.integrate = Some(integrate_seam);
    seams.face_move = Some(face_seam);
}
