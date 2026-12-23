use jayzee_engine::seam::{RULE_SELL, RULE_TAG_BITS};

use crate::shell::seam::{Order, ACT_RULE, ORDER_ATTACK_MOVE, ORDER_MOVE};

use super::game::ItemTarget;

pub const QUEUE_ATTACK: u8 = 255;

const TAG_BITS: u32 = RULE_TAG_BITS;
const QUEUE_UNIT_BITS: u32 = 12;
const QUEUE_UNIT_MASK: u32 = (1 << QUEUE_UNIT_BITS) - 1;

const GLYPH: u8 = 0;
const BUYBACK: u8 = 1;
const TALENT: u8 = 2;
const SELL: u8 = RULE_SELL as u8;
const MOVE_ITEM: u8 = 4;
const STASH_ITEM: u8 = 5;
const UNSTASH: u8 = 6;
const PACK_STASH: u8 = 7;
const DROP_ITEM: u8 = 8;
const PICKUP_ITEM: u8 = 9;
const GIVE_ITEM: u8 = 10;
const USE_ITEM_ON: u8 = 11;
const ITEM_LOCK: u8 = 12;
const COURIER: u8 = 13;
const PATROL: u8 = 14;
const FOLLOW: u8 = 15;
const QUEUE_MOVE: u8 = 16;
const QUEUE_ATTACK_MOVE: u8 = 17;
const QUEUE_TARGET: u8 = 18;
const TAUNT: u8 = 19;
const PING: u8 = 20;
const SETTING: u8 = 21;
const COMMEND: u8 = 22;
const CHAT: u8 = 23;
const PEER_LEFT: u8 = 24;
const PEER_BACK: u8 = 25;
const COURIER_SKIN: u8 = 26;
const COURIER_PING: u8 = 27;
const REFUSED: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleAction {
    Glyph,
    Buyback,
    Talent { unit: usize, tier: u8, side: u8 },
    Sell { slot: u8 },
    MoveItem { from: u8, to: u8 },
    StashItem { slot: u8 },
    Unstash { slot: u8 },
    PackStash,
    DropItem { slot: u8, x: i64, y: i64 },
    PickupItem { id: u32 },
    GiveItem { slot: u8, target: usize },
    UseItemOn { slot: u8, target: ItemTarget },
    ItemLock { slot: u8 },
    Courier(CourierOrder),
    CourierSkin,
    CourierPing,
    Patrol { unit: usize, x: i64, y: i64 },
    Follow { unit: usize, target: usize },
    QueueOrder { unit: usize, kind: u8, x: i64, y: i64, target: Option<usize> },
    Taunt,
    Ping { kind: u8, x: i64, y: i64 },
    Setting { key: SettingKey, value: i32 },
    Commend { seat: u8 },
    Chat(ChatCommand),
    PeerLeft { player: u8 },
    PeerBack { player: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourierOrder {
    Return,
    Secret,
    TakeItems,
    Transfer,
    TransferAndReturn,
    Burst,
    Shield,
    Move { x: i64, y: i64 },
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKey {
    OneHand,
    AutoAttack,
    BottleAutoPickup,
    QuestLog,
    CourierShared,
    DenyMarks,
    QuickCast(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatCommand {
    GameInfo,
    Matchup,
    CreepStats,
    TeamCreepStats,
    CreepStatsPanel(bool),
    ShowDeny(bool),
    DenyInfo,
    Courier,
    AutoDeliver(bool),
    SecretStop(bool),
    DoubleHold,
    MoveSpeed,
    Yes,
    FreeCamera,
    Camera(i32),
    Names(i32),
    Weather(i32),
    Music(i32),
    Share(i32),
    Unshare(i32),
    RemoveShare(i32),
    Drop(i32),
    KickAfk(i32),
    Random(i32),
    Repick,
    RollHero,
    SwapList,
    Swap(i32),
    SwapAll,
    SwapCancel,
    SwitchList,
    Switch(i32),
    SwitchAccept,
    SwitchReject,
    Roll(i32),
    ScoreDetails(bool),
}

struct Wire {
    tag: u8,
    extra: u32,
    x: i32,
    y: i32,
}

fn bare(tag: u8) -> Wire {
    Wire { tag, extra: 0, x: 0, y: 0 }
}

fn small(tag: u8, value: u8) -> Wire {
    Wire { tag, extra: u32::from(value), x: 0, y: 0 }
}

fn pair(low: u8, high: u8) -> u32 {
    u32::from(low) | u32::from(high) << 8
}

fn narrow(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn id(unit: usize) -> i32 {
    i32::try_from(unit).unwrap_or(-1)
}

fn unit(value: i32) -> Option<usize> {
    usize::try_from(value).ok()
}

fn byte(extra: u32, at: u32) -> u8 {
    (extra >> (8 * at)) as u8
}

fn patrol(unit: usize, x: i64, y: i64) -> Wire {
    match u32::try_from(unit).ok().filter(|unit| unit >> (u32::BITS - TAG_BITS) == 0) {
        Some(extra) => Wire { tag: PATROL, extra, x: narrow(x), y: narrow(y) },
        None => bare(REFUSED),
    }
}

fn queued(unit: usize, kind: u8, x: i64, y: i64, target: Option<usize>) -> Wire {
    let fits = |unit: usize| u32::try_from(unit).ok().filter(|&unit| unit <= QUEUE_UNIT_MASK);
    let Some(own) = fits(unit) else { return bare(REFUSED) };
    match (kind, target) {
        (ORDER_MOVE, None) => Wire { tag: QUEUE_MOVE, extra: own, x: narrow(x), y: narrow(y) },
        (ORDER_ATTACK_MOVE, None) => Wire { tag: QUEUE_ATTACK_MOVE, extra: own, x: narrow(x), y: narrow(y) },
        (QUEUE_ATTACK, Some(target)) => match fits(target) {
            Some(target) => Wire { tag: QUEUE_TARGET, extra: own | target << QUEUE_UNIT_BITS, x: narrow(x), y: narrow(y) },
            None => bare(REFUSED),
        },
        _ => bare(REFUSED),
    }
}

fn courier(order: CourierOrder) -> Wire {
    let (code, x, y) = match order {
        CourierOrder::Return => (0, 0, 0),
        CourierOrder::Secret => (1, 0, 0),
        CourierOrder::TakeItems => (2, 0, 0),
        CourierOrder::Transfer => (3, 0, 0),
        CourierOrder::TransferAndReturn => (4, 0, 0),
        CourierOrder::Burst => (5, 0, 0),
        CourierOrder::Shield => (6, 0, 0),
        CourierOrder::Move { x, y } => (7, x, y),
        CourierOrder::Drop => (8, 0, 0),
    };
    Wire { tag: COURIER, extra: code, x: narrow(x), y: narrow(y) }
}

fn courier_from(code: u32, x: i32, y: i32) -> Option<CourierOrder> {
    Some(match code {
        0 => CourierOrder::Return,
        1 => CourierOrder::Secret,
        2 => CourierOrder::TakeItems,
        3 => CourierOrder::Transfer,
        4 => CourierOrder::TransferAndReturn,
        5 => CourierOrder::Burst,
        6 => CourierOrder::Shield,
        7 => CourierOrder::Move { x: i64::from(x), y: i64::from(y) },
        8 => CourierOrder::Drop,
        _ => return None,
    })
}

fn setting(key: SettingKey, value: i32) -> Wire {
    let extra = match key {
        SettingKey::OneHand => pair(0, 0),
        SettingKey::AutoAttack => pair(1, 0),
        SettingKey::BottleAutoPickup => pair(2, 0),
        SettingKey::QuestLog => pair(3, 0),
        SettingKey::CourierShared => pair(4, 0),
        SettingKey::DenyMarks => pair(5, 0),
        SettingKey::QuickCast(slot) => pair(6, slot),
    };
    Wire { tag: SETTING, extra, x: value, y: 0 }
}

fn setting_from(extra: u32) -> Option<SettingKey> {
    Some(match byte(extra, 0) {
        0 => SettingKey::OneHand,
        1 => SettingKey::AutoAttack,
        2 => SettingKey::BottleAutoPickup,
        3 => SettingKey::QuestLog,
        4 => SettingKey::CourierShared,
        5 => SettingKey::DenyMarks,
        6 => SettingKey::QuickCast(byte(extra, 1)),
        _ => return None,
    })
}

fn pack(action: &RuleAction) -> Wire {
    match *action {
        RuleAction::Glyph => bare(GLYPH),
        RuleAction::Buyback => bare(BUYBACK),
        RuleAction::Talent { unit, tier, side } => Wire { tag: TALENT, extra: pair(tier, side), x: id(unit), y: 0 },
        RuleAction::Sell { slot } => small(SELL, slot),
        RuleAction::MoveItem { from, to } => Wire { tag: MOVE_ITEM, extra: pair(from, to), x: 0, y: 0 },
        RuleAction::StashItem { slot } => small(STASH_ITEM, slot),
        RuleAction::Unstash { slot } => small(UNSTASH, slot),
        RuleAction::PackStash => bare(PACK_STASH),
        RuleAction::DropItem { slot, x, y } => Wire { tag: DROP_ITEM, extra: u32::from(slot), x: narrow(x), y: narrow(y) },
        RuleAction::PickupItem { id } => Wire { tag: PICKUP_ITEM, extra: 0, x: id as i32, y: 0 },
        RuleAction::GiveItem { slot, target } => Wire { tag: GIVE_ITEM, extra: u32::from(slot), x: id(target), y: 0 },
        RuleAction::UseItemOn { slot, target: ItemTarget::Unit(target) } => Wire { tag: USE_ITEM_ON, extra: pair(slot, 0), x: id(target), y: 0 },
        RuleAction::UseItemOn { slot, target: ItemTarget::Prop(prop) } => Wire { tag: USE_ITEM_ON, extra: pair(slot, 1), x: prop as i32, y: 0 },
        RuleAction::ItemLock { slot } => small(ITEM_LOCK, slot),
        RuleAction::Courier(order) => courier(order),
        RuleAction::CourierSkin => bare(COURIER_SKIN),
        RuleAction::CourierPing => bare(COURIER_PING),
        RuleAction::Patrol { unit, x, y } => patrol(unit, x, y),
        RuleAction::Follow { unit, target } => Wire { tag: FOLLOW, extra: 0, x: id(unit), y: id(target) },
        RuleAction::QueueOrder { unit, kind, x, y, target } => queued(unit, kind, x, y, target),
        RuleAction::Taunt => bare(TAUNT),
        RuleAction::Ping { kind, x, y } => Wire { tag: PING, extra: u32::from(kind), x: narrow(x), y: narrow(y) },
        RuleAction::Setting { key, value } => setting(key, value),
        RuleAction::Commend { seat } => small(COMMEND, seat),
        RuleAction::Chat(command) => {
            let (code, n) = command.code();
            Wire { tag: CHAT, extra: u32::from(code), x: n, y: 0 }
        }
        RuleAction::PeerLeft { player } => small(PEER_LEFT, player),
        RuleAction::PeerBack { player } => small(PEER_BACK, player),
    }
}

pub fn encode(player: u8, hero: u32, action: &RuleAction) -> Order {
    let wire = pack(action);
    let aux = (wire.extra << TAG_BITS | u32::from(wire.tag)) as i32;
    Order { player, unit: hero, kind: ACT_RULE, x: wire.x, y: wire.y, aux }
}

pub fn decode(order: &Order) -> Option<RuleAction> {
    if order.kind != ACT_RULE {
        return None;
    }
    let (tag, extra) = (order.aux as u8, order.aux as u32 >> TAG_BITS);
    let (x, y) = (i64::from(order.x), i64::from(order.y));
    let first = byte(extra, 0);
    Some(match tag {
        GLYPH => RuleAction::Glyph,
        BUYBACK => RuleAction::Buyback,
        TALENT => RuleAction::Talent { unit: unit(order.x)?, tier: first, side: byte(extra, 1) },
        SELL => RuleAction::Sell { slot: first },
        MOVE_ITEM => RuleAction::MoveItem { from: first, to: byte(extra, 1) },
        STASH_ITEM => RuleAction::StashItem { slot: first },
        UNSTASH => RuleAction::Unstash { slot: first },
        PACK_STASH => RuleAction::PackStash,
        DROP_ITEM => RuleAction::DropItem { slot: first, x, y },
        PICKUP_ITEM => RuleAction::PickupItem { id: order.x as u32 },
        GIVE_ITEM => RuleAction::GiveItem { slot: first, target: unit(order.x)? },
        USE_ITEM_ON if byte(extra, 1) == 0 => RuleAction::UseItemOn { slot: first, target: ItemTarget::Unit(unit(order.x)?) },
        USE_ITEM_ON => RuleAction::UseItemOn { slot: first, target: ItemTarget::Prop(order.x as u32) },
        ITEM_LOCK => RuleAction::ItemLock { slot: first },
        COURIER => RuleAction::Courier(courier_from(extra, order.x, order.y)?),
        COURIER_SKIN => RuleAction::CourierSkin,
        COURIER_PING => RuleAction::CourierPing,
        PATROL => RuleAction::Patrol { unit: extra as usize, x, y },
        FOLLOW => RuleAction::Follow { unit: unit(order.x)?, target: unit(order.y)? },
        QUEUE_MOVE => RuleAction::QueueOrder { unit: extra as usize, kind: ORDER_MOVE, x, y, target: None },
        QUEUE_ATTACK_MOVE => RuleAction::QueueOrder { unit: extra as usize, kind: ORDER_ATTACK_MOVE, x, y, target: None },
        QUEUE_TARGET => RuleAction::QueueOrder {
            unit: (extra & QUEUE_UNIT_MASK) as usize,
            kind: QUEUE_ATTACK,
            x,
            y,
            target: Some((extra >> QUEUE_UNIT_BITS) as usize),
        },
        TAUNT => RuleAction::Taunt,
        PING => RuleAction::Ping { kind: first, x, y },
        SETTING => RuleAction::Setting { key: setting_from(extra)?, value: order.x },
        COMMEND => RuleAction::Commend { seat: first },
        CHAT => RuleAction::Chat(ChatCommand::from_code(first, order.x)?),
        PEER_LEFT => RuleAction::PeerLeft { player: first },
        PEER_BACK => RuleAction::PeerBack { player: first },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::ACT_CAST;

    const X: i64 = -7 * 65_536 + 3;
    const Y: i64 = 300 * 65_536 + 41_000;
    const CHAT_CODES: u8 = 36;

    #[test]
    fn a_bot_sells_with_the_order_a_player_sells_with() {
        let sale = jayzee_engine::seam::command_to_order(&jayzee_engine::bots::BotCmd::Sell { unit: 7, slot: 5 }, 2);
        assert_eq!(sale, encode(2, 7, &RuleAction::Sell { slot: 5 }));
        assert_eq!(decode(&sale), Some(RuleAction::Sell { slot: 5 }));
    }

    fn every_action() -> Vec<RuleAction> {
        let mut all = vec![
            RuleAction::Glyph,
            RuleAction::Buyback,
            RuleAction::Talent { unit: 1023, tier: 3, side: 1 },
            RuleAction::Sell { slot: 5 },
            RuleAction::MoveItem { from: 8, to: 9 },
            RuleAction::StashItem { slot: 9 },
            RuleAction::Unstash { slot: 2 },
            RuleAction::PackStash,
            RuleAction::DropItem { slot: 4, x: X, y: Y },
            RuleAction::PickupItem { id: u32::MAX - 1 },
            RuleAction::GiveItem { slot: 1, target: 700 },
            RuleAction::UseItemOn { slot: 3, target: ItemTarget::Unit(44) },
            RuleAction::UseItemOn { slot: 3, target: ItemTarget::Prop(u32::MAX) },
            RuleAction::ItemLock { slot: 7 },
            RuleAction::CourierSkin,
            RuleAction::CourierPing,
            RuleAction::Patrol { unit: 1000, x: X, y: Y },
            RuleAction::Follow { unit: 12, target: 900 },
            RuleAction::QueueOrder { unit: 1023, kind: ORDER_MOVE, x: X, y: Y, target: None },
            RuleAction::QueueOrder { unit: 0, kind: ORDER_ATTACK_MOVE, x: X, y: Y, target: None },
            RuleAction::QueueOrder { unit: 1023, kind: QUEUE_ATTACK, x: X, y: Y, target: Some(4095) },
            RuleAction::Taunt,
            RuleAction::Ping { kind: 6, x: X, y: Y },
            RuleAction::Commend { seat: 9 },
            RuleAction::PeerLeft { player: 4 },
            RuleAction::PeerBack { player: 15 },
        ];
        let couriers = [
            CourierOrder::Return,
            CourierOrder::Secret,
            CourierOrder::TakeItems,
            CourierOrder::Transfer,
            CourierOrder::TransferAndReturn,
            CourierOrder::Burst,
            CourierOrder::Shield,
            CourierOrder::Move { x: X, y: Y },
            CourierOrder::Drop,
        ];
        all.extend(couriers.map(RuleAction::Courier));
        let keys = [
            SettingKey::OneHand,
            SettingKey::AutoAttack,
            SettingKey::BottleAutoPickup,
            SettingKey::QuestLog,
            SettingKey::CourierShared,
            SettingKey::DenyMarks,
            SettingKey::QuickCast(5),
        ];
        all.extend(keys.map(|key| RuleAction::Setting { key, value: -1 }));
        all.extend((0..CHAT_CODES).filter_map(|code| ChatCommand::from_code(code, 1)).map(RuleAction::Chat));
        all
    }

    #[test]
    fn every_action_survives_the_wire() {
        let all = every_action();
        assert!(all.len() > usize::from(CHAT_CODES) + 30);
        for action in all {
            let order = encode(3, 77, &action);
            assert_eq!((order.player, order.unit, order.kind), (3, 77, ACT_RULE));
            assert_eq!(decode(&order), Some(action));
        }
    }

    #[test]
    fn what_the_wire_cannot_carry_and_what_is_no_action_decode_to_nothing() {
        let wide = RuleAction::QueueOrder { unit: 5000, kind: ORDER_MOVE, x: 0, y: 0, target: None };
        assert_eq!(decode(&encode(0, 1, &wide)), None);
        let unknown = RuleAction::QueueOrder { unit: 5, kind: 99, x: 0, y: 0, target: None };
        assert_eq!(decode(&encode(0, 1, &unknown)), None);
        assert_eq!(decode(&Order { player: 0, unit: 1, kind: ACT_CAST, x: 0, y: 0, aux: 0 }), None);
    }
}
