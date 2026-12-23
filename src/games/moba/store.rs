use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::api_items::{claimable_pool, ItemRequest};
use jayzee_engine::bots::BotWorld;
use jayzee_engine::data::types::Item;
use jayzee_engine::fixed::from_milli;
use jayzee_engine::inventory::{item_kind, item_lock_left, ItemVerdict, INV_SLOTS, ITEM_COMPONENTS, NO_TAKE};
use jayzee_engine::orders::queue::within_reach;
use jayzee_engine::refusal::Refusal;
use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::game::{Game, TICKS};
use super::rules::TICKS_PER_SECOND;
use super::shops::{reach_milli, Shop, SHOPS};
use super::{announce, courier, item_forms, shops};

const ITEM_FLAG_NO_BUY: u16 = 4;
const ITEM_FLAG_NO_SELL: u16 = 8;
const DEPOTS: [(&str, u8); 3] = [("depot", 1), ("side_depot", 2), ("secret_depot", 4)];
const REROUTE_TICKS: i64 = 8;
const HOME_REACH_MILLI: i64 = 1000;
const COURIER_REACH_MILLI: i64 = 1000;
const DELIVERY_SETTLE_TICKS: i64 = 2;
const JOBS_TIMER: &str = "courier_jobs";
const ONE_TICK_S: f64 = 1.0 / TICKS as f64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stock {
    pub count: i32,
    pub next_at: i64,
}

pub type StockBook = BTreeMap<(u8, usize), Stock>;

fn shop_in_reach(w: &EngineWorld, unit: usize, shop: &Shop) -> bool {
    reach_milli(shop.tag).is_some_and(|reach| within_reach(w, unit, from_milli(shop.x_milli), from_milli(shop.y_milli), reach))
}

pub fn sold_in_reach(w: &EngineWorld, unit: usize, item_name: &str) -> bool {
    SHOPS.iter().any(|shop| shop.items.contains(&item_name) && shop_in_reach(w, unit, shop))
}

pub fn catalog_index_of(w: &EngineWorld, item_name: &str) -> Option<usize> {
    (0..w.cat.items.len()).find(|&i| w.cat.name(w.cat.items[i].name) == item_name)
}

pub fn sellable_in_reach(w: &EngineWorld, unit: usize) -> Vec<usize> {
    let mut found: Vec<usize> = SHOPS
        .iter()
        .filter(|shop| shop_in_reach(w, unit, shop))
        .flat_map(|shop| shop.items.iter().filter_map(|name| catalog_index_of(w, name)))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn restock_every(def: &Item) -> i64 {
    i64::from(def.stock_time_s.max(1)) * TICKS_PER_SECOND
}

fn stock_cell<'a>(book: &'a mut StockBook, team: u8, item: usize, def: &Item, now: i64) -> &'a mut Stock {
    let cell = book.entry((team, item)).or_insert_with(|| {
        let first = if def.stock_start_s > 0 { def.stock_start_s } else { def.stock_time_s };
        let next_at = if def.stock_initial < def.stock_max { i64::from(first.max(1)) * TICKS_PER_SECOND } else { 0 };
        Stock { count: i32::from(def.stock_initial), next_at }
    });
    let every = restock_every(def);
    while cell.next_at != 0 && now >= cell.next_at {
        cell.count += 1;
        if cell.count < i32::from(def.stock_max) {
            cell.next_at += every;
        } else {
            cell.next_at = 0;
        }
    }
    cell
}

struct Bought {
    price: i32,
    takes: [u32; ITEM_COMPONENTS],
    treads_state: Option<i64>,
}

struct Claim {
    pool: Vec<(u32, u32)>,
    takes: Vec<u32>,
    treads_state: Option<i64>,
}

impl Claim {
    fn holds(&self, item: usize) -> bool {
        self.pool.iter().any(|&(kind, count)| kind == item_kind(item) && count > 0)
    }

    fn holds_named(&self, w: &EngineWorld, name: &str) -> bool {
        catalog_index_of(w, name).is_some_and(|item| self.holds(item))
    }

    fn take(&mut self, item: usize) -> bool {
        if self.takes.len() >= ITEM_COMPONENTS {
            return false;
        }
        let Some(held) = self.pool.iter_mut().find(|(kind, count)| *kind == item_kind(item) && *count > 0) else { return false };
        held.1 -= 1;
        self.takes.push(item as u32);
        true
    }

