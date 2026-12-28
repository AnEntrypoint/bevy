use jayzee_engine::hits::HitRecord;
use jayzee_engine::orders::{ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};
use jayzee_engine::replay_commands::Command;

use crate::shell::seam::{Order, ACT_ATTACK, ACT_BUY, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ACT_RULE, ACT_SKILL};

use super::action::{self, RuleAction, SettingKey};
use super::game::{CastRequest, Death, Game, ItemTarget, PLAYERS};
use super::{
    aegis, announce, area_spells, attack_spells, bottle, camps, chase, chat, clock, commend, courier, deny_mark, early_speed, effects, forget, forms, glyph,
    hero_spells, heroes, hud, item_forms, kill_gold, leave, levelup, march, mines, mode_rules, modes, night_stalker, observer, patrol, pings,
    projectile_spells, protection, questlog, recap, revival, runes, scoreboard, seat_colours, skills, spells, stack_spells, stats, store, super_creeps, talents,
    targeting, taunt, toggle_spells, tome, treant, trees, trigger_earthshaker, trigger_huskar, trigger_jakiro, trigger_lycan, trigger_spells,
    trigger_spells_a_b, trigger_spells_c_d, trigger_spells_hero, unit_rules, units, upgrades, waves, win,
};

const TIMER_FIRES_PER_TICK: usize = 256;
const DOUBLE_HOLD_TICKS: i64 = 3;
const NEUTRAL_SLOT: u8 = 9;
const NO_UNIT: i32 = -1;
const FEEDBACK: &str = "feedback";
const OUT_OF_REACH: &str = "outofreach";
pub(crate) const ONE_HAND: &str = "onehand";
const AUTO_ATTACK_OFF: &str = "autoattack_off";
const COURIER_SHARED: &str = "courier_shared";
const DENY_MARKS: &str = "showdeny";
const HAND_REACH_RULE: &str = "rune_pickup_milli";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errand {
    Drop { slot: usize, x: i64, y: i64 },
    Pickup { id: u32 },
    Give { slot: usize, target: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Spawned(usize),
    Attacked(usize),
    Died(usize, Option<usize>),
}

pub fn load(g: &mut Game) {
    trees::on_load(g);
    protection::on_load(g);
    super_creeps::on_load(g);
    spells::on_load(g);
    leave::on_load(g);
}

pub fn tick(g: &mut Game) {
    settle_requests(g);
    g.r.issued.clear();
    if !g.r.economy_open {
        g.r.economy_open = true;
        g.w.open_economy();
    }
    revival::settle(g);
    for hit in g.w.take_hits() {
        on_hit(g, &hit);
    }
    for launch in g.w.take_launches() {
        effects::on_launch(g, &launch);
    }
    march::on_tick(g.r, g.w);
    for (caster, ability) in g.w.take_casts() {
        if let Some(name) = ability_name(g, ability) {
            on_cast(g, caster, &name);
        }
    }
    for (caster, ability) in g.w.take_procs() {
        if let Some(name) = ability_name(g, ability) {
            on_proc(g, caster, &name);
        }
    }
    for fired in g.w.take_fired() {
        targeting::on_behaviour(g.r, g.w, &fired);
    }
    check_win(g);
    let mut local = Vec::new();
    for event in collect(g) {
        match event {
            Event::Spawned(unit) => on_spawned(g, unit),
            Event::Attacked(unit) if g.alive(unit) => targeting::on_attacked(g.r, g.w, unit),
            Event::Attacked(_) => {}
            Event::Died(unit, killer) => local.extend(die(g, unit, killer)),
        }
    }
    local.append(&mut g.r.queued);
    for cmd in local {
        apply(g, cmd);
    }
    waves::fire_timers(g.r, g.w);
    for _ in 0..TIMER_FIRES_PER_TICK {
        let now = g.ticks();
        let Some(action) = g.r.timers.take_due(now) else { break };
        action(g);
    }
    on_tick(g);
    forget::vacate_long_dead_units(g);
}

fn ability_name(g: &Game, index: usize) -> Option<String> {
    g.w.cat.abilities.get(index).map(|def| g.w.cat.name(def.name).to_owned())
}

fn settle_requests(g: &mut Game) {
    let log = store::on_requests(g);
    if !log.is_empty() {
        g.r.store_log = log;
    }
}

fn collect(g: &mut Game) -> Vec<Event> {
    let mut events = Vec::new();
    for unit in 0..g.w.n {
        if g.r.last_seen.len() <= unit {
            g.r.last_seen.push(None);
        }
        if g.w.is_vacant(unit) {
            continue;
        }
        let now = (g.w.hp[unit], g.w.alive[unit] != 0);
        let Some((hp, alive)) = g.r.last_seen[unit].replace(now) else {
            events.push(Event::Spawned(unit));
            continue;
        };
        if now.0 < hp {
            events.push(Event::Attacked(unit));
        }
        if now.1 {
            g.end_hiding(unit);
        } else if alive && g.is_fallen(unit) {
            events.push(Event::Died(unit, g.w.killer_of(unit)));
        }
    }
    events
}

fn die(g: &mut Game, unit: usize, killer: Option<usize>) -> Vec<Command> {
    let before = g.r.queued.len();
    let bounty = i64::from(g.w.roll_bounty(unit));
    g.r.note(&Command::RollBounty { unit });
    let now = g.ticks();
    g.r.died_at.insert(unit, now);
    g.r.redirect.seen.insert(unit, NO_UNIT);
    let death = Death {
        victim: unit,
        victim_player: g.owner(unit),
        killer,
        killer_player: killer.map(|killer| g.owner(killer)),
        bounty,
        killer_attributed: killer.is_some_and(|killer| g.is_attributed(killer)),
    };
    on_died(g, &death);
    if let Some(delay_s) = heroes::on_unit_died(g, unit) {
        g.r.queued.push(Command::SetRespawnDelay { unit, delay_s });
    }
    let kept = before.min(g.r.queued.len());
    g.r.queued.split_off(kept)
}

fn check_win(g: &mut Game) {
    let hooks: [fn(&mut Game) -> Option<u8>; 2] = [win::on_check_win, leave::on_check_win];
    for hook in hooks {
        if g.w.winner().is_some() {
            break;
        }
        if let Some(side) = hook(g).filter(|&side| side < PLAYERS) {
            g.r.queued.push(Command::DeclareSide { side });
        }
    }
}

fn acting_unit(cmd: &Command) -> Option<usize> {
    match *cmd {
        Command::Order { unit, .. }
        | Command::Hold { unit }
        | Command::Cast { unit, .. }
        | Command::Attack { unit, .. }
        | Command::Follow { unit, .. }
        | Command::UseItem { unit, .. }
        | Command::Buy { unit, .. }
        | Command::Sell { unit, .. }
        | Command::Unstash { unit, .. }
        | Command::MoveItem { unit, .. }
        | Command::StashItem { unit, .. }
        | Command::SkillUp { unit, .. }
        | Command::PackStash { unit } => Some(unit),
        Command::AttackMove { unit, .. } => Some(unit as usize),
        _ => None,
    }
}

fn is_recorded(cmd: &Command) -> bool {
    !matches!(
        cmd,
        Command::AddXp { .. }
            | Command::AddStat { .. }
            | Command::MoveItem { .. }
            | Command::StashItem { .. }
            | Command::Follow { .. }
            | Command::SetXpRate { .. }
            | Command::SetUnitScale { .. }
    )
}

fn allowed(g: &mut Game, cmd: &Command) -> bool {
    if acting_unit(cmd).is_some_and(|unit| !g.alive(unit)) {
        return false;
    }
    match *cmd {
        Command::SkillUp { unit, slot } => skills::on_skill_up(g, unit, slot),
        Command::Cast { unit, slot, target, x, y } => {
            let index = g.w.ability_in_slot(unit, slot);
            cast_allowed(g, index, unit, slot, (target, x, y), false)
        }
        Command::UseItem { unit, slot, target, x, y } => {
            let index = g.w.item_ability_at(unit, slot);
            cast_allowed(g, index, unit, slot, (target, x, y), true)
        }
        _ => true,
    }
}

fn cast_allowed(g: &mut Game, index: Option<usize>, unit: usize, slot: usize, aim: (i32, i32, i32), item: bool) -> bool {
    let Some(index) = index else { return true };
    let Some(ability) = ability_name(g, index) else { return true };
    let (target, x, y) = aim;
    let request = CastRequest { unit, slot, ability, index, target: usize::try_from(target).ok(), x: i64::from(x), y: i64::from(y), item };
    hero_spells::on_cast_request(g, &request)
}

#[cfg(test)]
pub fn apply_queued(g: &mut Game) {
    for cmd in std::mem::take(&mut g.r.queued) {
        apply(g, cmd);
    }
}

pub fn apply(g: &mut Game, cmd: Command) {
    if allowed(g, &cmd) {
        if is_recorded(&cmd) {
            g.r.emit(g.w, cmd);
        } else {
            cmd.apply(g.w);
        }
    }
    settle_requests(g);
}

fn index_of(value: i32, what: &str) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| format!("{what} {value} is negative"))
}

