use std::collections::BTreeMap;

use super::frames::WireOrder;
use crate::shell::seam::{ACT_ATTACK, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};

pub const STALE_MS: f64 = 2000.0;
const TRIP_WINDOW_MS: f64 = 30_000.0;

pub fn is_movement(order: &WireOrder) -> bool {
    matches!(order.cmd, ORDER_MOVE | ORDER_STOP | ORDER_ATTACK_MOVE | ORDER_HOLD)
}

pub fn is_strike(order: &WireOrder) -> bool {
    matches!(order.cmd, ACT_ATTACK | ACT_CAST | ACT_CAST_POINT | ACT_ITEM | ACT_ITEM_POINT)
}

#[derive(Clone, Copy, Debug)]
pub struct Trip {
    shortest: f64,
    before: f64,
    turned_at: f64,
}

impl Default for Trip {
    fn default() -> Trip {
        Trip { shortest: f64::INFINITY, before: f64::INFINITY, turned_at: f64::NEG_INFINITY }
    }
}

impl Trip {
    pub fn sample(&mut self, sent_ms: u64, now_ms: f64) {
        if now_ms - self.turned_at > TRIP_WINDOW_MS {
            (self.before, self.shortest, self.turned_at) = (self.shortest, f64::INFINITY, now_ms);
        }
        self.shortest = self.shortest.min(now_ms - sent_ms as f64);
    }

    pub fn expected_at(&self, sent_ms: u64, now_ms: f64) -> f64 {
        let usual = self.shortest.min(self.before);
        if usual.is_finite() { sent_ms as f64 + usual } else { now_ms }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub peer: u32,
    pub order: WireOrder,
    pub at_ms: u64,
    pub due_ms: f64,
}

#[derive(Default)]
pub struct Sifted {
    pub orders: Vec<(u32, WireOrder)>,
    pub dropped: BTreeMap<u32, u32>,
}

pub fn sift(held: &mut Vec<Asked>, limit: usize, told: impl Fn(u32, u32) -> Option<u64>, now_ms: f64) -> Sifted {
    let mut newest: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    for asked in held.iter().filter(|asked| is_movement(&asked.order)) {
        let at = newest.entry((asked.peer, asked.order.unit)).or_insert(asked.at_ms);
        *at = asked.at_ms.max(*at);
    }
    let mut sifted = Sifted::default();
    let count = held.len().min(limit);
    for asked in held.drain(..count) {
        let late = now_ms - asked.due_ms > STALE_MS;
        if late && is_strike(&asked.order) {
            *sifted.dropped.entry(asked.peer).or_insert(0) += 1;
            continue;
        }
        let latest = newest.get(&(asked.peer, asked.order.unit)).copied().max(told(asked.peer, asked.order.unit));
        if late && is_movement(&asked.order) && latest > Some(asked.at_ms) {
            continue;
        }
        sifted.orders.push((asked.peer, asked.order));
    }
    sifted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::{ACT_BUY, ACT_RULE};

    fn asked(cmd: u8, unit: u32, at_ms: u64, due_ms: f64) -> Asked {
        Asked { peer: 2, order: WireOrder { player: 1, cmd, unit, x: at_ms as i32, y: 0, aux: 0 }, at_ms, due_ms }
    }

    fn kinds(sifted: &Sifted) -> Vec<(u8, u32, i32)> {
        sifted.orders.iter().map(|(_, order)| (order.cmd, order.unit, order.x)).collect()
    }

    #[test]
    fn late_strikes_go_only_the_newest_late_move_stays_and_purchases_always_stay() {
        let mut held = vec![
            asked(ORDER_MOVE, 1, 10, 0.0),
            asked(ACT_CAST, 1, 11, 0.0),
            asked(ACT_BUY, 1, 12, 0.0),
            asked(ORDER_MOVE, 3, 13, 0.0),
            asked(ORDER_STOP, 1, 14, 0.0),
            asked(ACT_RULE, 1, 15, 0.0),
            asked(ACT_ATTACK, 1, 16, 9000.0),
        ];
        let sifted = sift(&mut held, 100, |_, _| None, 10_000.0);
        assert_eq!(kinds(&sifted), vec![(ACT_BUY, 1, 12), (ORDER_MOVE, 3, 13), (ORDER_STOP, 1, 14), (ACT_RULE, 1, 15), (ACT_ATTACK, 1, 16)]);
        assert_eq!(sifted.dropped, BTreeMap::from([(2, 1)]));
        assert!(held.is_empty());
    }

    #[test]
    fn a_late_move_gives_way_to_a_newer_one_that_is_still_on_its_way() {
        let late = asked(ORDER_MOVE, 1, 10, 0.0);
        assert!(sift(&mut vec![late], 9, |_, _| Some(11), 5000.0).orders.is_empty());
        assert_eq!(sift(&mut vec![late], 9, |_, _| Some(10), 5000.0).orders.len(), 1);
        assert_eq!(sift(&mut vec![late], 9, |_, _| Some(11), STALE_MS).orders.len(), 1, "a move in time is never skipped");
    }

    #[test]
    fn age_counts_from_the_links_usual_trip_and_not_from_the_clocks() {
        let mut trip = Trip::default();
        assert_eq!(trip.expected_at(5, 700.0), 700.0);
        trip.sample(100_000, 2600.0);
        trip.sample(100_100, 3900.0);
        assert_eq!(trip.expected_at(100_200, 0.0), 2800.0);
        trip.sample(140_000, 45_000.0);
        assert_eq!(trip.expected_at(140_000, 0.0), 42_600.0, "one slow packet does not move the usual trip");
        trip.sample(180_000, 85_000.0);
        assert_eq!(trip.expected_at(180_000, 0.0), 85_000.0, "a path that stays slower becomes the usual one");
    }
}
