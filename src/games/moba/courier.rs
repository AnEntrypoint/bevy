use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::replay_commands::Command;

use super::action::{ChatCommand, CourierOrder, RuleAction};
use super::bounty;
use super::courier_data::{home, is_courier_kind, is_flying, next_kind};
use super::game::{milli, Death, Game, ItemRow, TICKS, WHOLE};
use super::pings::{Note, PING_EVENT};

const COURIER: &str = "courier";
const FLYING: &str = "courier_flying";
const LIMIT: usize = 2;
const REVIVE_GROUND_S: i64 = 140;
const REVIVE_FLYING_S: i64 = 180;
const FLYING_UNLOCK_S: i64 = 180;
const PRICE_GROUND: i64 = 120;
const PRICE_FLYING: i64 = 340;
const SPAWN_AFTER_TICK: i64 = 2;
const FIRST_SEED: i64 = 40503;
const PICKUP_REACH_MILLI: i64 = 20312;
const FOLLOW_BREAK_MILLI: i64 = 93750;
const ARRIVE_MILLI: i64 = 1000;
const TEND_EVERY: i64 = TICKS / 4;
const STALL_TICKS: i64 = 3 * TICKS;
const INVENTORY_SLOTS: usize = 6;
const ORDER_MOVE: u8 = 0;
const ORDER_STOP: u8 = 1;
const ORDER_FOLLOW: u8 = 5;
const BURST: &str = "courier_burst";
const DELIVER: &str = "courier_deliver";
const SHIELD: &str = "courier_shield";
const SECRET_DEPOT: &str = "secret_depot";
const PING_COLOUR: &str = "#ffffff";
const PING_SECONDS: i64 = 1;
const PICKUP_DELAY_TICKS: i64 = 2;

const DROP_EXEMPT: [&str; 13] = [
    "bottle_illusion",
    "bottle_haste",
    "bottle_double_damage",
    "bottle_regeneration",
    "bottle_invisibility",
    "bottle_bounty",
    "bottle_illusion_loan",
    "bottle_haste_loan",
    "bottle_double_damage_loan",
    "bottle_regeneration_loan",
    "bottle_invisibility_loan",
    "bottle_bounty_loan",
    "aegis",
];

struct Rect {
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
}

const RECTS: [Rect; 2] = [
    Rect { x0: 53000, x1: 58500, y0: 267000, y1: 271000 },
    Rect { x0: 257937, x1: 264937, y0: 65500, y1: 70000 },
];

const BASES: [Rect; 2] = [
    Rect { x0: 39000, x1: 70500, y0: 253000, y1: 284500 },
    Rect { x0: 249000, x1: 284000, y0: 51500, y1: 82000 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Drop,
    Pickup,
    Ping,
    SecretShop,
    Skin,
    Burst,
}

impl Action {
    fn cooldown_ticks(self) -> i64 {
        match self {
            Action::Drop => 3 * TICKS,
            Action::Pickup => 6 * TICKS,
            Action::Ping => 5 * TICKS,
            Action::SecretShop => TICKS,
            Action::Skin => TICKS / 8,
            Action::Burst => 0,
        }
    }
}

struct Revive {
    at: i64,
    kind: String,
    player: u8,
    x: i64,
    y: i64,
}

struct PickupJob {
    unit: usize,
    ids: Vec<u32>,
    at: i64,
}

#[derive(Clone, Copy)]
struct MoveMark {
    tx: i64,
    ty: i64,
    x: i64,
    y: i64,
    at: i64,
}

#[derive(Default)]
pub struct State {
    revive: Vec<Revive>,
    reported: BTreeMap<u8, (usize, i64)>,
    spawned: bool,
    seed: Option<i64>,
    ready_at: BTreeMap<(usize, Action), i64>,
    pickups: Vec<PickupJob>,
    stop_visit: BTreeMap<usize, u8>,
    pub errand: BTreeSet<usize>,
    auto_delivery_off: BTreeSet<u8>,
    move_marks: BTreeMap<usize, MoveMark>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { revive: _, reported: _, spawned: _, seed: _, ready_at, pickups, stop_visit, errand, auto_delivery_off: _, move_marks } = self;
        stop_visit.remove(&unit);
        errand.remove(&unit);
        move_marks.remove(&unit);
        ready_at.retain(|&(courier, _), _| courier != unit);
        pickups.retain(|job| job.unit != unit);
    }
}

