use replay::duel::MAX_UNITS;
use replay::{Recording, Replayer};
use sim::Sim;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

const IMAGE: &[u8] = include_bytes!("../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../../testdata/duel-routes/duel-routes.replay");
const STRESS_IMAGE: &[u8] = include_bytes!("../../testdata/stress-routes/stress-routes.osdt");
const STRESS_RULES: &str = include_str!("../../testdata/stress-routes/attr_rules.txt");
const STRESS_REPLAY: &str = include_str!("../../testdata/stress-routes/stress-routes.replay");
const STRESS_MAX_UNITS: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Rec {
    id: u16,
    x: i16,
    y: i16,
    hp: u8,
    owner: u8,
}

impl Rec {
    fn bytes(self) -> [u8; 8] {
        let [a, b] = self.id.to_le_bytes();
        let [c, d] = self.x.to_le_bytes();
        let [e, f] = self.y.to_le_bytes();
        [a, b, c, d, e, f, self.hp, self.owner]
    }

    fn from_bytes(b: &[u8]) -> Rec {
        Rec {
            id: u16::from_le_bytes([b[0], b[1]]),
            x: i16::from_le_bytes([b[2], b[3]]),
            y: i16::from_le_bytes([b[4], b[5]]),
            hp: b[6],
            owner: b[7],
        }
    }
}

