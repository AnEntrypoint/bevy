use std::collections::BTreeMap;

use replay::Command;
use sim::Sim;

const GATHER_TICKS: i64 = 32;
const DEPOSIT_TICKS: i64 = 8;
const ARRIVE_SLACK: i64 = 32768;
const SCAN_BUDGET: i64 = 64;
const PLAYERS: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Seek,
    Gather,
    Return,
    Deposit,
}

#[derive(Clone, Copy, Debug)]
struct Trip {
    state: State,
    target: i64,
    timer: i64,
    carry: i64,
    gas: bool,
    dx: Option<i64>,
    dy: Option<i64>,
}

impl Trip {
    fn fresh() -> Self {
        Self { state: State::Seek, target: -1, timer: 0, carry: 0, gas: false, dx: None, dy: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queued {
    Remove(usize),
    AddGold { player: u8, amount: i64 },
    AddGas { player: u8, amount: i64 },
}

struct Resource {
    id: usize,
    gas: bool,
    x: i64,
    y: i64,
    r: i64,
    gone: bool,
}

struct Base {
    id: usize,
    x: i64,
    y: i64,
}

struct Structure {
    x: i64,
    y: i64,
    r: i64,
}

#[derive(Default)]
struct Survey {
    workers: Vec<usize>,
    res: Vec<Resource>,
    by_id: BTreeMap<usize, usize>,
    bases: BTreeMap<u8, Vec<Base>>,
    structs: BTreeMap<u8, Vec<Structure>>,
}

struct Env<'a> {
    sim: &'a mut Sim,
    out: &'a mut Vec<Command>,
    queued: &'a mut Vec<Queued>,
}

#[derive(Default)]
pub struct Harvest {
    trips: BTreeMap<usize, Trip>,
    pub queued: Vec<Queued>,
}

impl Harvest {
    pub fn on_tick(&mut self, sim: &mut Sim, out: &mut Vec<Command>) {
        let mut survey = survey(sim);
        let mut kept = BTreeMap::new();
        for &u in &survey.workers {
            kept.insert(u, self.trips.get(&u).copied().unwrap_or_else(Trip::fresh));
        }
        self.trips = kept;
        let mut scan = SCAN_BUDGET;
        for u in survey.workers.clone() {
            let mut t = self.trips[&u];
            let mut env = Env { sim: &mut *sim, out: &mut *out, queued: &mut self.queued };
            step(&mut env, &mut survey, &self.trips, &mut scan, u, &mut t);
            self.trips.insert(u, t);
        }
    }
}

fn position(sim: &Sim, u: usize) -> (i64, i64) {
    let (x, y) = sim.position_fixed(u);
    (i64::from(x), i64::from(y))
}

fn radius(sim: &Sim, u: usize) -> i64 {
    i64::from(sim.radius_fixed(u))
}

fn dist2(ax: i64, ay: i64, bx: i64, by: i64) -> i64 {
    let dx = ax.wrapping_sub(bx);
    let dy = ay.wrapping_sub(by);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

fn arrived(sim: &Sim, i: usize, j: usize) -> bool {
    let (ix, iy) = position(sim, i);
    let (jx, jy) = position(sim, j);
    let reach = radius(sim, i).wrapping_add(radius(sim, j)).wrapping_add(ARRIVE_SLACK);
    dist2(ix, iy, jx, jy) <= reach.wrapping_mul(reach)
}

fn class_of(sim: &Sim, u: usize) -> String {
    let role = role_of(sim, u);
    if role != "actor" {
        return role.to_owned();
    }
    sim.class_name(u).to_owned()
}

fn role_of(sim: &Sim, u: usize) -> &'static str {
    let Some(kind) = sim.kind_name(u) else { return "actor" };
    let catalog = sim.catalog();
    let Some(index) = catalog.unit_index(kind) else { return "actor" };
    let info = &catalog.units[index];
    if info.is_worker() {
        return "worker";
    }
    match info.product_index().filter(|&p| p < catalog.units.len()) {
        Some(p) => {
            if info.is_structure() && catalog.units[p].is_worker() {
                "base"
            } else {
                "producer"
            }
        }
        None => "actor",
    }
}

fn survey(sim: &Sim) -> Survey {
    let mut s = Survey::default();
    for u in 0..sim.count() {
        if !sim.alive(u) {
            continue;
        }
        let class = class_of(sim, u);
        let p = sim.player(u);
        let (x, y) = position(sim, u);
        if class == "worker" {
            s.workers.push(u);
        } else if class == "mineral" || class == "geyser" {
            if sim.resource_left(u) > 0 {
                s.res.push(Resource { id: u, gas: class == "geyser", x, y, r: radius(sim, u), gone: false });
                s.by_id.insert(u, s.res.len() - 1);
            }
        } else if class == "base" {
            s.bases.entry(p).or_default().push(Base { id: u, x, y });
        }
        if sim.is_structure(u) {
            s.structs.entry(p).or_default().push(Structure { x, y, r: radius(sim, u) });
        }
    }
    s
}

fn live_resource(sim: &Sim, e: &Resource) -> bool {
    !e.gone && sim.alive(e.id)
}

fn has_extractor(s: &Survey, p: u8, e: &Resource) -> bool {
    s.structs.get(&p).is_some_and(|list| {
        list.iter().any(|st| {
            let reach = st.r + e.r;
            dist2(st.x, st.y, e.x, e.y) <= reach * reach
        })
    })
}

fn usable(sim: &Sim, s: &Survey, p: u8, e: &Resource) -> bool {
    live_resource(sim, e) && (!e.gas || has_extractor(s, p, e))
}

fn nearest_resource(sim: &Sim, s: &Survey, u: usize, p: u8) -> Option<usize> {
    let (ux, uy) = position(sim, u);
    let mut best: Option<(usize, i64)> = None;
    for (i, e) in s.res.iter().enumerate() {
        if usable(sim, s, p, e) {
            let d2 = dist2(ux, uy, e.x, e.y);
            if best.is_none_or(|(_, best_d2)| d2 < best_d2) {
                best = Some((i, d2));
            }
        }
    }
    best.map(|(i, _)| i)
}

fn nearest_base(sim: &Sim, s: &Survey, u: usize, p: u8) -> Option<usize> {
    let (ux, uy) = position(sim, u);
    let mut best: Option<(usize, i64)> = None;
    for b in s.bases.get(&p).map_or(&[][..], Vec::as_slice) {
        if sim.alive(b.id) {
            let d2 = dist2(ux, uy, b.x, b.y);
            if best.is_none_or(|(_, best_d2)| d2 < best_d2) {
                best = Some((b.id, d2));
            }
        }
    }
    best.map(|(id, _)| id)
}

fn gather_ticks(sim: &Sim, s: &Survey, trips: &BTreeMap<usize, Trip>, e: &Resource, self_u: usize) -> i64 {
    let key = if e.gas { "workers_per_extractor" } else { "workers_per_mineral" };
    let sat = sim.econ_value(key).expect("the economy table has the saturation rate").max(1);
    let mut crowd: i64 = 1;
    for &o in &s.workers {
        if let Some(t) = trips.get(&o) {
            if o != self_u && t.state == State::Gather && t.target == e.id as i64 {
                crowd += 1;
            }
        }
    }
    GATHER_TICKS * crowd.max(sat) / sat
}

fn order(env: &mut Env, unit: usize, x: i64, y: i64) {
    let (x, y) = (x as i32, y as i32);
    env.sim.order(unit, x, y);
    env.out.push(Command::Order { unit, x, y });
}

fn head(env: &mut Env, u: usize, t: &mut Trip, x: i64, y: i64) {
    if t.dx != Some(x) || t.dy != Some(y) {
        order(env, u, x, y);
        t.dx = Some(x);
        t.dy = Some(y);
    }
}

fn stop(env: &mut Env, u: usize, t: &mut Trip) {
    let (x, y) = position(env.sim, u);
    head(env, u, t, x, y);
}

fn take(env: &mut Env, unit: usize, want: i64) -> i64 {
    let want = want as i32;
    let taken = env.sim.take_resource(unit, want);
    env.out.push(Command::TakeResource { unit, want });
    i64::from(taken)
}

fn search_allowed(scan: &mut i64) -> bool {
    if *scan <= 0 {
        return false;
    }
    *scan -= 1;
    true
}

fn step(env: &mut Env, s: &mut Survey, trips: &BTreeMap<usize, Trip>, scan: &mut i64, u: usize, t: &mut Trip) {
    let p = env.sim.player(u);
    match t.state {
        State::Seek => {
            let mut found = if t.target >= 0 { s.by_id.get(&(t.target as usize)).copied() } else { None };
            let usable_now = found.is_some_and(|i| usable(env.sim, s, p, &s.res[i]));
            if !usable_now {
                if !search_allowed(scan) {
                    return;
                }
                let Some(i) = nearest_resource(env.sim, s, u, p) else { return };
                found = Some(i);
                t.target = s.res[i].id as i64;
            }
            let e = &s.res[found.expect("a resource is chosen")];
            let (ex, ey, eid) = (e.x, e.y, e.id);
            head(env, u, t, ex, ey);
            if arrived(env.sim, u, eid) {
                t.timer = gather_ticks(env.sim, s, trips, &s.res[found.expect("a resource is chosen")], u);
                t.state = State::Gather;
                stop(env, u, t);
            }
        }
        State::Gather => {
            t.timer -= 1;
            if t.timer > 0 {
                return;
            }
            let live = if t.target >= 0 {
                s.by_id.get(&(t.target as usize)).copied().filter(|&i| live_resource(env.sim, &s.res[i]))
            } else {
                None
            };
            match live {
                Some(i) => {
                    let (id, gas) = (s.res[i].id, s.res[i].gas);
                    t.carry = if gas {
                        let per_trip = env.sim.econ_value("gas_per_trip").expect("the economy table has gas_per_trip");
                        take(env, id, per_trip)
                    } else {
                        let per_trip = i64::from(env.sim.harvest_per_trip(id));
                        take(env, id, per_trip)
                    };
                    t.gas = gas;
                    if env.sim.resource_left(id) <= 0 {
                        s.res[i].gone = true;
                        env.queued.push(Queued::Remove(id));
                    }
                }
                None => t.carry = 0,
            }
            t.state = State::Return;
            t.target = -1;
        }
        State::Return => {
            let mut b = t.target;
            if b < 0 || !env.sim.alive(b as usize) {
                if !search_allowed(scan) {
                    return;
                }
                let Some(id) = nearest_base(env.sim, s, u, p) else { return };
                b = id as i64;
                t.target = b;
            }
            let bu = b as usize;
            let (bx, by) = position(env.sim, bu);
            head(env, u, t, bx, by);
            if arrived(env.sim, u, bu) {
                t.timer = DEPOSIT_TICKS;
                t.state = State::Deposit;
                stop(env, u, t);
            }
        }
        State::Deposit => {
            t.timer -= 1;
            if t.timer > 0 {
                return;
            }
            if p < PLAYERS && t.carry > 0 {
                if t.gas {
                    env.queued.push(Queued::AddGas { player: p, amount: t.carry });
                } else {
                    env.queued.push(Queued::AddGold { player: p, amount: t.carry });
                }
            }
            t.carry = 0;
            t.state = State::Seek;
            t.target = -1;
        }
    }
}