pub fn next_ground_id(g: &Game) -> u32 {
    let queued = g.r.queued.iter().filter(|cmd| matches!(cmd, Command::DropGround { .. } | Command::DropUnitItem { .. })).count();
    g.w.ground.next.wrapping_add(queued as u32)
}

pub fn drop_unit_item(g: &mut Game, unit: usize, slot: usize, x: i64, y: i64) -> u32 {
    let id = next_ground_id(g);
    g.cmd_drop_item(unit, slot, x, y);
    id
}

fn kind_of<'g>(g: &'g Game, unit: usize) -> &'g str {
    let kind = g.w.type_of.get(unit).and_then(|&kind| usize::try_from(kind).ok()).and_then(|kind| g.w.cat.units.get(kind));
    kind.map_or("", |def| g.w.cat.name(def.name))
}

pub fn is_courier(g: &Game, unit: usize) -> bool {
    g.alive(unit) && is_courier_kind(kind_of(g, unit))
}

pub fn living(g: &Game) -> Vec<usize> {
    (0..g.unit_count()).filter(|&unit| is_courier(g, unit)).collect()
}

fn side(g: &Game, player: u8) -> usize {
    usize::from(g.team(player) != 0)
}

fn centre_of(rect: &Rect) -> (i64, i64) {
    (milli((rect.x0 + rect.x1) / 2), milli((rect.y0 + rect.y1) / 2))
}

fn roll(g: &mut Game, span: i64) -> i64 {
    let seed = (g.r.m.courier.seed.unwrap_or(FIRST_SEED) * 1103515245 + 12345) % 2147483648;
    g.r.m.courier.seed = Some(seed);
    seed % (span + 1)
}

fn change_skin(g: &mut Game, unit: usize) -> Result<(), &'static str> {
    let kind = g.unit_kind(unit);
    let target = next_kind(&kind, &mut |n| g.random(n)).ok_or("refused")?;
    if g.morph(unit, target) { Ok(()) } else { Err("refused") }
}

pub fn shared(g: &mut Game, unit: usize, who: u8) -> bool {
    if !is_courier(g, unit) {
        return false;
    }
    let owner = g.owner(unit);
    if g.hostile(owner, who) {
        return false;
    }
    owner == who || bounty::hero_of(g, owner).is_none() || g.setting(owner, "courier_shared") == 1
}

pub fn first(g: &Game, ids: &[usize]) -> Option<usize> {
    ids.iter().copied().find(|&unit| is_courier(g, unit))
}

fn go_home(g: &mut Game, unit: usize) {
    let owner = g.owner(unit);
    let (x, y) = centre_of(&RECTS[side(g, owner)]);
    g.queue_clear(unit);
    g.cmd_order(unit, x, y);
}

pub fn send_home(g: &mut Game, ids: &[usize], hero: Option<usize>) -> bool {
    if hero.is_some() {
        return false;
    }
    let mut sent = false;
    for &unit in ids {
        if is_courier(g, unit) {
            go_home(g, unit);
            sent = true;
        }
    }
    sent
}

fn cooling(g: &Game, unit: usize, action: Action) -> bool {
    g.r.m.courier.ready_at.get(&(unit, action)).is_some_and(|&at| g.ticks() < at)
}

fn start_cooldown(g: &mut Game, unit: usize, action: Action) {
    let at = g.ticks() + action.cooldown_ticks();
    g.r.m.courier.ready_at.insert((unit, action), at);
}

fn in_base(g: &Game, unit: usize) -> bool {
    let rect = &BASES[side(g, g.owner(unit))];
    let (x, y) = g.position(unit);
    x >= milli(rect.x0) && x <= milli(rect.x1) && y >= milli(rect.y0) && y <= milli(rect.y1)
}

fn on_ground(g: &Game, unit: usize) -> bool {
    !is_flying(kind_of(g, unit))
}

fn drop_point(g: &Game, unit: usize, owner: Option<u8>) -> (i64, i64) {
    let at_home = owner
        .filter(|&owner| !g.hostile(g.owner(unit), owner) && (on_ground(g, unit) || in_base(g, unit)))
        .and_then(home);
    match at_home {
        Some((x, y)) => (milli(x), milli(y)),
        None => g.position(unit),
    }
}

fn drop_items(g: &mut Game, unit: usize) {
    for row in g.unit_items(unit) {
        if !DROP_EXEMPT.contains(&row.name.as_str()) {
            let (x, y) = drop_point(g, unit, row.owner);
            g.cmd_drop_item(unit, row.slot, x, y);
        }
    }
}