fn aimed_at(g: &Game, unit: usize, target: i32) -> (i32, i32) {
    let at = usize::try_from(target).ok().filter(|&target| target < g.w.n).unwrap_or(unit);
    (g.w.pos_x[at], g.w.pos_y[at])
}

pub fn order(g: &mut Game, order: &Order) -> Result<(), String> {
    let unit = g.w.unit_of_order(order)?;
    chat::touch(g, order.player);
    let cmd = match order.kind {
        ACT_CAST => {
            let (x, y) = aimed_at(g, unit, order.aux);
            Command::Cast { unit, slot: index_of(order.x, "slot")?, target: order.aux.max(NO_UNIT), x, y }
        }
        ACT_CAST_POINT => Command::Cast { unit, slot: index_of(order.aux, "slot")?, target: NO_UNIT, x: order.x, y: order.y },
        ACT_ITEM => {
            let (x, y) = aimed_at(g, unit, order.aux);
            Command::UseItem { unit, slot: index_of(order.x, "slot")?, target: order.aux.max(NO_UNIT), x, y }
        }
        ACT_ITEM_POINT => Command::UseItem { unit, slot: index_of(order.aux, "slot")?, target: NO_UNIT, x: order.x, y: order.y },
        ACT_SKILL => Command::SkillUp { unit, slot: index_of(order.x, "slot")? },
        ACT_BUY => {
            let item = index_of(order.aux, "item")?;
            if let Err(reason) = store::buy(g, unit, item) {
                refuse(g, order.player, reason);
            }
            return Ok(());
        }
        ACT_RULE => {
            if let Some(action) = action::decode(order) {
                act(g, order.player, unit, &action);
            }
            return Ok(());
        }
        kind => {
            g.r.errands.remove(&unit);
            match kind {
                ORDER_MOVE | ORDER_STOP | ORDER_ATTACK_MOVE | ACT_ATTACK => replace_orders(g, order.player, unit),
                ORDER_HOLD if !hold(g, order.player, unit) => return Ok(()),
                _ => {}
            }
            return g.w.apply_shell_order(order);
        }
    };
    apply(g, cmd);
    Ok(())
}

