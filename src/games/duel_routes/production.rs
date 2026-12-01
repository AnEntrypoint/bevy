use std::collections::{BTreeMap, BTreeSet};

use replay::Command;
use sim::Sim;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Refusal {
    NoTarget,
    NoTrain,
    InvalidOrderTarget,
    ResearchBusy,
    Prerequisite,
    CannotAfford,
    CapacityBlocked,
}

pub enum Action {
    CancelTrain { unit: usize },
    ResumeTrain { unit: usize },
    Research { unit: usize, name: String },
}

struct Requirement {
    is_unit: bool,
    name: String,
}

#[derive(Clone)]
struct Train {
    kind: usize,
    left: i64,
}

#[derive(Clone)]
struct Job {
    name: String,
    left: i64,
}

#[derive(Clone)]
struct Snapshot {
    tick: u32,
    kinds: BTreeSet<String>,
    used: i64,
    provided: i64,
}

#[derive(Default)]
pub struct Production {
    seeded: bool,
    watch: Vec<usize>,
    watching: BTreeSet<usize>,
    product_of: BTreeMap<usize, usize>,
    trains: BTreeMap<usize, Train>,
    held: BTreeSet<usize>,
    research_at: BTreeMap<usize, Job>,
    done_order: BTreeMap<u8, Vec<String>>,
    snapshots: BTreeMap<u8, Snapshot>,
}

fn kind_of(sim: &Sim, u: usize) -> Option<usize> {
    sim.kind_name(u).and_then(|name| sim.catalog().unit_index(name))
}

fn product_kind(sim: &Sim, kind: usize) -> Option<usize> {
    sim.catalog().units[kind].product_index().filter(|&p| p < sim.catalog().units.len())
}

fn ext_capacity_provided(sim: &Sim, kind: usize) -> i64 {
    sim.catalog().unit_ext.get(kind).map_or(0, |e| i64::from(e.capacity_provided))
}

fn ext_rally(sim: &Sim, kind: usize) -> (i64, i64) {
    sim.catalog().unit_ext.get(kind).map_or((0, 0), |e| (i64::from(e.rally_x) * 65_536 / 1000, i64::from(e.rally_y) * 65_536 / 1000))
}

fn radius_q16(sim: &Sim, kind: usize) -> i64 {
    i64::from(sim.catalog().units[kind].radius) * 65_536 / 1000
}

fn units_of(sim: &Sim, player: Option<u8>) -> Vec<usize> {
    (0..sim.count()).filter(|&u| sim.alive(u) && player.map_or(true, |p| sim.player(u) == p)).collect()
}

fn research_index(sim: &Sim, name: &str) -> Option<usize> {
    sim.research_index(name)
}

fn is_done(sim: &Sim, p: u8, name: &str) -> bool {
    research_index(sim, name).is_some_and(|r| sim.research_bit(p, r))
}

fn prereqs(sim: &Sim, target_kind: u8, target: usize) -> Vec<Requirement> {
    let cat = sim.catalog();
    cat.prereqs
        .iter()
        .filter(|q| q.target_kind == target_kind && q.target as usize == target)
        .filter_map(|q| {
            if q.requirement_kind == 0 {
                cat.units.get(q.requirement as usize).map(|u| Requirement { is_unit: true, name: cat.name(u.name).to_owned() })
            } else {
                cat.research.get(q.requirement as usize).map(|r| Requirement { is_unit: false, name: cat.name(r.name).to_owned() })
            }
        })
        .collect()
}

fn capacity_cap(sim: &Sim, snap: &Snapshot) -> i64 {
    let econ = sim.catalog().econ;
    let cap = i64::from(econ.capacity_base) + snap.provided;
    cap.min(i64::from(econ.capacity_max))
}

fn add_resources(sim: &mut Sim, out: &mut Vec<Command>, player: u8, gold: i64, gas: i64) {
    let (gold, gas) = (gold as i32, gas as i32);
    sim.add_resources(player, gold, gas);
    out.push(Command::AddResources { player, gold, gas });
}

fn apply_research(sim: &mut Sim, out: &mut Vec<Command>, name: &str, unit: usize) {
    if let Some(r) = research_index(sim, name) {
        sim.apply_research(r, unit);
    }
    out.push(Command::ApplyResearch { name: name.to_owned(), unit });
}

fn set_research_bit(sim: &mut Sim, out: &mut Vec<Command>, player: u8, name: &str, on: bool) {
    if let Some(r) = research_index(sim, name) {
        sim.set_research_bit(player, r, on);
    }
    out.push(Command::SetResearchBit { player, name: name.to_owned(), on });
}