fn drop_rows(g: &mut Game, courier: usize, rows: &[ItemRow], x: i64, y: i64) -> Vec<u32> {
    rows.iter().map(|row| drop_unit_item(g, courier, row.slot, x, y)).collect()
}

fn schedule_pickup(g: &mut Game, unit: usize, ids: Vec<u32>) {
    if !ids.is_empty() {
        let at = g.ticks() + PICKUP_DELAY_TICKS;
        g.r.m.courier.pickups.push(PickupJob { unit, ids, at });
    }
}

fn live_hero_of(g: &mut Game, player: u8) -> Option<usize> {
    bounty::hero_of(g, player).filter(|&hero| g.alive(hero))
}

fn pickup_items(g: &mut Game, who: u8) -> Result<(), &'static str> {
    let hero = live_hero_of(g, who).ok_or("noHero")?;
    let (home_x, home_y) = home(who).map(|(x, y)| (milli(x), milli(y))).ok_or("noHero")?;
    let base = g.units(Some(who)).into_iter().find(|&unit| is_courier(g, unit) && on_ground(g, unit)).ok_or("noCourier")?;
    let (hx, hy) = g.position(hero);
    let mut dropped = Vec::new();
    for courier in living(g) {
        if g.within(courier, hx, hy, PICKUP_REACH_MILLI) {
            let rows: Vec<ItemRow> = g.unit_items(courier).into_iter().filter(|row| row.owner == Some(who)).collect();
            dropped.extend(drop_rows(g, courier, &rows, home_x, home_y));
        }
    }
    schedule_pickup(g, base, dropped);
    Ok(())
}

fn collect_pickups(g: &mut Game, now: i64) {
    if g.r.m.courier.pickups.is_empty() {
        return;
    }
    let (due, left): (Vec<PickupJob>, Vec<PickupJob>) = std::mem::take(&mut g.r.m.courier.pickups).into_iter().partition(|job| now >= job.at);
    g.r.m.courier.pickups = left;
    for job in due {
        if g.alive(job.unit) {
            for id in job.ids {
                g.cmd_pickup_item(job.unit, id);
            }
        }
    }
}

pub fn stalled(g: &mut Game, unit: usize) -> bool {
    let order = g.order_of(unit);
    if order.kind != ORDER_MOVE || g.within(unit, order.x, order.y, ARRIVE_MILLI) {
        g.r.m.courier.move_marks.remove(&unit);
        return false;
    }
    let now = g.ticks();
    match g.r.m.courier.move_marks.get(&unit).copied() {
        Some(mark) if mark.tx == order.x && mark.ty == order.y && g.within(unit, mark.x, mark.y, ARRIVE_MILLI) => now - mark.at >= STALL_TICKS,
        _ => {
            let (x, y) = g.position(unit);
            g.r.m.courier.move_marks.insert(unit, MoveMark { tx: order.x, ty: order.y, x, y, at: now });
            false
        }
    }
}

fn idle(g: &Game, unit: usize) -> bool {
    let order = g.order_of(unit);
    order.kind == ORDER_STOP || (order.kind == ORDER_MOVE && g.within(unit, order.x, order.y, ARRIVE_MILLI))
}

fn secret_depot_for(g: &Game, player: u8) -> Option<(i64, i64)> {
    let (hx, hy) = centre_of(&RECTS[side(g, player)]);
    g.props(SECRET_DEPOT)
        .into_iter()
        .map(|row| (i64::from(row.x), i64::from(row.y)))
        .min_by_key(|&(x, y)| {
            let (dx, dy) = ((x - hx).div_euclid(WHOLE), (y - hy).div_euclid(WHOLE));
            dx * dx + dy * dy
        })
}

fn auto_delivery_on(g: &Game, owner: u8) -> bool {
    !g.r.m.courier.auto_delivery_off.contains(&owner)
}

fn secret_stop_on(g: &Game, owner: u8) -> bool {
    g.setting(owner, "secretstop") == 1
}

fn near_point(x: i64, y: i64, px: i64, py: i64, reach: i64) -> bool {
    let (dx, dy) = (x - px, y - py);
    dx * dx + dy * dy <= reach * reach
}