fn refuse(g: &mut Game, player: u8, reason: &str) {
    g.ui_event(FEEDBACK, Some(player), 0, 0, reason);
}

fn rest_fire(g: &mut Game, player: u8, unit: usize) {
    let quiet = g.is_hero(unit) && g.setting(player, AUTO_ATTACK_OFF) == 1;
    if g.holds_fire(unit) != quiet {
        g.set_hold_fire(unit, quiet);
    }
}

fn replace_orders(g: &mut Game, player: u8, unit: usize) {
    spells::forget_parked(g, player, unit);
    g.queue_clear(unit);
    rest_fire(g, player, unit);
}

fn hold(g: &mut Game, player: u8, unit: usize) -> bool {
    let now = g.ticks();
    let before = g.r.hold_at.insert(unit, now);
    spells::forget_parked(g, player, unit);
    g.queue_clear(unit);
    let again = g.setting(player, "doublehold") == 1 && before.is_some_and(|before| now - before <= DOUBLE_HOLD_TICKS);
    if again && g.order_of(unit).kind == ORDER_HOLD {
        g.set_hold_fire(unit, true);
        return false;
    }
    rest_fire(g, player, unit);
    true
}

fn commands(g: &mut Game, player: u8, unit: usize) -> bool {
    units::own(g, unit, player) || courier::shared(g, unit, player)
}

