use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use jayzee_engine::bots::BotWorld;
use jayzee_engine::data::types::{Item, Skill};
use jayzee_engine::inventory::{ITEM_STATS, MAIN_SLOTS, NEUTRAL_SLOT};
use jayzee_engine::refusal::Refusal;
use jayzee_engine::spell::{FLAG_PASSIVE, S_ARMOR_X100, S_DAMAGE};
use jayzee_engine::status::{effective_speed, STATUS_NAMES};

use super::commend;
use super::courier;
use super::forms;
use super::game::{Game, ItemRow, NEUTRAL, PLAYERS, TICKS, WHOLE};
use super::glyph;
use super::heroes;
use super::item_words;
use super::modes;
use super::one_hand;
use super::post_view::{self, team_name, Report};
use super::protection;
use super::recap::{self, Fall, Fight, Who};
use super::rules::MobaRules;
use super::scoreboard::Panel;
use super::seat_colours;
use super::shops;
use super::spell_lib;
use super::stats;
use super::store;
use super::talents;
use super::units;
use super::{ability_keys, ability_text, ui_fill};
use crate::shell::seam::{AbilityHud, CourierHud, FightHud, HeroHud, HudView, ItemHud, ScoreRow, ShopRow};

const REFRESH_TICKS: i64 = 4;
const ASK_HOLD_TICKS: i64 = 2 * TICKS;
const ABILITY_SLOTS: usize = 8;
const CAST_KEYS: [char; 4] = ['q', 'w', 'e', 'r'];
const LEVEL_UP: &str = "ctrl";
const GOLD: &str = "g";
const SECOND: &str = "s";
const RECIPE_DEPTH: usize = 4;
const TIER_COSTS: [i64; 3] = [500, 1500, 3000];
const TIERS: [&str; 5] = ["Starting items", "Early", "Mid", "Late", "Not for sale"];
const UNPRICED_TIER: usize = 4;
const NOTHING: &str = "-";
const S_INTELLIGENCE: usize = 24;

pub const INFO_EVENT: &str = "info";
pub const ITEMS: &str = "items";
pub const SHOP: &str = "shop";
pub const INVENTORY: &str = "inventory";
pub const SCORES: &str = "scores";
pub const NET_WORTH: &str = "networth";
pub const MODES: &str = "modes";

pub const OFF_HAND: &str = "Off-hand: no shop is in reach of your hero or courier. Buy sends your courier to the nearest shop that sells the item.";
pub const OFF_HAND_BUY: &str = "Buy through your courier: it fetches the item from the nearest shop and brings it to your hero.";
pub const CATEGORIES: [(&str, &str); 6] = [
    ("all", "All"),
    ("consumables", "Consumables"),
    ("attributes", "Attributes"),
    ("offence", "Offence"),
    ("defence", "Defence"),
    ("utility", "Utility"),
];

const CATEGORY_STATS: [(&str, &[&str]); 3] = [
    ("attributes", &["strength", "agility", "intelligence"]),
    ("offence", &["damage", "attack_speed", "lifesteal"]),
    ("defence", &["armor", "health", "health_regen", "magic_resist", "evasion", "block_chance", "block_chance_nonhero", "block_amount"]),
];

const SHOP_KINDS: [(&str, &str); 3] = [("home", "Home Base"), ("side", "Side Shop"), ("secret", "Secret Shop")];

const SHOP_DENIED: [(&str, &str); 6] = [
    ("no-item", "No shop sells this item."),
    ("noCourier", "You have no courier to send."),
    ("busy", "Your courier is already on an errand."),
    ("dead", "Your hero is dead."),
    ("shopRefused", "Your courier came back empty: the shop refused the purchase."),
    ("noHero", "Select a hero first."),
];

const SALE_DENIED: [(&str, &str); 5] = [
    ("unpawnable", "This item cannot be pawned."),
    ("dead", "You cannot sell items while your hero is dead."),
    ("consumable", "Can't sell consumables"),
    ("locked", "This item cannot be sold yet."),
    ("outofreach", "You are not near a shop."),
];

const MODE_RULES: [(&str, &str, &str, &str); 23] = [
    ("ap", "All Pick", "hero", "Pick a hero from any tavern."),
    ("ar", "All Random", "hero", "Every seat gets a random hero from any tavern."),
    ("aa", "All Agility", "hero", "Only Agility heroes are allowed."),
    ("ai", "All Intelligence", "hero", "Only Intelligence heroes are allowed."),
    ("as", "All Strength", "hero", "Only Strength heroes are allowed."),
    ("ro", "Range Only", "hero", "Only range heroes are allowed."),
    ("mo", "Melee Only", "hero", "Only melee heroes are allowed."),
    ("du", "Duplicate Mode", "hero", "The same hero may be picked more than once."),
    ("sh", "Same Hero", "hero", "Every seat plays the same hero as the host."),
    ("sc", "Super Creeps", "rules", "Siege Golems, Scary Fish and Ancient Hydras join the creep waves."),
    ("fr", "Fast Respawn", "rules", "Respawn times are halved."),
    ("np", "No Powerups", "rules", "Powerups are disabled."),
    ("so", "Switch On", "rules", "Players may swap heroes by chat request."),
    ("em", "Easy Mode", "rules", "Passive gold is doubled, XP is 150%, and towers take 50% more damage."),
    ("mi", "Mini Heroes", "rules", "Heroes are drawn at half size."),
    ("id", "Item Drop", "rules", "A random inventory slot drops its item on death."),
    ("cm", "Captains Mode", "draft", "A captain from each side bans and picks heroes."),
    ("cd", "Captains Draft", "draft", "Captains draft heroes from a limited pool."),
    ("rd", "Random Draft", "draft", "Heroes come from a random draft pool."),
    ("sd", "Single Draft", "draft", "Each pick chooses one hero from three options."),
    ("rv", "Reverse", "draft", "Each player picks a hero for the opponent."),
    ("oi", "Observer Info", "rules", "Observers get no extra information."),
    ("x", "Extended", "draft", "Captains Draft uses a 42 hero pool and 6 bans."),
];

const SCORE_COLUMNS: [&str; 8] = ["player", "hero", "level", "K", "D", "A", "gold", "net worth"];

#[derive(Default)]
pub struct State {
    asked: AtomicU32,
    until: BTreeMap<u8, i64>,
    views: BTreeMap<u8, HudView>,
    sent: BTreeMap<(u8, &'static str), String>,
    listed: Option<Vec<usize>>,
}

pub fn view(r: &MobaRules, seat: u8) -> HudView {
    if seat >= PLAYERS {
        return HudView::default();
    }
    r.m.hud.asked.fetch_or(1 << seat, Ordering::Relaxed);
    r.m.hud.views.get(&seat).cloned().unwrap_or_default()
}

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|row| row.0 == key).map(|row| row.1)
}