impl Production {
    fn watch_add(&mut self, u: usize) {
        if self.watching.insert(u) {
            self.watch.push(u);
        }
    }

    fn register(&mut self, sim: &Sim, u: usize) {
        self.trains.remove(&u);
        self.held.remove(&u);
        self.research_at.remove(&u);
        self.product_of.remove(&u);
        if let Some(kind) = kind_of(sim, u) {
            if let Some(product) = product_kind(sim, kind) {
                self.product_of.insert(u, product);
                self.watch_add(u);
            }
        }
    }

    fn snapshot_mut(&mut self, sim: &Sim, p: u8, now: u32) -> &mut Snapshot {
        let stale = self.snapshots.get(&p).is_none_or(|s| s.tick != now);
        if stale {
            let cat = sim.catalog();
            let mut snap = Snapshot { tick: now, kinds: BTreeSet::new(), used: 0, provided: 0 };
            for u in units_of(sim, Some(p)) {
                if let Some(kind) = kind_of(sim, u) {
                    snap.kinds.insert(cat.name(cat.units[kind].name).to_owned());
                    snap.used += i64::from(cat.units[kind].capacity);
                    snap.provided += ext_capacity_provided(sim, kind);
                }
            }
            for &b in &self.watch {
                if let Some(job) = self.trains.get(&b) {
                    if sim.alive(b) && sim.player(b) == p {
                        snap.used += i64::from(cat.units[job.kind].capacity);
                    }
                }
            }
            self.snapshots.insert(p, snap);
        }
        self.snapshots.get_mut(&p).expect("the snapshot is stored")
    }

    fn check_requirements(&mut self, sim: &Sim, p: u8, now: u32, reqs: &[Requirement]) -> Result<(), Refusal> {
        let kinds = self.snapshot_mut(sim, p, now).kinds.clone();
        for req in reqs {
            if req.is_unit {
                if !kinds.contains(&req.name) {
                    return Err(Refusal::Prerequisite);
                }
            } else if !is_done(sim, p, &req.name) {
                return Err(Refusal::Prerequisite);
            }
        }
        Ok(())
    }

    fn train_block(&mut self, sim: &Sim, p: u8, kind: usize, now: u32) -> Result<(), Refusal> {
        let unit = &sim.catalog().units[kind];
        if i64::from(sim.resource_a(p)) < i64::from(unit.resource_a) || i64::from(sim.resource_b(p)) < i64::from(unit.gas) {
            return Err(Refusal::CannotAfford);
        }
        self.check_requirements(sim, p, now, &prereqs(sim, 0, kind))?;
        let snap = self.snapshot_mut(sim, p, now).clone();
        if snap.used + i64::from(unit.capacity) > capacity_cap(sim, &snap) {
            return Err(Refusal::CapacityBlocked);
        }
        Ok(())
    }

    fn complete_research(&mut self, sim: &mut Sim, out: &mut Vec<Command>, p: u8, name: &str) {
        self.done_order.entry(p).or_default();
        set_research_bit(sim, out, p, name, true);
        self.done_order.entry(p).or_default().push(name.to_owned());
        for u in units_of(sim, Some(p)) {
            apply_research(sim, out, name, u);
        }
    }

    fn step_research(&mut self, sim: &mut Sim, out: &mut Vec<Command>, b: usize, p: u8) {
        let Some(job) = self.research_at.get_mut(&b) else { return };
        job.left -= 1;
        if job.left > 0 {
            return;
        }
        let name = self.research_at.remove(&b).expect("the job is present").name;
        self.complete_research(sim, out, p, &name);
    }

    fn finish_train(&mut self, sim: &mut Sim, out: &mut Vec<Command>, b: usize, p: u8, job: Train) {
        self.trains.remove(&b);
        let building = kind_of(sim, b).expect("a training building has a kind");
        let (bx, by) = sim.position_fixed(b);
        let (bx, by) = (i64::from(bx), i64::from(by));
        let mut x = bx + radius_q16(sim, job.kind) + radius_q16(sim, building);
        let map_w = (sim.grid().w as i64) << 16;
        if x > map_w - 65_536 {
            x = map_w - 65_536;
        }
        let (x, y) = (x as i32, by as i32);
        let spawned = sim.spawn_for(p, job.kind as u32, x, y).is_some();
        out.push(Command::SpawnFor { player: p, kind: job.kind as u32, x, y });
        let (rx, ry) = ext_rally(sim, building);
        assert!(!(spawned && (rx != 0 || ry != 0)), "a rally order needs the queued-command port");
    }