    fn stand_in(&mut self, w: &EngineWorld, whole: usize, part: usize) -> Option<usize> {
        if self.holds(part) {
            return Some(part);
        }
        let part_name = w.cat.name(w.cat.items[part].name);
        if let Some(alias) = item_forms::held_alias(part_name, |name| self.holds_named(w, name)) {
            return catalog_index_of(w, alias);
        }
        let whole_name = w.cat.name(w.cat.items[whole].name);
        let &(swap, state) = item_forms::alternate_parts(whole_name, part_name).iter().find(|(name, _)| self.holds_named(w, name))?;
        self.treads_state = Some(state);
        catalog_index_of(w, swap)
    }

    fn parts_of(&mut self, w: &EngineWorld, item: usize) -> i32 {
        let mut saved = 0;
        for component in w.cat.items[item].components {
            let part = component as usize;
            if part >= w.cat.items.len() {
                continue;
            }
            let claimed = self.stand_in(w, item, part).is_some_and(|held| self.take(held));
            saved += if claimed { w.cat.items[part].cost } else { self.parts_of(w, part) };
        }
        saved
    }
}

fn settle_purchase(w: &EngineWorld, book: &mut StockBook, unit: usize, item: usize) -> Result<Bought, Refusal> {
    let def = w.cat.items.get(item).copied().ok_or(Refusal::NoItem)?;
    let name = w.cat.name(def.name);
    if def.flags & ITEM_FLAG_NO_BUY != 0 || !shops::listed(name) {
        return Err(Refusal::NoItem);
    }
    if !sold_in_reach(w, unit, name) {
        return Err(Refusal::OutOfReach);
    }
    let player = w.player[unit];
    let (team, now) = (w.team(player), i64::from(w.ticks));
    if def.stock_max > 0 && stock_cell(book, team, item, &def, now).count <= 0 {
        return Err(Refusal::NoItem);
    }
    let mut claim = Claim { pool: claimable_pool(w, unit), takes: Vec::new(), treads_state: None };
    let recharge = item_forms::recharge_of(name)
        .and_then(|(copy, cost)| Some((catalog_index_of(w, copy)?, cost)))
        .filter(|&(copy, _)| claim.holds(copy));
    let price = match recharge {
        Some((copy, cost)) => {
            claim.take(copy);
            cost as i32
        }
        None => def.cost - claim.parts_of(w, item),
    };
    if w.gold(player) < price {
        return Err(Refusal::CannotAfford);
    }
    if def.stock_max > 0 {
        let cell = stock_cell(book, team, item, &def, now);
        if cell.count == i32::from(def.stock_max) {
            cell.next_at = now + restock_every(&def);
        }
        cell.count -= 1;
    }
    let mut takes = [NO_TAKE; ITEM_COMPONENTS];
    for (slot, part) in takes.iter_mut().zip(claim.takes) {
        *slot = part;
    }
    Ok(Bought { price, takes, treads_state: claim.treads_state })
}

pub fn depot_tags_in_reach(w: &EngineWorld, unit: usize) -> u8 {
    let mut mask = 0;
    for (kind_name, tag) in DEPOTS {
        let Some(kind) = w.cat.names.prop_kinds.iter().position(|name| name == kind_name) else { continue };
        let Some(reach) = reach_milli(tag) else { continue };
        if w.props.iter().any(|prop| usize::from(prop.kind) == kind && within_reach(w, unit, from_milli(prop.x), from_milli(prop.y), reach)) {
            mask |= tag;
        }
    }
    mask
}

pub fn sale_refund(def: &Item) -> i64 {
    i64::from(def.cost).div_euclid(2)
}

pub fn sale_refusal(def: &Item) -> Option<Refusal> {
    if def.flags & ITEM_FLAG_NO_SELL != 0 {
        return Some(Refusal::Unpawnable);
    }
    (def.charges > 0).then_some(Refusal::Consumable)
}

fn settle_sale(w: &EngineWorld, unit: usize, slot: usize) -> Result<i32, Refusal> {
    if depot_tags_in_reach(w, unit) == 0 {
        return Err(Refusal::OutOfReach);
    }
    if slot >= INV_SLOTS {
        return Err(Refusal::NoItem);
    }
    let at = unit * INV_SLOTS + slot;
    let (kind, count) = (w.inv_kind[at], w.inv_count[at]);
    if kind == 0 || count == 0 {
        return Err(Refusal::NoItem);
    }
    let def = w.cat.items.get(kind as usize - 1).ok_or(Refusal::NoItem)?;
    if let Some(refusal) = sale_refusal(def) {
        return Err(refusal);
    }
    if item_lock_left(w, unit, slot) > 0 {
        return Err(Refusal::Locked);
    }
    Ok((sale_refund(def) * i64::from(count)) as i32)
}

