use super::lobby::Lobby;
use super::seam::{Engine, Order, PlayerId};
use crate::net::frames::WireOrder;

pub struct Refused {
    pub peer: u32,
    pub unit: u32,
    pub reason: &'static str,
}

pub fn host_accept(incoming: &[(u32, WireOrder)], lobby: &Lobby, engine: &dyn Engine) -> (Vec<Order>, Vec<Refused>) {
    let mut accepted = Vec::new();
    let mut refused = Vec::new();
    for &(peer, w) in incoming {
        let order = Order { player: w.player, unit: w.unit, kind: w.cmd, x: w.x, y: w.y };
        match lobby.human_seat_of(peer) {
            None => refused.push(Refused { peer, unit: w.unit, reason: "sender has no seat" }),
            Some(seat) if seat != w.player => refused.push(Refused { peer, unit: w.unit, reason: "order names another seat" }),
            Some(_) if engine.owner_of(w.unit) != Some(w.player) => refused.push(Refused { peer, unit: w.unit, reason: "unit is not owned by the sender" }),
            Some(_) => accepted.push(order),
        }
    }
    accepted
}

pub fn host_bot_orders(lobby: &Lobby, engine: &mut dyn Engine) -> Vec<Order> {
    let mut out = Vec::new();
    for seat in lobby.bot_seats() {
        for o in engine.bot_orders(seat) {
            if engine.owner_of(o.unit) == Some(seat) {
                out.push(o);
            }
        }
    }
    out
}

pub fn seat_of_host_bot(seat: PlayerId) -> PlayerId {
    seat
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::{UnitView};

    struct Fake {
        owners: Vec<(u32, PlayerId)>,
    }

    impl Engine for Fake {
        fn tick(&mut self, _: &[Order]) -> Result<(), String> { Ok(()) }
        fn tick_number(&self) -> u32 { 0 }
        fn hash(&self) -> u64 { 0 }
        fn owner_of(&self, unit: u32) -> Option<PlayerId> { self.owners.iter().find(|(u, _)| *u == unit).map(|(_, o)| *o) }
        fn view(&self, _: PlayerId) -> Vec<UnitView> { Vec::new() }
        fn units_of(&self, _: PlayerId) -> Vec<u32> { Vec::new() }
        fn bot_orders(&mut self, seat: PlayerId) -> Vec<Order> {
            vec![Order { player: seat, unit: 5, kind: 0, x: 1, y: 1 }]
        }
    }

    fn order(unit: u32, player: u8) -> WireOrder {
        WireOrder { player, cmd: 0, unit, x: 0, y: 0 }
    }

    #[test]
    fn the_host_refuses_units_the_sender_does_not_own() {
        let mut lobby = Lobby::new(true);
        lobby.claim(0, 7).unwrap();
        let engine = Fake { owners: vec![(1, 0), (2, 1)] };
        let (accepted, refused) = host_accept(&[(7, order(1, 0)), (7, order(2, 0))], &lobby, &engine);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].unit, 1);
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].reason, "unit is not owned by the sender");
    }

    #[test]
    fn a_peer_without_a_seat_is_refused() {
        let lobby = Lobby::new(true);
        let engine = Fake { owners: vec![(1, 0)] };
        let (accepted, refused) = host_accept(&[(9, order(1, 0))], &lobby, &engine);
        assert!(accepted.is_empty());
        assert_eq!(refused[0].reason, "sender has no seat");
    }

    #[test]
    fn bot_seats_order_their_own_units_only() {
        let mut lobby = Lobby::new(true);
        lobby.fill_with_bots().unwrap();
        let mut engine = Fake { owners: vec![(5, 2)] };
        let orders = host_bot_orders(&lobby, &mut engine);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].player, 2);
    }
}
