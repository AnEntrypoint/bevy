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

fn encode(upserts: &[Rec], removes: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + upserts.len() * 8 + removes.len() * 2);
    out.extend_from_slice(&(upserts.len() as u32).to_le_bytes());
    out.extend_from_slice(&(removes.len() as u32).to_le_bytes());
    for r in upserts {
        out.extend_from_slice(&r.bytes());
    }
    for id in removes {
        out.extend_from_slice(&id.to_le_bytes());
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
        if bytes.len() < 8 {
            return Err(JsValue::from_str("short delta"));
        }
        let up = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let rm = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        if bytes.len() != 8 + up * 8 + rm * 2 {
            return Err(JsValue::from_str("delta length mismatch"));
        }
        let mut at = 8;
        for _ in 0..up {
            let r = Rec::from_bytes(&bytes[at..at + 8]);
            self.recs.insert(r.id, r);
            at += 8;
        }
        for _ in 0..rm {
            self.recs.remove(&u16::from_le_bytes([bytes[at], bytes[at + 1]]));
            at += 2;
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
}

fn duel(sim: Sim, player: Option<Replayer>) -> Duel {
    Duel { sim, player, views: Vec::new() }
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
        }
        let (up, rm) = diff(&self.views[slot], &cur);
        self.views[slot] = cur;
        encode(&up, &rm)
    }

    pub fn seat_full(&self, seat: u8) -> Vec<u8> {
        encode(&self.current(seat), &[])
    }

    pub fn seat_hash(&self, seat: u8) -> u64 {
        fnv(self.current(seat).into_iter())
    }
}
