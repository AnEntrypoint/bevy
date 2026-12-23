use std::collections::BTreeMap;

use super::action::{RuleAction, SettingKey};
use super::bounty;
use super::courier;
use super::game::{milli, Death, Game, ItemRow, ItemTarget, TICKS};
use super::{camps, protection};

const FULL: &str = "bottle";
const EMPTY: &str = "bottle_empty";
const BOUNTY: &str = "bottle_bounty";
const LOAN_FULL: &str = "bottle_loan";
const LOAN_EMPTY: &str = "bottle_empty_loan";
const FULL_CHARGES: i64 = 3;
const STORE_TICKS: i64 = 120 * TICKS;
const FOUNTAIN: &str = "fountain";
const USE_REACH_MILLI: i64 = 3906 + 234;
const AUTOPICKUP_OFF: &str = "bottle_autopickup_off";
const REGEN_UNTIL: &str = "bottle_regen_until";
const REGEN_HP: &str = "bottle_regen_hp";
const REGEN_MANA: &str = "bottle_regen_mana";
const SLOW: &str = "bottle_slow";
const S_MANA_REGEN: usize = 13;
const S_HEALTH_REGEN: usize = 14;
const S_SPEED_PCT: usize = 19;
const TOGGLE_SECONDS: f64 = 10.0;
const WARN_SECONDS: f64 = 8.0;
const WARN_TEXT: &str = "Bottled rune will be activated in 20 seconds";
const SLOW_SCAN_EVERY: i64 = 4;
const BORROW_SCAN_EVERY: i64 = 2;
const MISSING_GRACE_TICKS: i64 = 8;
const ORDER_MOVE: u8 = 0;

const RUNE_ITEM: [&str; 5] = ["bottle_illusion", "bottle_haste", "bottle_double_damage", "bottle_regeneration", "bottle_invisibility"];

const LOANS: [(&str, &str); 8] = [
    (FULL, LOAN_FULL),
    (EMPTY, LOAN_EMPTY),
    (BOUNTY, "bottle_bounty_loan"),
    ("bottle_illusion", "bottle_illusion_loan"),
    ("bottle_haste", "bottle_haste_loan"),
    ("bottle_double_damage", "bottle_double_damage_loan"),
    ("bottle_regeneration", "bottle_regeneration_loan"),
    ("bottle_invisibility", "bottle_invisibility_loan"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    item: &'static str,
    power: Option<i64>,
    first: bool,
    since: i64,
    due: i64,
    warned: bool,
}

#[derive(Default)]
pub struct State {
    stored: BTreeMap<usize, Vec<Entry>>,
    approaching: BTreeMap<usize, usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { stored, approaching } = self;
        stored.remove(&unit);
        approaching.remove(&unit);
    }
}

fn loan_of(name: &str) -> Option<&'static str> {
    LOANS.iter().find(|(base, _)| *base == name).map(|(_, loan)| *loan)
}

fn base_of(name: &str) -> Option<&'static str> {
    LOANS.iter().find(|(_, loan)| *loan == name).map(|(base, _)| *base)
}

fn is_loan(name: &str) -> bool {
    base_of(name).is_some()
}

fn is_full(name: &str) -> bool {
    name == FULL || name == LOAN_FULL
}

fn is_empty(name: &str) -> bool {
    name == EMPTY || name == LOAN_EMPTY
}

fn holds_rune(name: &str) -> bool {
    !is_full(name) && !is_empty(name) && (loan_of(name).is_some() || is_loan(name))
}

fn full_form(name: &str) -> &'static str {
    if is_loan(name) { LOAN_FULL } else { FULL }
}

pub fn rune_kind(power: Option<i64>) -> &'static str {
    power.and_then(|kind| usize::try_from(kind - 1).ok()).and_then(|at| RUNE_ITEM.get(at).copied()).unwrap_or(BOUNTY)
}

fn set_bonus(g: &mut Game, unit: usize, counter: &str, code: usize, target: i64) {
    let previous = g.counter(unit, counter);
    if target != previous {
        g.add_stat(unit, code, target - previous);
        g.set_counter(unit, counter, target);
    }
}

fn used_row(rows: Vec<ItemRow>) -> Option<ItemRow> {
    let mut rows = rows.into_iter();
    let first = rows.next()?;
    Some(rows.fold(first, |best, row| if row.cooldown > best.cooldown { row } else { best }))
}