fn visits_secret_depot(g: &mut Game, unit: usize, owner: u8) -> bool {
    if g.r.m.courier.stop_visit.get(&unit) == Some(&owner) {
        return false;
    }
    let Some((x, y)) = secret_depot_for(g, owner) else { return false };
    if g.within(unit, x, y, PICKUP_REACH_MILLI) || stalled(g, unit) {
        g.r.m.courier.stop_visit.insert(unit, owner);
        return false;
    }
    let order = g.order_of(unit);
    if !(order.kind == ORDER_MOVE && near_point(order.x, order.y, x, y, milli(ARRIVE_MILLI))) {
        g.queue_clear(unit);
        g.cmd_order(unit, x, y);
    }
    true
}

struct Batch {
    owner: u8,
    hero: Option<usize>,
    rows: Vec<ItemRow>,
}

fn batches_by_owner(g: &mut Game, unit: usize) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    for row in g.unit_items(unit) {
        let Some(owner) = row.owner else { continue };
        if DROP_EXEMPT.contains(&row.name.as_str()) {
            continue;
        }
        match batches.iter_mut().find(|batch| batch.owner == owner) {
            Some(batch) => batch.rows.push(row),
            None => {
                let hero = live_hero_of(g, owner);
                batches.push(Batch { owner, hero, rows: vec![row] });
            }
        }
    }
    batches
}

fn deliver(g: &mut Game, unit: usize) -> bool {
    let (cx, cy) = g.position(unit);
    let batches = batches_by_owner(g, unit);
    let visited = g.r.m.courier.stop_visit.get(&unit).copied();
    if visited.is_some_and(|owner| batches.iter().all(|batch| batch.owner != owner)) {
        g.r.m.courier.stop_visit.remove(&unit);
    }
    let mut routed = false;
    for batch in batches {
        let Some(hero) = batch.hero else { continue };
        let room = INVENTORY_SLOTS.saturating_sub(g.unit_items(hero).len());
        if room == 0 || !auto_delivery_on(g, batch.owner) {
            continue;
        }
        let secret_stop = secret_stop_on(g, batch.owner);
        if secret_stop && visits_secret_depot(g, unit, batch.owner) {
            routed = true;
        } else if g.within(hero, cx, cy, PICKUP_REACH_MILLI) {
            let ids = drop_rows(g, unit, &batch.rows[..room.min(batch.rows.len())], cx, cy);
            schedule_pickup(g, hero, ids);
            g.r.m.courier.stop_visit.remove(&unit);
        } else if secret_stop && g.r.m.courier.stop_visit.get(&unit) == Some(&batch.owner) {
            if g.order_of(unit).kind != ORDER_FOLLOW {
                g.cmd_follow(unit, hero);
            }
            routed = true;
        }
    }
    routed
}

fn tend(g: &mut Game, unit: usize) {
    let (cx, cy) = g.position(unit);
    let owner = g.owner(unit);
    let hero = live_hero_of(g, owner);
    let stuck = stalled(g, unit);
    if g.order_of(unit).kind == ORDER_FOLLOW {
        if !hero.is_some_and(|hero| g.within(hero, cx, cy, FOLLOW_BREAK_MILLI)) {
            go_home(g, unit);
        }
        return;
    }
    if (stuck || idle(g, unit)) && !in_base(g, unit) {
        go_home(g, unit);
    }
}

fn tend_couriers(g: &mut Game) {
    for unit in living(g) {
        if !g.r.m.courier.errand.contains(&unit) && !deliver(g, unit) {
            tend(g, unit);
        }
    }
}

fn ping_courier(g: &mut Game, who: u8) -> Result<(), &'static str> {
    for unit in living(g) {
        if shared(g, unit, who) {
            let (x, y) = g.position(unit);
            let note = Note { kind: "ping".to_owned(), seconds: PING_SECONDS, colour: PING_COLOUR.to_owned(), ..Note::default() };
            g.ui_event(PING_EVENT, Some(who), x, y, &note.encode());
            return Ok(());
        }
    }
    Err("noCourier")
}

fn find_secret_shop(g: &mut Game, unit: usize) -> Result<(), &'static str> {
    let (x, y) = secret_depot_for(g, g.owner(unit)).ok_or("noDepot")?;
    g.queue_clear(unit);
    g.cmd_order(unit, x, y);
    Ok(())
}

fn cast(g: &mut Game, unit: usize, ability: &str, target: Option<usize>) -> Result<(), &'static str> {
    let row = g.unit_abilities(unit).into_iter().find(|row| row.name == ability).ok_or("noAbility")?;
    if g.unit_cooldown(unit, row.slot) > 0 {
        return Err("cooldown");
    }
    let (x, y) = g.position(target.unwrap_or(unit));
    g.cmd_cast(unit, row.slot, target, x, y);
    Ok(())
}

