use std::collections::BTreeMap;

use super::frames::WireOrder;
use crate::shell::seam::{ORDER_ATTACK_MOVE, ORDER_MOVE};

const TRUSTED_MS: f64 = 6000.0;
const CELL: f32 = 65536.0;
const ARRIVED_CELLS: f32 = 0.5;

struct Hint {
    order: WireOrder,
    since_ms: f64,
}

#[derive(bevy::prelude::Resource, Default)]
pub struct Foretold(BTreeMap<u32, Hint>);

impl Foretold {
    pub fn asked(&mut self, orders: &[WireOrder], now_ms: f64) {
        for order in orders {
            if matches!(order.cmd, ORDER_MOVE | ORDER_ATTACK_MOVE) {
                self.0.insert(order.unit, Hint { order: *order, since_ms: now_ms });
            } else {
                self.0.remove(&order.unit);
            }
        }
    }

    pub fn answered(&mut self, orders: &[WireOrder]) {
        for order in orders {
            if self.0.get(&order.unit).is_some_and(|hint| hint.order == *order) {
                self.0.remove(&order.unit);
            }
        }
    }

    pub fn expire(&mut self, now_ms: f64) {
        self.0.retain(|_, hint| now_ms - hint.since_ms < TRUSTED_MS);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn heading(&self, unit: u32, at: (f32, f32)) -> Option<f32> {
        let order = self.0.get(&unit)?.order;
        let (dx, dy) = (order.x as f32 / CELL - at.0, order.y as f32 / CELL - at.1);
        (dx.hypot(dy) > ARRIVED_CELLS).then(|| dy.atan2(dx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::ORDER_STOP;

    fn order(cmd: u8, x: i32, y: i32) -> WireOrder {
        WireOrder { player: 1, cmd, unit: 4, x: x << 16, y: y << 16, aux: 0 }
    }

    #[test]
    fn a_move_turns_the_unit_until_the_host_answers_or_the_hint_grows_old() {
        let mut hints = Foretold::default();
        hints.asked(&[order(ORDER_MOVE, 5, 9)], 0.0);
        assert_eq!(hints.heading(4, (5.0, 2.0)), Some(std::f32::consts::FRAC_PI_2));
        assert_eq!(hints.heading(4, (5.0, 8.9)), None);
        assert_eq!(hints.heading(3, (0.0, 0.0)), None);
        hints.answered(&[order(ORDER_MOVE, 1, 1)]);
        assert!(!hints.is_empty(), "the answer to an earlier order leaves the later one shown");
        hints.answered(&[order(ORDER_MOVE, 5, 9)]);
        assert!(hints.is_empty());
        hints.asked(&[order(ORDER_MOVE, 5, 9)], 0.0);
        hints.expire(TRUSTED_MS - 1.0);
        assert!(!hints.is_empty());
        hints.expire(TRUSTED_MS);
        assert!(hints.is_empty());
        hints.asked(&[order(ORDER_MOVE, 5, 9), order(ORDER_STOP, 0, 0)], 0.0);
        assert!(hints.is_empty());
    }
}