    fn step_train(&mut self, sim: &mut Sim, out: &mut Vec<Command>, b: usize, p: u8, now: u32) {
        if self.held.contains(&b) {
            return;
        }
        if let Some(job) = self.trains.get_mut(&b) {
            job.left -= 1;
            if job.left <= 0 {
                let job = job.clone();
                self.finish_train(sim, out, b, p, job);
            }
            return;
        }
        let kind = self.product_of[&b];
        if self.train_block(sim, p, kind, now).is_ok() {
            let unit = &sim.catalog().units[kind];
            let (cost, gas, capacity) = (i64::from(unit.resource_a), i64::from(unit.gas), i64::from(unit.capacity));
            let left = i64::from(unit.build_ticks).max(1);
            add_resources(sim, out, p, -cost, -gas);
            self.trains.insert(b, Train { kind, left });
            self.snapshot_mut(sim, p, now).used += capacity;
        }
    }

    fn start_research(&mut self, sim: &mut Sim, out: &mut Vec<Command>, b: usize, name: &str, now: u32) -> Result<(), Refusal> {
        if !sim.alive(b) {
            return Err(Refusal::NoTarget);
        }
        let cat = sim.catalog();
        let r = cat.research.iter().position(|r| cat.name(r.name) == name).ok_or(Refusal::InvalidOrderTarget)?;
        let info = cat.research[r].clone();
        let p = sim.player(b);
        let building = cat.name(cat.units[info.building as usize].name);
        if sim.kind_name(b) != Some(building) || is_done(sim, p, name) {
            return Err(Refusal::InvalidOrderTarget);
        }
        if self.research_at.contains_key(&b) {
            return Err(Refusal::ResearchBusy);
        }
        self.check_requirements(sim, p, now, &prereqs(sim, 1, r))?;
        if i64::from(sim.resource_a(p)) < i64::from(info.resource_a) || i64::from(sim.resource_b(p)) < i64::from(info.gas) {
            return Err(Refusal::CannotAfford);
        }
        add_resources(sim, out, p, -i64::from(info.resource_a), -i64::from(info.gas));
        let left = i64::from(info.time).max(1);
        self.research_at.insert(b, Job { name: name.to_owned(), left });
        self.watch_add(b);
        Ok(())
    }

    fn cancel_train(&mut self, sim: &mut Sim, out: &mut Vec<Command>, b: usize) -> Result<(), Refusal> {
        if !sim.alive(b) {
            return Err(Refusal::NoTarget);
        }
        let job = self.trains.get(&b).cloned().ok_or(Refusal::NoTrain)?;
        let unit = &sim.catalog().units[job.kind];
        let (cost, gas) = (i64::from(unit.resource_a), i64::from(unit.gas));
        let p = sim.player(b);
        add_resources(sim, out, p, cost, gas);
        self.trains.remove(&b);
        self.held.insert(b);
        Ok(())
    }

    pub fn on_action(&mut self, sim: &mut Sim, out: &mut Vec<Command>, action: Action, now: u32) -> Result<(), Refusal> {
        match action {
            Action::CancelTrain { unit } => self.cancel_train(sim, out, unit),
            Action::ResumeTrain { unit } => {
                self.held.remove(&unit);
                Ok(())
            }
            Action::Research { unit, name } => self.start_research(sim, out, unit, &name, now),
        }
    }

    pub fn on_spawned(&mut self, sim: &mut Sim, out: &mut Vec<Command>, unit: usize) {
        self.register(sim, unit);
        let p = sim.player(unit);
        let names = self.done_order.get(&p).cloned().unwrap_or_default();
        for name in names {
            let to_new = sim.catalog().research[research_index(sim, &name).expect("a completed research exists")].to_new;
            if to_new {
                apply_research(sim, out, &name, unit);
            }
        }
    }

    pub fn on_tick(&mut self, sim: &mut Sim, out: &mut Vec<Command>) {
        if !self.seeded {
            self.seeded = true;
            for u in units_of(sim, None) {
                self.register(sim, u);
            }
        }
        let now = sim.ticks();
        for b in self.watch.clone() {
            if sim.alive(b) {
                let p = sim.player(b);
                self.step_research(sim, out, b, p);
                if self.product_of.contains_key(&b) {
                    self.step_train(sim, out, b, p, now);
                }
                if !self.product_of.contains_key(&b) && !self.research_at.contains_key(&b) {
                    self.watching.remove(&b);
                }
            } else {
                self.trains.remove(&b);
                self.held.remove(&b);
                self.research_at.remove(&b);
                self.product_of.remove(&b);
                self.watching.remove(&b);
            }
        }
        let watching = &self.watching;
        self.watch.retain(|b| watching.contains(b));
    }
}
