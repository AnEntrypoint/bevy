use super::lobby::{Action, Lobby};
use super::seam::{Engine, Order};
use crate::engine::bots::Bots;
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
        let order = Order { player: w.player, unit: w.unit, kind: w.cmd, x: w.x, y: w.y, aux: w.aux };
        match lobby.human_seat_of(peer) {
            None => refused.push(Refused { peer, unit: w.unit, reason: "sender has no seat" }),
            Some(seat) if seat != w.player => refused.push(Refused { peer, unit: w.unit, reason: "order names another seat" }),
            Some(_) if engine.owner_of(w.unit) != Some(w.player) => refused.push(Refused { peer, unit: w.unit, reason: "unit is not owned by the sender" }),
            Some(_) => accepted.push(order),
        }
    }
    (accepted, refused)
}

pub fn host_bot_orders(lobby: &Lobby, engine: &mut dyn Engine, bots: &mut Bots, ticks: u32) -> Vec<Order> {
    let bot_seats = lobby.bot_seats();
    engine
        .bot_orders(bots, ticks)
        .into_iter()
        .filter(|o| bot_seats.contains(&o.player) && engine.owner_of(o.unit) == Some(o.player))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::{UnitView, ORDER_MOVE};
    use crate::shell::seam::PlayerId;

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
        fn bot_orders(&mut self, _: &mut Bots, _: u32) -> Vec<Order> {
            vec![Order::new(2, 5, ORDER_MOVE, 1, 1), Order::new(0, 1, ORDER_MOVE, 1, 1)]
        }
    }

    fn order(unit: u32, player: u8) -> WireOrder {
        WireOrder { player, cmd: 0, unit, x: 0, y: 0, aux: 0 }
    }

    #[test]
    fn the_host_refuses_units_the_sender_does_not_own() {
        let mut lobby = Lobby::server();
        lobby.act(7, Action::Claim(0)).unwrap();
        let engine = Fake { owners: vec![(1, 0), (2, 1)] };
        let (accepted, refused) = host_accept(&[(7, order(1, 0)), (7, order(2, 0))], &lobby, &engine);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].unit, 1);
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].reason, "unit is not owned by the sender");
    }

    #[test]
    fn a_peer_without_a_seat_is_refused() {
        let lobby = Lobby::server();
        let engine = Fake { owners: vec![(1, 0)] };
        let (accepted, refused) = host_accept(&[(9, order(1, 0))], &lobby, &engine);
        assert!(accepted.is_empty());
        assert_eq!(refused[0].reason, "sender has no seat");
    }

    #[test]
    fn bot_orders_pass_only_for_bot_seats_and_owned_units() {
        let mut lobby = Lobby::server();
        lobby.act(7, Action::Claim(0)).unwrap();
        lobby.act(7, Action::FillBots).unwrap();
        let mut engine = Fake { owners: vec![(5, 2), (1, 0)] };
        let mut bots = Bots::default();
        let orders = host_bot_orders(&lobby, &mut engine, &mut bots, 0);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].player, 2);
        assert_eq!(orders[0].unit, 5);
    }
}