fn rows_where(g: &Game, unit: usize, wanted: impl Fn(&str) -> bool) -> Vec<ItemRow> {
    g.unit_items(unit).into_iter().filter(|row| wanted(&row.name)).collect()
}

fn apply_regen(g: &mut Game, unit: usize, now: i64) {
    let running = g.counter(unit, REGEN_UNTIL) > now;
    let sip_s = g.rule("bottle_sip_s").max(1);
    let hp = if running { g.rule("bottle_sip_hp") * 100 / sip_s } else { 0 };
    let mana = if running { g.rule("bottle_sip_mana") * 100 / sip_s } else { 0 };
    set_bonus(g, unit, REGEN_HP, S_HEALTH_REGEN, hp);
    set_bonus(g, unit, REGEN_MANA, S_MANA_REGEN, mana);
}

fn start_regen(g: &mut Game, unit: usize, now: i64) {
    if g.counter(unit, REGEN_UNTIL) > now {
        return;
    }
    let until = now + g.rule("bottle_sip_s") * TICKS;
    g.set_counter(unit, REGEN_UNTIL, until);
    apply_regen(g, unit, now);
}

pub fn end_regen(g: &mut Game, unit: usize, now: i64) {
    if g.counter(unit, REGEN_UNTIL) == 0 {
        return;
    }
    g.set_counter(unit, REGEN_UNTIL, 0);
    apply_regen(g, unit, now);
}

fn drink_water(g: &mut Game, caster: usize, now: i64) {
    let Some(row) = used_row(rows_where(g, caster, is_full)) else { return };
    start_regen(g, caster, now);
    if row.count >= FULL_CHARGES && protection::in_fountain(g, caster) {
        return;
    }
    if row.count > 1 {
        g.cmd_set_item_charges(caster, row.slot, row.count - 1);
    } else {
        g.cmd_replace_item(caster, row.slot, if is_loan(&row.name) { LOAN_EMPTY } else { EMPTY }, 1);
    }
}

fn release(g: &mut Game, unit: usize, row: &ItemRow, entry: &Entry, now: i64) {
    g.cmd_replace_item(unit, row.slot, full_form(&row.name), FULL_CHARGES);
    camps::use_rune(g, unit, entry.power, entry.first, now);
}

fn drink_rune(g: &mut Game, caster: usize, now: i64) {
    let Some(row) = used_row(rows_where(g, caster, holds_rune)) else { return };
    let held = g.r.m.bottle.stored.get_mut(&caster).and_then(|entries| {
        let at = entries.iter().position(|entry| entry.item == row.name)?;
        Some(entries.remove(at))
    });
    match held {
        Some(entry) => release(g, caster, &row, &entry, now),
        None => g.cmd_replace_item(caster, row.slot, full_form(&row.name), FULL_CHARGES),
    }
}

fn store_rank(name: &str, drinks: i64, forced: bool) -> i64 {
    let loaned = i64::from(is_loan(name));
    if forced { drinks * 2 + loaned } else { loaned * 4 + drinks }
}

fn emptiest(g: &Game, unit: usize, forced: bool) -> Option<ItemRow> {
    let drinks = |row: &ItemRow| if is_empty(&row.name) { 0 } else { row.count };
    g.unit_items(unit)
        .into_iter()
        .filter(|row| is_empty(&row.name) || is_full(&row.name))
        .min_by_key(|row| store_rank(&row.name, drinks(row), forced))
}

pub fn store(g: &mut Game, unit: usize, power: Option<i64>, first: bool, now: i64, forced: bool) -> bool {
    let Some(best) = emptiest(g, unit, forced) else { return false };
    if !forced && g.counter(unit, AUTOPICKUP_OFF) != 0 {
        g.cmd_replace_item(unit, best.slot, full_form(&best.name), FULL_CHARGES);
        return false;
    }
    let plain = rune_kind(power);
    let item = if is_loan(&best.name) { loan_of(plain).unwrap_or(plain) } else { plain };
    g.cmd_replace_item(unit, best.slot, item, 1);
    let entry = Entry { item, power, first, since: now, due: now + STORE_TICKS, warned: false };
    g.r.m.bottle.stored.entry(unit).or_default().push(entry);
    true
}