pub fn command(g: &mut Game, who: u8, unit: usize, action: Action) -> Result<(), &'static str> {
    if !is_courier(g, unit) {
        return Err("noCourier");
    }
    if action == Action::Burst {
        return cast(g, unit, BURST, None);
    }
    if cooling(g, unit, action) {
        return Err("cooldown");
    }
    match action {
        Action::Ping => ping_courier(g, who)?,
        Action::Drop => drop_items(g, unit),
        Action::Pickup => pickup_items(g, who)?,
        Action::SecretShop => find_secret_shop(g, unit)?,
        Action::Skin => change_skin(g, unit)?,
        Action::Burst => {}
    }
    start_cooldown(g, unit, action);
    Ok(())
}

pub fn courier_of(g: &mut Game, who: u8) -> Option<usize> {
    let own = g.units(Some(who));
    if let Some(unit) = first(g, &own) {
        return Some(unit);
    }
    living(g).into_iter().find(|&unit| shared(g, unit, who))
}

fn run_order(g: &mut Game, who: u8, order: &CourierOrder) -> Result<(), &'static str> {
    let unit = courier_of(g, who).ok_or("noCourier")?;
    match *order {
        CourierOrder::Return => {
            go_home(g, unit);
            Ok(())
        }
        CourierOrder::Secret => command(g, who, unit, Action::SecretShop),
        CourierOrder::TakeItems => command(g, who, unit, Action::Pickup),
        CourierOrder::Drop => command(g, who, unit, Action::Drop),
        CourierOrder::Transfer => {
            let hero = live_hero_of(g, who).ok_or("noHero")?;
            cast(g, unit, DELIVER, Some(hero))
        }
        CourierOrder::TransferAndReturn => {
            command(g, who, unit, Action::Drop)?;
            go_home(g, unit);
            Ok(())
        }
        CourierOrder::Burst => command(g, who, unit, Action::Burst),
        CourierOrder::Shield => cast(g, unit, SHIELD, None),
        CourierOrder::Move { x, y } => {
            g.queue_clear(unit);
            g.cmd_order(unit, x, y);
            Ok(())
        }
    }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    match action {
        RuleAction::Courier(order) => {
            if let Err(reason) = run_order(g, player, order) {
                g.ui_event("feedback", Some(player), 0, 0, reason);
            }
        }
        RuleAction::Chat(ChatCommand::AutoDeliver(true)) => {
            g.r.m.courier.auto_delivery_off.remove(&player);
        }
        RuleAction::Chat(ChatCommand::AutoDeliver(false)) => {
            g.r.m.courier.auto_delivery_off.insert(player);
        }
        _ => {}
    }
}

fn courier_count(g: &Game, player: u8) -> usize {
    g.units(Some(player)).into_iter().filter(|&unit| is_courier(g, unit)).count()
}

fn spawn_couriers(g: &mut Game) {
    for hero in bounty::heroes(g) {
        let player = g.owner(hero);
        if courier_count(g, player) == 0 {
            let rect = &RECTS[side(g, player)];
            let (across, down) = (roll(g, rect.x1 - rect.x0), roll(g, rect.y1 - rect.y0));
            let (x, y) = (milli(rect.x0 + across), milli(rect.y0 + down));
            g.cmd_spawn(COURIER, x, y, player);
        }
    }
}

fn use_items(g: &mut Game, now: i64) {
    for hero in bounty::heroes(g) {
        for row in g.unit_items(hero) {
            let (kind, price) = match row.name.as_str() {
                "courier" => (COURIER, PRICE_GROUND),
                "flying_courier" => (FLYING, PRICE_FLYING),
                _ => continue,
            };
            if row.count <= 0 {
                continue;
            }
            let player = g.owner(hero);
            g.consume_item_charge(hero, row.slot);
            let early = kind == FLYING && now < FLYING_UNLOCK_S * TICKS;
            if early || courier_count(g, player) >= LIMIT {
                g.cmd_add_gold(player, price);
            } else {
                let (x, y) = g.position(hero);
                g.cmd_spawn(kind, x, y, player);
            }
        }
    }
}

fn revive_due(g: &mut Game, now: i64) {
    if g.r.m.courier.revive.is_empty() {
        return;
    }
    let (due, left): (Vec<Revive>, Vec<Revive>) = std::mem::take(&mut g.r.m.courier.revive).into_iter().partition(|row| now >= row.at);
    g.r.m.courier.revive = left;
    for row in due {
        g.cmd_spawn(&row.kind, row.x, row.y, row.player);
    }
}