struct Settled {
    verdict: ItemVerdict,
    treads_state: Option<i64>,
}

fn settle(w: &EngineWorld, book: &mut StockBook, request: &ItemRequest) -> Option<Settled> {
    let mut treads_state = None;
    let verdict = match *request {
        ItemRequest::Acquire { unit, item } => match settle_purchase(w, book, unit, item) {
            Ok(bought) => {
                treads_state = bought.treads_state;
                ItemVerdict::Acquire { unit, item, allow: true, deny: Refusal::NoItem, debit: bought.price, takes: bought.takes }
            }
            Err(deny) => ItemVerdict::Acquire { unit, item, allow: false, deny, debit: 0, takes: [NO_TAKE; ITEM_COMPONENTS] },
        },
        ItemRequest::Release { unit, slot } => match settle_sale(w, unit, slot) {
            Ok(credit) => ItemVerdict::Release { unit, slot, allow: true, deny: Refusal::NoItem, credit },
            Err(deny) => ItemVerdict::Release { unit, slot, allow: false, deny, credit: 0 },
        },
        ItemRequest::TakeOut { unit, slot } => {
            let allow = depot_tags_in_reach(w, unit) != 0;
            ItemVerdict::TakeOut { unit, slot, allow, deny: if allow { Refusal::NoItem } else { Refusal::OutOfReach } }
        }
        ItemRequest::Carry { .. } => return None,
    };
    Some(Settled { verdict, treads_state })
}

fn treads_command(verdict: &ItemVerdict, state: Option<i64>) -> Option<Command> {
    let ItemVerdict::Acquire { unit, .. } = *verdict else { return None };
    state.map(|value| Command::SetCounter { unit, name: "treads_state".to_owned(), value })
}

pub fn on_tick(w: &mut EngineWorld, book: &mut StockBook) -> Vec<String> {
    let mut log = Vec::new();
    for request in std::mem::take(&mut w.item_requests) {
        let Some(settled) = settle(w, book, &request) else { continue };
        if let Some(command) = treads_command(&settled.verdict, settled.treads_state) {
            command.apply(w);
        }
        let applied = w.apply_verdict(&settled.verdict);
        log.push(format!("{:?} applied={applied}", settled.verdict));
    }
    log
}

pub fn on_requests(g: &mut Game) -> Vec<String> {
    let mut log = Vec::new();
    while !g.w.item_requests.is_empty() {
        for request in std::mem::take(&mut g.w.item_requests) {
            if let ItemRequest::Carry { caster, target } = request {
                carry(g, caster, target);
                continue;
            }
            let Some(settled) = settle(g.w, &mut g.r.stock, &request) else { continue };
            if let ItemVerdict::Acquire { unit, item, allow: true, .. } = settled.verdict {
                if let Some(state) = settled.treads_state {
                    item_forms::note_treads_state(g, unit, state);
                }
                let name = g.w.cat.name(g.w.cat.items[item].name).to_owned();
                announce::purchase(g, unit, &name);
            }
            log.push(format!("{:?}", settled.verdict));
            g.r.emit(g.w, Command::Trade { verdict: settled.verdict });
        }
    }
    log
}

enum Leg {
    Fetch,
    Deliver { bought_at: i64 },
    Pickup { drops: Vec<u32>, dropped_at: i64 },
}

enum Errand {
    Carry { home_x: i64, home_y: i64, outbound: bool, target: usize },
    Delivery { hero: usize, item: usize, place: &'static Shop, leg: Leg },
}

struct Job {
    courier: usize,
    due: i64,
    errand: Errand,
}

#[derive(Default)]
pub struct State {
    jobs: Vec<Job>,
    notes: BTreeMap<u8, &'static str>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { jobs, notes: _ } = self;
        jobs.retain(|job| {
            let party = match job.errand {
                Errand::Carry { target, .. } => target,
                Errand::Delivery { hero, .. } => hero,
            };
            job.courier != unit && party != unit
        });
    }
}