fn expire_runes(g: &mut Game, hero: usize, now: i64) {
    let Some(entries) = g.r.m.bottle.stored.remove(&hero) else { return };
    let mut kept = Vec::new();
    for mut entry in entries {
        let held = g.unit_items(hero).into_iter().find(|row| row.name == entry.item);
        let Some(row) = held else {
            if now - entry.since <= MISSING_GRACE_TICKS {
                kept.push(entry);
            }
            continue;
        };
        if now >= entry.due && g.alive(hero) {
            release(g, hero, &row, &entry, now);
            continue;
        }
        if !entry.warned && now >= entry.due - g.rule("bottle_warn_s") * TICKS {
            entry.warned = true;
            let player = g.owner(hero);
            g.message(Some(player), WARN_TEXT, WARN_SECONDS);
        }
        kept.push(entry);
    }
    if !kept.is_empty() {
        g.r.m.bottle.stored.insert(hero, kept);
    }
}

fn refill(g: &mut Game, hero: usize) {
    for row in g.unit_items(hero) {
        if is_empty(&row.name) {
            g.cmd_replace_item(hero, row.slot, full_form(&row.name), FULL_CHARGES);
        } else if is_full(&row.name) && row.count < FULL_CHARGES {
            g.cmd_set_item_charges(hero, row.slot, FULL_CHARGES);
        }
    }
}

fn near(g: &Game, a: usize, b: usize, reach: i64) -> bool {
    let ((ax, ay), (bx, by)) = (g.position(a), g.position(b));
    let (dx, dy) = (ax - bx, ay - by);
    dx * dx + dy * dy <= reach * reach
}

fn within_reach(g: &Game, hero: usize, fountain: usize) -> bool {
    near(g, hero, fountain, milli(USE_REACH_MILLI))
}

fn settle_approach(g: &mut Game, hero: usize) {
    let Some(&fountain) = g.r.m.bottle.approaching.get(&hero) else { return };
    if !g.alive(hero) || !g.alive(fountain) {
        g.r.m.bottle.approaching.remove(&hero);
    } else if within_reach(g, hero, fountain) {
        g.r.m.bottle.approaching.remove(&hero);
        refill(g, hero);
    }
}

pub fn on_item_use(g: &mut Game, unit: usize, _slot: usize, item: &str, target: ItemTarget) {
    let ItemTarget::Unit(fountain) = target else { return };
    let usable = item == EMPTY || item == FULL;
    if !usable || !g.alive(fountain) || g.unit_kind(fountain) != FOUNTAIN || g.hostile(g.owner(unit), g.owner(fountain)) {
        return;
    }
    if within_reach(g, unit, fountain) {
        g.r.m.bottle.approaching.remove(&unit);
        refill(g, unit);
    } else {
        let (x, y) = g.position(fountain);
        g.r.m.bottle.approaching.insert(unit, fountain);
        g.issue_order(unit, ORDER_MOVE, x, y);
    }
}

fn holds_unfilled_bottle(g: &Game, unit: usize) -> bool {
    g.unit_items(unit).iter().any(|row| is_empty(&row.name) || (row.name == FULL && row.count < FULL_CHARGES))
}

fn share_dose(g: &mut Game, unit: usize, row: &ItemRow, owner_hero: usize, now: i64) {
    start_regen(g, unit, now);
    g.cmd_set_item_charges(unit, row.slot, 0);
    if row.count > 1 {
        g.cmd_give_item(owner_hero, FULL, row.count - 1);
    } else {
        g.cmd_give_item(owner_hero, EMPTY, 1);
    }
}

fn borrow_scan(g: &mut Game, unit: usize, now: i64) {
    let mine = g.owner(unit);
    for row in g.unit_items(unit) {
        let Some(owner) = row.owner else { continue };
        let gone = g.r.m.units.left.contains(&owner);
        if let Some(base) = base_of(&row.name) {
            if owner == mine || gone {
                g.cmd_replace_item(unit, row.slot, base, row.count);
            }
            continue;
        }
        let Some(loan) = loan_of(&row.name) else { continue };
        if owner == mine || gone {
            continue;
        }
        let reach = milli(g.rule("bottle_share_reach_milli"));
        let giver = if row.name == FULL && g.is_hero(unit) { bounty::hero_of(g, owner) } else { None };
        match giver.filter(|&hero| g.alive(hero) && near(g, unit, hero, reach)) {
            Some(hero) => share_dose(g, unit, &row, hero, now),
            None => g.cmd_replace_item(unit, row.slot, loan, row.count),
        }
    }
}