pub fn revive_left_s(g: &Game, player: u8) -> i64 {
    let now = g.ticks();
    let left = g.r.m.courier.revive.iter().filter(|row| row.player == player).map(|row| row.at - now).max().unwrap_or(0).max(0);
    (left + TICKS - 1) / TICKS
}

fn report_couriers(g: &mut Game) {
    for hero in bounty::heroes(g) {
        let player = g.owner(hero);
        let seconds = revive_left_s(g, player);
        let alive = courier_count(g, player);
        if g.r.m.courier.reported.insert(player, (alive, seconds)) != Some((alive, seconds)) {
            g.ui_event("courier", Some(player), alive as i64, seconds, &LIMIT.to_string());
        }
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    let kind = kind_of(g, d.victim).to_owned();
    if !is_courier_kind(&kind) {
        return;
    }
    let (x, y) = g.position(d.victim);
    let seconds = if is_flying(&kind) { REVIVE_FLYING_S } else { REVIVE_GROUND_S };
    let at = g.ticks() + seconds * TICKS;
    g.r.m.courier.revive.push(Revive { at, kind, player: d.victim_player, x, y });
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    if now < SPAWN_AFTER_TICK {
        return;
    }
    if !g.r.m.courier.spawned {
        g.r.m.courier.spawned = true;
        spawn_couriers(g);
    }
    revive_due(g, now);
    if now % TICKS == 0 {
        report_couriers(g);
    }
    if now % TEND_EVERY == 0 {
        tend_couriers(g);
    }
    collect_pickups(g, now);
    use_items(g, now);
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_dead_courier_returns_after_its_revive_time_and_not_before() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let unit = g.spawn(0, COURIER, milli(55000), milli(269000)).expect("a courier");
        let d = fixture::death(g, unit, None);
        on_died(g, &d);
        assert_eq!(revive_left_s(g, 0), REVIVE_GROUND_S);
        let due = g.ticks() + REVIVE_GROUND_S * TICKS;
        revive_due(g, due - 1);
        assert_eq!(g.r.m.courier.revive.len(), 1);
        revive_due(g, due);
        assert!(g.r.m.courier.revive.is_empty());
    }

    #[test]
    fn a_courier_action_waits_for_its_own_cooldown() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let unit = g.spawn(0, COURIER, milli(55000), milli(269000)).expect("a courier");
        assert_eq!(command(g, 0, unit, Action::Ping), Ok(()));
        assert_eq!(command(g, 0, unit, Action::Ping), Err("cooldown"));
        assert_eq!(command(g, 0, unit, Action::Drop), Ok(()));
        assert_eq!(command(g, 0, unit, Action::Burst), Err("noAbility"), "a ground courier has no burst");
        let hero = fixture::hero(g, 0);
        assert_eq!(command(g, 0, hero, Action::Drop), Err("noCourier"));
    }

    #[test]
    fn a_drop_order_drops_the_items_and_a_transfer_order_does_not() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let unit = courier_of(g, 0).or_else(|| g.spawn(0, COURIER, milli(55000), milli(269000))).expect("a courier");
        on_action(g, 0, &RuleAction::Courier(CourierOrder::Transfer));
        assert!(!cooling(g, unit, Action::Drop));
        on_action(g, 0, &RuleAction::Courier(CourierOrder::Drop));
        assert!(cooling(g, unit, Action::Drop));
    }

    #[test]
    fn a_courier_delivers_on_its_own_until_its_owner_turns_that_off() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        assert!(auto_delivery_on(g, 0));
        on_action(g, 0, &RuleAction::Chat(ChatCommand::AutoDeliver(false)));
        assert!(!auto_delivery_on(g, 0));
        on_action(g, 0, &RuleAction::Chat(ChatCommand::AutoDeliver(true)));
        assert!(auto_delivery_on(g, 0));
    }

    #[test]
    fn a_courier_answers_its_owner_and_not_the_enemy() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let unit = g.spawn(0, COURIER, milli(55000), milli(269000)).expect("a courier");
        assert!(shared(g, unit, 0));
        assert!(!shared(g, unit, 1));
        assert!(!send_home(g, &[unit], Some(0)), "a selected hero keeps the key");
        assert!(send_home(g, &[unit], None));
    }
}