pub fn shop_denied(reason: &str) -> &str {
    lookup(&SHOP_DENIED, reason).unwrap_or(reason)
}

pub fn sale_denied(reason: &str) -> &str {
    lookup(&SALE_DENIED, reason).unwrap_or(reason)
}

fn seconds_up(ticks: i64) -> i64 {
    (ticks.max(0) + TICKS - 1) / TICKS
}

fn seconds_f(ticks: i64) -> f32 {
    ticks.max(0) as f32 / TICKS as f32
}

fn seconds_text(ticks: i64) -> String {
    let tenths = (ticks * 20 + TICKS).div_euclid(2 * TICKS);
    if tenths % 10 == 0 {
        return (tenths / 10).to_string();
    }
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn clock_text(tick: i64) -> String {
    let seconds = tick.max(0) / TICKS;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn heroes_by_player(g: &Game) -> BTreeMap<u8, usize> {
    let mut out = BTreeMap::new();
    for unit in (0..g.unit_count()).filter(|&u| g.is_attributed(u)) {
        let player = g.owner(unit);
        if player != NEUTRAL {
            out.entry(player).or_insert(unit);
        }
    }
    out
}

fn item_name(g: &Game, item: usize) -> String {
    g.w.cat.items.get(item).map_or_else(String::new, |def| g.w.cat.name(def.name).to_owned())
}

fn parts(g: &Game, def: &Item) -> Vec<usize> {
    def.components.iter().map(|&part| usize::from(part)).filter(|&part| part < g.w.cat.items.len()).collect()
}

fn claim(g: &Game, pool: &mut BTreeMap<usize, i64>, def: &Item) -> i64 {
    let mut saved = 0;
    for part in parts(g, def) {
        let own = g.w.cat.items[part];
        match pool.get_mut(&part).filter(|n| **n > 0) {
            Some(held) => {
                *held -= 1;
                saved += i64::from(own.cost);
            }
            None => saved += claim(g, pool, &own),
        }
    }
    saved
}

fn owned_parts(g: &Game, hero: usize) -> BTreeMap<usize, i64> {
    let mut pool = BTreeMap::new();
    let held = g.unit_items(hero).into_iter().filter(|row| row.slot != NEUTRAL_SLOT);
    for row in held.chain(g.unit_stash(hero)) {
        *pool.entry(row.index).or_insert(0) += row.count;
    }
    pool
}

fn net_price(g: &Game, owned: &BTreeMap<usize, i64>, def: &Item) -> i64 {
    i64::from(def.cost) - claim(g, &mut owned.clone(), def)
}

fn tier_of(cost: i64) -> usize {
    if cost <= 0 {
        return UNPRICED_TIER;
    }
    TIER_COSTS.iter().position(|&edge| cost <= edge).unwrap_or(TIER_COSTS.len())
}

fn stat_rows(def: &Item) -> impl Iterator<Item = (&'static str, i32)> + '_ {
    ITEM_STATS.iter().copied().zip(def.stats).filter(|row| row.1 != 0)
}

fn category_of(def: &Item) -> &'static str {
    if def.charges > 0 {
        return "consumables";
    }
    let holds = |wanted: &[&str]| stat_rows(def).any(|(name, _)| wanted.contains(&name));
    CATEGORY_STATS.iter().find(|row| holds(row.1)).map_or("utility", |row| row.0)
}

fn effect_sentence(def: &Item) -> String {
    let shown = item_words::stat_words(def);
    if !shown.is_empty() {
        return format!("{}.", shown.join(", "));
    }
    if def.charges > 0 {
        return format!("Consumable with {} charges.", def.charges);
    }
    "No passive stats; it works through its ability or as a recipe part.".to_owned()
}

fn priced(g: &Game, item: usize) -> String {
    let cost = g.w.cat.items.get(item).map_or(0, |def| def.cost);
    format!("{} {cost}{GOLD}", item_words::title(&item_name(g, item)))
}

fn component_text(g: &Game, item: usize) -> String {
    let inner: Vec<String> = parts(g, &g.w.cat.items[item]).into_iter().map(|part| priced(g, part)).collect();
    if inner.is_empty() {
        return priced(g, item);
    }
    format!("{} ({})", priced(g, item), inner.join(", "))
}

fn builds_sentence(g: &Game, def: &Item) -> String {
    let built: Vec<String> = parts(g, def).into_iter().map(|part| component_text(g, part)).collect();
    if built.is_empty() {
        return "No build tree.".to_owned();
    }
    format!("Builds from {}.", built.join(" + "))
}

fn recipe_lines(g: &Game, item: usize, depth: usize, out: &mut Vec<String>) {
    let Some(def) = g.w.cat.items.get(item).filter(|_| depth <= RECIPE_DEPTH) else { return };
    out.push(format!("{}{}", "  ".repeat(depth), priced(g, item)));
    for part in parts(g, def) {
        recipe_lines(g, part, depth + 1, out);
    }
}

fn sellers_text(name: &str) -> String {
    let label = |building: &'static str| match ui_fill::shop_kind(building).and_then(|kind| lookup(&SHOP_KINDS, kind)) {
        Some(kind) => format!("{building} ({kind})"),
        None => building.to_owned(),
    };
    shops::sellers(name).into_iter().map(label).collect::<Vec<_>>().join("/")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemInfo {
    pub index: i32,
    pub name: String,
    pub cost: i64,
    pub category: String,
    pub tier: String,
    pub effect: String,
    pub builds: String,
    pub part_of: Vec<String>,
    pub sellers: String,
    pub recipe: Vec<String>,
}

const LINE: &str = "\n";
const ITEM_FIELDS: usize = 10;

fn split_lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

impl ItemInfo {
    fn encode(&self) -> Vec<String> {
        vec![
            self.index.to_string(),
            self.name.clone(),
            self.cost.to_string(),
            self.category.clone(),
            self.tier.clone(),
            self.effect.clone(),
            self.builds.clone(),
            self.part_of.join(LINE),
            self.sellers.clone(),
            self.recipe.join(LINE),
        ]
    }

    fn decode(cells: &[String]) -> Option<ItemInfo> {
        let [index, name, cost, category, tier, effect, builds, part_of, sellers, recipe] = <&[String; ITEM_FIELDS]>::try_from(cells).ok()?;
        Some(ItemInfo {
            index: index.parse().ok()?,
            name: name.clone(),
            cost: cost.parse().ok()?,
            category: category.clone(),
            tier: tier.clone(),
            effect: effect.clone(),
            builds: builds.clone(),
            part_of: split_lines(part_of),
            sellers: sellers.clone(),
            recipe: split_lines(recipe),
        })
    }

    pub fn read(panel: &Panel) -> Vec<ItemInfo> {
        panel.rows.iter().filter_map(|cells| ItemInfo::decode(cells)).collect()
    }

    pub fn matches(&self, category: &str, search: &str) -> bool {
        (category == "all" || self.category == category) && self.name.to_lowercase().contains(&search.to_lowercase())
    }

    pub fn short_tip(&self) -> String {
        format!("{} {}{GOLD}. {}", item_words::title(&self.name), self.cost, self.effect)
    }

    pub fn tip(&self, offer: &Offer) -> String {
        let mut out = vec![self.effect.clone(), format!("Costs {}{GOLD}.", self.cost)];
        if let Some(stock) = offer.stock_sentence() {
            out.push(stock);
        }
        out.push(self.builds.clone());
        if !self.part_of.is_empty() {
            out.push(format!("Part of {}.", self.part_of.join(", ")));
        }
        out.push("Buying pays the cost less the value of owned parts, which are used up; the item goes to the first free inventory slot, else the stash.".to_owned());
        out.push(offer.reach_sentence());
        out.join(" ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub index: i32,
    pub price: i64,
    pub route: String,
    pub stock: i64,
    pub restock_s: i64,
}

const DIRECT: &str = "direct";
const BY_COURIER: &str = "courier";

impl Offer {
    fn encode(&self) -> Vec<String> {
        vec![self.index.to_string(), self.price.to_string(), self.route.clone(), self.stock.to_string(), self.restock_s.to_string()]
    }

    fn decode(cells: &[String]) -> Option<Offer> {
        let [index, price, route, stock, restock_s] = <&[String; 5]>::try_from(cells).ok()?;
        Some(Offer {
            index: index.parse().ok()?,
            price: price.parse().ok()?,
            route: route.clone(),
            stock: stock.parse().ok()?,
            restock_s: restock_s.parse().ok()?,
        })
    }

    pub fn read(panel: &Panel) -> Vec<Offer> {
        panel.rows.iter().filter_map(|cells| Offer::decode(cells)).collect()
    }

    pub fn open(&self) -> bool {
        self.route == DIRECT || self.route == BY_COURIER
    }

    pub fn buy_tip(&self) -> Option<&str> {
        match self.route.as_str() {
            DIRECT => None,
            BY_COURIER => Some(OFF_HAND_BUY),
            reason => Some(shop_denied(reason)),
        }
    }

    pub fn stock_sentence(&self) -> Option<String> {
        match self.stock {
            n if n < 0 => None,
            0 => Some(format!("Out of stock. Restocks in {}{SECOND}.", self.restock_s)),
            n => Some(format!("Stock left: {n}.")),
        }
    }

    pub fn reach_sentence(&self) -> String {
        match self.route.as_str() {
            DIRECT => "Buy from here: yes, your hero is in reach of a seller.".to_owned(),
            BY_COURIER => "Buy from here: yes, your courier fetches it from the nearest seller.".to_owned(),
            reason => format!("Buy from here: no. {}", shop_denied(reason)),
        }
    }

    pub fn shortfall(&self, gold: i64, buyback: Option<i64>) -> String {
        let short = (self.price - gold).max(0);
        match buyback {
            Some(cost) => format!("Needs {} gold more for this item, buyback ({cost} gold) included.", short + cost),
            None if short == 0 => "You can afford this item now.".to_owned(),
            None => format!("Needs {short} gold more for this item."),
        }
    }
}

fn restock_s(g: &Game, seat: u8, item: usize, def: &Item) -> i64 {
    let every = i64::from(def.stock_time_s.max(1)) * TICKS;
    let first = if def.stock_start_s > 0 { def.stock_start_s } else { def.stock_time_s };
    let held = g.r.stock.get(&(g.w.team(seat), item));
    let next = held.map_or_else(|| if def.stock_initial < def.stock_max { i64::from(first.max(1)) * TICKS } else { 0 }, |cell| cell.next_at);
    let late = g.ticks() - next;
    match next {
        0 => 0,
        _ if late < 0 => seconds_up(-late),
        _ => seconds_up(every - late % every),
    }
}

fn catalogue_panel(g: &Game, listed: &[usize]) -> Panel {
    let mut parents: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (owner, def) in g.w.cat.items.iter().enumerate() {
        for part in parts(g, def) {
            let owners = parents.entry(part).or_default();
            if owners.last() != Some(&owner) {
                owners.push(owner);
            }
        }
    }
    let row = |&item: &usize| {
        let def = g.w.cat.items[item];
        let name = item_name(g, item);
        let mut recipe = Vec::new();
        if !parts(g, &def).is_empty() {
            recipe_lines(g, item, 0, &mut recipe);
        }
        ItemInfo {
            index: item as i32,
            cost: i64::from(def.cost),
            category: category_of(&def).to_owned(),
            tier: TIERS[tier_of(i64::from(def.cost))].to_owned(),
            effect: effect_sentence(&def),
            builds: builds_sentence(g, &def),
            part_of: parents.get(&item).into_iter().flatten().map(|&owner| priced(g, owner)).collect(),
            sellers: sellers_text(&name),
            recipe,
            name,
        }
        .encode()
    };
    Panel { id: ITEMS.to_owned(), title: "Shop".to_owned(), rows: listed.iter().map(row).collect(), ..Panel::default() }
}

struct ShopView {
    rows: Vec<ShopRow>,
    offers: Panel,
}

fn shop_view(g: &Game, seat: u8, hero: Option<usize>, listed: &[usize]) -> ShopView {
    let gold = g.gold(seat);
    let owned = hero.map(|hero| owned_parts(g, hero)).unwrap_or_default();
    let ctx = hero.map(|hero| store::route_context(g, hero));
    let mut rows = Vec::with_capacity(listed.len());
    let mut offers = Vec::with_capacity(listed.len());
    for &item in listed {
        let def = g.w.cat.items[item];
        let price = net_price(g, &owned, &def);
        let route = ctx.as_ref().map_or(Err("noHero"), |ctx| store::route_in(g, ctx, item));
        let stock = store::stock_left(g, seat, item);
        let offer = Offer {
            index: item as i32,
            price,
            route: match route {
                Ok(store::Route::Direct) => DIRECT,
                Ok(store::Route::Courier(_)) => BY_COURIER,
                Err(reason) => reason,
            }
            .to_owned(),
            stock,
            restock_s: if stock == 0 { restock_s(g, seat, item, &def) } else { 0 },
        };
        rows.push(ShopRow {
            index: item as i32,
            name: item_name(g, item),
            cost: i64::from(def.cost),
            affordable: gold >= price,
            in_reach: offer.open(),
            stock,
            components: parts(g, &def).into_iter().map(|part| item_name(g, part)).collect(),
            group: TIERS[tier_of(i64::from(def.cost))].to_owned(),
        });
        offers.push(offer.encode());
    }
    let off_hand = hero.is_some_and(|hero| !shops::at_any(g, hero) && !store::courier_at_shop(g, hero));
    let mut notes: Vec<&str> = Vec::new();
    if off_hand {
        notes.push(OFF_HAND);
    }
    notes.extend(store::delivery_note(g, seat).map(shop_denied));
    ShopView { rows, offers: Panel { id: SHOP.to_owned(), title: "Shop".to_owned(), text: notes.join(LINE), rows: offers, ..Panel::default() } }
}

fn per_level<T: Copy>(values: &[T], shown: impl Fn(T) -> String) -> String {
    values.iter().map(|&v| shown(v)).collect::<Vec<_>>().join(" / ")
}

fn whole_text(n: i32) -> String {
    n.to_string()
}

fn ability_tip(g: &Game, name: &str, skill: Option<&Skill>, rank: i64, key: Option<char>) -> String {
    let entry = ability_text::of(g.r.pack, name);
    let mut lines = vec![entry.map_or_else(|| item_words::title(name), |e| e.name.to_owned())];
    if let Some(key) = key.map(|k| k.to_ascii_uppercase()) {
        lines.push(format!("Hotkey: {key}  level up: {LEVEL_UP}+{key}"));
    }
    match skill.filter(|s| s.max_rank > 0) {
        Some(skill) => {
            let ranks = usize::from(skill.max_rank).min(skill.gates.len());
            let unless_zero = |values: &[i32], text: String| if values.iter().all(|&v| v == 0) { "none".to_owned() } else { text };
            let (energy, cooldown, damage) = (&skill.energy[..ranks], &skill.cooldown[..ranks], &skill.damage[..ranks]);
            lines.push(format!("Mana: {}", unless_zero(energy, per_level(energy, whole_text))));
            let waits = format!("{} {SECOND}", per_level(cooldown, |ticks| seconds_text(i64::from(ticks))));
            lines.push(format!("Cooldown: {}", unless_zero(cooldown, waits)));
            lines.push(format!("Learn at level: {}", per_level(&skill.gates[..ranks], whole_text)));
            if damage.iter().any(|&v| v != 0) {
                lines.push(format!("Damage: {}", per_level(damage, whole_text)));
            }
            lines.push(format!("Rank {rank} of {}", skill.max_rank));
        }
        None => lines.push("no skill data".to_owned()),
    }
    let range = entry.map(|e| e.range).filter(|r| !r.is_empty());
    lines.push(format!("Range: {}", range.map_or_else(|| "no range in 6.88g data".to_owned(), |r| per_level(r, |n| n.to_string()))));
    let does = ability_text::description(g.r.pack, name, rank).unwrap_or_else(|| "no description in 6.88g data".to_owned());
    lines.push(format!("What it does: {does}"));
    lines.join(LINE)
}

fn abilities(g: &Game, hero: usize, points: i64, level: i64) -> Vec<AbilityHud> {
    let held = g.unit_abilities(hero);
    let explicit: Vec<Option<char>> = held.iter().map(|a| ability_keys::of(&a.name)).collect();
    let mana = g.mana(hero);
    let mut out = Vec::with_capacity(held.len());
    for (a, own) in held.iter().zip(&explicit).filter(|(a, _)| !talents::is_carrier(&a.name)) {
        let Some(def) = g.w.cat.abilities.get(a.index) else { continue };
        let common = CAST_KEYS.get(a.slot).copied().filter(|&key| !explicit.contains(&Some(key)));
        let key = own.or(common);
        let rank = g.skill_rank(hero, a.slot);
        let skill = def.skill.as_ref();
        let max = skill.map_or(0, |s| i64::from(s.max_rank));
        let row = usize::try_from(rank.max(1) - 1).unwrap_or(0);
        let cost = i64::from(skill.and_then(|s| s.energy.get(row).copied()).unwrap_or(def.energy));
        let gate = skill.filter(|_| rank < max).and_then(|s| s.gates.get(usize::try_from(rank).ok()?)).copied();
        let wait = i64::from(a.cooldown).max(i64::from(g.w.charge_wait(hero, a.slot)));
        let passive = g.w.ability_gate(a.index).is_some_and(|gate| gate.0 & FLAG_PASSIVE != 0);
        out.push(AbilityHud {
            slot: a.slot as u8,
            title: ability_text::of(g.r.pack, &a.name).map_or_else(|| item_words::title(&a.name), |e| e.name.to_owned()),
            text: ability_tip(g, &a.name, skill, rank, key),
            key: key.unwrap_or_default(),
            rank,
            max,
            cooldown_s: seconds_f(wait),
            mana: cost,
            target: def.target,
            passive,
            learnable: points > 0 && gate.is_some_and(|gate| level >= i64::from(gate)),
            ready: !passive && (rank > 0 || skill.is_none()) && wait <= 0 && cost <= mana,
            one_hand: one_hand::aim(g, hero, a.index, false),
            range: range_cells(g, hero, a.index),
            name: a.name.clone(),
        });
    }
    out
}

fn range_cells(g: &Game, unit: usize, ability: usize) -> f32 {
    if ability < g.w.cat.abilities.len() { g.w.cast_range_of(unit, ability) as f32 / 1000.0 } else { 0.0 }
}

fn item_hud(g: &Game, unit: usize, row: &ItemRow) -> ItemHud {
    let ability = g.w.cat.items.get(row.index).and_then(|def| g.w.cat.abilities.get(usize::from(def.ability)));
    ItemHud {
        slot: row.slot as u8,
        name: row.name.clone(),
        count: row.count,
        cooldown_s: seconds_f(row.cooldown),
        target: ability.map_or(0, |a| a.target),
        locked: g.item_lock_left(unit, row.slot) > 0,
        one_hand: g.w.cat.items.get(row.index).and_then(|def| one_hand::aim(g, unit, usize::from(def.ability), true)),
        range: g.w.cat.items.get(row.index).map_or(0.0, |def| range_cells(g, unit, usize::from(def.ability))),
    }
}

fn items(g: &Game, unit: usize) -> Vec<ItemHud> {
    g.unit_items(unit).iter().map(|row| item_hud(g, unit, row)).collect()
}

fn intelligence_of(g: &Game, unit: usize) -> i64 {
    let field = |name: &str| g.attr_field(unit, name).unwrap_or(0);
    let own = (field("int") + field("int_gain") * g.level_of(unit)).div_euclid(100);
    own + g.item_bonus(unit, "intelligence") + g.stat_value(unit, S_INTELLIGENCE)
}

fn experience_span(curve: &[i64], level: usize) -> (i64, i64) {
    let from = level.checked_sub(1).and_then(|at| curve.get(at)).copied().unwrap_or(0);
    (from, curve.get(level).copied().unwrap_or(from))
}

fn hero_hud(g: &Game, hero: usize) -> HeroHud {
    let level = g.character_level(hero);
    let spent: i64 = (0..ABILITY_SLOTS).map(|slot| g.skill_rank(hero, slot)).sum();
    let points = level - spent;
    let (xp_from, xp_to) = experience_span(&g.xp_curve(), usize::try_from(g.level_of(hero)).unwrap_or(0));
    let alive = g.alive(hero);
    let whole = |values: &[i32]| i64::from(values.get(hero).copied().unwrap_or(0));
    let armour_x100 = (whole(&g.w.armor) * 100).div_euclid(WHOLE) + g.stat_value(hero, S_ARMOR_X100);
    HeroHud {
        unit: hero as u32,
        name: ui_fill::hero_name(g.r.pack, &g.unit_kind(hero)),
        level,
        xp: g.xp(hero),
        xp_from,
        xp_to,
        hp: if alive { (g.hp(hero) + WHOLE - 1).div_euclid(WHOLE) } else { 0 },
        hp_max: g.max_hp(hero).div_euclid(WHOLE),
        mana: g.mana(hero),
        mana_max: g.max_mana(hero),
        damage: whole(&g.w.damage).div_euclid(WHOLE) + g.stat_value(hero, S_DAMAGE),
        armor: armour_x100.div_euclid(100),
        speed: i64::from(effective_speed(g.w, hero)).div_euclid(g.rule("speed_point_q16").max(1)),
        strength: spell_lib::strength_of(g, hero),
        agility: spell_lib::agility_of(g, hero),
        intelligence: intelligence_of(g, hero),
        alive,
        hidden: !alive && !g.is_fallen(hero),
        respawn_s: if alive { 0 } else { seconds_up(heroes::respawn_left(g, hero)) },
        skill_points: points,
        abilities: abilities(g, hero, points, level),
        items: items(g, hero),
        talents: Vec::new(),
        statuses: STATUS_NAMES.iter().map(|&name| (name, g.status_left(hero, name))).filter(|s| s.1 > 0).map(|(name, left)| (name.to_owned(), seconds_f(left))).collect(),
    }
}

fn courier_hud(g: &Game, seat: u8) -> Option<CourierHud> {
    let own = courier::first(g, &g.units(Some(seat)));
    let unit = own.or_else(|| courier::living(g).into_iter().find(|&unit| units::own(g, unit, seat)));
    let respawn_s = courier::revive_left_s(g, seat);
    match unit {
        Some(unit) => Some(CourierHud { unit: unit as u32, alive: true, respawn_s, items: items(g, unit) }),
        None if respawn_s > 0 => Some(CourierHud { unit: u32::MAX, alive: false, respawn_s, items: Vec::new() }),
        None => None,
    }
}

fn sale_refusal(g: &Game, hero: usize, item: usize) -> Option<&'static str> {
    if !g.alive(hero) {
        return Some("dead");
    }
    if !store::in_reach(g, hero) {
        return Some("outofreach");
    }
    g.w.cat.items.get(item).and_then(store::sale_refusal).map(|refusal| if refusal == Refusal::Consumable { "consumable" } else { "unpawnable" })
}

fn neutral_refusal(g: &Game, hero: usize) -> Option<&'static str> {
    if !g.alive(hero) {
        return Some("dead");
    }
    (!protection::in_fountain(g, hero)).then_some("outofreach")
}

fn inventory_panel(g: &Game, hero: usize) -> Panel {
    let mut rows = Vec::new();
    for row in g.unit_items(hero) {
        let title = item_words::title(&row.name);
        let place = match row.slot {
            NEUTRAL_SLOT => "neutral",
            slot if slot < MAIN_SLOTS => "main",
            _ => "backpack",
        };
        let refusal = if row.slot == NEUTRAL_SLOT { neutral_refusal(g, hero) } else { sale_refusal(g, hero, row.index) };
        let tip = match refusal {
            Some(reason) => sale_denied(reason).to_owned(),
            None if row.slot == NEUTRAL_SLOT => "Click or right-click to stash this neutral item (at your fountain)".to_owned(),
            None => {
                let gold = g.w.cat.items.get(row.index).map_or(0, store::sale_refund);
                format!("Sell {title} for {gold} gold")
            }
        };
        rows.push(vec![place.to_owned(), row.slot.to_string(), row.name, row.count.to_string(), refusal.unwrap_or("").to_owned(), tip]);
    }
    let near = store::in_reach(g, hero);
    for row in g.unit_stash(hero) {
        let refusal = if near { "" } else { "outofreach" };
        let title = item_words::title(&row.name);
        let tip = if near { title } else { format!("{title}: {}", sale_denied(refusal)) };
        rows.push(vec!["stash".to_owned(), row.slot.to_string(), row.name, row.count.to_string(), refusal.to_owned(), tip]);
    }
    Panel {
        id: INVENTORY.to_owned(),
        columns: ["place", "slot", "item", "count", "refusal", "tip"].map(str::to_owned).to_vec(),
        rows,
        ..Panel::default()
    }
}

fn mode_summary(g: &Game) -> String {
    let codes = modes::codes(g);
    if codes.is_empty() {
        return "Mode: All Pick".to_owned();
    }
    let name = |code: &String| MODE_RULES.iter().find(|m| m.0 == code.as_str()).map_or_else(|| code.clone(), |m| m.1.to_owned());
    format!("Mode: {}", codes.iter().map(name).collect::<Vec<_>>().join(", "))
}

fn modes_panel(g: &Game) -> Panel {
    let codes = modes::codes(g);
    let badge = |code: &String| MODE_RULES.iter().find(|m| m.0 == code.as_str()).map(|m| [m.0, m.1, m.2, m.3].map(str::to_owned).to_vec());
    Panel { id: MODES.to_owned(), title: mode_summary(g), rows: codes.iter().filter_map(badge).collect(), ..Panel::default() }
}

fn score_rows(g: &Game, by_player: &BTreeMap<u8, usize>) -> Vec<ScoreRow> {
    let row = |player: u8| {
        let hero = by_player.get(&player).copied();
        let count = |key: &str| hero.map_or(0, |hero| g.counter(hero, key));
        ScoreRow {
            seat: player,
            team: u8::try_from(g.team(player)).unwrap_or(0),
            name: seat_colours::name_of(player),
            hero: hero.map_or_else(|| NOTHING.to_owned(), |hero| forms::own_kind(g.r.pack, &g.unit_kind(hero)).to_owned()),
            level: hero.map_or(0, |hero| g.character_level(hero)),
            kills: hero.map_or(0, |hero| stats::hero_kills(g, hero)),
            deaths: hero.map_or(0, |hero| g.deaths_of(hero)),
            assists: hero.map_or(0, |hero| g.credits_of(hero)),
            last_hits: count("st_creep"),
            denies: count("st_deny"),
            gold: g.gold(player),
            respawn_s: hero.filter(|&hero| !g.alive(hero)).map_or(0, |hero| seconds_up(heroes::respawn_left(g, hero))),
            items: hero.map(|hero| g.unit_items(hero).into_iter().map(|row| row.name).collect()).unwrap_or_default(),
            left: g.r.m.units.left.contains(&player),
        }
    };
    let mut rows: Vec<ScoreRow> = (0..PLAYERS).filter(|&p| g.seat_start(p).is_some()).map(row).collect();
    rows.sort_by_key(|row| (row.team, row.seat));
    rows
}

fn team_kills(rows: &[ScoreRow]) -> [i64; 2] {
    [0, 1].map(|side| rows.iter().filter(|row| row.team == side).map(|row| row.kills).sum())
}

fn scores_panel(g: &Game, seat: u8, rows: &[ScoreRow], by_player: &BTreeMap<u8, usize>) -> Panel {
    let mut out: Vec<Vec<String>> = Vec::with_capacity(rows.len() + 2);
    let mut side = None;
    for row in rows {
        if side.replace(row.team) != Some(row.team) {
            out.push(vec![team_name(i64::from(row.team))]);
        }
        let hero = by_player.get(&row.seat).copied();
        let or_nothing = |n: Option<i64>| n.map_or_else(|| NOTHING.to_owned(), |n| n.to_string());
        let mine = if row.seat == seat { " *" } else { "" };
        let mut cells = vec![format!("{}{mine}", row.name), hero.map_or_else(|| NOTHING.to_owned(), |hero| ui_fill::hero_name(g.r.pack, &g.unit_kind(hero))), or_nothing(hero.map(|_| row.level))];
        cells.extend([row.kills, row.deaths, row.assists, row.gold].iter().map(i64::to_string));
        cells.push(or_nothing(hero.map(|hero| store::net_worth(g, hero))));
        cells.extend(stats::cells(g, hero));
        out.push(cells);
    }
    Panel {
        id: SCORES.to_owned(),
        title: "Scoreboard".to_owned(),
        text: mode_summary(g),
        columns: SCORE_COLUMNS.iter().chain(stats::HEADERS.iter()).map(|&title| title.to_owned()).collect(),
        rows: out,
    }
}

fn net_worth_panel(g: &Game, by_player: &BTreeMap<u8, usize>) -> Panel {
    let mut totals: BTreeMap<i64, i64> = (0..PLAYERS).filter(|&p| g.seat_start(p).is_some()).map(|p| (g.team(p), 0)).collect();
    for (&player, &hero) in by_player {
        if let Some(total) = totals.get_mut(&g.team(player)) {
            *total += store::net_worth(g, hero);
        }
    }
    Panel {
        id: NET_WORTH.to_owned(),
        title: "Net worth".to_owned(),
        rows: totals.into_iter().map(|(side, total)| vec![team_name(side), total.to_string()]).collect(),
        ..Panel::default()
    }
}

pub fn who_text(who: &Who) -> &str {
    match who {
        Who::Hero(name) => name,
        Who::Unknown => "unknown",
        Who::Roshan => "Roshan",
        Who::Structure => "a building",
        Who::Summon => "a summon",
        Who::Neutral => "a neutral creep",
        Who::Creep => "a creep",
    }
}

fn fight_lines(fight: &Fight) -> Vec<String> {
    let mut out = vec!["Teamfight".to_owned(), format!("{} deaths in {} s", fight.deaths.len(), recap::FIGHT_SECONDS)];
    out.extend(fight.deaths.iter().map(|d| format!("{}  {} killed by {}", clock_text(d.tick), who_text(&d.victim), who_text(&d.killer))));
    let flow = |s: recap::SideFlow| format!("{}: gained {}, lost {}, net {}", team_name(s.side), s.gained, s.lost, s.net);
    out.extend(recap::sides(fight).into_iter().map(flow));
    out.push(match recap::swing(fight) {
        Some((side, gold)) => format!("Gold swing: {} +{gold}", team_name(side)),
        None => "Gold swing: even".to_owned(),
    });
    out
}

fn death_lines(fall: &Fall) -> Vec<String> {
    let sources: Vec<String> = fall.sources.iter().map(|s| format!("{} {}", who_text(&s.who), s.amount)).collect();
    let hitters: Vec<&str> = fall.hitters.iter().map(who_text).collect();
    let or = |text: String, none: &str| if text.is_empty() { none.to_owned() } else { text };
    vec![
        "You died".to_owned(),
        format!("Killed by {}", who_text(&fall.killer)),
        format!("Damage by source: {}", or(sources.join(", "), "nothing in the damage window")),
        format!("Hit by {}", or(hitters.join(", "), "nobody")),
        format!("Gold lost {}{GOLD}", fall.lost),
        format!("Died at {}", clock_text(fall.tick)),
    ]
}

fn recap_lines(g: &Game, hero: Option<usize>) -> Vec<String> {
    hero.filter(|&hero| g.is_fallen(hero)).and_then(|hero| g.r.m.recap.last_death(hero)).map(death_lines).unwrap_or_default()
}

fn refresh_quick(g: &Game, seat: u8, hero: Option<usize>, view: &mut HudView) {
    view.tick = u32::try_from(g.ticks()).unwrap_or(u32::MAX);
    view.clock_s = g.ticks() / TICKS;
    view.night = g.is_night();
    view.gold = g.gold(seat);
    view.reliable = hero.map_or(0, |hero| g.counter(hero, "reliable_gold").min(view.gold).max(0));
    let (cost, wait) = hero.map_or((0, 0), |hero| heroes::buyback_quote(g, hero));
    view.buyback_cost = cost;
    view.buyback_ready = hero.is_some_and(|hero| g.is_fallen(hero)) && wait == 0 && view.gold >= cost;
    view.buyback_wait_s = seconds_up(wait);
    view.glyph_left_s = glyph::left_s(g, seat);
    view.hero = hero.map(|hero| hero_hud(g, hero));
    view.courier = courier_hud(g, seat);
    view.winner = g.winner().and_then(|side| u8::try_from(side).ok());
}

struct Full {
    view: HudView,
    info: Vec<(&'static str, Panel)>,
}

fn build(g: &Game, seat: u8, by_player: &BTreeMap<u8, usize>, listed: &[usize], first: bool) -> Full {
    let hero = by_player.get(&seat).copied();
    let mut view = HudView::default();
    refresh_quick(g, seat, hero, &mut view);
    let shop = shop_view(g, seat, hero, listed);
    view.shop = shop.rows;
    view.scoreboard = score_rows(g, by_player);
    view.kills = team_kills(&view.scoreboard);
    view.fight = g.r.m.recap.teamfight(g.ticks()).map(|fight| FightHud { id: fight.id, lines: fight_lines(fight) });
    view.recap = recap_lines(g, hero);
    let mut info = vec![
        (SHOP, shop.offers),
        (SCORES, scores_panel(g, seat, &view.scoreboard, by_player)),
        (NET_WORTH, net_worth_panel(g, by_player)),
        (MODES, modes_panel(g)),
    ];
    if first {
        info.push((ITEMS, catalogue_panel(g, listed)));
    }
    if let Some(hero) = hero {
        info.push((INVENTORY, inventory_panel(g, hero)));
    }
    if let Some(winner) = view.winner {
        let report = Report::collect(&g.r.m.match_stats, seat, i64::from(winner), &commend::view(g, seat));
        view.post = post_view::summary(&report);
        info.push(("post", report.encode()));
    }
    Full { view, info }
}

fn send(g: &mut Game, seat: u8, key: &'static str, panel: &Panel) {
    let text = panel.encode();
    if g.r.m.hud.sent.get(&(seat, key)) == Some(&text) {
        return;
    }
    g.ui_event(INFO_EVENT, Some(seat), 0, 0, &text);
    g.r.m.hud.sent.insert((seat, key), text);
}

fn listed_items(g: &mut Game) -> Vec<usize> {
    if let Some(listed) = &g.r.m.hud.listed {
        return listed.clone();
    }
    let listed: Vec<usize> = (0..g.w.cat.items.len()).filter(|&item| shops::listed(g.w.cat.name(g.w.cat.items[item].name))).collect();
    g.r.m.hud.listed = Some(listed.clone());
    listed
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    let state = &mut g.r.m.hud;
    let asked = std::mem::take(state.asked.get_mut());
    for seat in (0..PLAYERS).filter(|seat| (asked >> *seat) & 1 == 1) {
        state.until.insert(seat, now + ASK_HOLD_TICKS);
    }
    state.until.retain(|_, until| *until > now);
    let due: Vec<(u8, bool)> = state.until.keys().map(|&seat| (seat, state.views.contains_key(&seat))).collect();
    if due.is_empty() {
        return;
    }
    let by_player = heroes_by_player(g);
    for (seat, seen) in due {
        if seen && now % REFRESH_TICKS != 0 {
            let mut view = g.r.m.hud.views.remove(&seat).unwrap_or_default();
            refresh_quick(g, seat, by_player.get(&seat).copied(), &mut view);
            g.r.m.hud.views.insert(seat, view);
            continue;
        }
        let listed = listed_items(g);
        let full = build(g, seat, &by_player, &listed, !seen);
        g.r.m.hud.views.insert(seat, full.view);
        for (key, panel) in full.info {
            send(g, seat, key, &panel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::fixture;

    fn shown(g: &mut Game, seat: u8) -> HudView {
        view(g.r, seat);
        on_tick(g);
        view(g.r, seat)
    }

    fn info(g: &Game, id: &str) -> Panel {
        let panels = g.r.out.iter().filter_map(|out| match out {
            Out::Event { name, text, .. } if name == INFO_EVENT => Panel::decode(text),
            _ => None,
        });
        panels.filter(|panel| panel.id == id).last().expect("the panel was sent")
    }

    #[test]
    fn nothing_is_built_for_a_seat_that_never_asked() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        on_tick(g);
        assert!(g.r.m.hud.views.is_empty() && g.r.out.is_empty());
        assert_eq!(shown(g, 0).gold, g.gold(0));
    }

    #[test]
    fn the_view_shows_the_seats_hero_its_skills_and_a_priced_shop() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let hud = shown(g, 0);
        let own = hud.hero.expect("a hero");
        assert_eq!((own.unit, own.level, own.skill_points), (hero as u32, 1, 1));
        assert!(own.alive && own.hp > 0 && own.hp <= own.hp_max);
        assert!(own.abilities.iter().any(|a| a.learnable) && own.abilities.iter().all(|a| !a.text.is_empty()));
        assert!(!hud.shop.is_empty() && hud.scoreboard.iter().any(|row| row.seat == 1));
        let items = ItemInfo::read(&info(g, ITEMS));
        assert_eq!(items.len(), hud.shop.len());
        assert_eq!(Offer::read(&info(g, SHOP)).len(), items.len());
    }

    #[test]
    fn the_shop_speaks_of_items_and_stats_in_words() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        shown(g, 0);
        let items = ItemInfo::read(&info(g, ITEMS));
        for item in &items {
            let texts = [&item.effect, &item.builds, &item.short_tip()].into_iter().chain(&item.part_of).chain(&item.recipe).cloned().collect::<Vec<_>>();
            assert!(texts.iter().all(|text| !text.contains('_')), "{}: {texts:?}", item.name);
        }
        let lace = items.iter().find(|item| item.name == "wind_lace").expect("the shop sells it");
        assert_eq!(lace.short_tip(), "Wind Lace 250g. +20 movement speed.");
        assert!(lace.part_of.contains(&"Eul's Scepter 2825g".to_owned()), "{:?}", lace.part_of);
    }

    #[test]
    fn no_hero_shows_the_ability_that_only_carries_its_talents() {
        let heroes = ["antimage", "axe", "crystal_maiden", "dazzle", "lina", "lion", "omniknight", "slardar", "zuus"];
        for hero in heroes {
            let mut f = crate::games::moba::spells::field::Field::of(hero, "sven");
            let caster = f.caster;
            assert!(f.game().unit_abilities(caster).iter().any(|a| talents::is_carrier(&a.name)), "{hero} carries talents");
            let shown = abilities(&f.game(), caster, 0, 1);
            assert_eq!(shown.len(), 4, "{hero}");
            assert!(shown.iter().all(|a| !a.title.contains('_') && !a.text.contains("_talents")), "{hero}");
        }
    }

    #[test]
    fn an_ability_without_a_charge_shows_the_wait_for_the_next_one() {
        let mut f = crate::games::moba::spells::field::Field::of("broodmother", "axe");
        let mother = f.caster;
        f.teach(mother, "broodmother_spin_web", 1);
        let slot = f.game().slot_of(mother, "broodmother_spin_web").expect("the ability is held");
        let web = |f: &mut crate::games::moba::spells::field::Field| abilities(&f.game(), mother, 0, 1).into_iter().find(|a| usize::from(a.slot) == slot).expect("the ability is shown");
        assert_eq!(web(&mut f).cooldown_s, 0.0);
        let held = mother * ABILITY_SLOTS + slot;
        f.w.spell.charge_n[held] = 0;
        f.w.spell.charge_t[held] = 2 * TICKS as i32;
        let empty = web(&mut f);
        assert!(!empty.ready && empty.cooldown_s == 2.0);
    }

    #[test]
    fn the_speed_on_the_panel_counts_the_boots_the_hero_wears() {
        let mut f = crate::games::moba::spells::field::Field::duel();
        let hero = f.caster;
        let bare = hero_hud(&f.game(), hero).speed;
        let boots = f.w.cat.item_index("boots").expect("the catalogue has boots");
        assert!(f.w.grant_item(hero, boots, 1));
        let shod = hero_hud(&f.game(), hero).speed;
        assert!((45..=55).contains(&(shod - bare)), "{bare} without boots, {shod} with them");
    }

    #[test]
    fn a_ranged_ability_tells_how_far_it_reaches() {
        let mut f = crate::games::moba::spells::field::Field::duel();
        let hero = f.caster;
        f.learn("sven_storm_bolt", 1);
        let shown = abilities(&f.game(), hero, 0, 1);
        let bolt = shown.iter().find(|a| a.name == "sven_storm_bolt").expect("the ability is shown");
        let index = f.game().ability_index("sven_storm_bolt").expect("the catalogue has it");
        let (x, y) = (f.w.pos_x[hero], f.w.pos_y[hero]);
        let reaches = |cells: f32| f.w.cast_in_range(hero, index, x + (cells * 65_536.0) as i32, y);
        assert!(bolt.range > 1.0 && reaches(bolt.range - 0.1) && !reaches(bolt.range + 0.1));
        assert!(shown.iter().any(|a| a.range == 0.0), "a spell without a target has no range");
    }

    #[test]
    fn a_teamfight_is_shown_apart_from_the_death_recap() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (a, b) = (fixture::hero(g, 0), fixture::hero(g, 1));
        for (victim, killer, players) in [(b, a, (1, 0)), (a, b, (0, 1))] {
            recap::hero_died(g, victim, Some(killer), Some(players.1), players.0, &BTreeMap::new());
        }
        let view = shown(g, 0);
        assert!(view.fight.is_some_and(|fight| !fight.lines.is_empty()));
        assert!(view.recap.is_empty(), "a living hero has no death recap");
    }

    #[test]
    fn the_buyback_wait_is_shown_in_whole_seconds() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        assert_eq!(shown(g, 0).buyback_wait_s, 0);
        let ready = g.ticks() + 90 * TICKS;
        g.set_counter(hero, "buyback_ready", ready);
        assert_eq!(shown(g, 0).buyback_wait_s, 90);
    }

    #[test]
    fn a_score_row_counts_the_hero_and_not_the_lane_creeps_its_seat_owns() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let other = (0..g.unit_count()).find(|&unit| g.owner(unit) == 0 && !g.is_hero(unit)).expect("seat 0 owns more than its hero");
        g.w.unit_deaths[hero] = 2;
        g.w.unit_deaths[other] = 300;
        g.w.unit_kills[other] = 40;
        let hud = shown(g, 0);
        let row = hud.scoreboard.iter().find(|row| row.seat == 0).expect("the row of seat 0");
        assert_eq!((row.deaths, row.kills), (2, 0));
    }

    #[test]
    fn owned_parts_lower_the_price_of_what_they_build() {
        let (mut w, mut r) = fixture::world(&[]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let built = (0..g.w.cat.items.len()).find(|&item| !parts(g, &g.w.cat.items[item]).is_empty()).expect("an item with parts");
        let def = g.w.cat.items[built];
        let part = parts(g, &def)[0];
        let part_cost = i64::from(g.w.cat.items[part].cost);
        assert_eq!(net_price(g, &BTreeMap::new(), &def), i64::from(def.cost));
        assert_eq!(net_price(g, &BTreeMap::from([(part, 1)]), &def), i64::from(def.cost) - part_cost);
    }

    #[test]
    fn items_fall_into_the_tier_their_cost_reaches() {
        assert_eq!([0, 1, 500, 501, 1500, 3000, 3001].map(tier_of), [4, 0, 0, 1, 1, 2, 3]);
    }

    #[test]
    fn a_shortfall_counts_the_buyback_only_when_asked() {
        let offer = Offer { price: 1000, ..Offer::default() };
        assert_eq!(offer.shortfall(1200, None), "You can afford this item now.");
        assert_eq!(offer.shortfall(900, None), "Needs 100 gold more for this item.");
        assert_eq!(offer.shortfall(1200, Some(300)), "Needs 300 gold more for this item, buyback (300 gold) included.");
    }

    #[test]
    fn an_offer_explains_its_stock_and_its_route() {
        let offer = Offer { route: "busy".to_owned(), stock: 0, restock_s: 12, ..Offer::default() };
        assert!(!offer.open());
        assert_eq!(offer.stock_sentence().as_deref(), Some("Out of stock. Restocks in 12s."));
        assert_eq!(offer.reach_sentence(), "Buy from here: no. Your courier is already on an errand.");
        assert_eq!(Offer::decode(&offer.encode()), Some(offer));
    }

    #[test]
    fn seconds_and_experience_read_as_the_panels_showed_them() {
        assert_eq!([16, 24, 8, 168].map(seconds_text), ["1", "1.5", "0.5", "10.5"]);
        assert_eq!([0, 1, 16, 17].map(seconds_up), [0, 1, 1, 2]);
        let curve = [200, 500, 900];
        assert_eq!([0, 1, 3].map(|level| experience_span(&curve, level)), [(0, 200), (200, 500), (900, 900)]);
    }

    #[test]
    fn a_death_recap_names_the_killer_the_sources_and_the_gold() {
        let source = recap::Source { who: Who::Creep, amount: 40 };
        let fall = Fall { unit: 1, tick: 65 * TICKS, side: 0, victim: Who::Unknown, killer: Who::Roshan, hitters: Vec::new(), sources: vec![source], lost: 30 };
        let lines = death_lines(&fall);
        assert_eq!(lines[1..], ["Killed by Roshan", "Damage by source: a creep 40", "Hit by nobody", "Gold lost 30g", "Died at 1:05"]);
    }
}
