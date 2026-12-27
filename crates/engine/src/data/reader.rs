use super::types::*;
use super::super::fixed;
use super::super::grid::Grid;
use super::super::inventory::{ITEM_COMPONENTS, ITEM_FLAG_MASK, ITEM_STAT_COUNT, NEUTRAL_TIERS};
use super::super::spell::{self, AbilityExt};
use super::super::waypoints::{self, Route};
use std::fmt;

pub const MAX_PLAYERS: usize = 16;
pub const ACTION_FLEE: u8 = 0;
const ACTION_CODES: u8 = 2;
const MAGIC: &[u8; 4] = b"OSDT";
const VERSION: u16 = 37;
const NEUTRAL_PLAYER: u8 = 0xFF;
const PLACE_START: u32 = 1;
const PLACE_TEAM: u32 = 2;
const PLACE_TEAM_SHIFT: u32 = 8;
const PLACE_TEAM_MASK: u32 = 0xFF << PLACE_TEAM_SHIFT;
const PLACE_TURN_SHIFT: u32 = 16;
const PLACE_TURN_MASK: u32 = 0x1FF << PLACE_TURN_SHIFT;
const LIMT_COUNT: usize = 1;
const EFFECT_MOVE: u16 = 2;
const RESOURCE_KINDS: u8 = 3;
const ABILITY_FILTER_BITS: u16 = 15;
const CELL_BITS: u8 = 0b111;
const HEADER_LEN: usize = 16;
const SECTION_ENTRY: usize = 16;
const SECTION_TAGS: [&[u8; 4]; 27] = [
    b"STRS", b"EFCT", b"ABIL", b"UABL", b"UNIT", b"BHVR", b"PLCE", b"REGN", b"LIMT", b"ECON", b"UEXT", b"ACHN", b"RSCH",
    b"PREQ", b"DMGF", b"DODA", b"GRID", b"ITEM", b"SKIL", b"AXTN", b"ROUT", b"TUNE", b"SNAM", b"EKND", b"FNAM", b"MCND",
    b"DKND",
];
const RECORD_SIZES: [usize; 27] = [
    1, 20, 32, 2, 86, 16, 16, 12, 4, 32, 68, 8, 32, 8, 8, 24, 1, 40 + ITEM_STAT_COUNT * 4, 72, 256, 520,
    12 + XP_CURVE_LEN * 4, 1, 1, 1, 1, 1,
];
const TELEPORT_RING_MAX_POINTS: u8 = 8;
const STRUCTURE_SCAN_MAX_CELLS: u8 = 64;
const SKILL_RANKS_U8: u8 = SKILL_RANKS as u8;
const ULTIMATE_RANKS: u8 = 3;
const DAMAGE_TYPE_COUNT: u8 = 9;
const SIZE_CATEGORY_COUNT: u8 = 8;
const NORMAL_GATE: i32 = 1;
const MAX_NORMAL_GATE: i32 = 30;
const EFFECT_AMOUNT_KINDS: [u16; 2] = [0, 1];
const EFFECT_CREATE_HEALER: u16 = 7;
const EFFECT_VITAL_FRACTION: u16 = 9;
const EFFECT_DAMAGE: u16 = 0;
const EFFECT_HEAL: u16 = 1;
pub const EFFECT_STAT: u16 = 16;
const EFFECT_TIMED_SPAWN: u16 = 17;
const EFFECT_SLOW: u16 = 12;
const EFFECT_STATUS_DURATION: [u16; 4] = [11, 13, 14, 15];
const EFFECT_ISSUE_ORDER: u16 = 5;
const EFFECT_REMOVE_BEHAVIOUR: u16 = 6;
const EFFECT_USE_CALLDOWN: u16 = 8;
const EFFECT_SHIELD_BONUS: u16 = 10;
const EFFECT_BUFF: u16 = 4;
const TARGET_CODES: u8 = 4;
const TRIGGER_CODES: u8 = 5;
const RESPONSE_CODES: u8 = 3;
const FILTER_BITS: u32 = 15;
const GRID_HEADER: usize = 16;
const NO_INDEX_U32: usize = NO_INDEX as usize;