fn quant(v: i32) -> i16 {
    (v >> 13).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

fn fnv(recs: impl Iterator<Item = Rec>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for r in recs {
        for byte in r.bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn get_varint(b: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut v: u64 = 0;
    let mut shift = 0;
    loop {
        let byte = *b.get(*at).ok_or("truncated varint")?;
        *at += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(v);
        }
        shift += 7;
        if shift > 63 {
            return Err("varint too long".to_owned());
        }
    }
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unzigzag(u: u64) -> i64 {
    ((u >> 1) as i64) ^ -((u & 1) as i64)
}

fn encode(prev: &[Rec], cur: &[Rec]) -> Vec<u8> {
    let (up, rm) = diff(prev, cur);
    let mut out = Vec::with_capacity(8 + up.len() * 6 + rm.len() * 2);
    put_varint(&mut out, up.len() as u64);
    put_varint(&mut out, rm.len() as u64);
    let mut last = 0u64;
    for r in &up {
        let base = match prev.binary_search_by_key(&r.id, |p| p.id) {
            Ok(i) => prev[i],
            Err(_) => Rec { id: r.id, x: 0, y: 0, hp: 0, owner: 0 },
        };
        put_varint(&mut out, u64::from(r.id) - last);
        last = u64::from(r.id);
        let mut mask = 0u8;
        if r.x != base.x {
            mask |= 1;
        }
        if r.y != base.y {
            mask |= 2;
        }
        if r.hp != base.hp {
            mask |= 4;
        }
        if r.owner != base.owner {
            mask |= 8;
        }
        out.push(mask);
        if mask & 1 != 0 {
            put_varint(&mut out, zigzag(i64::from(r.x) - i64::from(base.x)));
        }
        if mask & 2 != 0 {
            put_varint(&mut out, zigzag(i64::from(r.y) - i64::from(base.y)));
        }
        if mask & 4 != 0 {
            out.push(r.hp);
        }
        if mask & 8 != 0 {
            out.push(r.owner);
        }
    }
    let mut last = 0u64;
    for id in &rm {
        put_varint(&mut out, u64::from(*id) - last);
        last = u64::from(*id);
    }
    out
}

fn diff(prev: &[Rec], cur: &[Rec]) -> (Vec<Rec>, Vec<u16>) {
    let mut up = Vec::new();
    let mut rm = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < prev.len() || j < cur.len() {
        match (prev.get(i), cur.get(j)) {
            (Some(p), Some(c)) if p.id == c.id => {
                if p != c {
                    up.push(*c);
                }
                i += 1;
                j += 1;
            }
            (Some(p), Some(c)) if p.id < c.id => {
                rm.push(p.id);
                i += 1;
            }
            (Some(_), Some(c)) => {
                up.push(*c);
                j += 1;
            }
            (Some(p), None) => {
                rm.push(p.id);
                i += 1;
            }
            (None, Some(c)) => {
                up.push(*c);
                j += 1;
            }
            (None, None) => break,
        }
    }
    (up, rm)
}

#[wasm_bindgen]
pub struct Mirror {
    recs: BTreeMap<u16, Rec>,
}

#[wasm_bindgen]
impl Mirror {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Mirror {
        Mirror { recs: BTreeMap::new() }
    }

    pub fn reset(&mut self) {
        self.recs.clear();
    }

    pub fn apply(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        let fail = |e: String| JsValue::from_str(&e);
        let mut at = 0usize;
        let n_up = get_varint(bytes, &mut at).map_err(fail)?;
        let n_rm = get_varint(bytes, &mut at).map_err(fail)?;
        let mut id = 0u64;
        for _ in 0..n_up {
            id += get_varint(bytes, &mut at).map_err(fail)?;
            let key = u16::try_from(id).map_err(|_| JsValue::from_str("unit id out of range"))?;
            let mut r = self.recs.get(&key).copied().unwrap_or(Rec { id: key, x: 0, y: 0, hp: 0, owner: 0 });
            let mask = *bytes.get(at).ok_or_else(|| JsValue::from_str("truncated mask"))?;
            at += 1;
            if mask & 1 != 0 {
                let d = unzigzag(get_varint(bytes, &mut at).map_err(fail)?);
                r.x = (i64::from(r.x) + d) as i16;
            }
            if mask & 2 != 0 {
                let d = unzigzag(get_varint(bytes, &mut at).map_err(fail)?);
                r.y = (i64::from(r.y) + d) as i16;
            }
            if mask & 4 != 0 {
                r.hp = *bytes.get(at).ok_or_else(|| JsValue::from_str("truncated hp"))?;
                at += 1;
            }
            if mask & 8 != 0 {
                r.owner = *bytes.get(at).ok_or_else(|| JsValue::from_str("truncated owner"))?;
                at += 1;
            }
            self.recs.insert(key, r);
        }
        let mut id = 0u64;
        for _ in 0..n_rm {
            id += get_varint(bytes, &mut at).map_err(fail)?;
            let key = u16::try_from(id).map_err(|_| JsValue::from_str("unit id out of range"))?;
            self.recs.remove(&key);
        }
        if at != bytes.len() {
            return Err(JsValue::from_str("trailing bytes in delta"));
        }
        Ok(())
    }

    pub fn hash(&self) -> u64 {
        fnv(self.recs.values().copied())
    }
}

#[wasm_bindgen]
pub struct Duel {
    sim: Sim,
    player: Option<Replayer>,
    views: Vec<Vec<Rec>>,
    hashes: Vec<u64>,
}

fn duel(sim: Sim, player: Option<Replayer>) -> Duel {
    Duel { sim, player, views: Vec::new(), hashes: Vec::new() }
}

fn start() -> Result<Sim, JsValue> {
    let mut sim = sim::load(IMAGE, MAX_UNITS).map_err(|e| JsValue::from_str(&format!("load: {e:?}")))?;
    if !sim.set_attr_rules_text(RULES) {
        return Err(JsValue::from_str("the duel-routes rules text is refused"));
    }
    Ok(sim)
}

impl Duel {
    fn current(&self, seat: u8) -> Vec<Rec> {
        (0..self.sim.count())
            .filter(|&i| self.sim.alive(i) && self.sim.visible(seat, i))
            .map(|i| {
                let (x, y) = self.sim.position_fixed(i);
                Rec {
                    id: i as u16,
                    x: quant(x),
                    y: quant(y),
                    hp: self.sim.hp(i).clamp(0, 255) as u8,
                    owner: self.sim.player(i) as u8,
                }
            })
            .collect()
    }
}

#[wasm_bindgen]
impl Duel {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Duel, JsValue> {
        let sim = start()?;
        let recording = Recording::parse(REPLAY).map_err(|e| JsValue::from_str(&format!("parse: {e:?}")))?;
        let player = Replayer::new(recording, &sim).map_err(|e| JsValue::from_str(&format!("start: {e:?}")))?;
        Ok(duel(sim, Some(player)))
    }

    pub fn stress() -> Result<Duel, JsValue> {
        let mut sim = sim::load(STRESS_IMAGE, STRESS_MAX_UNITS).map_err(|e| JsValue::from_str(&format!("load: {e:?}")))?;
        if !sim.set_attr_rules_text(STRESS_RULES) {
            return Err(JsValue::from_str("the stress-routes rules text is refused"));
        }
        let recording = Recording::parse(STRESS_REPLAY).map_err(|e| JsValue::from_str(&format!("parse: {e:?}")))?;
        let player = Replayer::new(recording, &sim).map_err(|e| JsValue::from_str(&format!("start: {e:?}")))?;
        Ok(duel(sim, Some(player)))
    }

    pub fn live() -> Result<Duel, JsValue> {
        Ok(duel(start()?, None))
    }

    pub fn step(&mut self) -> Result<(), JsValue> {
        let tick = self.sim.ticks();
        match self.player.as_mut() {
            Some(player) => player.step(&mut self.sim).map_err(|e| JsValue::from_str(&format!("tick {tick}: {e:?}"))),
            None => Err(JsValue::from_str("a live duel steps with advance()")),
        }
    }

    pub fn advance(&mut self) {
        self.sim.tick();
    }

    pub fn apply(&mut self, unit: u32, kind: u8, x: i32, y: i32) -> bool {
        self.sim.issue_order_kind(unit as usize, kind, x, y).is_ok()
    }

    pub fn owner(&self, unit: u32) -> i32 {
        let i = unit as usize;
        if i < self.sim.count() && self.sim.alive(i) { i32::from(self.sim.player(i)) } else { -1 }
    }

    pub fn units(&self, player: u8) -> Vec<u32> {
        (0..self.sim.count()).filter(|&i| self.sim.alive(i) && self.sim.player(i) == player).map(|i| i as u32).collect()
    }

    pub fn position(&self, unit: u32) -> Vec<i32> {
        let (x, y) = self.sim.position_fixed(unit as usize);
        vec![x, y]
    }

    pub fn tick(&self) -> u32 {
        self.sim.ticks()
    }

    pub fn hash(&self) -> String {
        format!("{:016x}", self.sim.state_hash())
    }

    pub fn seat_delta(&mut self, seat: u8) -> Vec<u8> {
        let cur = self.current(seat);
        let slot = usize::from(seat);
        if self.views.len() <= slot {
            self.views.resize(slot + 1, Vec::new());
            self.hashes.resize(slot + 1, 0);
        }
        self.hashes[slot] = fnv(cur.iter().copied());
        let bytes = encode(&self.views[slot], &cur);
        self.views[slot] = cur;
        bytes
    }

    pub fn last_hash(&self, seat: u8) -> u64 {
        self.hashes.get(usize::from(seat)).copied().unwrap_or(0)
    }

    pub fn seat_full(&self, seat: u8) -> Vec<u8> {
        encode(&[], &self.current(seat))
    }

    pub fn seat_hash(&self, seat: u8) -> u64 {
        fnv(self.current(seat).into_iter())
    }
}