pub fn act(g: &mut Game, player: u8, hero: usize, action: &RuleAction) {
    if g.is_hero(hero) {
        carry_out(g, player, hero, action);
    }
    heroes::on_action(g, player, action);
    courier::on_action(g, player, action);
    bottle::on_action(g, player, action);
    glyph::on_action(g, player, action);
    patrol::on_action(g, player, action);
    talents::on_action(g, player, action);
    leave::on_action(g, player, action);
    pings::on_action(g, player, action);
    chat::on_action(g, player, action);
    commend::on_action(g, player, action);
    questlog::on_action(g, player, action);
}

fn carry_out(g: &mut Game, player: u8, hero: usize, action: &RuleAction) {
    match *action {
        RuleAction::Sell { slot } => g.cmd_sell(hero, slot.into()),
        RuleAction::MoveItem { from, to } => g.cmd_move_item(hero, from.into(), to.into()),
        RuleAction::StashItem { slot } => {
            let near = if slot == NEUTRAL_SLOT { protection::in_fountain(g, hero) } else { store::in_reach(g, hero) };
            if near {
                g.cmd_stash_item(hero, slot.into());
            } else {
                refuse(g, player, OUT_OF_REACH);
            }
        }
        RuleAction::Unstash { slot } if store::in_reach(g, hero) => g.cmd_unstash(hero, slot.into()),
        RuleAction::PackStash if store::in_reach(g, hero) => g.cmd_pack_stash(hero),
        RuleAction::Unstash { .. } | RuleAction::PackStash => refuse(g, player, OUT_OF_REACH),
        RuleAction::DropItem { slot, x, y } => send(g, player, hero, Errand::Drop { slot: slot.into(), x, y }),
        RuleAction::PickupItem { id } => send(g, player, hero, Errand::Pickup { id }),
        RuleAction::GiveItem { slot, target } => send(g, player, hero, Errand::Give { slot: slot.into(), target }),
        RuleAction::UseItemOn { slot, target } => use_item_on(g, hero, slot.into(), target),
        RuleAction::Follow { unit, target } if commands(g, player, unit) => {
            g.r.errands.remove(&unit);
            replace_orders(g, player, unit);
            g.cmd_follow(unit, target);
        }
        RuleAction::QueueOrder { unit, kind, x, y, target } if commands(g, player, unit) => {
            let target = target.and_then(|target| i64::try_from(target).ok()).unwrap_or(i64::from(NO_UNIT));
            g.queue_order(unit, kind, x, y, target);
        }
        RuleAction::CourierSkin => command_courier(g, player, courier::Action::Skin),
        RuleAction::CourierPing => command_courier(g, player, courier::Action::Ping),
        RuleAction::Setting { key, value } => change_setting(g, player, hero, key, value),
        _ => {}
    }
}

fn command_courier(g: &mut Game, player: u8, action: courier::Action) {
    let done = match courier::courier_of(g, player) {
        Some(unit) => courier::command(g, player, unit, action),
        None => Err("noCourier"),
    };
    if let Err(reason) = done {
        refuse(g, player, reason);
    }
}

fn change_setting(g: &mut Game, player: u8, hero: usize, key: SettingKey, value: i32) {
    let on = value != 0;
    match key {
        SettingKey::OneHand => {
            g.set_setting(player, ONE_HAND, i64::from(on));
            g.set_strike_on_move(hero, on);
        }
        SettingKey::AutoAttack => {
            g.set_setting(player, AUTO_ATTACK_OFF, i64::from(!on));
            rest_fire(g, player, hero);
        }
        SettingKey::CourierShared => g.set_setting(player, COURIER_SHARED, i64::from(on)),
        SettingKey::DenyMarks => g.set_setting(player, DENY_MARKS, i64::from(on)),
        SettingKey::QuickCast(slot) => g.set_setting(player, &format!("quickcast_{slot}"), i64::from(on)),
        SettingKey::BottleAutoPickup | SettingKey::QuestLog => {}
    }
}

fn use_item_on(g: &mut Game, hero: usize, slot: usize, target: ItemTarget) {
    let known = match target {
        ItemTarget::Unit(unit) => g.alive(unit),
        ItemTarget::Prop(id) => g.w.props.iter().any(|prop| prop.id == id),
    };
    if !known || !g.alive(hero) {
        return;
    }
    let held = g.unit_items(hero).into_iter().find(|row| row.slot == slot && row.count > 0);
    if let Some(row) = held {
        bottle::on_item_use(g, hero, slot, &row.name, target);
    }
}

