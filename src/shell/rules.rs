use super::chat_view::{Channel, ChatLine};
use super::lobby::{Action, Lobby};
use super::plugin::LOCAL_PEER;
use super::seam::{
    Engine, Order, PlayerId, SeatKind, ACT_ATTACK, ACT_BUY, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ACT_RULE, ACT_SKILL, ORDER_ATTACK_MOVE,
    ORDER_HOLD, ORDER_MOVE, ORDER_STOP,
};
use crate::games::moba::action::{self, RuleAction};
use crate::net::frames::WireOrder;
use jayzee_engine::bots::Bots;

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
            Some(_) if only_the_host_may_send(&order) => refused.push(Refused { peer, unit: w.unit, reason: "only the host reports a player leaving" }),
            Some(_) if !is_well_formed(&order) => refused.push(Refused { peer, unit: w.unit, reason: "the engine knows no such order" }),
            Some(_) => accepted.push(order),
        }
    }
    (accepted, refused)
}

fn is_well_formed(order: &Order) -> bool {
    match order.kind {
        ORDER_MOVE | ORDER_STOP | ORDER_ATTACK_MOVE | ORDER_HOLD | ACT_RULE => true,
        ACT_CAST | ACT_ITEM | ACT_SKILL => order.x >= 0,
        ACT_ATTACK | ACT_BUY | ACT_CAST_POINT | ACT_ITEM_POINT => order.aux >= 0,
        _ => false,
    }
}

fn only_the_host_may_send(order: &Order) -> bool {
    matches!(action::decode(order), Some(RuleAction::PeerLeft { .. } | RuleAction::PeerBack { .. }))
}

pub fn presence_order(peer: u32, gone: bool, lobby: &Lobby, engine: &dyn Engine) -> Option<Order> {
    let player = lobby.human_seat_of(peer)?;
    let hero = engine.hud(player).hero?.unit;
    let change = if gone { RuleAction::PeerLeft { player } } else { RuleAction::PeerBack { player } };
    Some(action::encode(player, hero, &change))
}

pub fn host_chat(peer: u32, body: &[u8], lobby: &Lobby) -> Result<ChatLine, &'static str> {
    let seat = lobby.human_seat_of(peer).ok_or("sender has no seat")?;
    let line = ChatLine::decode(body)?;
    if line.seat != seat {
        return Err("chat names another seat");
    }
    Ok(line)
}

pub fn hears(line: &ChatLine, listener: PlayerId, engine: &dyn Engine) -> bool {
    line.channel == Channel::All || engine.team_of(line.seat) == engine.team_of(listener)
}

pub fn remote_listeners(line: &ChatLine, lobby: &Lobby, engine: &dyn Engine) -> Vec<u32> {
    lobby
        .seats
        .iter()
        .enumerate()
        .filter(|(_, seat)| seat.kind == SeatKind::Human && seat.peer != LOCAL_PEER)
        .filter(|&(player, _)| hears(line, player as PlayerId, engine))
        .map(|(_, seat)| seat.peer)
        .collect()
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
    use crate::shell::seam::UnitView;

    struct Fake {
        owners: Vec<(u32, PlayerId)>,
    }

    impl Engine for Fake {
        fn tick(&mut self, _: &[Order]) -> Result<(), String> { Ok(()) }
        fn tick_number(&self) -> u32 { 0 }
        fn hash(&self) -> u64 { 0 }
        fn team_of(&self, player: PlayerId) -> u8 { player / 5 }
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

    fn seated(seats: &[(u32, u8)]) -> Lobby {
        let mut lobby = Lobby::server();
        for &(peer, seat) in seats {
            lobby.act(peer, Action::Claim(seat)).unwrap();
        }
        lobby
    }

    #[test]
    fn the_host_refuses_units_the_sender_does_not_own() {
        let lobby = seated(&[(7, 0)]);
        let engine = Fake { owners: vec![(1, 0), (2, 1)] };
        let (accepted, refused) = host_accept(&[(7, order(1, 0)), (7, order(2, 0))], &lobby, &engine);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].unit, 1);
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].reason, "unit is not owned by the sender");
    }

    #[test]
    fn an_order_the_engine_cannot_read_is_refused_before_it_can_stop_a_tick() {
        let lobby = seated(&[(7, 0)]);
        let engine = Fake { owners: vec![(1, 0)] };
        let bad = [WireOrder { cmd: 99, ..order(1, 0) }, WireOrder { cmd: ACT_CAST, x: -1, ..order(1, 0) }, WireOrder { cmd: ACT_BUY, aux: -4, ..order(1, 0) }];
        let incoming: Vec<(u32, WireOrder)> = bad.iter().map(|&w| (7, w)).chain([(7, WireOrder { cmd: ACT_CAST, aux: -1, ..order(1, 0) })]).collect();
        let (accepted, refused) = host_accept(&incoming, &lobby, &engine);
        assert_eq!((accepted.len(), refused.len()), (1, 3));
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
    fn a_player_cannot_report_another_player_as_gone() {
        let lobby = seated(&[(7, 0)]);
        let engine = Fake { owners: vec![(1, 0)] };
        let forged = action::encode(0, 1, &RuleAction::PeerLeft { player: 3 });
        let wire = WireOrder { player: forged.player, cmd: forged.kind, unit: forged.unit, x: forged.x, y: forged.y, aux: forged.aux };
        let (accepted, refused) = host_accept(&[(7, wire)], &lobby, &engine);
        assert!(accepted.is_empty());
        assert_eq!(refused[0].reason, "only the host reports a player leaving");
    }

    #[test]
    fn chat_carries_the_senders_own_seat_and_team_chat_stays_in_the_team() {
        let lobby = seated(&[(7, 0), (8, 1), (9, 5)]);
        let engine = Fake { owners: Vec::new() };
        let line = ChatLine { seat: 0, channel: Channel::Allies, text: "go mid".to_owned() };
        assert!(host_chat(8, &line.encode(), &lobby).is_err());
        let heard = host_chat(7, &line.encode(), &lobby).unwrap();
        assert_eq!(remote_listeners(&heard, &lobby, &engine), vec![7, 8]);
        let shout = ChatLine { channel: Channel::All, ..line };
        assert_eq!(remote_listeners(&shout, &lobby, &engine), vec![7, 8, 9]);
    }

    #[test]
    fn bot_orders_pass_only_for_bot_seats_and_owned_units() {
        let mut lobby = seated(&[(7, 0)]);
        lobby.act(7, Action::FillBots).unwrap();
        let mut engine = Fake { owners: vec![(5, 2), (1, 0)] };
        let mut bots = Bots::default();
        let orders = host_bot_orders(&lobby, &mut engine, &mut bots, 0);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].player, 2);
        assert_eq!(orders[0].unit, 5);
    }
}
