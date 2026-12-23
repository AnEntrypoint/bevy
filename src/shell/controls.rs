use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::{KeyCode, Resource};

use super::seam::{HeroHud, HudView, OneHandAim, Order, PlayerId, ACT_ATTACK, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ACT_SKILL, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE};
use crate::games::moba::action::{CourierOrder, RuleAction, SettingKey};

pub const MOVE: u8 = 0;
pub const QUEUE_ATTACK: u8 = 255;
pub const PICK_RADIUS: f32 = 1.2;
pub const DRAG_SLOP_CELLS: f32 = 0.25;
pub const DRAG_SLOP_PX: f32 = 4.0;
const FORMATION_SPACING: f32 = 0.7;
const DOUBLE_TAP_TICKS: u32 = 5;
const WALK_TICKS: u32 = 160;
const RETARGET_TICKS: u32 = 4;
const RETARGET_CELLS: f32 = 1.0;
const APPROACH_SHARE: f32 = 0.9;
const GROUPS: usize = 9;
const QUICK_SLOTS: usize = 8;

#[derive(Resource, Default, Debug)]
pub struct Selection(pub BTreeSet<u32>);

pub fn move_orders(selection: &Selection, owner_of: impl Fn(u32) -> Option<PlayerId>, player: PlayerId, x: i32, y: i32) -> Vec<Order> {
    selection
        .0
        .iter()
        .filter(|&&unit| owner_of(unit) == Some(player))
        .map(|&unit| Order::new(player, unit, MOVE, x, y))
        .collect()
}

pub fn select_owned(units: &[u32], owner_of: impl Fn(u32) -> Option<PlayerId>, player: PlayerId) -> Selection {
    Selection(units.iter().copied().filter(|&u| owner_of(u) == Some(player)).collect())
}

pub fn fixed(cells: f32) -> i32 {
    (f64::from(cells) * 65536.0).floor() as i32
}

pub fn refusal_text(reason: &str) -> &'static str {
    match reason {
        "cooldown" => "on cooldown",
        "noHero" => "select a hero first",
        "noCourier" => "no courier",
        "noDepot" => "no secret shop",
        "noAbility" => "no ability in that slot",
        "noItem" => "empty item slot",
        "mana" => "no mana",
        "range" => "out of range",
        "outofreach" => "not near a shop",
        _ => "refused",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Unit,
    Point,
    UnitOrPoint,
}