fn add_job(g: &mut Game, courier: usize, errand: Errand) {
    if g.r.m.store.jobs.is_empty() {
        g.timer(JOBS_TIMER, ONE_TICK_S, Some(ONE_TICK_S), step_jobs);
    }
    let due = g.ticks() + 1;
    g.r.m.store.jobs.push(Job { courier, due, errand });
}

fn step_jobs(g: &mut Game) {
    let now = g.ticks();
    let mut waiting = Vec::new();
    for mut job in std::mem::take(&mut g.r.m.store.jobs) {
        if now < job.due || step_job(g, &mut job) {
            waiting.push(job);
        }
    }
    waiting.append(&mut g.r.m.store.jobs);
    if waiting.is_empty() {
        g.cancel_timer(JOBS_TIMER);
    }
    g.r.m.store.jobs = waiting;
}

fn step_job(g: &mut Game, job: &mut Job) -> bool {
    let courier = job.courier;
    match &mut job.errand {
        Errand::Carry { home_x, home_y, outbound, target } => {
            if !g.alive(courier) {
                return false;
            }
            step_carry(g, courier, (*home_x, *home_y), outbound, *target)
        }
        Errand::Delivery { hero, item, place, leg } => {
            let going = g.alive(courier) && g.alive(*hero) && step_delivery(g, courier, *hero, *item, place, leg);
            if !going {
                g.r.m.courier.errand.remove(&courier);
            }
            going
        }
    }
}

fn step_carry(g: &mut Game, courier: usize, home: (i64, i64), outbound: &mut bool, target: usize) -> bool {
    let reroute = g.ticks() % REROUTE_TICKS == 0;
    if *outbound {
        if !g.alive(target) {
            *outbound = false;
            return true;
        }
        let (x, y) = g.position(target);
        if g.within(courier, x, y, COURIER_REACH_MILLI) {
            g.cmd_pack_stash(target);
            *outbound = false;
            g.cmd_restore_order(courier);
        } else if reroute {
            g.cmd_order(courier, x, y);
        }
        return true;
    }
    if g.within(courier, home.0, home.1, HOME_REACH_MILLI) {
        return false;
    }
    if reroute {
        g.cmd_restore_order(courier);
    }
    true
}

fn step_delivery(g: &mut Game, courier: usize, hero: usize, item: usize, place: &Shop, leg: &mut Leg) -> bool {
    let now = g.ticks();
    let reroute = now % REROUTE_TICKS == 0;
    match leg {
        Leg::Fetch => {
            let (x, y) = shops::place(place);
            if shops::hero_reach(g, place, courier) {
                let name = g.w.cat.name(g.w.cat.items[item].name).to_owned();
                g.cmd_buy(courier, &name);
                *leg = Leg::Deliver { bought_at: now };
            } else if courier::stalled(g, courier) {
                return false;
            } else if reroute {
                g.cmd_order(courier, x, y);
            }
            true
        }
        Leg::Deliver { bought_at } => {
            if now < *bought_at + DELIVERY_SETTLE_TICKS {
                return true;
            }
            let (x, y) = g.position(hero);
            if g.within(courier, x, y, COURIER_REACH_MILLI) {
                let mut drops = Vec::new();
                for row in g.unit_items(courier) {
                    drops.push(courier::drop_unit_item(g, courier, row.slot, x, y));
                }
                if drops.is_empty() {
                    let player = g.owner(hero);
                    g.r.m.store.notes.insert(player, "shopRefused");
                }
                *leg = Leg::Pickup { drops, dropped_at: now };
            } else if courier::stalled(g, courier) {
                return false;
            } else if reroute {
                g.cmd_order(courier, x, y);
            }
            true
        }
        Leg::Pickup { drops, dropped_at } => {
            if now < *dropped_at + DELIVERY_SETTLE_TICKS {
                return true;
            }
            for &id in drops.iter() {
                g.cmd_pickup_item(hero, id);
            }
            courier::send_home(g, &[courier], None);
            false
        }
    }
}

fn has_delivery(g: &Game, courier: usize) -> bool {
    g.r.m.store.jobs.iter().any(|job| job.courier == courier && matches!(job.errand, Errand::Delivery { .. }))
}