fn place_of(g: &Game, hero: usize, errand: Errand) -> Option<(i64, i64)> {
    if !g.alive(hero) {
        return None;
    }
    match errand {
        Errand::Drop { x, y, .. } => Some((x, y)),
        Errand::Pickup { id } => g.ground_items().iter().find(|row| row.id == id).map(|row| (row.x, row.y)),
        Errand::Give { target, .. } => {
            let taker = target != hero && g.alive(target) && !g.is_structure(target) && !g.hostile(g.owner(hero), g.owner(target));
            taker.then(|| g.position(target))
        }
    }
}

fn send(g: &mut Game, player: u8, hero: usize, errand: Errand) {
    g.r.errands.remove(&hero);
    if let Errand::Drop { slot, .. } | Errand::Give { slot, .. } = errand {
        if g.item_lock_left(hero, slot) > 0 {
            refuse(g, player, "locked");
            return;
        }
    }
    let Some((x, y)) = place_of(g, hero, errand) else { return };
    if finish(g, hero, errand, x, y) {
        return;
    }
    replace_orders(g, player, hero);
    match errand {
        Errand::Give { target, .. } => g.cmd_follow(hero, target),
        _ => g.cmd_order(hero, x, y),
    }
    g.r.errands.insert(hero, errand);
}

fn finish(g: &mut Game, hero: usize, errand: Errand, x: i64, y: i64) -> bool {
    if !g.within(hero, x, y, g.rule(HAND_REACH_RULE)) {
        return false;
    }
    match errand {
        Errand::Drop { slot, .. } => g.cmd_drop_item(hero, slot, x, y),
        Errand::Pickup { id } => g.cmd_pickup_item(hero, id),
        Errand::Give { slot, target } => {
            let id = courier::drop_unit_item(g, hero, slot, x, y);
            g.cmd_pickup_item(target, id);
        }
    }
    true
}

fn run_errands(g: &mut Game) {
    let open: Vec<(usize, Errand)> = g.r.errands.iter().map(|(&hero, &errand)| (hero, errand)).collect();
    for (hero, errand) in open {
        let done = match place_of(g, hero, errand) {
            Some((x, y)) => finish(g, hero, errand, x, y),
            None => true,
        };
        if done {
            g.r.errands.remove(&hero);
        }
    }
}

fn on_hit(g: &mut Game, hit: &HitRecord) {
    announce::on_hit(g, hit);
    recap::on_hit(g, hit);
    treant::on_hit(g, hit);
    runes::on_hit(g, hit);
    trigger_spells::on_hit(g, hit);
    stack_spells::on_hit(g, hit);
    trigger_spells_a_b::on_hit(g, hit);
    trigger_spells_c_d::on_hit(g, hit);
    attack_spells::on_hit(g, hit);
    area_spells::on_hit(g, hit);
    trigger_spells_hero::on_hit(g, hit);
    hero_spells::on_hit(g, hit);
    toggle_spells::on_hit(g, hit);
    effects::on_hit(g, hit);
    if let Ok(attacker) = usize::try_from(hit.attacker) {
        targeting::on_hit(g.r, g.w, attacker, hit.victim as usize);
    }
}

fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    heroes::on_cast(g, caster, ability);
    announce::on_cast(g, caster, ability);
    item_forms::on_cast(g, caster, ability);
    night_stalker::on_cast(g, caster, ability);
    treant::on_cast(g, caster, ability);
    runes::on_cast(g, caster, ability);
    bottle::on_cast(g, caster, ability);
    protection::on_cast(g, caster, ability);
    spells::on_cast(g, caster, ability);
    trigger_spells::on_cast(g, caster, ability);
    trigger_earthshaker::on_cast(g, caster, ability);
    trigger_jakiro::on_cast(g, caster, ability);
    trigger_huskar::on_cast(g, caster, ability);
    trigger_lycan::on_cast(g, caster, ability);
    stack_spells::on_cast(g, caster, ability);
    trigger_spells_a_b::on_cast(g, caster, ability);
    trigger_spells_c_d::on_cast(g, caster, ability);
    attack_spells::on_cast(g, caster, ability);
    mines::on_cast(g, caster, ability);
    area_spells::on_cast(g, caster, ability);
    trigger_spells_hero::on_cast(g, caster, ability);
    forms::on_cast(g, caster, ability);
    hero_spells::on_cast(g, caster, ability);
    projectile_spells::on_cast(g, caster, ability);
    toggle_spells::on_cast(g, caster, ability);
    deny_mark::on_cast(g, caster, ability);
    effects::on_cast(g, caster, ability);
    tome::on_cast(g, caster, ability);
    upgrades::on_cast(g, caster, ability);
}

