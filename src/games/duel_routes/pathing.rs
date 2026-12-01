use sim::fixed::{self, ONE};
use sim::{KinView, KinematicSeams, Sim, UnitSeam, ORDER_ATTACK_MOVE, ORDER_MOVE, ORDER_STOP};

pub fn route_for(v: &mut KinView, i: usize) {
    v.set_cur_field(None);
    if v.is_flying(i) {
        return;
    }
    if v.routed(i) != 0 {
        let (tx, ty) = v.tgt(i);
        let (px, py) = v.pos(i);
        let dx = tx.wrapping_sub(px) as i64;
        let dy = ty.wrapping_sub(py) as i64;
        if dx * dx + dy * dy < (ONE as i64) * (ONE as i64) {
            v.set_routed(i, 0);
        } else {
            let slot = v.route_slot(i);
            if v.field_unreachable(slot, KinView::cell_of(px), KinView::cell_of(py)) {
                v.set_routed(i, 0);
                if v.order_kind(i) == ORDER_MOVE && v.attack_order(i) < 0 {
                    v.set_order_kind(i, ORDER_STOP);
                }
                return;
            }
            let wanted = (fixed::round(tx), fixed::round(ty));
            let served_elsewhere = v.field_want(slot) != wanted;
            if served_elsewhere && !v.is_blocked(i) && !v.needs_route(i, tx, ty) {
                v.set_routed(i, 0);
            } else {
                v.set_cur_field(Some(slot));
            }
        }
    } else if v.is_blocked(i) {
        v.set_routed(i, 1);
        let slot = v.route_slot(i);
        v.set_cur_field(Some(slot));
    }
}

pub fn walk_waypoint(v: &mut KinView, i: usize) {
    let id = v.dest_id(i);
    if id == 0 {
        return;
    }
    let step = v.dest_step(i) as usize;
    let player = v.player(i);
    let Some((x, y, last)) = v.waypoint_at(player, id, step) else {
        v.waypoint_clear(i);
        return;
    };
    let (tx, ty) = v.tgt(i);
    if v.order_kind(i) != ORDER_ATTACK_MOVE || tx != x || ty != y {
        v.waypoint_clear(i);
        return;
    }
    let reach = v.waypoint_reach();
    let (px, py) = v.pos(i);
    if KinView::dist2(px, py, x, y) > reach * reach {
        return;
    }
    if last {
        v.waypoint_clear(i);
        v.request_destination(i, player);
        return;
    }
    if let Some((nx, ny, _)) = v.waypoint_at(player, id, step + 1) {
        if v.issue_attack_move(i, nx, ny) {
            v.set_dest_step(i, (step + 1) as u8);
        }
    }
}

pub fn install(seams: &mut KinematicSeams) {
    let route: UnitSeam = std::sync::Arc::new(|sim: &mut Sim, i: usize| route_for(&mut sim.kin(), i));
    let walk: UnitSeam = std::sync::Arc::new(|sim: &mut Sim, i: usize| walk_waypoint(&mut sim.kin(), i));
    seams.route_for = Some(route);
    seams.walk_waypoint = Some(walk);
}