fn carry(g: &mut Game, caster: usize, target: usize) {
    if target == caster || !g.alive(target) || g.hostile(g.owner(caster), g.owner(target)) || has_delivery(g, caster) {
        return;
    }
    let due = g.ticks() + 1;
    match g.r.m.store.jobs.iter_mut().find(|job| job.courier == caster) {
        Some(job) => {
            job.due = due;
            if let Errand::Carry { outbound, target: bound, .. } = &mut job.errand {
                *outbound = true;
                *bound = target;
            }
        }
        None => {
            let (home_x, home_y) = g.position(caster);
            g.cmd_save_order(caster, home_x, home_y);
            add_job(g, caster, Errand::Carry { home_x, home_y, outbound: true, target });
        }
    }
    let (x, y) = g.position(target);
    g.cmd_order(caster, x, y);
}

fn courier_of(g: &Game, hero: usize) -> Option<usize> {
    courier::first(g, &g.units(Some(g.owner(hero))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Direct,
    Courier(usize),
}

pub struct RouteContext {
    hero: usize,
    courier: Result<usize, &'static str>,
    here: BTreeSet<&'static str>,
}

fn courier_state(g: &Game, hero: usize) -> Result<usize, &'static str> {
    if !g.alive(hero) {
        return Err("dead");
    }
    let courier = courier_of(g, hero).ok_or("noCourier")?;
    if g.r.m.store.jobs.iter().any(|job| job.courier == courier) {
        return Err("busy");
    }
    Ok(courier)
}

pub fn route_context(g: &Game, hero: usize) -> RouteContext {
    RouteContext { hero, courier: courier_state(g, hero), here: shops::reachable_items(g, hero) }
}

pub fn route_in(g: &Game, ctx: &RouteContext, item: usize) -> Result<Route, &'static str> {
    let def = g.w.cat.items.get(item).ok_or("no-item")?;
    let name = g.w.cat.name(def.name);
    if def.flags & ITEM_FLAG_NO_BUY != 0 || !shops::listed(name) {
        return Err("no-item");
    }
    if !g.alive(ctx.hero) {
        return Err("dead");
    }
    if ctx.here.contains(name) {
        return Ok(Route::Direct);
    }
    ctx.courier.map(Route::Courier)
}

pub fn buy(g: &mut Game, hero: usize, item: usize) -> Result<(), &'static str> {
    let ctx = route_context(g, hero);
    let route = route_in(g, &ctx, item)?;
    let name = g.w.cat.name(g.w.cat.items[item].name).to_owned();
    let courier = match route {
        Route::Direct => {
            g.cmd_buy(hero, &name);
            return Ok(());
        }
        Route::Courier(courier) => courier,
    };
    let place = shops::nearest_seller(g, courier, &name).ok_or("no-item")?;
    let player = g.owner(hero);
    g.r.m.store.notes.remove(&player);
    g.r.m.courier.errand.insert(courier);
    let mut job = Job { courier, due: 0, errand: Errand::Delivery { hero, item, place, leg: Leg::Fetch } };
    if step_job(g, &mut job) {
        add_job(g, courier, job.errand);
    }
    Ok(())
}

pub fn stock_status(g: &mut Game, player: u8, item: usize) -> Option<(i64, i64)> {
    let def = g.w.cat.items.get(item).copied().filter(|def| def.stock_max > 0)?;
    let (team, now) = (g.w.team(player), g.ticks());
    let cell = stock_cell(&mut g.r.stock, team, item, &def, now);
    let seconds = if cell.next_at == 0 { 0 } else { (cell.next_at - now + TICKS - 1) / TICKS };
    Some((i64::from(cell.count), seconds))
}

pub fn stock_left(g: &Game, player: u8, item: usize) -> i64 {
    let Some(def) = g.w.cat.items.get(item).copied().filter(|def| def.stock_max > 0) else { return -1 };
    let mut cell: StockBook = g.r.stock.get(&(g.w.team(player), item)).map(|&held| ((g.w.team(player), item), held)).into_iter().collect();
    i64::from(stock_cell(&mut cell, g.w.team(player), item, &def, g.ticks()).count)
}

pub fn courier_at_shop(g: &Game, hero: usize) -> bool {
    courier_of(g, hero).is_some_and(|courier| shops::at_any(g, courier))
}

pub fn in_reach(g: &Game, unit: usize) -> bool {
    depot_tags_in_reach(g.w, unit) != 0
}

pub fn delivery_note(g: &Game, player: u8) -> Option<&'static str> {
    g.r.m.store.notes.get(&player).copied()
}

