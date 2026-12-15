use std::collections::BTreeMap;

use jayzee_engine::api_items::{claimable_pool, ItemRequest};
use jayzee_engine::bots::BotWorld;
use jayzee_engine::data::types::Item;
use jayzee_engine::fixed::from_milli;
use jayzee_engine::inventory::{item_kind, ItemVerdict, ITEM_COMPONENTS, NO_TAKE};
use jayzee_engine::orders::queue::within_reach;
use jayzee_engine::refusal::Refusal;
use jayzee_engine::world::EngineWorld;

use super::rules::TICKS_PER_SECOND;
use super::shops::{reach_milli, Shop, SHOPS};

const ITEM_FLAG_NO_BUY: u16 = 4;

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

pub fn on_tick(w: &mut EngineWorld, book: &mut StockBook) -> Vec<String> {
    let now = i64::from(w.ticks);
    let mut log = Vec::new();
    for request in std::mem::take(&mut w.item_requests) {
        let ItemRequest::Acquire { unit, item } = request else { continue };
        let player = w.player[unit];
        let team = w.team(player);
        let def = w.cat.items[item];
        let name = w.cat.name(def.name).to_owned();
        let mut pool = claimable_pool(w, unit);
        let mut claimed = Vec::new();
        let saved = claim_parts(w, &mut pool, item, &mut claimed);
        let price = def.cost - saved;
        let (allow, deny, debit) = if def.flags & ITEM_FLAG_NO_BUY != 0 {
            (false, Refusal::NoItem, 0)
        } else if !sold_in_reach(w, unit, &name) {
            (false, Refusal::OutOfReach, 0)
        } else if def.stock_max > 0 && stock_cell(book, team, item, &def, now).count <= 0 {
            (false, Refusal::NoItem, 0)
        } else if w.gold(player) < price {
            (false, Refusal::CannotAfford, 0)
        } else {
            (true, Refusal::Unset, price)
        };
        let mut takes = [NO_TAKE; ITEM_COMPONENTS];
        for (slot, part) in takes.iter_mut().zip(claimed.iter()) {
            *slot = *part;
        }
        let verdict = ItemVerdict::Acquire { unit, item, allow, deny, debit, takes };
        let applied = w.apply_verdict(&verdict);
        if applied && allow && def.stock_max > 0 {
            let every = restock_every(&def);
            let cell = stock_cell(book, team, item, &def, now);
            if cell.count == i32::from(def.stock_max) {
                cell.next_at = now + every;
            }
            cell.count -= 1;
        }
        log.push(format!("u{unit}i{item} allow={allow} deny={deny:?} applied={applied}"));
    }
    log
}

fn claim_parts(w: &EngineWorld, pool: &mut [(u32, u32)], item: usize, claimed: &mut Vec<u32>) -> i32 {
    let mut saved = 0;
    for component in w.cat.items[item].components {
        let part = component as usize;
        if part >= w.cat.items.len() {
            continue;
        }
        let kind = item_kind(part);
        match pool.iter().position(|&(k, n)| k == kind && n > 0) {
            Some(index) if claimed.len() < ITEM_COMPONENTS => {
                pool[index].1 -= 1;
                claimed.push(part as u32);
                saved += w.cat.items[part].cost;
            }
            _ => saved += claim_parts(w, pool, part, claimed),
        }
    }
    saved
}