fn on_proc(g: &mut Game, caster: usize, ability: &str) {
    spells::on_proc(g, caster, ability);
    trigger_huskar::on_proc(g, caster, ability);
    trigger_spells_a_b::on_proc(g, caster, ability);
    trigger_spells_hero::on_proc(g, caster, ability);
}

fn on_spawned(g: &mut Game, unit: usize) {
    announce::on_spawned(g, unit);
    item_forms::track(g.r, g.w, unit);
    waves::register(g.r, g.w, unit);
    upgrades::on_spawned(g, unit);
    unit_rules::on_spawned(g, unit);
}

fn on_died(g: &mut Game, death: &Death) {
    aegis::on_died(g, death);
    heroes::on_died(g, death);
    kill_gold::on_died(g, death);
    announce::on_died(g, death);
    stats::on_died(g, death);
    courier::on_died(g, death);
    camps::on_died(g, death);
    bottle::on_died(g, death);
    protection::on_died(g, death);
    glyph::on_died(g, death);
    trigger_spells::on_died(g, death);
    trigger_lycan::on_died(g, death);
    trigger_spells_a_b::on_died(g, death);
    mode_rules::on_died(g, death);
    effects::on_died(g, death);
    upgrades::on_died(g, death);
    unit_rules::on_died(g, death);
}

fn keep_one_hand_heroes_striking_on_the_move(g: &mut Game) {
    for player in 0..PLAYERS {
        if g.setting(player, ONE_HAND) == 0 {
            continue;
        }
        let hero = super::bounty::hero_of(g, player).filter(|&hero| g.alive(hero) && !g.strikes_on_move(hero));
        if let Some(hero) = hero {
            g.set_strike_on_move(hero, true);
        }
    }
}

fn show_units_in_reused_slots(g: &mut Game) -> Vec<usize> {
    let slots = g.w.take_reused_slots();
    for &slot in &slots {
        g.end_hiding(slot);
    }
    slots
}