pub fn net_worth(g: &Game, unit: usize) -> i64 {
    let worth = |kind: u32, count: u32| {
        let def = (kind as usize).checked_sub(1).and_then(|item| g.w.cat.items.get(item));
        def.map_or(0, |def| i64::from(def.cost) * i64::from(count))
    };
    let base = unit * INV_SLOTS;
    let held: i64 = (base..base + INV_SLOTS)
        .map(|at| {
            let row = |kinds: &[u32], counts: &[u32]| worth(kinds.get(at).copied().unwrap_or(0), counts.get(at).copied().unwrap_or(0));
            row(&g.w.inv_kind, &g.w.inv_count) + row(&g.w.stash_kind, &g.w.stash_count)
        })
        .sum();
    g.gold(g.owner(unit)) + held
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    fn named(g: &Game, name: &str) -> usize {
        catalog_index_of(g.w, name).expect("the item exists")
    }

    fn claim(g: &Game, held: &[&str]) -> Claim {
        Claim { pool: held.iter().map(|name| (item_kind(named(g, name)), 1)).collect(), takes: Vec::new(), treads_state: None }
    }

    #[test]
    fn power_treads_take_a_belt_in_place_of_the_elven_boots_and_remember_it() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let treads = named(g, "power_treads");
        let mut held = claim(g, &["belt_of_strength"]);
        let saved = held.parts_of(g.w, treads);
        assert_eq!(held.treads_state, Some(1));
        assert_eq!(held.takes, vec![named(g, "belt_of_strength") as u32]);
        assert_eq!(saved, g.w.cat.items[named(g, "boots_of_elves")].cost);
    }

    #[test]
    fn a_changed_form_of_a_part_still_counts_as_the_part() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let mut held = claim(g, &["stout_shield_ranged"]);
        let saved = held.parts_of(g.w, named(g, "poor_mans_shield"));
        assert!(saved >= g.w.cat.items[named(g, "stout_shield")].cost);
        assert_eq!(held.takes, vec![named(g, "stout_shield_ranged") as u32]);
    }

    #[test]
    fn a_consumable_is_never_bought_back_and_a_plain_item_returns_half() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let items = &g.w.cat.items;
        let tango = items[named(g, "tango")];
        assert_eq!(sale_refusal(&tango), Some(if tango.flags & ITEM_FLAG_NO_SELL != 0 { Refusal::Unpawnable } else { Refusal::Consumable }));
        let belt = items[named(g, "belt_of_strength")];
        assert_eq!(sale_refusal(&belt), None);
        assert_eq!(sale_refund(&belt), i64::from(belt.cost / 2));
    }

    #[test]
    fn a_sale_far_from_every_depot_is_out_of_reach() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let belt = named(g, "belt_of_strength");
        assert!(g.w.grant_item(hero, belt, 1));
        g.w.pos_x[hero] = 160 * 65536;
        g.w.pos_y[hero] = 160 * 65536;
        assert_eq!(settle_sale(g.w, hero, 0), Err(Refusal::OutOfReach));
    }

    #[test]
    fn a_buyer_without_a_courier_away_from_the_shop_is_told_so() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        g.w.pos_x[hero] = 160 * 65536;
        g.w.pos_y[hero] = 160 * 65536;
        let belt = named(g, "belt_of_strength");
        let couriers: Vec<usize> = courier::living(g).into_iter().filter(|&unit| g.owner(unit) == 0).collect();
        assert!(!couriers.is_empty(), "the map gives player 0 a courier");
        for unit in couriers {
            assert!(g.w.remove_unit(unit));
        }
        assert_eq!(buy(g, hero, belt), Err("noCourier"));
        assert!(g.r.m.store.jobs.is_empty(), "no delivery starts without a courier");
    }

    #[test]
    fn a_buyer_away_from_the_shop_has_its_courier_fetch_the_item() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        g.w.pos_x[hero] = 160 * 65536;
        g.w.pos_y[hero] = 160 * 65536;
        let belt = named(g, "belt_of_strength");
        let courier = courier_of(g, hero).expect("the map gives player 0 a courier");
        assert_eq!(buy(g, hero, belt), Ok(()));
        assert!(g.r.m.store.jobs.iter().any(|job| job.courier == courier && matches!(job.errand, Errand::Delivery { item, .. } if item == belt)));
    }
}