fn courier_scan(g: &mut Game, now: i64) {
    for unit in courier::living(g) {
        let slow = if holds_unfilled_bottle(g, unit) { -g.rule("bottle_slow_pct") } else { 0 };
        set_bonus(g, unit, SLOW, S_SPEED_PCT, slow);
        borrow_scan(g, unit, now);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    let now = g.ticks();
    match ability {
        "item_bottle" => drink_water(g, caster, now),
        "item_bottle_rune" => drink_rune(g, caster, now),
        "item_bottle_capture" => camps::capture_rune(g, caster, now),
        _ => {}
    }
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    for hero in bounty::heroes(g) {
        expire_runes(g, hero, now);
        settle_approach(g, hero);
        let until = g.counter(hero, REGEN_UNTIL);
        if until != 0 {
            apply_regen(g, hero, now);
            if until <= now {
                g.set_counter(hero, REGEN_UNTIL, 0);
            }
        }
        if now % TICKS == 0 && g.alive(hero) && protection::in_fountain(g, hero) {
            refill(g, hero);
        }
        if now % BORROW_SCAN_EVERY == 0 && g.alive(hero) {
            borrow_scan(g, hero, now);
        }
    }
    if now % SLOW_SCAN_EVERY == 0 {
        courier_scan(g, now);
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    let now = g.ticks();
    end_regen(g, d.victim, now);
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    let RuleAction::Setting { key: SettingKey::BottleAutoPickup, value } = *action else { return };
    let Some(hero) = bounty::hero_of(g, player) else { return };
    let off = match value {
        0 => true,
        1 => false,
        _ => g.counter(hero, AUTOPICKUP_OFF) == 0,
    };
    g.set_counter(hero, AUTOPICKUP_OFF, i64::from(off));
    let text = if off { "Autopickup runes into Bottle turned OFF" } else { "Autopickup runes into Bottle turned ON" };
    g.message(Some(player), text, TOGGLE_SECONDS);
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    fn give(g: &mut Game, hero: usize, item: &str, count: u32) {
        let index = super::super::store::catalog_index_of(g.w, item).expect("the item exists");
        assert!(g.w.grant_item(hero, index, count));
    }

    #[test]
    fn every_bottle_form_has_a_loan_and_returns_to_itself() {
        for (base, loan) in LOANS {
            assert_eq!(loan_of(base), Some(loan));
            assert_eq!(base_of(loan), Some(base));
        }
        assert!(holds_rune("bottle_haste") && holds_rune("bottle_bounty_loan"));
        assert!(!holds_rune(FULL) && !holds_rune(LOAN_EMPTY) && !holds_rune("tango"));
        assert_eq!(rune_kind(None), BOUNTY);
        assert_eq!(rune_kind(Some(2)), "bottle_haste");
    }

    #[test]
    fn a_rune_is_stored_only_in_a_bottle() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        assert!(!store(g, hero, Some(2), false, 100, false));
        give(g, hero, EMPTY, 1);
        assert!(store(g, hero, Some(2), false, 100, false));
        assert_eq!(g.r.m.bottle.stored[&hero][0].due, 100 + STORE_TICKS);
        assert_eq!(g.r.m.bottle.stored[&hero][0].item, "bottle_haste");
    }

    #[test]
    fn a_sip_heals_until_it_ends_and_its_bonus_is_taken_back() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let (before, now) = (g.stat_value(hero, S_HEALTH_REGEN), g.ticks());
        start_regen(g, hero, now);
        assert!(g.stat_value(hero, S_HEALTH_REGEN) > before);
        end_regen(g, hero, now);
        assert_eq!(g.stat_value(hero, S_HEALTH_REGEN), before);
        assert_eq!(g.counter(hero, REGEN_UNTIL), 0);
    }

    #[test]
    fn a_hero_that_turned_autopickup_off_refills_the_bottle_and_takes_the_rune_at_once() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        give(g, hero, EMPTY, 1);
        on_action(g, 0, &RuleAction::Setting { key: SettingKey::BottleAutoPickup, value: -1 });
        assert_eq!(g.counter(hero, AUTOPICKUP_OFF), 1);
        assert!(!store(g, hero, Some(2), false, 100, false));
        assert!(!g.r.m.bottle.stored.contains_key(&hero));
        assert!(store(g, hero, Some(2), false, 100, true), "a cast on the rune stores it all the same");
        on_action(g, 0, &RuleAction::Setting { key: SettingKey::BottleAutoPickup, value: -1 });
        assert_eq!(g.counter(hero, AUTOPICKUP_OFF), 0);
    }
}