#[derive(Debug)]
pub enum LoadError {
    Io(String),
    BadMagic,
    BadVersion(u16),
    BadLength { header: u32, file: usize },
    Section(&'static str),
    Truncated(&'static str),
    Range(&'static str),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "read failed: {e}"),
            LoadError::BadMagic => write!(f, "magic is not OSDT"),
            LoadError::BadVersion(v) => write!(f, "unknown version {v}"),
            LoadError::BadLength { header, file } => {
                write!(f, "header length {header} does not match file length {file}")
            }
            LoadError::Section(s) => write!(f, "section table: {s}"),
            LoadError::Truncated(s) => write!(f, "truncated: {s}"),
            LoadError::Range(s) => write!(f, "invalid value: {s}"),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Debug, Default, Clone)]
pub struct NameLists {
    pub stat_names: Vec<String>,
    pub effect_kinds: Vec<String>,
    pub filter_names: Vec<String>,
    pub mod_conds: Vec<String>,
    pub prop_kinds: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub names: NameLists,
    pub strs: Vec<u8>,
    pub items: Vec<Item>,
    pub effects: Vec<Effect>,
    pub abilities: Vec<Ability>,
    pub uabl: Vec<u16>,
    pub units: Vec<Unit>,
    pub behaviours: Vec<Behaviour>,
    pub placements: Vec<Placement>,
    pub regen: Vec<Regen>,
    pub limit: u32,
    pub starts: Vec<Start>,
    pub econ: Econ,
    pub tune: Tune,
    pub unit_ext: Vec<UnitExt>,
    pub channels: Vec<Channel>,
    pub ext: Vec<AbilityExt>,
    pub research: Vec<Research>,
    pub prereqs: Vec<Prereq>,
    pub damage_factors: Vec<DamageFactor>,
    pub props: Vec<Prop>,
    pub routes: Vec<Route>,
}

impl Catalog {
    pub fn name(&self, n: Name) -> &str {
        let a = n.offset as usize;
        let b = a + n.len as usize;
        std::str::from_utf8(&self.strs[a..b]).unwrap_or("")
    }

    pub fn unit_index(&self, name: &str) -> Option<usize> {
        self.units.iter().position(|u| self.name(u.name) == name)
    }

    pub fn item_index(&self, name: &str) -> Option<usize> {
        self.items.iter().position(|i| self.name(i.name) == name)
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], LoadError> {
        let buf: &'a [u8] = self.buf;
        let end = self.at.checked_add(n).ok_or(LoadError::Truncated(what))?;
        if end > buf.len() {
            return Err(LoadError::Truncated(what));
        }
        let s = &buf[self.at..end];
        self.at = end;
        Ok(s)
    }

    fn skip(&mut self, n: usize, what: &'static str) -> Result<(), LoadError> {
        self.take(n, what).map(|_| ())
    }

    fn u8(&mut self, what: &'static str) -> Result<u8, LoadError> {
        Ok(self.take(1, what)?[0])
    }

    fn u16(&mut self, what: &'static str) -> Result<u16, LoadError> {
        let b = self.take(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self, what: &'static str) -> Result<u32, LoadError> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self, what: &'static str) -> Result<i32, LoadError> {
        Ok(self.u32(what)? as i32)
    }

    fn name(&mut self, what: &'static str) -> Result<Name, LoadError> {
        Ok(Name { offset: self.u32(what)?, len: self.u16(what)? })
    }
}

fn valid_name(s: &[u8]) -> bool {
    !s.is_empty()
        && s[0].is_ascii_lowercase()
        && s.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn check_model(strs: &[u8], n: Name) -> Result<(), LoadError> {
    if n.len == 0 {
        return Ok(());
    }
    let a = n.offset as usize;
    let b = a + n.len as usize;
    let ok = b <= strs.len()
        && strs[a..b].iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_');
    if !ok {
        return Err(LoadError::Range("model name"));
    }
    Ok(())
}

fn check_name(strs: &[u8], n: Name) -> Result<(), LoadError> {
    let a = n.offset as usize;
    let b = a + n.len as usize;
    if b > strs.len() || !valid_name(&strs[a..b]) {
        return Err(LoadError::Range("name"));
    }
    Ok(())
}

fn effect_param_error(e: &Effect) -> Option<&'static str> {
    match e.kind {
        EFFECT_ISSUE_ORDER if !(0..=2).contains(&e.p0) || !(0..=1).contains(&e.p1) => {
            Some("issue_order order or point code")
        }
        EFFECT_REMOVE_BEHAVIOUR if e.p0 < 0 || e.p1 < 0 => Some("remove_behaviour kind or radius"),
        EFFECT_SHIELD_BONUS if e.p0 < 0 || e.p1 < 0 || e.p2 < 0 => Some("shield_bonus amount, duration or lock"),
        EFFECT_VITAL_FRACTION
            if !(0..=1).contains(&e.p0)
                || !(0..=65536).contains(&e.p1)
                || !(0..=1).contains(&e.p2)
                || !(0..=1).contains(&e.p3) =>
        {
            Some("vital_fraction vital, fraction, mode or target")
        }
        EFFECT_DAMAGE | EFFECT_HEAL
            if e.p0 < 0
                || e.p1 < 0
                || (e.kind == EFFECT_DAMAGE && !spell::spell_type_valid(e.p2))
                || (e.kind == EFFECT_HEAL && !(0..=2).contains(&e.p2)) =>
        {
            Some("damage or heal amount, radius or type")
        }
        EFFECT_BUFF if e.p0 < 0 || e.p1 < 0 => Some("buff kind or duration"),
        EFFECT_SLOW if e.p0 < 1 || !(0..=65536).contains(&e.p1) => Some("slow duration or multiplier"),
        k if EFFECT_STATUS_DURATION.contains(&k) && e.p0 < 1 => Some("status duration"),
        EFFECT_STAT if !(0..spell::STAT_COUNT as i32).contains(&e.p0) => Some("stat code"),
        k if k >= spell::FIRST_SPELL_KIND => spell::spell_effect_error(e),
        EFFECT_TIMED_SPAWN if e.p0 < 0 || e.p1 < 1 || e.p2 < 0 || e.p3 < 0 => Some("ward unit, lifetime, count or spacing"),
        EFFECT_CREATE_HEALER if e.p0 < 0 || e.p1 < 0 || e.p2 < 1 || e.p3 < 1 => {
            Some("create_healer amount, radius, period or lifetime")
        }
        _ => None,
    }
}

fn read_skill(sr: &mut Reader<'_>, effects: &[Effect], first: usize, count: usize) -> Result<Option<Skill>, LoadError> {
    let has = sr.u8("skill has")?;
    let max_rank = sr.u8("skill max rank")?;
    let ultimate = sr.u8("skill ultimate")?;
    sr.skip(5, "skill reserved")?;
    let mut skill = Skill::default();
    for table in [&mut skill.gates, &mut skill.damage, &mut skill.cooldown, &mut skill.energy] {
        for value in table.iter_mut() {
            *value = sr.i32("skill value")?;
        }
    }
    if has == 0 {
        if max_rank != 0 || ultimate != 0 || skill != Skill::default() {
            return Err(LoadError::Range("skill values without a skill tree"));
        }
        return Ok(None);
    }
    if has != 1 || max_rank == 0 || max_rank > SKILL_RANKS_U8 || ultimate > 1 {
        return Err(LoadError::Range("skill header"));
    }
    if ultimate == 1 && max_rank > ULTIMATE_RANKS {
        return Err(LoadError::Range("ultimate rank count"));
    }
    let ranks = max_rank as usize;
    for k in 0..SKILL_RANKS {
        if k >= ranks {
            if skill.gates[k] != 0 || skill.damage[k] != 0 || skill.cooldown[k] != 0 || skill.energy[k] != 0 {
                return Err(LoadError::Range("skill entry past max rank"));
            }
            continue;
        }
        let gate_ok = (NORMAL_GATE..=MAX_NORMAL_GATE).contains(&skill.gates[k])
            && (k == 0 || skill.gates[k] >= skill.gates[k - 1]);
        if !gate_ok {
            return Err(LoadError::Range("skill level gate"));
        }
        if skill.damage[k] < 0 || skill.cooldown[k] < 0 || skill.energy[k] < 0 {
            return Err(LoadError::Range("skill value negative"));
        }
    }
    let takes_amount = effects[first..first + count].iter().any(|e| EFFECT_AMOUNT_KINDS.contains(&e.kind));
    if !takes_amount && skill.damage.iter().any(|&d| d != 0) {
        return Err(LoadError::Range("skill damage without an amount effect"));
    }
    skill.ultimate = ultimate == 1;
    skill.max_rank = max_rank;
    Ok(Some(skill))
}

fn name_list(bytes: &[u8], (off, count): (usize, usize), what: &'static str) -> Result<Vec<String>, LoadError> {
    let body = bytes.get(off..off + count).ok_or(LoadError::Section(what))?;
    let mut names: Vec<String> = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let len = body[at] as usize;
        if len == 0 {
            return Err(LoadError::Section(what));
        }
        let text = body.get(at + 1..at + 1 + len).ok_or(LoadError::Section(what))?;
        let name = std::str::from_utf8(text).map_err(|_| LoadError::Section(what))?;
        if names.iter().any(|n| n == name) {
            return Err(LoadError::Section(what));
        }
        names.push(name.to_owned());
        at += 1 + len;
    }
    if names.is_empty() {
        return Err(LoadError::Section(what));
    }
    Ok(names)
}

pub fn parse(bytes: &[u8]) -> Result<(Catalog, Grid), LoadError> {
    let mut r = Reader { buf: bytes, at: 0 };
    if r.take(4, "magic")? != &MAGIC[..] {
        return Err(LoadError::BadMagic);
    }
    let version = r.u16("version")?;
    if version != VERSION {
        return Err(LoadError::BadVersion(version));
    }
    let header_len = r.u16("header length")?;
    let section_count = r.u32("section count")?;
    let total = r.u32("total length")?;
    if header_len as usize != HEADER_LEN || section_count as usize != SECTION_TAGS.len() || total as usize != bytes.len() {
        return Err(LoadError::BadLength { header: total, file: bytes.len() });
    }

    let mut sections = [(0usize, 0usize); 27];
    let mut expect = HEADER_LEN + SECTION_TAGS.len() * SECTION_ENTRY;
    for (k, tag) in SECTION_TAGS.iter().enumerate() {
        if r.take(4, "section tag")? != &tag[..] {
            return Err(LoadError::Section("tag order"));
        }
        let off = r.u32("section offset")? as usize;
        let count = r.u32("section count")? as usize;
        let rec = r.u32("record size")? as usize;
        if off != expect || rec != RECORD_SIZES[k] {
            return Err(LoadError::Section("body offset or record size"));
        }
        let body = count.checked_mul(rec).ok_or(LoadError::Section("body size"))?;
        expect = off.checked_add(body).ok_or(LoadError::Section("body size"))?;
        sections[k] = (off, count);
    }
    if expect != bytes.len() {
        return Err(LoadError::Section("bodies do not end at total length"));
    }
    let body = |k: usize| sections[k];

    let names = NameLists {
        stat_names: name_list(bytes, body(22), "SNAM")?,
        effect_kinds: name_list(bytes, body(23), "EKND")?,
        filter_names: name_list(bytes, body(24), "FNAM")?,
        mod_conds: name_list(bytes, body(25), "MCND")?,
        prop_kinds: name_list(bytes, body(26), "DKND")?,
    };
    if names.stat_names.len() != spell::STAT_COUNT {
        return Err(LoadError::Section("SNAM count differs from the engine's stat slots"));
    }

    let (so, sl) = body(0);
    let strs = bytes[so..so + sl].to_vec();

    let (eo, ec) = body(1);
    let mut er = Reader { buf: bytes, at: eo };
    let mut effects = Vec::with_capacity(ec);
    for _ in 0..ec {
        let kind = er.u16("effect kind")?;
        if kind as usize >= names.effect_kinds.len() {
            return Err(LoadError::Range("effect kind"));
        }
        er.skip(2, "effect reserved")?;
        let eff = Effect { kind, p0: er.i32("p0")?, p1: er.i32("p1")?, p2: er.i32("p2")?, p3: er.i32("p3")? };
        if let Some(why) = effect_param_error(&eff) {
            return Err(LoadError::Range(why));
        }
        effects.push(eff);
    }

    let (ao, ac) = body(2);
    let mut ar = Reader { buf: bytes, at: ao };
    let (sko, skc) = body(18);
    if skc != ac {
        return Err(LoadError::Section("skill count"));
    }
    let mut sr = Reader { buf: bytes, at: sko };
    let mut abilities = Vec::with_capacity(ac);
    for _ in 0..ac {
        let name = ar.name("ability name")?;
        let flags = ar.u16("ability flags")?;
        let cooldown = ar.i32("cooldown")?;
        let energy = ar.i32("energy")?;
        let target = ar.u8("target")?;
        let effect_count = ar.u8("effect count")?;
        let filter = ar.u16("target filter")?;
        let effect_first = ar.u32("effect first")?;
        let projectile_speed = ar.i32("projectile speed")?;
        let initial_cooldown = ar.i32("initial cooldown")?;
        if initial_cooldown < 0 {
            return Err(LoadError::Range("ability initial cooldown"));
        }
        check_name(&strs, name)?;
        if flags & !1 != 0 {
            return Err(LoadError::Range("ability flags reserved bit"));
        }
        if filter >> ABILITY_FILTER_BITS != 0 {
            return Err(LoadError::Range("ability filter bit out of range"));
        }
        if (flags & 1 != 0) != (projectile_speed > 0) {
            return Err(LoadError::Range("projectile flag disagrees with speed"));
        }
        if projectile_speed < 0 || target >= TARGET_CODES {
            return Err(LoadError::Range("ability speed or target code"));
        }
        if effect_first as usize + effect_count as usize > ec {
            return Err(LoadError::Range("effect run"));
        }
        let skill = read_skill(&mut sr, &effects, effect_first as usize, effect_count as usize)?;
        abilities.push(Ability {
            name,
            flags,
            cooldown,
            energy,
            target,
            effect_count,
            effect_first,
            projectile_speed,
            initial_cooldown,
            filter,
            skill,
        });
    }

    if effects.iter().any(|e| e.kind == EFFECT_USE_CALLDOWN && (e.p0 < 0 || e.p0 as usize >= abilities.len())) {
        return Err(LoadError::Range("use_calldown ability index"));
    }

    let (uo, uc) = body(3);
    let mut ur = Reader { buf: bytes, at: uo };
    let mut uabl = Vec::with_capacity(uc);
    for _ in 0..uc {
        let ai = ur.u16("ability ref")?;
        if ai as usize >= ac {
            return Err(LoadError::Range("UABL ability index"));
        }
        uabl.push(ai);
    }

    let (no, nc) = body(4);
    let mut nr = Reader { buf: bytes, at: no };
    let mut units = Vec::with_capacity(nc);
    for _ in 0..nc {
        let name = nr.name("unit name")?;
        let flags = nr.u16("unit flags")?;
        let health = nr.i32("health")?;
        let speed = nr.i32("speed")?;
        let radius = nr.i32("radius")?;
        let resource_a = nr.i32("resource_a")?;
        let gas = nr.i32("gas")?;
        let build_ticks = nr.i32("build time")?;
        let abil_first = nr.u32("first ability")?;
        let abil_count = nr.u16("ability count")?;
        let capacity = nr.u16("capacity")?;
        let filter = nr.u32("filter mask")?;
        let shield = nr.i32("shield")?;
        let armor = nr.i32("armor")?;
        let weapon_damage = nr.i32("weapon damage")?;
        let weapon_range = nr.i32("weapon range")?;
        let weapon_period = nr.i32("weapon period")?;
        let sight = nr.i32("sight")?;
        let product = nr.u16("product")?;
        let response = nr.u8("damage response")?;
        let resource_kind = nr.u8("resource kind")?;
        let harvest_amount = nr.i32("harvest amount")?;
        let model = nr.name("unit model")?;
        nr.skip(4, "unit reserved")?;
        if resource_kind >= RESOURCE_KINDS {
            return Err(LoadError::Range("resource kind code"));
        }
        if harvest_amount < 0 {
            return Err(LoadError::Range("harvest amount must be >= 0"));
        }
        check_name(&strs, name)?;
        check_model(&strs, model)?;
        if health <= 0 {
            return Err(LoadError::Range("health must be > 0"));
        }
        if flags & !1 != 0 {
            return Err(LoadError::Range("unit flags reserved bit"));
        }
        if shield < 0 || sight < 0 || speed < 0 || radius < 0 {
            return Err(LoadError::Range("negative unit size, speed or shield"));
        }
        if filter >> FILTER_BITS != 0 {
            return Err(LoadError::Range("filter mask bit out of range"));
        }
        if response >= RESPONSE_CODES {
            return Err(LoadError::Range("damage response code"));
        }
        if product != NO_INDEX && product as usize >= nc {
            return Err(LoadError::Range("product index"));
        }
        if flags & 1 == 0 && (weapon_damage != 0 || weapon_range != 0 || weapon_period != 0) {
            return Err(LoadError::Range("weapon fields set without weapon flag"));
        }
        if flags & 1 != 0 && weapon_period <= 0 {
            return Err(LoadError::Range("weapon period must be > 0"));
        }
        if abil_first as usize + abil_count as usize > uabl.len() {
            return Err(LoadError::Range("UABL run"));
        }
        units.push(Unit {
            name,
            model,
            flags,
            health,
            speed,
            radius,
            resource_a,
            gas,
            build_ticks,
            abil_first,
            abil_count,
            capacity,
            filter,
            shield,
            armor,
            weapon_damage,
            weapon_range,
            weapon_period,
            sight,
            product,
            response,
            resource_kind,
            harvest_amount,
        });
    }

    let (bo, bc) = body(5);
    let mut br = Reader { buf: bytes, at: bo };
    let mut behaviours = Vec::with_capacity(bc);
    for _ in 0..bc {
        let name = br.name("behaviour name")?;
        let trigger = br.u8("trigger")?;
        let action = br.u8("action")?;
        let param = br.i32("param")?;
        let ability = br.u16("ability index")?;
        br.skip(2, "behaviour reserved")?;
        check_name(&strs, name)?;
        if trigger >= TRIGGER_CODES || action >= ACTION_CODES {
            return Err(LoadError::Range("trigger or action code"));
        }
        if action == ACTION_FLEE {
            return Err(LoadError::Range("behaviour action flee is not implemented"));
        }
        if action == 2 && ability == NO_INDEX {
            return Err(LoadError::Range("use_ability needs an ability"));
        }
        if ability != NO_INDEX && ability as usize >= ac {
            return Err(LoadError::Range("behaviour ability index"));
        }
        behaviours.push(Behaviour { name, trigger, action, param, ability });
    }

    let (go, gl) = body(16);
    if gl < GRID_HEADER {
        return Err(LoadError::Truncated("GRID header"));
    }
    let mut gr = Reader { buf: bytes, at: go };
    let w = gr.u32("grid width")? as usize;
    let h = gr.u32("grid height")? as usize;
    let cell_milli = gr.i32("cell size")?;
    let height_step = gr.i32("height step")?;
    if height_step < 1 {
        return Err(LoadError::Range("height step must be >= 1"));
    }
    if w < 1 || h < 1 {
        return Err(LoadError::Range("grid size must be >= 1"));
    }
    if cell_milli != CELL_MILLI {
        return Err(LoadError::Range("cell size must be 1000 milli-units"));
    }
    let cells = w.checked_mul(h).ok_or(LoadError::Range("grid size"))?;
    if cells.checked_mul(3).and_then(|n| n.checked_add(GRID_HEADER)) != Some(gl) {
        return Err(LoadError::Range("GRID body length is not 16 + 3*w*h"));
    }
    let flags = gr.take(w * h, "grid cells")?.to_vec();
    if flags.iter().any(|&c| c & !CELL_BITS != 0) {
        return Err(LoadError::Range("grid cell bits outside 0b111 (blocked, cliff, ramp)"));
    }
    let heights = gr.take(w * h, "grid heights")?.to_vec();
    let tiles = gr.take(w * h, "grid tiles")?.to_vec();
    let grid = Grid { w, h, flags, heights, tiles, height_step };

    let diagonal2 = (w as i64 * CELL_MILLI as i64).pow(2) + (h as i64 * CELL_MILLI as i64).pow(2);
    if effects.iter().any(|e| e.kind == EFFECT_MOVE && (e.p0 <= 0 || (e.p0 as i64).pow(2) > diagonal2)) {
        return Err(LoadError::Range("move cap outside 1..=grid diagonal"));
    }

    let (po, pc) = body(6);
    let mut pr = Reader { buf: bytes, at: po };
    let mut placements = Vec::with_capacity(pc);
    let mut starts: Vec<Start> = Vec::new();
    for _ in 0..pc {
        let unit = pr.u16("placement unit")? as usize;
        let player = pr.u16("placement player")?;
        let x = pr.i32("placement x")?;
        let y = pr.i32("placement y")?;
        let flags = pr.u32("placement flags")?;
        if flags & !(PLACE_START | PLACE_TEAM | PLACE_TEAM_MASK | PLACE_TURN_MASK) != 0 {
            return Err(LoadError::Range("placement flags outside the start, team and facing bits"));
        }
        let turn = ((flags & PLACE_TURN_MASK) >> PLACE_TURN_SHIFT) as u16;
        if turn >= FULL_CIRCLE_DEG || (turn != 0 && flags & PLACE_START != 0) {
            return Err(LoadError::Range("placement facing"));
        }
        if x < 0 || y < 0 || x as i64 >= w as i64 * CELL_MILLI as i64 || y as i64 >= h as i64 * CELL_MILLI as i64 {
            return Err(LoadError::Range("placement outside the grid"));
        }
        let (x, y) = (fixed::from_milli(x), fixed::from_milli(y));
        if flags & PLACE_START != 0 {
            if unit != NO_INDEX_U32 || player > 15 {
                return Err(LoadError::Range("start record needs unit 0xFFFF and player 0..=15"));
            }
            if starts.iter().any(|s| s.player == player as u8) {
                return Err(LoadError::Range("two start records for one player"));
            }
            let team = if flags & PLACE_TEAM != 0 {
                ((flags & PLACE_TEAM_MASK) >> PLACE_TEAM_SHIFT) as usize
            } else {
                player as usize
            };
            if team >= MAX_PLAYERS {
                return Err(LoadError::Range("start team outside 0..MAX_PLAYERS"));
            }
            starts.push(Start { player: player as u8, team: team as u8, x, y });
            continue;
        }
        if unit >= units.len() || (player > 15 && player != NO_INDEX) {
            return Err(LoadError::Range("placement unit or player"));
        }
        let owner = if player == NO_INDEX { NEUTRAL_PLAYER } else { player as u8 };
        let facing = (DEFAULT_FACING_DEG + turn) % FULL_CIRCLE_DEG;
        placements.push(Placement { unit, player: owner, x, y, facing });
    }

    let (ro, rc) = body(7);
    if rc != units.len() {
        return Err(LoadError::Range("REGN count is not the UNIT count"));
    }
    let mut rr = Reader { buf: bytes, at: ro };
    let mut regen = Vec::with_capacity(rc);
    for _ in 0..rc {
        let shield_per_tick = rr.i32("regen shield")?;
        let delay = rr.i32("regen delay")?;
        let hp_per_tick = rr.i32("regen health")?;
        if shield_per_tick < 0 || delay < 0 || hp_per_tick < 0 {
            return Err(LoadError::Range("regeneration below zero"));
        }
        regen.push(Regen { shield_per_tick, delay, hp_per_tick });
    }

    let (lo, lc) = body(8);
    if lc != LIMT_COUNT {
        return Err(LoadError::Range("LIMT count is not 1"));
    }
    let limit = Reader { buf: bytes, at: lo }.u32("cell unit limit")?;

    let (eco, ecn) = body(9);
    if ecn != 1 {
        return Err(LoadError::Range("ECON count is not 1"));
    }
    let econ = {
        let mut er = Reader { buf: bytes, at: eco };
        let workers_per_mineral = er.u8("econ mineral saturation")?;
        let workers_per_extractor = er.u8("econ gas saturation")?;
        let patches_per_base = er.u8("econ mineral patches")?;
        let extractors_per_base = er.u8("econ extractors")?;
        let gas_per_trip = er.i32("econ gas per trip")?;
        let opening_resource_a = er.i32("econ opening resource_a")?;
        let opening_gas = er.i32("econ opening gas")?;
        let opening_workers = er.u16("econ opening workers")?;
        let capacity_base = er.u16("econ capacity base")?;
        let capacity_max = er.u16("econ capacity max")?;
        er.skip(2, "econ reserved")?;
        let resource_a_per_patch = er.i32("econ resource_a per patch")?;
        let gas_per_geyser = er.i32("econ gas per geyser")?;
        if workers_per_mineral < 1
            || workers_per_extractor < 1
            || gas_per_trip < 0
            || opening_resource_a < 0
            || opening_gas < 0
            || resource_a_per_patch < 0
            || gas_per_geyser < 0
        {
            return Err(LoadError::Range("economy value outside its table"));
        }
        Econ {
            workers_per_mineral,
            workers_per_extractor,
            patches_per_base,
            extractors_per_base,
            gas_per_trip,
            opening_resource_a,
            opening_gas,
            opening_workers,
            capacity_base,
            capacity_max,
            resource_a_per_patch,
            gas_per_geyser,
        }
    };

    let (to, tc) = body(21);
    if tc != 1 {
        return Err(LoadError::Range("TUNE count is not 1"));
    }
    let tune = {
        let mut tr = Reader { buf: bytes, at: to };
        let structure_scan_cells = tr.u8("tune structure scan cells")?;
        let teleport_ring_points = tr.u8("tune teleport ring points")?;
        let teleport_ring_steps = tr.u8("tune teleport ring steps")?;
        tr.skip(1, "tune reserved")?;
        let mut mask = [0u8; 8];
        mask.copy_from_slice(tr.take(8, "tune best only")?);
        let best_only = u64::from_le_bytes(mask);
        let mut xp_curve = Vec::with_capacity(XP_CURVE_LEN);
        for _ in 0..XP_CURVE_LEN {
            xp_curve.push(tr.u32("tune xp threshold")?);
        }
        if structure_scan_cells > STRUCTURE_SCAN_MAX_CELLS {
            return Err(LoadError::Range("tune structure scan cells above its maximum"));
        }
        if teleport_ring_points == 0 || teleport_ring_points > TELEPORT_RING_MAX_POINTS {
            return Err(LoadError::Range("tune teleport ring points outside 1..=8"));
        }
        if teleport_ring_steps == 0 {
            return Err(LoadError::Range("tune teleport ring steps is 0"));
        }
        if best_only >> ITEM_STAT_COUNT != 0 {
            return Err(LoadError::Range("tune best-only mask names a stat past the item stats"));
        }
        if !xp_curve.windows(2).all(|w| w[0] <= w[1]) {
            return Err(LoadError::Range("tune xp curve is not nondecreasing"));
        }
        Tune { structure_scan_cells, teleport_ring_points, teleport_ring_steps, best_only, xp_curve }
    };

    let (xo, xc) = body(10);
    if xc != units.len() {
        return Err(LoadError::Range("UEXT count is not the UNIT count"));
    }
    let mut xr = Reader { buf: bytes, at: xo };
    let mut unit_ext = Vec::with_capacity(xc);
    for _ in 0..xc {
        let capacity_provided = xr.u16("ext capacity")?;
        let transport = xr.u16("ext transport")?;
        let size = xr.u8("ext size")?;
        let damage_type = xr.u8("ext damage type")?;
        let cloak = xr.u8("ext cloak")?;
        xr.skip(1, "ext reserved")?;
        let detector_radius = xr.i32("ext detector radius")?;
        let miss_chance = xr.i32("ext miss chance")?;
        let burrow_ticks = xr.i32("ext burrow time")?;
        let rally_x = xr.i32("ext rally x")?;
        let rally_y = xr.i32("ext rally y")?;
        let bounty = xr.i32("ext bounty")?;
        let deny_pct = xr.u8("ext deny pct")?;
        let deny_xp_pct = xr.u8("ext deny xp pct")?;
        let flags = xr.u8("ext flags")?;
        xr.skip(1, "ext reserved 2")?;
        let xp_bounty = xr.i32("ext xp bounty")?;
        let assist_radius = xr.i32("ext assist radius")?;
        let acquire = xr.u32("ext acquire")?;
        let night_sight = xr.i32("ext night sight")?;
        let attack_point = xr.u16("ext attack point")?;
        let missile_speed = xr.u16("ext missile speed")?;
        let bounty_min = xr.i32("ext bounty min")?;
        let bounty_max = xr.i32("ext bounty max")?;
        let attack_backswing = xr.u16("ext attack backswing")?;
        let missile_flags = xr.u8("ext missile flags")?;
        let missile_arc = xr.u8("ext missile arc")?;
        if missile_flags > 1 {
            return Err(LoadError::Range("unit extension missile flags"));
        }
        if bounty_min < 0 || bounty_max < bounty_min {
            return Err(LoadError::Range("unit bounty range is negative or inverted"));
        }
        if size >= SIZE_CATEGORY_COUNT
            || damage_type >= DAMAGE_TYPE_COUNT
            || cloak > 0b111
            || !(0..=65536).contains(&miss_chance)
            || burrow_ticks < 0
            || bounty < 0
        {
            return Err(LoadError::Range("unit extension outside its table"));
        }
        if deny_pct > 100 || deny_xp_pct > 100 || flags > 7 || xp_bounty < 0 || assist_radius < 0 || night_sight < 0 {
            return Err(LoadError::Range("unit extension deny or xp outside its table"));
        }
        unit_ext.push(UnitExt {
            capacity_provided,
            transport,
            size,
            damage_type,
            cloak,
            detector_radius,
            miss_chance,
            burrow_ticks,
            rally_x,
            rally_y,
            bounty,
            deny_pct,
            deny_xp_pct,
            player_controlled: flags & 1 != 0,
            melee: flags & 2 != 0,
            form: flags & 4 != 0,
            xp_bounty,
            assist_radius,
            acquire,
            night_sight,
            attack_point,
            missile_speed,
            bounty_min,
            bounty_max,
            attack_backswing,
            missile_homing: missile_flags & 1 != 0,
            missile_arc,
        });
    }

    let (ach, achn) = body(11);
    if achn != abilities.len() {
        return Err(LoadError::Range("ACHN count is not the ABIL count"));
    }
    let mut cr = Reader { buf: bytes, at: ach };
    let mut channels = Vec::with_capacity(achn);
    for _ in 0..achn {
        let flags = cr.u16("channel flags")?;
        cr.skip(2, "channel reserved")?;
        let duration = cr.i32("channel duration")?;
        let channelled = flags & 1 == 1;
        if flags & !1 != 0 || duration < 0 || (channelled && duration < 1) || (!channelled && duration != 0) {
            return Err(LoadError::Range("channel record outside its table"));
        }
        channels.push(Channel { channelled, duration });
    }

    let routes = waypoints::parse_waypoints(bytes, body(20), w, h, &grid.flags)?;
    let ext = spell::parse_ext(bytes, body(19), &abilities, &effects)?;

    let (rso, rsc) = body(12);
    let mut rsr = Reader { buf: bytes, at: rso };
    let mut research = Vec::with_capacity(rsc);
    for _ in 0..rsc {
        let name = rsr.name("research name")?;
        let building = rsr.u16("research building")?;
        let time = rsr.i32("research time")?;
        let resource_a = rsr.i32("research resource_a")?;
        let gas = rsr.i32("research gas")?;
        let effect = rsr.u32("research effect")?;
        let applies_mask = rsr.u32("research applies-to")?;
        rsr.skip(4, "research reserved")?;
        if name.offset as usize + name.len as usize > strs.len()
            || building as usize >= units.len()
            || effect as usize >= effects.len()
        {
            return Err(LoadError::Range("research name, building or effect index"));
        }
        research.push(Research { name, building, time, resource_a, gas, effect, applies_mask, to_new: false });
    }

    let (pqo, pqc) = body(13);
    let mut pqr = Reader { buf: bytes, at: pqo };
    let mut prereqs = Vec::with_capacity(pqc);
    for _ in 0..pqc {
        let target_kind = pqr.u8("prereq target kind")?;
        let requirement_kind = pqr.u8("prereq requirement kind")?;
        let target = pqr.u16("prereq target")?;
        let requirement = pqr.u16("prereq requirement")?;
        pqr.skip(2, "prereq reserved")?;
        if target_kind > 1 || requirement_kind > 1 {
            return Err(LoadError::Range("prerequisite kind above 1"));
        }
        let target_ok = if target_kind == 0 { (target as usize) < units.len() } else { (target as usize) < research.len() };
        let req_ok = if requirement_kind == 0 {
            (requirement as usize) < units.len()
        } else {
            (requirement as usize) < research.len()
        };
        if !target_ok || !req_ok {
            return Err(LoadError::Range("prerequisite index past its section"));
        }
        prereqs.push(Prereq { target_kind, requirement_kind, target, requirement });
    }

    let (dmo, dmc) = body(14);
    let mut dmr = Reader { buf: bytes, at: dmo };
    let mut damage_factors = Vec::with_capacity(dmc);
    for _ in 0..dmc {
        let damage_type = dmr.u8("factor damage type")?;
        let size = dmr.u8("factor size")?;
        dmr.skip(2, "factor reserved")?;
        let factor = dmr.i32("factor")?;
        if damage_type >= DAMAGE_TYPE_COUNT || size >= SIZE_CATEGORY_COUNT || factor < 0 {
            return Err(LoadError::Range("damage factor outside its table"));
        }
        damage_factors.push(DamageFactor { damage_type, size, factor });
    }

    let (dd, ddc) = body(15);
    let mut ddr = Reader { buf: bytes, at: dd };
    let mut props: Vec<Prop> = Vec::with_capacity(ddc);
    for _ in 0..ddc {
        let id = ddr.u32("prop id")?;
        let kind = ddr.u16("prop kind")?;
        ddr.skip(2, "prop reserved")?;
        let x = ddr.i32("prop x")?;
        let y = ddr.i32("prop y")?;
        let rotation = ddr.i32("prop rotation")?;
        let scale = ddr.i32("prop scale")?;
        if kind as usize >= names.prop_kinds.len()
            || !(0..1000).contains(&rotation)
            || !(1..=100000).contains(&scale)
            || x < 0
            || y < 0
            || x as i64 >= w as i64 * CELL_MILLI as i64
            || y as i64 >= h as i64 * CELL_MILLI as i64
        {
            return Err(LoadError::Range("prop outside its table"));
        }
        if props.iter().any(|d| d.id == id) {
            return Err(LoadError::Range("prop id repeats"));
        }
        props.push(Prop { id, kind, x, y, rotation, scale });
    }

    let (io, ic) = body(17);
    let mut ir = Reader { buf: bytes, at: io };
    let mut items: Vec<Item> = Vec::with_capacity(ic);
    for _ in 0..ic {
        let name = ir.name("item name")?;
        let flags = ir.u16("item flags")?;
        let cost = ir.i32("item cost")?;
        let ability = ir.u16("item ability")?;
        let tier = ir.u8("item tier")?;
        let tags = ir.u8("item tags")?;
        let mut components = [NO_INDEX; ITEM_COMPONENTS];
        for c in components.iter_mut() {
            *c = ir.u16("item component")?;
        }
        let charges = ir.u16("item charges")?;
        let stack_max = ir.u16("item stack")?;
        let stock_max = ir.u8("item stock max")?;
        let stock_initial = ir.u8("item stock initial")?;
        let stock_time_s = ir.u16("item stock time")?;
        let stock_start_s = ir.u16("item stock start")?;
        let aura = ir.u16("item aura")?;
        let mut stats = [0i32; ITEM_STAT_COUNT];
        for v in stats.iter_mut() {
            *v = ir.i32("item stat")?;
        }
        let item = Item {
            name,
            cost,
            stats,
            ability,
            aura,
            components,
            flags,
            tier,
            tags,
            charges,
            stack_max,
            stock_max,
            stock_initial,
            stock_time_s,
            stock_start_s,
        };
        let ability_ok = item.ability == NO_INDEX || (item.ability as usize) < abilities.len();
        let aura_ok = item.aura == NO_INDEX || (item.aura as usize) < abilities.len();
        let mut component_cost = 0i64;
        let components_ok = item.components.iter().all(|&c| {
            if c == NO_INDEX {
                return true;
            }
            match items.get(c as usize) {
                Some(part) => {
                    component_cost += i64::from(part.cost);
                    true
                }
                None => false,
            }
        });
        if item.cost < 0
            || item.flags & !ITEM_FLAG_MASK != 0
            || item.tier > NEUTRAL_TIERS
            || item.stock_initial > item.stock_max
            || !ability_ok
            || !aura_ok
            || !components_ok
            || component_cost > i64::from(item.cost)
        {
            return Err(LoadError::Range("item outside its table"));
        }
        items.push(item);
    }

    Ok((
        Catalog {
            names,
            strs,
            items,
            effects,
            abilities,
            uabl,
            units,
            behaviours,
            placements,
            regen,
            limit,
            starts,
            econ,
            tune,
            unit_ext,
            channels,
            ext,
            research,
            prereqs,
            damage_factors,
            props,
            routes,
        },
        grid,
    ))
}