fn on_tick(g: &mut Game) {
    keep_one_hand_heroes_striking_on_the_move(g);
    run_errands(g);
    aegis::on_tick(g);
    heroes::on_tick(g);
    kill_gold::on_tick(g);
    announce::on_tick(g);
    courier::on_tick(g);
    modes::on_tick(g);
    trees::on_tick(g);
    camps::on_tick(g);
    bottle::on_tick(g);
    clock::on_tick(g);
    night_stalker::on_tick(g);
    let reused = show_units_in_reused_slots(g);
    early_speed::on_tick(g.r, g.w, &reused);
    item_forms::on_tick(g.r, g.w);
    chase::on_tick(g.r, g.w);
    protection::on_tick(g);
    super_creeps::on_tick(g);
    spells::on_tick(g);
    trigger_spells::on_tick(g);
    trigger_jakiro::on_tick(g);
    trigger_huskar::on_tick(g);
    trigger_lycan::on_tick(g);
    stack_spells::on_tick(g);
    trigger_spells_a_b::on_tick(g);
    trigger_spells_c_d::on_tick(g);
    attack_spells::on_tick(g);
    mines::on_tick(g);
    area_spells::on_tick(g);
    trigger_spells_hero::on_tick(g);
    forms::on_tick(g);
    hero_spells::on_tick(g);
    projectile_spells::on_tick(g);
    toggle_spells::on_tick(g);
    deny_mark::on_tick(g);
    win::on_tick(g);
    mode_rules::on_tick(g);
    effects::on_tick(g);
    targeting::on_tick(g.r, g.w);
    scoreboard::on_tick(g);
    observer::on_tick(g);
    seat_colours::on_tick(g);
    taunt::on_tick(g);
    levelup::on_tick(g);
    upgrades::on_tick(g);
    unit_rules::on_tick(g);
    hud::on_tick(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;
    use jayzee_engine::diplomacy::CONTROLLER_COMPUTER;

    #[test]
    fn units_are_reported_once_in_unit_order_and_a_hit_comes_before_the_death_it_caused() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        let count = f.w.n;
        let first = collect(&mut f.game());
        assert_eq!(first, (0..count).map(Event::Spawned).collect::<Vec<_>>());
        assert!(collect(&mut f.game()).is_empty());
        f.w.hp[foe] = 0;
        f.w.alive[foe] = 0;
        f.w.killer[foe] = caster as i32;
        assert_eq!(collect(&mut f.game()), [Event::Attacked(foe), Event::Died(foe, Some(caster))]);
        assert!(collect(&mut f.game()).is_empty(), "a death is reported once");
    }

    #[test]
    fn a_death_rolls_its_bounty_first_and_keeps_what_was_queued_before_it() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        f.game().cmd_hold(caster);
        f.w.alive[foe] = 0;
        let during = die(&mut f.game(), foe, Some(caster));
        assert_eq!(f.r.issued.first(), Some(&Command::RollBounty { unit: foe }.encode()));
        assert_eq!(f.r.queued.len(), 1, "the command queued before the death waits its turn");
        assert!(during.iter().any(|cmd| matches!(cmd, Command::SetRespawnDelay { unit, .. } if *unit == foe)));
    }

    #[test]
    fn commands_of_a_dead_unit_are_neither_applied_nor_recorded() {
        let mut f = Field::duel();
        let foe = f.foe;
        apply(&mut f.game(), Command::Hold { unit: foe });
        assert_eq!(f.r.issued.len(), 1);
        f.w.alive[foe] = 0;
        apply(&mut f.game(), Command::Hold { unit: foe });
        assert_eq!(f.r.issued.len(), 1);
    }

    fn walks(g: &Game, hero: usize) -> bool {
        g.r.queued.iter().any(|cmd| matches!(cmd, Command::Order { unit, .. } if *unit == hero))
    }

    fn walking_into_cast_range() -> Field {
        const STORM_BOLT: &str = "sven_storm_bolt";
        const FAR: i32 = 60 * 65_536;
        let mut f = Field::duel();
        f.learn(STORM_BOLT, 1);
        let (caster, foe) = (f.caster, f.foe);
        let slot = f.game().slot_of(caster, STORM_BOLT).expect("sven has storm bolt");
        let (x, y) = (f.w.pos_x[foe], f.w.pos_y[foe]);
        assert!(f.w.set_position(foe, if x > 100 * 65_536 { x - FAR } else { x + FAR }, y));
        let g = &mut f.game();
        order(g, &Order { player: 0, unit: caster as u32, kind: ACT_CAST, x: slot as i32, y: 0, aux: foe as i32 }).expect("the cast is taken");
        spells::on_tick(g);
        assert!(g.r.m.spells.parked.contains_key(&caster) && walks(g, caster), "the hero walks into range");
        f
    }

    #[test]
    fn a_bots_later_orders_leave_its_cast_waiting_and_it_is_cast_in_range() {
        let mut f = walking_into_cast_range();
        let (caster, foe) = (f.caster, f.foe);
        f.w.add_player(0, CONTROLLER_COMPUTER).expect("the seat is a computer's");
        let (x, y) = (f.w.pos_x[caster], f.w.pos_y[caster]);
        for kind in [ORDER_MOVE, ACT_ATTACK] {
            order(&mut f.game(), &Order { player: 0, unit: caster as u32, kind, x, y, aux: foe as i32 }).expect("the order is taken");
            assert!(f.r.m.spells.parked.contains_key(&caster), "order {kind} drops the cast of a bot");
            assert!(walks(&f.game(), caster), "order {kind} ends the walk of a bot");
        }
        assert!(f.w.set_position(foe, x + 2 * 65_536, y));
        spells::on_tick(&mut f.game());
        assert!(f.r.m.spells.parked.is_empty());
        assert!(f.r.queued.iter().any(|cmd| matches!(cmd, Command::Cast { unit, .. } if *unit == caster)), "the bot casts in range");
    }

    #[test]
    fn every_new_order_of_the_player_drops_the_cast_that_walks_into_range() {
        let plain = [ORDER_MOVE, ORDER_STOP, ORDER_ATTACK_MOVE, ORDER_HOLD, ACT_ATTACK].map(Some);
        for kind in plain.into_iter().chain([None]) {
            let mut f = walking_into_cast_range();
            let (caster, foe) = (f.caster, f.foe);
            let g = &mut f.game();
            let (x, y) = (g.w.pos_x[caster], g.w.pos_y[caster]);
            let next = match kind {
                Some(kind) => Order { player: 0, unit: caster as u32, kind, x, y, aux: foe as i32 },
                None => action::encode(0, caster as u32, &RuleAction::Patrol { unit: caster, x: i64::from(x), y: i64::from(y) }),
            };
            order(g, &next).expect("the order is taken");
            assert!(g.r.m.spells.parked.is_empty(), "order {kind:?} leaves the cast waiting");
            assert!(!walks(g, caster), "order {kind:?} leaves the walk to the target queued");
        }
    }

    #[test]
    fn a_one_handed_hero_strikes_on_the_move_again_after_its_death() {
        for chosen in [true, false] {
            let mut f = Field::duel();
            let hero = f.caster;
            let (x, y) = (f.w.pos_x[hero], f.w.pos_y[hero]);
            let action = RuleAction::Setting { key: SettingKey::OneHand, value: i32::from(chosen) };
            order(&mut f.game(), &action::encode(0, hero as u32, &action)).expect("the setting is taken");
            f.r.on_tick(&mut f.w);
            assert_eq!(f.game().strikes_on_move(hero), chosen);
            f.w.hp[hero] = 0;
            f.w.alive[hero] = 0;
            f.r.on_tick(&mut f.w);
            assert!(f.w.revive_at_point(hero, x, y), "the engine returns the hero");
            assert!(!f.game().strikes_on_move(hero), "a returned hero starts without it");
            f.r.on_tick(&mut f.w);
            assert_eq!(f.game().strikes_on_move(hero), chosen);
        }
    }

    #[test]
    fn an_item_is_stashed_and_taken_out_and_sold_at_the_home_shop_and_nowhere_else() {
        let mut f = Field::duel();
        let hero = f.caster;
        let boots = f.w.cat.item_index("boots").expect("the catalogue has boots");
        assert!(f.w.grant_item(hero, boots, 1));
        let g = &mut f.game();
        let send = |g: &mut Game, action: RuleAction| {
            order(g, &action::encode(0, hero as u32, &action)).expect("the order is taken");
            apply_queued(g);
        };
        let held = |g: &Game| g.unit_items(hero).into_iter().find(|row| row.name == "boots").map(|row| row.slot as u8);
        let stashed = |g: &Game| g.unit_stash(hero).into_iter().find(|row| row.name == "boots").map(|row| row.slot as u8);
        let slot = held(g).expect("the hero holds the boots");
        send(g, RuleAction::StashItem { slot });
        assert_eq!(held(g), None);
        let slot = stashed(g).expect("the boots are in the stash");
        send(g, RuleAction::Unstash { slot });
        assert_eq!(stashed(g), None);
        let slot = held(g).expect("the boots are back");
        let home = (g.w.pos_x[hero], g.w.pos_y[hero]);
        assert!(g.w.set_position(hero, 160 * 65_536, 160 * 65_536));
        send(g, RuleAction::StashItem { slot });
        assert_eq!(held(g), Some(slot), "no shop is near the middle of the map");
        assert!(g.w.set_position(hero, home.0, home.1));
        let gold = g.gold(0);
        send(g, RuleAction::Sell { slot });
        assert_eq!(held(g), None);
        assert!(g.gold(0) > gold);
    }

    #[test]
    fn an_item_is_dropped_at_hand_and_walked_to_when_far() {
        let mut f = Field::duel();
        let caster = f.caster;
        assert!(f.w.grant_item(caster, 0, 1));
        let g = &mut f.game();
        let slot = g.unit_items(caster)[0].slot as u8;
        let (x, y) = g.position(caster);
        act(g, 0, caster, &RuleAction::DropItem { slot, x: x + 60 * 65_536, y });
        assert!(g.r.errands.contains_key(&caster));
        assert!(matches!(g.r.queued.last(), Some(Command::Order { .. })));
        act(g, 0, caster, &RuleAction::DropItem { slot, x, y });
        assert!(g.r.errands.is_empty());
        assert!(matches!(g.r.queued.last(), Some(Command::DropUnitItem { .. })));
    }
}
