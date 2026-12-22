use std::fmt::Display;
use std::str::{FromStr, SplitWhitespace};

use super::data::types::Effect;
use super::inventory::{ItemVerdict, NO_TAKE, VERDICT_TAKES};
use super::modapi::{AbilitySpec, ItemSpec, UnitSpec, UpgradeSpec};
use super::orders::{ORDER_ATTACK_MOVE, ORDER_HOLD};
use super::refusal::{Refusal, ALL_REFUSALS};
use super::world::EngineWorld;

const LEGACY_COMMAND_CODES: &[(&str, &str)] = &[("ah", "au")];

fn normalise_command_code(code: &str) -> &str {
    LEGACY_COMMAND_CODES.iter().find(|(legacy, _)| *legacy == code).map_or(code, |&(_, canonical)| canonical)
}

trait Wire: Sized {
    fn put(&self, out: &mut String);
    fn take(it: &mut SplitWhitespace) -> Option<Self>;
}

fn next_number<T: FromStr>(it: &mut SplitWhitespace) -> Option<T> {
    it.next()?.parse().ok()
}

fn next_number_or<T: FromStr>(it: &mut SplitWhitespace, default: T) -> Option<T> {
    match it.next() {
        None => Some(default),
        Some(token) => token.parse().ok(),
    }
}

fn put_token<T: Display>(out: &mut String, value: T) {
    out.push(' ');
    out.push_str(&value.to_string());
}

fn put_text(out: &mut String, text: &str) {
    out.push_str(" x");
    for byte in text.bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
}