impl Aim {
    pub fn of(code: u8) -> Option<Aim> {
        match code {
            1 => Some(Aim::Unit),
            2 => Some(Aim::Point),
            3 => Some(Aim::UnitOrPoint),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Armed {
    pub item: bool,
    pub slot: u8,
    pub aim: Aim,
    pub quick: Option<KeyCode>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NextClick {
    #[default]
    None,
    AttackMove,
    Move,
    Patrol,
    Drop(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub owner: PlayerId,
    pub hostile: bool,
    pub deniable: bool,
    pub mobile: bool,
    pub kind: u8,
    pub hp: i32,
    pub hp_max: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aimed {
    pub x: f32,
    pub y: f32,
    pub unit: Option<u32>,
}

pub struct Facts<'a> {
    pub seat: PlayerId,
    pub tick: u32,
    pub hud: &'a HudView,
    pub seen: &'a [Seen],
}

impl Facts<'_> {
    pub fn unit(&self, id: u32) -> Option<&Seen> {
        self.seen.binary_search_by_key(&id, |u| u.id).ok().map(|at| &self.seen[at])
    }

    pub fn hero(&self) -> Option<&HeroHud> {
        self.hud.hero.as_ref()
    }

    pub fn courier(&self) -> Option<u32> {
        self.hud.courier.as_ref().filter(|c| c.alive).map(|c| c.unit)
    }

    fn living_hero(&self) -> Option<&Seen> {
        self.hero().filter(|h| h.alive).and_then(|h| self.unit(h.unit))
    }

    pub fn picked(&self, at: Aimed) -> Option<&Seen> {
        if let Some(unit) = at.unit.and_then(|id| self.unit(id)) {
            return Some(unit);
        }
        let distance = |u: &Seen| (u.x - at.x).powi(2) + (u.y - at.y).powi(2);
        self.seen.iter().filter(|u| distance(u) <= PICK_RADIUS * PICK_RADIUS).min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }
}

pub enum Intent {
    Walk { unit: u32, x: f32, y: f32 },
    EndWalk { unit: u32 },
    Give(Order),
    Rule(RuleAction),
    Refuse(&'static str),
    Centre { x: f32, y: f32 },
    Mark { x: f32, y: f32, attack: bool },
}

struct Pending {
    order: Order,
    target: Option<u32>,
    goal: (f32, f32),
    reach: f32,
    walked_to: (f32, f32),
    walked_at: u32,
    expires: u32,
}

impl Pending {
    fn is_beyond(&self, here: (f32, f32)) -> bool {
        self.reach > 0.0 && apart(here, self.goal) > self.reach
    }

    fn walk_closer(&mut self, here: (f32, f32), tick: u32, out: &mut Vec<Intent>) {
        let share = self.reach * APPROACH_SHARE / apart(here, self.goal);
        let along = |from: f32, goal: f32| goal + (from - goal) * share;
        out.push(Intent::Walk { unit: self.order.unit, x: along(here.0, self.goal.0), y: along(here.1, self.goal.1) });
        self.walked_to = self.goal;
        self.walked_at = tick;
    }

    fn has_lost_its_goal(&self, tick: u32) -> bool {
        let moved = apart(self.walked_to, self.goal);
        moved > RETARGET_CELLS || (moved > 0.0 && tick >= self.walked_at + RETARGET_TICKS)
    }
}

#[derive(Resource, Default)]
pub struct Controls {
    pub armed: Option<Armed>,
    pub next: NextClick,
    pub quick: [bool; QUICK_SLOTS],
    pub one_hand: bool,
    groups: [Vec<u32>; GROUPS],
    recalled: [Option<u32>; GROUPS],
    hero_key: Option<u32>,
    courier_key: Option<u32>,
    last_click: Option<(u32, u32)>,
    pending: Option<Pending>,
    fallen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    SetGroup(usize),
    RecallGroup(usize),
    FocusHero,
    AttackMove,
    Move,
    Stop,
    Hold,
    Centre,
    SelectHero,
    SelectCourier,
    Patrol,
    Glyph,
    Item(u8),
    SkillUp(u8),
    Cast(u8),
}

const LETTERS: [(KeyCode, char); 26] = [
    (KeyCode::KeyA, 'a'),
    (KeyCode::KeyB, 'b'),
    (KeyCode::KeyC, 'c'),
    (KeyCode::KeyD, 'd'),
    (KeyCode::KeyE, 'e'),
    (KeyCode::KeyF, 'f'),
    (KeyCode::KeyG, 'g'),
    (KeyCode::KeyH, 'h'),
    (KeyCode::KeyI, 'i'),
    (KeyCode::KeyJ, 'j'),
    (KeyCode::KeyK, 'k'),
    (KeyCode::KeyL, 'l'),
    (KeyCode::KeyM, 'm'),
    (KeyCode::KeyN, 'n'),
    (KeyCode::KeyO, 'o'),
    (KeyCode::KeyP, 'p'),
    (KeyCode::KeyQ, 'q'),
    (KeyCode::KeyR, 'r'),
    (KeyCode::KeyS, 's'),
    (KeyCode::KeyT, 't'),
    (KeyCode::KeyU, 'u'),
    (KeyCode::KeyV, 'v'),
    (KeyCode::KeyW, 'w'),
    (KeyCode::KeyX, 'x'),
    (KeyCode::KeyY, 'y'),
    (KeyCode::KeyZ, 'z'),
];

const DIGITS: [KeyCode; GROUPS] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

const ITEM_KEYS: [KeyCode; 6] = [KeyCode::KeyZ, KeyCode::KeyX, KeyCode::KeyC, KeyCode::KeyV, KeyCode::KeyB, KeyCode::KeyN];
const ITEM_PAD: [KeyCode; 6] = [KeyCode::Numpad7, KeyCode::Numpad8, KeyCode::Numpad4, KeyCode::Numpad5, KeyCode::Numpad1, KeyCode::Numpad2];

pub fn letter_of(key: KeyCode) -> Option<char> {
    LETTERS.iter().find(|(code, _)| *code == key).map(|(_, letter)| *letter)
}

pub fn resolve_key(key: KeyCode, mods: Mods, hero: Option<&HeroHud>) -> Option<KeyAction> {
    if let (Some(hero), Some(letter)) = (hero, letter_of(key)) {
        if let Some(ability) = hero.abilities.iter().find(|a| a.key.to_ascii_lowercase() == letter) {
            return Some(if mods.ctrl { KeyAction::SkillUp(ability.slot) } else { KeyAction::Cast(ability.slot) });
        }
    }
    if let Some(group) = DIGITS.iter().position(|&digit| digit == key) {
        return Some(match (mods.ctrl, group) {
            (true, _) => KeyAction::SetGroup(group),
            (false, 0) => KeyAction::FocusHero,
            (false, _) => KeyAction::RecallGroup(group),
        });
    }
    let slot_in = |keys: &[KeyCode]| keys.iter().position(|&k| k == key).map(|slot| KeyAction::Item(slot as u8));
    match key {
        KeyCode::KeyA => Some(KeyAction::AttackMove),
        KeyCode::KeyM if !mods.shift => Some(KeyAction::Move),
        KeyCode::KeyS => Some(KeyAction::Stop),
        KeyCode::KeyH => Some(KeyAction::Hold),
        KeyCode::Space => Some(KeyAction::Centre),
        KeyCode::F1 => Some(KeyAction::SelectHero),
        KeyCode::F8 => Some(KeyAction::SelectCourier),
        KeyCode::KeyP => Some(KeyAction::Patrol),
        KeyCode::KeyF => Some(KeyAction::Glyph),
        _ => slot_in(&ITEM_KEYS).or_else(|| slot_in(&ITEM_PAD)),
    }
}

pub fn courier_key(key: KeyCode) -> Option<RuleAction> {
    match key {
        KeyCode::KeyE => Some(RuleAction::Courier(CourierOrder::Return)),
        KeyCode::KeyD => Some(RuleAction::Courier(CourierOrder::Drop)),
        KeyCode::KeyA => Some(RuleAction::Courier(CourierOrder::TakeItems)),
        KeyCode::KeyR => Some(RuleAction::Courier(CourierOrder::Burst)),
        KeyCode::KeyF => Some(RuleAction::Courier(CourierOrder::Secret)),
        KeyCode::KeyW => Some(RuleAction::CourierPing),
        KeyCode::KeyG => Some(RuleAction::CourierSkin),
        _ => None,
    }
}

impl Controls {
    pub fn remember(&mut self, sent: &RuleAction) {
        match *sent {
            RuleAction::Setting { key: SettingKey::OneHand, value } => self.one_hand = value != 0,
            RuleAction::Setting { key: SettingKey::QuickCast(slot), value } => {
                if let Some(quick) = self.quick.get_mut(usize::from(slot)) {
                    *quick = value != 0;
                }
            }
            _ => {}
        }
    }

    pub fn cancel(&mut self) {
        self.armed = None;
        self.next = NextClick::None;
    }

    pub fn mine(facts: &Facts, selection: &Selection) -> Vec<u32> {
        selection.0.iter().copied().filter(|&id| facts.unit(id).is_some_and(|u| u.owner == facts.seat) || facts.courier() == Some(id)).collect()
    }

    pub fn selected_hero<'a>(facts: &'a Facts, selection: &Selection) -> Option<&'a HeroHud> {
        facts.hero().filter(|h| h.alive && selection.0.contains(&h.unit))
    }

    fn courier_selected(facts: &Facts, selection: &Selection) -> bool {
        Self::selected_hero(facts, selection).is_none() && facts.courier().is_some_and(|id| selection.0.contains(&id))
    }

    pub fn ground_order(&mut self, facts: &Facts, selection: &Selection, at: Aimed, attack: bool, queued: bool, out: &mut Vec<Intent>) {
        self.pending = None;
        let ids = Self::mine(facts, selection);
        if ids.is_empty() {
            return;
        }
        let denied = |u: &Seen| u.deniable && !ids.contains(&u.id) && facts.courier() != Some(u.id);
        let victim = facts.picked(at).filter(|u| u.hostile || denied(u)).map(|u| u.id);
        out.push(Intent::Mark { x: at.x, y: at.y, attack: attack || victim.is_some() });
        for (i, unit) in ids.into_iter().enumerate() {
            let (x, y) = if victim.is_some() { (at.x, at.y) } else { formation(at.x, at.y, i) };
            let owned = facts.unit(unit).is_some_and(|u| u.owner == facts.seat);
            if !owned {
                if victim.is_none() {
                    out.push(Intent::Rule(RuleAction::Courier(CourierOrder::Move { x: i64::from(fixed(x)), y: i64::from(fixed(y)) })));
                }
                continue;
            }
            if queued {
                let kind = if victim.is_some() { QUEUE_ATTACK } else if attack { ORDER_ATTACK_MOVE } else { ORDER_MOVE };
                out.push(Intent::Rule(RuleAction::QueueOrder { unit: unit as usize, kind, x: i64::from(fixed(x)), y: i64::from(fixed(y)), target: victim.map(|v| v as usize) }));
            } else if let Some(victim) = victim {
                out.push(Intent::Give(Order { player: facts.seat, unit, kind: ACT_ATTACK, x: 0, y: 0, aux: victim as i32 }));
            } else if attack {
                out.push(Intent::Give(Order::new(facts.seat, unit, ORDER_ATTACK_MOVE, fixed(x), fixed(y))));
            } else {
                out.push(Intent::Walk { unit, x, y });
            }
        }
    }

    pub fn right_click(&mut self, facts: &Facts, selection: &Selection, at: Aimed, shift: bool, out: &mut Vec<Intent>) {
        if self.armed.take().is_some() {
            return;
        }
        self.next = NextClick::None;
        self.ground_order(facts, selection, at, false, shift, out);
    }

    pub fn left_click(&mut self, facts: &Facts, selection: &mut Selection, at: Aimed, shift: bool, on_screen: impl Fn(&Seen) -> bool, out: &mut Vec<Intent>) {
        if self.armed.is_some() {
            self.resolve_armed(facts, selection, at, out);
            return;
        }
        let hit = facts.picked(at).copied();
        let double = self.is_double_click(facts, hit.as_ref());
        match std::mem::take(&mut self.next) {
            NextClick::Move => {
                let ground = Aimed { unit: None, ..at };
                self.walk_order(facts, selection, ground, shift, out);
            }
            NextClick::Patrol => self.patrol(facts, selection, at, out),
            NextClick::AttackMove => self.ground_order(facts, selection, at, true, shift, out),
            NextClick::Drop(slot) => out.push(Intent::Rule(drop_or_give(facts, slot, at))),
            NextClick::None => {
                let Some(hit) = hit else { return };
                if double && !shift {
                    selection.0 = facts.seen.iter().filter(|u| u.owner == facts.seat && u.kind == hit.kind && u.mobile == hit.mobile && on_screen(u)).map(|u| u.id).collect();
                } else if shift {
                    if !selection.0.remove(&hit.id) {
                        selection.0.insert(hit.id);
                    }
                } else {
                    selection.0 = BTreeSet::from([hit.id]);
                }
            }
        }
    }

    fn walk_order(&mut self, facts: &Facts, selection: &Selection, at: Aimed, queued: bool, out: &mut Vec<Intent>) {
        self.pending = None;
        out.push(Intent::Mark { x: at.x, y: at.y, attack: false });
        for (i, unit) in Self::mine(facts, selection).into_iter().enumerate() {
            let (x, y) = formation(at.x, at.y, i);
            if queued {
                out.push(Intent::Rule(RuleAction::QueueOrder { unit: unit as usize, kind: ORDER_MOVE, x: i64::from(fixed(x)), y: i64::from(fixed(y)), target: None }));
            } else {
                out.push(Intent::Walk { unit, x, y });
            }
        }
    }

    fn patrol(&mut self, facts: &Facts, selection: &Selection, at: Aimed, out: &mut Vec<Intent>) {
        self.pending = None;
        out.push(Intent::Mark { x: at.x, y: at.y, attack: true });
        for unit in Self::mine(facts, selection) {
            out.push(Intent::Rule(RuleAction::Patrol { unit: unit as usize, x: i64::from(fixed(at.x)), y: i64::from(fixed(at.y)) }));
        }
    }

    fn is_double_click(&mut self, facts: &Facts, hit: Option<&Seen>) -> bool {
        let Some(hit) = hit else {
            self.last_click = None;
            return false;
        };
        let last = self.last_click.replace((hit.id, facts.tick));
        hit.owner == facts.seat && last.is_some_and(|(id, tick)| id == hit.id && facts.tick.saturating_sub(tick) <= DOUBLE_TAP_TICKS)
    }

    pub fn box_select(facts: &Facts, selection: &mut Selection, from: (f32, f32), to: (f32, f32), additive: bool) {
        let (x0, x1) = (from.0.min(to.0), from.0.max(to.0));
        let (y0, y1) = (from.1.min(to.1), from.1.max(to.1));
        let inside: Vec<u32> = facts.seen.iter().filter(|u| u.owner == facts.seat && u.x >= x0 && u.x <= x1 && u.y >= y0 && u.y <= y1).map(|u| u.id).collect();
        let hero = facts.hero().map(|h| h.unit).filter(|id| inside.contains(id));
        let picked: BTreeSet<u32> = hero.map_or_else(|| inside.iter().copied().collect(), |hero| BTreeSet::from([hero]));
        if picked.is_empty() {
            return;
        }
        if additive {
            selection.0.extend(picked);
        } else {
            selection.0 = picked;
        }
    }

    pub fn press(&mut self, action: KeyAction, key: KeyCode, facts: &Facts, selection: &mut Selection, cursor: Option<Aimed>, out: &mut Vec<Intent>) {
        if let Some(armed) = self.armed {
            let same = match action {
                KeyAction::Cast(slot) => !armed.item && armed.slot == slot,
                KeyAction::Item(slot) => armed.item && armed.slot == slot,
                _ => false,
            };
            if same {
                self.armed = None;
                return;
            }
        }
        match action {
            KeyAction::AttackMove => self.next = NextClick::AttackMove,
            KeyAction::Move => self.next = NextClick::Move,
            KeyAction::Patrol => self.next = NextClick::Patrol,
            KeyAction::Stop => self.stop(facts, selection, out),
            KeyAction::Hold => self.hold(facts, selection, out),
            KeyAction::Centre => {
                let id = Self::selected_hero(facts, selection).map(|h| h.unit).or_else(|| Self::mine(facts, selection).first().copied()).or_else(|| facts.hero().map(|h| h.unit));
                centre_on(facts, id, out);
            }
            KeyAction::FocusHero => self.focus_hero(facts, selection, out),
            KeyAction::SelectHero => {
                let Some(hero) = facts.living_hero().map(|h| h.id) else {
                    out.push(Intent::Refuse("noHero"));
                    return;
                };
                selection.0 = BTreeSet::from([hero]);
                if tapped_again(&mut self.hero_key, facts.tick) {
                    centre_on(facts, Some(hero), out);
                }
            }
            KeyAction::SelectCourier => {
                let Some(courier) = facts.courier() else {
                    out.push(Intent::Refuse("noCourier"));
                    return;
                };
                selection.0 = BTreeSet::from([courier]);
                if tapped_again(&mut self.courier_key, facts.tick) {
                    centre_on(facts, Some(courier), out);
                }
            }
            KeyAction::Glyph => out.push(Intent::Rule(RuleAction::Glyph)),
            KeyAction::Item(slot) => self.use_item(facts, selection, slot, cursor, out),
            KeyAction::SkillUp(slot) => skill_up(facts, selection, slot, out),
            KeyAction::Cast(slot) => self.cast(facts, selection, slot, cursor, Some(key), out),
            KeyAction::SetGroup(group) => self.groups[group] = Self::mine(facts, selection),
            KeyAction::RecallGroup(group) => {
                let alive: BTreeSet<u32> = self.groups[group].iter().copied().filter(|&id| facts.unit(id).is_some_and(|u| u.owner == facts.seat)).collect();
                let first = alive.first().copied();
                selection.0 = alive;
                if tapped_again(&mut self.recalled[group], facts.tick) {
                    centre_on(facts, first, out);
                }
            }
        }
    }

    pub fn release(&mut self, key: KeyCode, facts: &Facts, selection: &Selection, cursor: Option<Aimed>, out: &mut Vec<Intent>) {
        let Some(armed) = self.armed.filter(|a| a.quick == Some(key)) else { return };
        let Some(at) = cursor else {
            self.armed = None;
            out.push(Intent::Refuse("noTarget"));
            return;
        };
        if armed.aim == Aim::Unit && facts.picked(at).is_none() {
            self.armed = None;
            out.push(Intent::Refuse("noTarget"));
            return;
        }
        self.resolve_armed(facts, selection, at, out);
    }

    pub fn courier_press(&mut self, key: KeyCode, facts: &Facts, selection: &Selection, out: &mut Vec<Intent>) -> bool {
        if !Self::courier_selected(facts, selection) {
            return false;
        }
        let Some(action) = courier_key(key) else { return false };
        out.push(Intent::Rule(action));
        true
    }

    pub fn focus_hero(&mut self, facts: &Facts, selection: &mut Selection, out: &mut Vec<Intent>) {
        let Some(hero) = facts.living_hero().map(|h| h.id) else {
            out.push(Intent::Refuse("noHero"));
            return;
        };
        selection.0 = BTreeSet::from([hero]);
        centre_on(facts, Some(hero), out);
    }

    fn stop(&mut self, facts: &Facts, selection: &Selection, out: &mut Vec<Intent>) {
        self.pending = None;
        for unit in Self::mine(facts, selection) {
            if let Some(at) = facts.unit(unit).filter(|u| u.owner == facts.seat) {
                out.push(Intent::Give(Order::new(facts.seat, unit, ORDER_MOVE, fixed(at.x), fixed(at.y))));
            }
        }
    }

    fn hold(&mut self, facts: &Facts, selection: &Selection, out: &mut Vec<Intent>) {
        self.pending = None;
        for unit in Self::mine(facts, selection) {
            if let Some(at) = facts.unit(unit).filter(|u| u.owner == facts.seat) {
                out.push(Intent::Give(Order::new(facts.seat, unit, ORDER_HOLD, fixed(at.x), fixed(at.y))));
            }
        }
    }

    pub fn cast(&mut self, facts: &Facts, selection: &Selection, slot: u8, cursor: Option<Aimed>, key: Option<KeyCode>, out: &mut Vec<Intent>) {
        let Some(hero) = Self::selected_hero(facts, selection) else {
            out.push(Intent::Refuse("noHero"));
            return;
        };
        let Some(ability) = hero.abilities.iter().find(|a| a.slot == slot && a.rank > 0) else {
            out.push(Intent::Refuse("noAbility"));
            return;
        };
        if ability.passive {
            out.push(Intent::Refuse("refused"));
            return;
        }
        if ability.cooldown_s > 0.0 {
            out.push(Intent::Refuse("cooldown"));
            return;
        }
        if ability.mana > hero.mana {
            out.push(Intent::Refuse("mana"));
            return;
        }
        match Aim::of(ability.target) {
            None => {
                self.pending = None;
                out.push(Intent::Give(Order { player: facts.seat, unit: hero.unit, kind: ACT_CAST, x: i32::from(slot), y: 0, aux: -1 }));
            }
            Some(aim) if self.one_hand && ability.one_hand.is_some() => {
                self.one_hand_fire(facts, hero, Armed { item: false, slot, aim, quick: None }, ability.one_hand.unwrap_or_default(), cursor, out);
            }
            Some(aim) => {
                let quick = key.filter(|_| self.quick.get(usize::from(slot)).copied().unwrap_or(false));
                self.armed = Some(Armed { item: false, slot, aim, quick });
            }
        }
    }

    pub fn use_item(&mut self, facts: &Facts, selection: &Selection, slot: u8, cursor: Option<Aimed>, out: &mut Vec<Intent>) {
        let Some(hero) = Self::selected_hero(facts, selection) else {
            out.push(Intent::Refuse("noHero"));
            return;
        };
        let Some(item) = hero.items.iter().find(|i| i.slot == slot) else {
            out.push(Intent::Refuse("noItem"));
            return;
        };
        if item.cooldown_s > 0.0 {
            out.push(Intent::Refuse("cooldown"));
            return;
        }
        match Aim::of(item.target) {
            None => out.push(Intent::Give(Order { player: facts.seat, unit: hero.unit, kind: ACT_ITEM, x: i32::from(slot), y: 0, aux: -1 })),
            Some(aim) if self.one_hand && item.one_hand.is_some() => {
                self.one_hand_fire(facts, hero, Armed { item: true, slot, aim, quick: None }, item.one_hand.unwrap_or_default(), None, out);
            }
            Some(aim) => self.armed = Some(Armed { item: true, slot, aim, quick: None }),
        }
    }

    fn one_hand_fire(&mut self, facts: &Facts, hero: &HeroHud, armed: Armed, best: OneHandAim, cursor: Option<Aimed>, out: &mut Vec<Intent>) {
        let target = best.target.and_then(|id| facts.unit(id));
        if armed.aim == Aim::Unit && target.is_none() {
            out.push(Intent::Refuse("noTarget"));
            return;
        }
        let ahead = Aimed { x: best.x, y: best.y, unit: None };
        let at = match target {
            Some(unit) => Aimed { x: unit.x, y: unit.y, unit: Some(unit.id) },
            None => cursor.filter(|_| best.cursor_first).unwrap_or(ahead),
        };
        self.walk_then_fire(facts, hero, armed, target.map(|unit| unit.id), at, out);
    }

    fn resolve_armed(&mut self, facts: &Facts, selection: &Selection, at: Aimed, out: &mut Vec<Intent>) {
        let Some(armed) = self.armed else { return };
        let Some(hero) = Self::selected_hero(facts, selection) else {
            self.armed = None;
            out.push(Intent::Refuse("noHero"));
            return;
        };
        let hit = facts.picked(at).map(|u| u.id);
        if armed.aim == Aim::Unit && hit.is_none() {
            out.push(Intent::Refuse("noTarget"));
            return;
        }
        self.armed = None;
        self.walk_then_fire(facts, hero, armed, hit, at, out);
    }

    fn walk_then_fire(&mut self, facts: &Facts, hero: &HeroHud, armed: Armed, hit: Option<u32>, at: Aimed, out: &mut Vec<Intent>) {
        let order = fire_order(facts.seat, hero.unit, armed, hit, at);
        let target = hit.filter(|_| armed.aim != Aim::Point);
        let goal = target.and_then(|id| facts.unit(id)).map_or((at.x, at.y), |u| (u.x, u.y));
        let mut pending = Pending { order, target, goal, reach: reach_of(hero, armed), walked_to: goal, walked_at: facts.tick, expires: facts.tick + WALK_TICKS };
        self.pending = None;
        match facts.unit(hero.unit).map(|u| (u.x, u.y)).filter(|&here| pending.is_beyond(here)) {
            Some(here) => {
                pending.walk_closer(here, facts.tick, out);
                self.pending = Some(pending);
            }
            None => out.push(Intent::Give(order)),
        }
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn forget_pending(&mut self) {
        self.pending = None;
    }

    fn drop_dead_from_groups(&mut self, facts: &Facts) {
        let hero = facts.hero().map(|hero| hero.unit);
        for group in &mut self.groups {
            group.retain(|&id| hero == Some(id) || facts.unit(id).is_some());
        }
    }

    pub fn step(&mut self, facts: &Facts, selection: &mut Selection, out: &mut Vec<Intent>) {
        self.drop_dead_from_groups(facts);
        self.follow_respawn(facts, selection, out);
        let Some(mut pending) = self.pending.take() else { return };
        let Some(here) = facts.living_hero().filter(|u| u.id == pending.order.unit).map(|u| (u.x, u.y)) else { return };
        if let Some(target) = pending.target {
            let Some(at) = facts.unit(target) else { return };
            pending.goal = (at.x, at.y);
        }
        if facts.tick > pending.expires {
            out.push(Intent::Refuse("range"));
            return;
        }
        if !pending.is_beyond(here) {
            out.push(Intent::EndWalk { unit: pending.order.unit });
            out.push(Intent::Give(pending.order));
            return;
        }
        if pending.has_lost_its_goal(facts.tick) {
            pending.walk_closer(here, facts.tick, out);
        }
        self.pending = Some(pending);
    }

    fn follow_respawn(&mut self, facts: &Facts, selection: &mut Selection, out: &mut Vec<Intent>) {
        let Some(hero) = facts.hero() else { return };
        if !hero.alive {
            self.fallen = true;
        } else if self.fallen && facts.unit(hero.unit).is_some() {
            self.fallen = false;
            self.focus_hero(facts, selection, out);
        }
    }
}

fn formation(x: f32, y: f32, index: usize) -> (f32, f32) {
    let across = (index % 3) as f32 - 1.0;
    let down = (index / 3) as f32;
    (x + across * FORMATION_SPACING, y + down * FORMATION_SPACING)
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn tapped_again(last: &mut Option<u32>, tick: u32) -> bool {
    last.replace(tick).is_some_and(|then| tick.saturating_sub(then) <= DOUBLE_TAP_TICKS)
}

fn centre_on(facts: &Facts, unit: Option<u32>, out: &mut Vec<Intent>) {
    if let Some(at) = unit.and_then(|id| facts.unit(id)) {
        out.push(Intent::Centre { x: at.x, y: at.y });
    }
}

pub fn skill_up(facts: &Facts, selection: &Selection, slot: u8, out: &mut Vec<Intent>) {
    match Controls::selected_hero(facts, selection) {
        Some(hero) => out.push(Intent::Give(Order { player: facts.seat, unit: hero.unit, kind: ACT_SKILL, x: i32::from(slot), y: 0, aux: 0 })),
        None => out.push(Intent::Refuse("noHero")),
    }
}

pub fn drop_or_give(facts: &Facts, slot: u8, at: Aimed) -> RuleAction {
    let hero = facts.hero().map(|h| h.unit);
    match facts.picked(at).filter(|u| !u.hostile && u.mobile && Some(u.id) != hero) {
        Some(ally) => RuleAction::GiveItem { slot, target: ally.id as usize },
        None => RuleAction::DropItem { slot, x: i64::from(fixed(at.x)), y: i64::from(fixed(at.y)) },
    }
}

fn fire_order(player: PlayerId, unit: u32, armed: Armed, hit: Option<u32>, at: Aimed) -> Order {
    let slot = i32::from(armed.slot);
    match hit.filter(|_| armed.aim != Aim::Point) {
        Some(target) => Order { player, unit, kind: if armed.item { ACT_ITEM } else { ACT_CAST }, x: slot, y: 0, aux: target as i32 },
        None => Order { player, unit, kind: if armed.item { ACT_ITEM_POINT } else { ACT_CAST_POINT }, x: fixed(at.x), y: fixed(at.y), aux: slot },
    }
}

fn reach_of(hero: &HeroHud, armed: Armed) -> f32 {
    if armed.item {
        hero.items.iter().find(|i| i.slot == armed.slot).map_or(0.0, |i| i.range)
    } else {
        hero.abilities.iter().find(|a| a.slot == armed.slot).map_or(0.0, |a| a.range)
    }
}

#[derive(Debug, Default)]
pub struct Route {
    pub points: Vec<(i32, i32)>,
    pub sent: Option<(i32, i32)>,
    pub at: (i32, i32),
    pub still: u32,
    pub then: Vec<Order>,
}

#[derive(Resource, Default)]
pub struct Routes(pub BTreeMap<u32, Route>);

const STILL_TICKS: u32 = 16;
const JUMP_CELLS: i32 = 4;

impl Route {
    pub fn next_step(&mut self, at: (i32, i32)) -> Option<(i32, i32)> {
        let jumped = self.sent.is_some() && (at.0 - self.at.0).abs().max((at.1 - self.at.1).abs()) > JUMP_CELLS;
        if jumped {
            self.points.clear();
            return None;
        }
        self.still = if at == self.at { self.still + 1 } else { 0 };
        self.at = at;
        let reached = |p: (i32, i32)| (p.0 >> 16, p.1 >> 16) == at;
        while self.points.len() > 1 && reached(self.points[0]) {
            self.points.remove(0);
        }
        let next = *self.points.first()?;
        let arrived = self.points.len() == 1 && reached(next);
        if arrived {
            self.points.clear();
        }
        if self.sent == Some(next) && (arrived || self.still < STILL_TICKS) {
            return None;
        }
        self.still = 0;
        self.sent = Some(next);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::{AbilityHud, CourierHud, ItemHud};

    fn unit(id: u32, x: f32, y: f32, owner: u8) -> Seen {
        Seen { id, x, y, owner, hostile: owner >= 5, deniable: false, mobile: true, kind: 1, hp: 100, hp_max: 100 }
    }

    fn view() -> HudView {
        let ability = |slot: u8, key: char, target: u8| AbilityHud { slot, key, target, rank: 1, max: 4, mana: 50, ready: true, ..Default::default() };
        HudView {
            hero: Some(HeroHud {
                unit: 1,
                alive: true,
                mana: 200,
                mana_max: 200,
                abilities: vec![ability(0, 'q', 1), ability(1, 't', 2), ability(2, 'e', 0)],
                items: vec![ItemHud { slot: 0, name: "tango".to_owned(), count: 3, target: 2, ..Default::default() }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn orders(intents: &[Intent]) -> Vec<Order> {
        intents.iter().filter_map(|i| if let Intent::Give(o) = i { Some(*o) } else { None }).collect()
    }

    fn refusals(intents: &[Intent]) -> Vec<&'static str> {
        intents.iter().filter_map(|i| if let Intent::Refuse(r) = i { Some(*r) } else { None }).collect()
    }

    #[test]
    fn a_move_only_orders_the_players_own_selected_units() {
        let sel = Selection([1, 2, 3].into_iter().collect());
        let owner = |u: u32| Some(if u == 2 { 1 } else { 0 });
        let orders = move_orders(&sel, owner, 0, 10, 20);
        assert_eq!(orders.iter().map(|o| o.unit).collect::<Vec<_>>(), vec![1, 3]);
        assert!(orders.iter().all(|o| o.x == 10 && o.y == 20));
    }

    #[test]
    fn selecting_keeps_only_owned_units() {
        let sel = select_owned(&[4, 5], |u| Some(if u == 4 { 0 } else { 1 }), 0);
        assert_eq!(sel.0.into_iter().collect::<Vec<_>>(), vec![4]);
    }

    #[test]
    fn a_right_click_attacks_the_enemy_under_the_cursor_and_walks_to_open_ground() {
        let hud = view();
        let seen = [unit(1, 10.0, 10.0, 0), unit(9, 20.0, 10.0, 5)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        controls.right_click(&facts, &selection, Aimed { x: 20.4, y: 10.0, unit: None }, false, &mut out);
        assert_eq!(orders(&out), vec![Order { player: 0, unit: 1, kind: ACT_ATTACK, x: 0, y: 0, aux: 9 }]);
        out.clear();
        controls.right_click(&facts, &selection, Aimed { x: 40.0, y: 10.0, unit: None }, false, &mut out);
        assert!(out.iter().any(|i| matches!(i, Intent::Walk { unit: 1, .. })));
        out.clear();
        controls.right_click(&facts, &selection, Aimed { x: 40.0, y: 10.0, unit: None }, true, &mut out);
        assert!(out.iter().any(|i| matches!(i, Intent::Rule(RuleAction::QueueOrder { unit: 1, kind: 0, target: None, .. }))));
    }

    #[test]
    fn a_right_click_denies_a_worn_down_ally_and_walks_past_a_healthy_one() {
        let hud = HudView { courier: Some(CourierHud { unit: 4, alive: true, ..Default::default() }), ..view() };
        let worn = |id: u32, x: f32, owner: u8| Seen { deniable: true, ..unit(id, x, 10.0, owner) };
        let seen = [unit(1, 10.0, 10.0, 0), worn(2, 20.0, 0), unit(3, 30.0, 10.0, 0), worn(4, 40.0, 0), worn(5, 50.0, 2)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let clicked = |selected: u32, x: f32, queued: bool| {
            let mut out = Vec::new();
            Controls::default().right_click(&facts, &Selection(BTreeSet::from([selected])), Aimed { x, y: 10.0, unit: None }, queued, &mut out);
            out
        };
        for (x, victim) in [(20.0, 2), (50.0, 5)] {
            assert_eq!(orders(&clicked(1, x, false)), vec![Order { player: 0, unit: 1, kind: ACT_ATTACK, x: 0, y: 0, aux: victim }]);
            let queued = clicked(1, x, true);
            assert!(queued.iter().any(|i| matches!(i, Intent::Rule(RuleAction::QueueOrder { kind: QUEUE_ATTACK, target: Some(target), .. }) if *target == victim as usize)));
        }
        for (selected, x) in [(1, 30.0), (1, 40.0), (2, 20.0)] {
            let out = clicked(selected, x, false);
            assert!(orders(&out).is_empty() && out.iter().any(|i| matches!(i, Intent::Walk { .. })), "unit {selected} walks to {x}");
        }
    }

    #[test]
    fn m_walks_past_the_enemy_under_the_next_click() {
        let hud = view();
        let seen = [unit(1, 10.0, 10.0, 0), unit(9, 20.0, 10.0, 5)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        let action = resolve_key(KeyCode::KeyM, Mods::default(), hud.hero.as_ref()).expect("m is bound");
        assert_eq!(resolve_key(KeyCode::KeyM, Mods { shift: true, ..Mods::default() }, hud.hero.as_ref()), None);
        controls.press(action, KeyCode::KeyM, &facts, &mut selection, None, &mut out);
        assert_eq!(controls.next, NextClick::Move);
        controls.left_click(&facts, &mut selection, Aimed { x: 20.0, y: 10.0, unit: Some(9) }, false, |_| true, &mut out);
        assert!(orders(&out).is_empty() && out.iter().any(|i| matches!(i, Intent::Walk { unit: 1, .. })));
        assert_eq!(controls.next, NextClick::None);
    }

    #[test]
    fn the_courier_keys_drop_ping_and_change_the_skin_only_while_it_is_selected() {
        let hud = HudView { courier: Some(CourierHud { unit: 4, alive: true, ..Default::default() }), ..view() };
        let seen = [unit(1, 10.0, 10.0, 0), unit(4, 12.0, 10.0, 0)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let pressed = |key: KeyCode, selected: u32| {
            let mut out = Vec::new();
            let taken = Controls::default().courier_press(key, &facts, &Selection(BTreeSet::from([selected])), &mut out);
            (taken, out.pop())
        };
        assert!(matches!(pressed(KeyCode::KeyD, 4), (true, Some(Intent::Rule(RuleAction::Courier(CourierOrder::Drop))))));
        assert!(matches!(pressed(KeyCode::KeyW, 4), (true, Some(Intent::Rule(RuleAction::CourierPing)))));
        assert!(matches!(pressed(KeyCode::KeyG, 4), (true, Some(Intent::Rule(RuleAction::CourierSkin)))));
        assert!(matches!(pressed(KeyCode::KeyD, 1), (false, None)));
    }

    #[test]
    fn a_unit_spell_arms_refuses_empty_ground_and_fires_on_a_unit() {
        let hud = view();
        let seen = [unit(1, 10.0, 10.0, 0), unit(9, 20.0, 10.0, 5)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        controls.press(KeyAction::Cast(0), KeyCode::KeyQ, &facts, &mut selection, None, &mut out);
        assert_eq!(controls.armed.map(|a| a.aim), Some(Aim::Unit));
        controls.left_click(&facts, &mut selection, Aimed { x: 40.0, y: 40.0, unit: None }, false, |_| true, &mut out);
        assert_eq!(refusals(&out), vec!["noTarget"]);
        assert!(controls.armed.is_some());
        controls.left_click(&facts, &mut selection, Aimed { x: 20.0, y: 10.0, unit: Some(9) }, false, |_| true, &mut out);
        assert_eq!(orders(&out), vec![Order { player: 0, unit: 1, kind: ACT_CAST, x: 0, y: 0, aux: 9 }]);
        assert!(controls.armed.is_none());
    }

    #[test]
    fn a_quick_cast_point_spell_fires_at_the_cursor_when_its_key_is_released() {
        let hud = view();
        let seen = [unit(1, 10.0, 10.0, 0)];
        let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        controls.remember(&RuleAction::Setting { key: SettingKey::QuickCast(1), value: 1 });
        let mut out = Vec::new();
        let cursor = Some(Aimed { x: 30.0, y: 12.0, unit: None });
        controls.press(KeyAction::Cast(1), KeyCode::KeyT, &facts, &mut selection, cursor, &mut out);
        assert!(orders(&out).is_empty());
        controls.release(KeyCode::KeyT, &facts, &selection, cursor, &mut out);
        assert_eq!(orders(&out), vec![Order { player: 0, unit: 1, kind: ACT_CAST_POINT, x: 30 << 16, y: 12 << 16, aux: 1 }]);
    }

    #[test]
    fn a_one_hand_cast_takes_the_engines_target_or_the_ground_the_pack_allows() {
        let mut hud = view();
        let seen = [unit(1, 10.0, 10.0, 0), unit(8, 11.0, 10.0, 5), unit(9, 14.0, 10.0, 5)];
        let aim = |target: Option<u32>, cursor_first: bool| Some(OneHandAim { target, x: 18.0, y: 10.0, cursor_first });
        let cursor = Some(Aimed { x: 30.0, y: 12.0, unit: None });
        let mut fire = |slot: u8, given: Option<OneHandAim>| {
            hud.hero.as_mut().unwrap().abilities[usize::from(slot)].one_hand = given;
            let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
            let mut controls = Controls::default();
            controls.remember(&RuleAction::Setting { key: SettingKey::OneHand, value: 1 });
            let mut out = Vec::new();
            controls.cast(&facts, &Selection(BTreeSet::from([1])), slot, cursor, None, &mut out);
            (orders(&out), refusals(&out), controls.armed.is_some(), controls.has_pending())
        };
        let point = |x: i32, y: i32| vec![Order { player: 0, unit: 1, kind: ACT_CAST_POINT, x: x << 16, y: y << 16, aux: 1 }];
        assert_eq!(fire(0, aim(Some(9), true)).0, vec![Order { player: 0, unit: 1, kind: ACT_CAST, x: 0, y: 0, aux: 9 }], "not the nearer unit 8");
        assert_eq!(fire(0, aim(None, false)).1, vec!["noTarget"]);
        assert_eq!(fire(1, aim(Some(9), true)).0, point(14, 10));
        assert_eq!(fire(1, aim(None, true)).0, point(30, 12));
        assert_eq!(fire(1, aim(None, false)), (point(18, 10), Vec::new(), false, false));
        assert!(fire(1, None).2, "before the engine knows the setting the spell is aimed by hand");
    }

    #[test]
    fn a_control_group_forgets_the_dead_but_keeps_the_own_hero() {
        let hud = view();
        let mut selection = Selection(BTreeSet::from([1, 7]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        let both = [unit(1, 10.0, 10.0, 0), unit(7, 12.0, 10.0, 0)];
        controls.press(KeyAction::SetGroup(1), KeyCode::Digit2, &Facts { seat: 0, tick: 100, hud: &hud, seen: &both }, &mut selection, None, &mut out);
        controls.step(&Facts { seat: 0, tick: 101, hud: &hud, seen: &[] }, &mut selection, &mut out);
        controls.press(KeyAction::RecallGroup(1), KeyCode::Digit2, &Facts { seat: 0, tick: 200, hud: &hud, seen: &both }, &mut selection, None, &mut out);
        assert_eq!(selection.0, BTreeSet::from([1]), "a new unit with the id of a dead one is not in the group");
    }

    #[test]
    fn a_cast_out_of_reach_walks_until_it_is_in_reach_and_gives_up_after_ten_seconds() {
        let mut hud = view();
        hud.hero.as_mut().unwrap().abilities[1].range = 10.0;
        let seen = [unit(1, 10.0, 10.0, 0)];
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        {
            let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
            controls.press(KeyAction::Cast(1), KeyCode::KeyT, &facts, &mut selection, None, &mut out);
            controls.left_click(&facts, &mut selection, Aimed { x: 40.0, y: 10.0, unit: None }, false, |_| true, &mut out);
        }
        assert!(orders(&out).is_empty(), "nothing is cast from too far away");
        assert!(out.iter().any(|i| matches!(i, Intent::Walk { unit: 1, x, .. } if (*x - 31.0).abs() < 0.01)), "it walks to nine tenths of the reach");
        out.clear();
        controls.step(&Facts { seat: 0, tick: 111, hud: &hud, seen: &seen }, &mut selection, &mut out);
        assert!(out.is_empty() && controls.has_pending());
        let near = [unit(1, 30.5, 10.0, 0)];
        controls.step(&Facts { seat: 0, tick: 130, hud: &hud, seen: &near }, &mut selection, &mut out);
        assert_eq!(orders(&out), vec![Order { player: 0, unit: 1, kind: ACT_CAST_POINT, x: 40 << 16, y: 10 << 16, aux: 1 }]);
        assert!(!controls.has_pending());
        out.clear();
        {
            let facts = Facts { seat: 0, tick: 400, hud: &hud, seen: &seen };
            controls.press(KeyAction::Cast(1), KeyCode::KeyT, &facts, &mut selection, None, &mut out);
            controls.left_click(&facts, &mut selection, Aimed { x: 40.0, y: 10.0, unit: None }, false, |_| true, &mut out);
        }
        out.clear();
        controls.step(&Facts { seat: 0, tick: 561, hud: &hud, seen: &seen }, &mut selection, &mut out);
        assert_eq!(refusals(&out), vec!["range"]);
        assert!(!controls.has_pending());
    }

    #[test]
    fn a_cast_in_reach_is_ordered_once_even_when_the_match_refuses_it() {
        let mut hud = view();
        hud.hero.as_mut().unwrap().abilities[0].range = 12.0;
        let seen = [unit(1, 10.0, 10.0, 0), unit(9, 20.0, 10.0, 5)];
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        {
            let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &seen };
            controls.press(KeyAction::Cast(0), KeyCode::KeyQ, &facts, &mut selection, None, &mut out);
            controls.left_click(&facts, &mut selection, Aimed { x: 20.0, y: 10.0, unit: Some(9) }, false, |_| true, &mut out);
        }
        assert_eq!(orders(&out).len(), 1);
        out.clear();
        for tick in 101..300 {
            controls.step(&Facts { seat: 0, tick, hud: &hud, seen: &seen }, &mut selection, &mut out);
        }
        assert!(out.is_empty(), "the hero neither walks to the target nor casts again");
    }

    #[test]
    fn a_cast_follows_a_target_that_walks_away() {
        let mut hud = view();
        hud.hero.as_mut().unwrap().abilities[0].range = 5.0;
        let seen = |x: f32| [unit(1, 10.0, 10.0, 0), unit(9, x, 10.0, 5)];
        let mut selection = Selection(BTreeSet::from([1]));
        let mut controls = Controls::default();
        let mut out = Vec::new();
        {
            let units = seen(20.0);
            let facts = Facts { seat: 0, tick: 100, hud: &hud, seen: &units };
            controls.press(KeyAction::Cast(0), KeyCode::KeyQ, &facts, &mut selection, None, &mut out);
            controls.left_click(&facts, &mut selection, Aimed { x: 20.0, y: 10.0, unit: Some(9) }, false, |_| true, &mut out);
        }
        out.clear();
        controls.step(&Facts { seat: 0, tick: 101, hud: &hud, seen: &seen(20.5) }, &mut selection, &mut out);
        assert!(out.is_empty(), "a short step waits");
        controls.step(&Facts { seat: 0, tick: 104, hud: &hud, seen: &seen(20.5) }, &mut selection, &mut out);
        assert!(out.iter().any(|i| matches!(i, Intent::Walk { unit: 1, x, .. } if (*x - 16.0).abs() < 0.01)));
        assert!(orders(&out).is_empty());
    }

    #[test]
    fn a_heros_own_key_comes_before_the_common_keys() {
        let hud = view();
        let hero = hud.hero.as_ref();
        let mods = Mods::default();
        assert_eq!(resolve_key(KeyCode::KeyT, mods, hero), Some(KeyAction::Cast(1)));
        assert_eq!(resolve_key(KeyCode::KeyT, Mods { ctrl: true, ..mods }, hero), Some(KeyAction::SkillUp(1)));
        assert_eq!(resolve_key(KeyCode::KeyW, mods, hero), None, "a slot with its own key gives up the common one");
        assert_eq!(resolve_key(KeyCode::Digit1, mods, hero), Some(KeyAction::FocusHero));
        assert_eq!(resolve_key(KeyCode::Digit2, Mods { ctrl: true, ..mods }, hero), Some(KeyAction::SetGroup(1)));
        assert_eq!(resolve_key(KeyCode::Numpad4, mods, hero), Some(KeyAction::Item(2)));
    }

    #[test]
    fn a_box_prefers_the_hero_and_an_empty_box_keeps_the_selection() {
        let hud = view();
        let seen = [unit(1, 10.0, 10.0, 0), unit(2, 11.0, 10.0, 0), unit(3, 30.0, 10.0, 0)];
        let facts = Facts { seat: 0, tick: 1, hud: &hud, seen: &seen };
        let mut selection = Selection::default();
        Controls::box_select(&facts, &mut selection, (9.0, 9.0), (12.0, 12.0), false);
        assert_eq!(selection.0, BTreeSet::from([1]));
        Controls::box_select(&facts, &mut selection, (50.0, 50.0), (60.0, 60.0), false);
        assert_eq!(selection.0, BTreeSet::from([1]));
        Controls::box_select(&facts, &mut selection, (29.0, 9.0), (31.0, 12.0), true);
        assert_eq!(selection.0, BTreeSet::from([1, 3]));
    }

    #[test]
    fn a_route_sends_each_waypoint_once_and_again_only_when_the_unit_stands_still() {
        let mut route = Route { points: vec![(5 << 16, 1 << 16), (9 << 16, 1 << 16)], ..Default::default() };
        assert_eq!(route.next_step((1, 1)), Some((5 << 16, 1 << 16)));
        assert_eq!(route.next_step((2, 1)), None);
        assert_eq!(route.next_step((5, 1)), Some((9 << 16, 1 << 16)));
        let repeats = (0..STILL_TICKS + 1).filter(|_| route.next_step((5, 1)).is_some()).count();
        assert_eq!(repeats, 1);
        assert_eq!(route.next_step((40, 1)), None, "a teleport ends the walk");
        assert!(route.points.is_empty());
    }
}
