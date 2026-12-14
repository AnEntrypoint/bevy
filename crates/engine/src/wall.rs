use super::data::types::{cell_of, Effect};
use super::fixed;
use super::movement::isqrt;
use super::refusal::Refusal;
use super::world::EngineWorld;

const WALL_FROM_CASTER: i32 = 0;

impl EngineWorld {
    pub(crate) fn wall_effect(&mut self, caster: usize, eff: Effect, tx: i32, ty: i32) {
        let (cx, cy) = (self.pos_x[caster] as i64, self.pos_y[caster] as i64);
        let (dx, dy) = (tx as i64 - cx, ty as i64 - cy);
        let len = isqrt(dx * dx + dy * dy);
        if len == 0 {
            self.refuse(Refusal::NoTarget);
            return;
        }
        let total = fixed::from_milli(eff.p0) as i64;
        let (ux, uy, sx, sy) = if eff.p3 == WALL_FROM_CASTER {
            (dx, dy, cx, cy)
        } else {
            (-dy, dx, tx as i64 - (-dy) * total / len / 2, ty as i64 - dx * total / len / 2)
        };
        let side = eff.p2.max(1);
        let step = fixed::HALF as i64;
        let first = if eff.p3 == WALL_FROM_CASTER { 4 } else { 0 };
        let mut last = (i32::MIN, i32::MIN);
        for k in first..=total / step {
            let along = k * step;
            let (px, py) = (sx + ux * along / len, sy + uy * along / len);
            let cell = (cell_of(px as i32), cell_of(py as i32));
            if cell == last {
                continue;
            }
            last = cell;
            let _ = self.add_blocker(cell.0, cell.1, side, side, eff.p1 as u32);
        }
    }
}