fn take_text(it: &mut SplitWhitespace) -> Option<String> {
    let hex = it.next()?.strip_prefix('x')?;
    if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

fn put_texts(out: &mut String, list: &[String]) {
    put_token(out, list.len());
    for text in list {
        put_text(out, text);
    }
}

fn take_texts(it: &mut SplitWhitespace) -> Option<Vec<String>> {
    let count: usize = next_number(it)?;
    (0..count).map(|_| take_text(it)).collect()
}

fn refusal_index(refusal: Refusal) -> usize {
    ALL_REFUSALS.iter().position(|&known| known == refusal).unwrap_or(0)
}

macro_rules! plain_wire {
    ($($ty:ty),*) => {
        $(impl Wire for $ty {
            fn put(&self, out: &mut String) {
                put_token(out, *self);
            }
            fn take(it: &mut SplitWhitespace) -> Option<Self> {
                next_number(it)
            }
        })*
    };
}

plain_wire!(i32, i64, u8, u16, u32, usize);

impl Wire for bool {
    fn put(&self, out: &mut String) {
        put_token(out, u8::from(*self));
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        Some(next_number::<u8>(it)? != 0)
    }
}

impl<T: Copy + Default + Display + FromStr> Wire for Option<T> {
    fn put(&self, out: &mut String) {
        put_token(out, u8::from(self.is_some()));
        put_token(out, self.unwrap_or_default());
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let present: u8 = next_number(it)?;
        let value: T = next_number(it)?;
        Some((present != 0).then_some(value))
    }
}

impl Wire for String {
    fn put(&self, out: &mut String) {
        put_text(out, self);
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        take_text(it)
    }
}

impl Wire for Effect {
    fn put(&self, out: &mut String) {
        put_token(out, self.kind);
        put_token(out, self.p0);
        put_token(out, self.p1);
        put_token(out, self.p2);
        put_token(out, self.p3);
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        Some(Effect { kind: next_number(it)?, p0: next_number(it)?, p1: next_number(it)?, p2: next_number(it)?, p3: next_number(it)? })
    }
}

impl Wire for Vec<Effect> {
    fn put(&self, out: &mut String) {
        put_token(out, self.len());
        for effect in self {
            effect.put(out);
        }
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let count: usize = next_number(it)?;
        (0..count).map(|_| Effect::take(it)).collect()
    }
}

impl Wire for [u32; 3] {
    fn put(&self, out: &mut String) {
        for value in self {
            put_token(out, *value);
        }
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        Some([next_number(it)?, next_number(it)?, next_number(it)?])
    }
}

impl Wire for ItemVerdict {
    fn put(&self, out: &mut String) {
        match self {
            ItemVerdict::Acquire { unit, item, allow, deny, debit, takes } => {
                put_token(out, "b");
                put_token(out, unit);
                put_token(out, item);
                put_token(out, u8::from(*allow));
                put_token(out, refusal_index(*deny));
                put_token(out, debit);
                for take in takes {
                    put_token(out, take);
                }
            }
            ItemVerdict::Release { unit, slot, allow, deny, credit } => {
                put_token(out, "s");
                put_token(out, unit);
                put_token(out, slot);
                put_token(out, u8::from(*allow));
                put_token(out, refusal_index(*deny));
                put_token(out, credit);
            }
            ItemVerdict::TakeOut { unit, slot, allow, deny } => {
                put_token(out, "u");
                put_token(out, unit);
                put_token(out, slot);
                put_token(out, u8::from(*allow));
                put_token(out, refusal_index(*deny));
            }
        }
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let kind: String = next_number(it)?;
        let unit: usize = next_number(it)?;
        let slot_or_item: usize = next_number(it)?;
        let allow = next_number::<u8>(it)? != 0;
        let deny = *ALL_REFUSALS.get(next_number::<usize>(it)?)?;
        Some(match kind.as_str() {
            "b" => {
                let debit = next_number(it)?;
                let mut takes = [NO_TAKE; VERDICT_TAKES];
                for take in takes.iter_mut() {
                    *take = next_number(it)?;
                }
                ItemVerdict::Acquire { unit, item: slot_or_item, allow, deny, debit, takes }
            }
            "s" => ItemVerdict::Release { unit, slot: slot_or_item, allow, deny, credit: next_number(it)? },
            "u" => ItemVerdict::TakeOut { unit, slot: slot_or_item, allow, deny },
            _ => return None,
        })
    }
}

impl Wire for UnitSpec {
    fn put(&self, out: &mut String) {
        put_text(out, &self.name);
        put_text(out, &self.model);
        for value in [self.health, self.speed, self.radius, self.armor, self.shield, self.sight] {
            put_token(out, value);
        }
        put_token(out, self.filter);
        put_token(out, self.cost);
        put_token(out, self.bounty);
        match self.weapon {
            None => put_token(out, 0),
            Some((a, b, c)) => {
                put_token(out, 1);
                put_token(out, a);
                put_token(out, b);
                put_token(out, c);
            }
        }
        put_texts(out, &self.abilities);
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let name = take_text(it)?;
        let model = take_text(it)?;
        let health = next_number(it)?;
        let speed = next_number(it)?;
        let radius = next_number(it)?;
        let armor = next_number(it)?;
        let shield = next_number(it)?;
        let sight = next_number(it)?;
        let filter = next_number(it)?;
        let cost = next_number(it)?;
        let bounty = next_number(it)?;
        let weapon = if next_number::<u8>(it)? == 0 { None } else { Some((next_number(it)?, next_number(it)?, next_number(it)?)) };
        let abilities = take_texts(it)?;
        Some(UnitSpec { name, model, health, speed, radius, armor, shield, sight, filter, cost, bounty, weapon, abilities })
    }
}

impl Wire for ItemSpec {
    fn put(&self, out: &mut String) {
        put_text(out, &self.name);
        for value in [self.cost, self.armor, self.damage, self.health] {
            put_token(out, value);
        }
        match &self.ability {
            None => put_token(out, 0),
            Some(ability) => {
                put_token(out, 1);
                put_text(out, ability);
            }
        }
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let name = take_text(it)?;
        let cost = next_number(it)?;
        let armor = next_number(it)?;
        let damage = next_number(it)?;
        let health = next_number(it)?;
        let ability = if next_number::<u8>(it)? == 0 { None } else { Some(take_text(it)?) };
        Some(ItemSpec { name, cost, armor, damage, health, ability })
    }
}

impl Wire for UpgradeSpec {
    fn put(&self, out: &mut String) {
        put_text(out, &self.name);
        put_text(out, &self.building);
        for value in [self.time, self.cost, self.gas] {
            put_token(out, value);
        }
        self.effect.put(out);
        put_token(out, self.filter);
        put_texts(out, &self.requires);
        put_texts(out, &self.unlocks);
    }
    fn take(it: &mut SplitWhitespace) -> Option<Self> {
        let name = take_text(it)?;
        let building = take_text(it)?;
        let time = next_number(it)?;
        let cost = next_number(it)?;
        let gas = next_number(it)?;
        let effect = Effect::take(it)?;
        let filter = next_number(it)?;
        let requires = take_texts(it)?;
        let unlocks = take_texts(it)?;
        Some(UpgradeSpec { name, building, time, cost, gas, effect, filter, requires, unlocks })
    }
}

macro_rules! commands {
    ($($variant:ident { $($field:ident : $ty:ty),* $(,)? } = $code:literal;)*) => {
        #[derive(Clone)]
        pub enum Command {
            $($variant { $($field: $ty),* },)*
        }

        impl Command {
            pub fn encode(&self) -> String {
                match self {
                    $(Command::$variant { $($field),* } => {
                        let mut out = String::from($code);
                        $($field.put(&mut out);)*
                        out
                    })*
                }
            }

            fn decode_table(code: &str, it: &mut SplitWhitespace) -> Option<Command> {
                Some(match code {
                    $($code => Command::$variant { $($field: <$ty as Wire>::take(it)?),* },)*
                    _ => return None,
                })
            }
        }
    };
}

commands! {
    Order { unit: usize, x: i32, y: i32 } = "o";
    Hold { unit: usize } = "h";
    Kind { unit: usize, kind: u8, x: i32, y: i32 } = "ok";
    OrderAll { player: u8, x: i32, y: i32 } = "oa";
    Attack { unit: usize, target: usize } = "a";
    Cast { unit: usize, slot: usize, target: i32, x: i32, y: i32 } = "c";
    SkillUp { unit: usize, slot: usize } = "s";
    UseItem { unit: usize, slot: usize, target: i32, x: i32, y: i32 } = "u";
    Buy { unit: usize, item: usize } = "b";
    Sell { unit: usize, slot: usize } = "l";
    Unstash { unit: usize, slot: usize } = "t";
    Trade { verdict: ItemVerdict } = "tr";
    PackStash { unit: usize } = "pk";
    SaveOrder { unit: usize, x: i32, y: i32 } = "sv";
    RestoreOrder { unit: usize } = "ro";
    Fog { on: bool } = "f";
    ClassOverride { unit: u32, class: u8 } = "co";
    HoldOverride { unit: u32, hold: u8 } = "ho";
    SetRespawn { unit: u32, delay_s: u32 } = "rs";
    Invulnerable { unit: u32, ticks: u32 } = "iv";
    Reduction { unit: u32, pct: u8 } = "rd";
    Healing { unit: u32, hp_per_s: i32 } = "hl";
    DeclareSide { side: u8 } = "ds";
    AttackMove { unit: u32, x: i32, y: i32 } = "am";
    Cadence { paths: bool, vision: bool } = "k";
    Spawn { handle: u32, index: u32, x: i32, y: i32, owner: u8, route: i32 } = "sp";
    Damage { caster: usize, target: usize, dmg: i32 } = "dm";
    Buff { unit: usize, kind: i32, ticks: i32 } = "bf";
    SetOwner { unit: usize, player: u8 } = "so";
    SetTeam { player: u8, team: u8 } = "st";
    SetAlliance { a: u8, b: u8, kind: usize } = "sa";
    AddPlayer { player: u8, controller: u8 } = "ap";
    RemovePlayer { player: u8 } = "rp";
    DefineAbility { name: String, cooldown: i32, energy: i32, target: u8, filter: u16, effects: Vec<Effect> } = "da";
    DefineUnit { spec: UnitSpec } = "du";
    DefineItem { spec: ItemSpec } = "di";
    DefineUpgrade { spec: UpgradeSpec } = "dr";
    GrantUpgrade { player: u8, name: String } = "gu";
    GiveAbility { unit: usize, slot: usize, name: String } = "ga";
    Remove { unit: usize } = "rm";
    GiveItem { unit: usize, item: usize, count: u32 } = "gi";
    AddGold { player: u8, amount: i32 } = "ag";
    AddUnitGold { unit: usize, amount: i32 } = "au";
    Victory { player: u8 } = "vw";
    Defeat { player: u8 } = "df";
    Ui { body: String } = "ui";
    Respawn { unit: usize, kind: u32, player: u8, x: i32, y: i32 } = "rn";
    AddResources { player: u8, gold: i32, gas: i32 } = "ar";
    SetClock { night: bool, cycle: [u32; 3] } = "sc";
    SetResearchBit { player: u8, name: String, on: bool } = "sr";
    ApplyResearch { name: String, unit: usize } = "ai";
    SetSpeedBounds { unit: usize, floor: i32, cap: i32 } = "ss";
    SetMissChance { unit: usize, chance: i32 } = "sx";
    SetArmourScale { unit: usize, scale: i32 } = "sq";
    SetDamageKeep { unit: usize, pct: i32 } = "dk";
    SetMagicKeep { unit: usize, pct: i32 } = "mk";
    SetResponseKeep { unit: usize, pct: i32 } = "rk";
    Revive { unit: usize, x: i32, y: i32 } = "rv";
    SpawnFor { player: u8, kind: u32, x: i32, y: i32 } = "sf";
    SetHeading { unit: usize, heading: i32 } = "sh";
    TakeResource { unit: usize, want: i32 } = "tk";
    SetRespawnDelay { unit: usize, delay_s: Option<u32> } = "rx";
    RespawnAs { unit: usize, kind: u32, heading: Option<i32> } = "ra";
    SetHome { unit: usize, x: i32, y: i32 } = "hm";
    SetHoldOverride { unit: usize, hold: Option<bool> } = "hx";
    SetStrike { unit: usize, target: i32 } = "sk";
    TimedStat { unit: usize, code: usize, delta: i32, ticks: i32, key: i32 } = "ts";
    TreeAdd { x0: i32, y0: i32, w: i32, h: i32, prop: i32 } = "ta";
    TreeKill { id: u32, ticks: u32 } = "tx";
    BlockerAdd { x0: i32, y0: i32, w: i32, h: i32, ticks: u32 } = "ba";
    TakeBlocks {} = "tb";
    SetMoveTreeRule { half: i32, ticks: u32 } = "tm";
    SetTreeGuard { radius: i32 } = "tg";
    SetCounter { unit: usize, name: String, value: i64 } = "sn";
    SetStatusFlags { kind: usize, bits: i32 } = "sg";
    SetStatBounds { code: usize, lo: i32, hi: i32 } = "sw";
    SetFlying { unit: usize, on: bool } = "fy";
    SetHoldFire { unit: usize, on: bool } = "hf";
    SetBasePeriod { unit: usize, ticks: i32 } = "bp";
    SetTurnRate { unit: usize, deg: i32 } = "tu";
    SetStrikeOnMove { unit: usize, on: bool } = "sm";
    SetAggro { unit: usize, target: usize, hold: u32 } = "gg";
    SetSkillRank { unit: usize, slot: usize, rank: u8 } = "kr";
    SetAbilityCooldown { unit: usize, slot: usize, ticks: i32 } = "ac";
    SetSpellBlock { unit: usize, ticks: u32 } = "sl";
    SetUpgradeBit { unit: usize, bit: u32, on: bool } = "ub";
    DropGround { item: usize, count: u32, x: i32, y: i32 } = "dp";
    DropUnitItem { unit: usize, slot: usize, x: i32, y: i32 } = "dq";
    PickupGround { unit: usize, id: u32 } = "pg";
    RemoveGround { id: u32 } = "rg";
    SetGroundCount { id: u32, count: u32 } = "gc";
    SetItemCharges { unit: usize, slot: usize, count: u32 } = "ic";
    ReplaceItem { unit: usize, slot: usize, item: usize, count: u32 } = "ri";
    SetItemOwner { unit: usize, slot: usize, player: usize } = "io";
    SpawnImage { caster: usize, x: i32, y: i32, life: i32, out: i32, inc: i32 } = "si";
    RollBounty { unit: usize } = "rb";
    RandomBits {} = "rq";
    ChaseSet { unit: usize, target: i32, kind: u8, x: i32, y: i32 } = "cs";
    RemoveBlocker { id: u32 } = "bx";
    RestoreTree { id: u32 } = "rt";
    Teleport { unit: usize, x: i32, y: i32 } = "tp";
    JoinSpawnGroup { unit: usize } = "jg";
    AddXp { unit: usize, amount: u32 } = "xa";
    AddStat { unit: usize, code: usize, delta: i32 } = "xs";
    MoveItem { unit: usize, from: usize, to: usize } = "mv";
    StashItem { unit: usize, slot: usize } = "zi";
    Follow { unit: usize, target: usize } = "fw";
    SetXpRate { player: usize, percent: u16 } = "xr";
    SetUnitScale { unit: usize, percent: u16 } = "us";
}

impl Command {
    pub fn apply(&self, w: &mut EngineWorld) -> bool {
        match self {
            Command::Order { unit, x, y } => { w.order(*unit, *x, *y); true }
            Command::Hold { unit } => w.issue_order_kind(*unit, ORDER_HOLD, 0, 0).is_ok(),
            Command::Kind { unit, kind, x, y } => w.issue_order_kind(*unit, *kind, *x, *y).is_ok(),
            Command::OrderAll { player, x, y } => w.order_all(*player, *x, *y).is_ok(),
            Command::Attack { unit, target } => w.order_attack_or_approach(*unit, *target).is_ok(),
            Command::Cast { unit, slot, target, x, y } => w.cast_ability(*unit, *slot, *target, *x, *y),
            Command::SkillUp { unit, slot } => w.rank_up(*unit, *slot).is_ok(),
            Command::UseItem { unit, slot, target, x, y } => w.use_item(*unit, *slot, *target, *x, *y),
            Command::Buy { unit, item } => w.buy_item(*unit, *item),
            Command::Sell { unit, slot } => w.sell_item(*unit, *slot),
            Command::Unstash { unit, slot } => w.unstash(*unit, *slot),
            Command::Trade { verdict } => w.apply_verdict(verdict),
            Command::PackStash { unit } => { w.pack_stash(*unit); true }
            Command::SaveOrder { unit, x, y } => w.save_order(*unit, *x, *y),
            Command::RestoreOrder { unit } => w.restore_order(*unit),
            Command::Fog { on } => { w.set_fog(*on); true }
            Command::ClassOverride { unit, class } => w.set_class_override(*unit as usize, (*class != 255).then_some(*class)).is_ok(),
            Command::HoldOverride { unit, hold } => {
                let hold = match *hold { 255 => None, h => Some(h == 1) };
                w.set_hold_override(*unit as usize, hold).is_ok()
            }
            Command::SetRespawn { unit, delay_s } => w.set_respawn(*unit as usize, (*delay_s != u32::MAX).then_some(*delay_s)).is_ok(),
            Command::Invulnerable { unit, ticks } => w.set_invulnerable(*unit as usize, *ticks).is_ok(),
            Command::Reduction { unit, pct } => w.set_damage_reduction(*unit as usize, *pct).is_ok(),
            Command::Healing { unit, hp_per_s } => w.set_healing(*unit as usize, *hp_per_s).is_ok(),
            Command::DeclareSide { side } => { w.declare_winner(*side); true }
            Command::AttackMove { unit, x, y } => w.issue_order_kind(*unit as usize, ORDER_ATTACK_MOVE, *x, *y).is_ok(),
            Command::Cadence { .. } => true,
            Command::Spawn { index, x, y, owner, route, .. } => w.spawn_mod_unit(*owner, *index, *x, *y, *route).is_some(),
            Command::Damage { caster, target, dmg } => {
                let player = w.player(*caster);
                w.damage_target(*caster as i32, player, *dmg, *target as i32);
                true
            }
            Command::Buff { unit, kind, ticks } => w.apply_buff(*unit, *kind, *ticks),
            Command::SetOwner { unit, player } => w.set_owner(*unit, *player).is_ok(),
            Command::SetTeam { player, team } => w.set_team(*player, *team).is_ok(),
            Command::SetAlliance { a, b, kind } => w.set_relation(*a, *b, *kind).is_ok(),
            Command::AddPlayer { player, controller } => w.add_player(*player, *controller).is_ok(),
            Command::RemovePlayer { player } => w.remove_player(*player).is_ok(),
            Command::DefineAbility { name, cooldown, energy, target, filter, effects } => w
                .define_ability(AbilitySpec { name: name.as_str(), cooldown: *cooldown, energy: *energy, target: *target, filter: *filter, effects: effects.clone() })
                .is_ok(),
            Command::DefineUnit { spec } => w.define_unit(spec).is_ok(),
            Command::DefineItem { spec } => w.define_item(spec).is_ok(),
            Command::DefineUpgrade { spec } => w.define_upgrade(spec).is_ok(),
            Command::GrantUpgrade { player, name } => match w.research_index(name) {
                Some(r) => w.set_research_bit(*player, r, true),
                None => false,
            },
            Command::GiveAbility { unit, slot, name } => w.give_ability(*unit, *slot, name),
            Command::Remove { unit } => w.remove_unit(*unit),
            Command::GiveItem { unit, item, count } => w.grant_item(*unit, *item, *count),
            Command::AddGold { player, amount } => { w.add_resources(*player, *amount, 0); true }
            Command::AddUnitGold { unit, amount } => w.add_unit_gold(*unit, *amount),
            Command::Victory { player } => { w.declare_victory(*player); true }
            Command::Defeat { player } => { w.declare_defeat(*player); true }
            Command::Ui { .. } => true,
            Command::Respawn { unit, kind, player, x, y } => w.spawn_at(*unit, *kind, *player, *x, *y),
            Command::AddResources { player, gold, gas } => { w.add_resources(*player, *gold, *gas); true }
            Command::SetClock { night, cycle } => { w.set_clock(*night, *cycle); true }
            Command::SetResearchBit { player, name, on } => match w.research_index(name) {
                Some(r) => w.set_research_bit(*player, r, *on),
                None => false,
            },
            Command::ApplyResearch { name, unit } => {
                let found = w.cat.research.iter().position(|r| w.cat.name(r.name) == name.as_str());
                match found {
                    Some(r) => w.apply_research(r, *unit),
                    None => false,
                }
            }
            Command::SetSpeedBounds { unit, floor, cap } => { w.set_speed_bounds(*unit, *floor, *cap); true }
            Command::SetMissChance { unit, chance } => { w.set_miss_chance(*unit, *chance); true }
            Command::SetArmourScale { unit, scale } => { w.set_armour_scale(*unit, *scale); true }
            Command::SetDamageKeep { unit, pct } => { w.set_damage_keep(*unit, *pct); true }
            Command::SetMagicKeep { unit, pct } => { w.set_magic_keep(*unit, *pct); true }
            Command::SetResponseKeep { unit, pct } => { w.set_response_keep(*unit, *pct); true }
            Command::Revive { unit, x, y } => w.revive_unit(*unit, *x, *y),
            Command::SpawnFor { player, kind, x, y } => w.spawn_for(*player, *kind, *x, *y).is_some(),
            Command::SetHeading { unit, heading } => w.set_heading(*unit, *heading),
            Command::TakeResource { unit, want } => { w.take_resource(*unit, *want); true }
            Command::SetRespawnDelay { unit, delay_s } => crate::spawn_groups::set_respawn(w, *unit, *delay_s).is_ok(),
            Command::RespawnAs { unit, kind, heading } => {
                let kind_ok = w.set_respawn_kind(*unit, *kind).is_ok();
                let heading_ok = w.set_respawn_heading(*unit, *heading).is_ok();
                kind_ok && heading_ok
            }
            Command::SetHome { unit, x, y } => w.set_group_home(*unit, *x, *y).is_ok(),
            Command::SetHoldOverride { unit, hold } => w.set_hold_override(*unit, *hold).is_ok(),
            Command::SetStrike { unit, target } => w.set_strike_target_now(*unit, *target).is_ok(),
            Command::TimedStat { unit, code, delta, ticks, key } => w.pack_timed_stat(*unit, *code, *delta, *ticks, *key),
            Command::TreeAdd { x0, y0, w: width, h, prop } => w.add_tree(*x0, *y0, *width, *h, *prop).is_ok(),
            Command::TreeKill { id, ticks } => w.kill_tree(*id, *ticks).is_ok(),
            Command::BlockerAdd { x0, y0, w: width, h, ticks } => w.add_blocker(*x0, *y0, *width, *h, *ticks).is_ok(),
            Command::TakeBlocks {} => { w.take_blocks(); true }
            Command::SetMoveTreeRule { half, ticks } => { w.set_move_tree_rule(*half, *ticks); true }
            Command::SetTreeGuard { radius } => { w.set_tree_guard(*radius); true }
            Command::SetCounter { unit, name, value } => { w.set_counter(*unit, name, *value); true }
            Command::SetStatusFlags { kind, bits } => w.set_status_flags(*kind, *bits),
            Command::SetStatBounds { code, lo, hi } => w.set_stat_bounds(*code, *lo, *hi),
            Command::SetFlying { unit, on } => { w.set_flying(*unit, *on); true }
            Command::SetHoldFire { unit, on } => w.set_hold_fire(*unit, *on),
            Command::SetBasePeriod { unit, ticks } => w.set_base_period(*unit, *ticks),
            Command::SetTurnRate { unit, deg } => w.set_turn_rate(*unit, *deg),
            Command::SetStrikeOnMove { unit, on } => w.set_strike_on_move(*unit, *on),
            Command::SetAggro { unit, target, hold } => { w.set_aggro(*unit, *target, *hold); true }
            Command::SetSkillRank { unit, slot, rank } => w.set_skill_rank(*unit, *slot, *rank).is_some(),
            Command::SetAbilityCooldown { unit, slot, ticks } => { w.set_ability_cooldown(*unit, *slot, *ticks); true }
            Command::SetSpellBlock { unit, ticks } => { w.set_spell_block(*unit, *ticks); true }
            Command::SetUpgradeBit { unit, bit, on } => w.set_upgrade_bit(*unit, *bit, *on).is_ok(),
            Command::DropGround { item, count, x, y } => w.place_ground_item(*item, *count, *x, *y).is_ok(),
            Command::DropUnitItem { unit, slot, x, y } => w.drop_item_to_ground(*unit, *slot, *x, *y).is_ok(),
            Command::PickupGround { unit, id } => w.pickup_ground_item(*unit, *id).is_ok(),
            Command::RemoveGround { id } => w.remove_ground_item(*id).is_ok(),
            Command::SetGroundCount { id, count } => w.set_ground_item_count(*id, *count).is_ok(),
            Command::SetItemCharges { unit, slot, count } => w.set_item_charges(*unit, *slot, *count).is_ok(),
            Command::ReplaceItem { unit, slot, item, count } => w.replace_item(*unit, *slot, *item as u32 + 1, *count).is_ok(),
            Command::SetItemOwner { unit, slot, player } => w.set_item_owner(*unit, *slot, *player).is_ok(),
            Command::SpawnImage { caster, x, y, life, out, inc } => w.spawn_image(*caster, *x, *y, *life, *out, *inc).is_some(),
            Command::RollBounty { unit } => { w.roll_bounty(*unit); true }
            Command::RandomBits {} => { w.random_bits(); true }
            Command::ChaseSet { unit, target, kind, x, y } => { w.chase_set(*unit, *target, *kind, *x, *y); true }
            Command::RemoveBlocker { id } => w.remove_blocker(*id).is_ok(),
            Command::RestoreTree { id } => w.restore_tree(*id).is_ok(),
            Command::Teleport { unit, x, y } => w.teleport(*unit, *x, *y),
            Command::JoinSpawnGroup { unit } => w.join_spawn_group(*unit).is_ok(),
            Command::AddXp { unit, amount } => { w.add_xp(*unit, *amount); true }
            Command::AddStat { unit, code, delta } => { w.add_stat_bonus(*unit, *code, *delta); true }
            Command::MoveItem { unit, from, to } => w.move_item(*unit, *from, *to),
            Command::StashItem { unit, slot } => w.stash_item(*unit, *slot),
            Command::Follow { unit, target } => w.issue_follow(*unit, *target).is_ok(),
            Command::SetXpRate { player, percent } => w.set_xp_rate(*player, *percent),
            Command::SetUnitScale { unit, percent } => w.set_unit_scale(*unit, *percent),
        }
    }
}

impl Command {
    fn decode(code: &str, it: &mut SplitWhitespace) -> Option<Command> {
        let code = normalise_command_code(code);
        if code == "sp" {
            return Some(Command::Spawn {
                handle: next_number(it)?,
                index: next_number(it)?,
                x: next_number(it)?,
                y: next_number(it)?,
                owner: next_number_or(it, 0)?,
                route: next_number_or(it, 0)?,
            });
        }
        Command::decode_table(code, it)
    }
}

pub fn decode_command_line(line: &str) -> Option<Command> {
    let mut it = line.split_whitespace();
    let code = it.next()?;
    Command::decode(code, &mut it)
}
