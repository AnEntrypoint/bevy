use std::collections::{BTreeMap, BTreeSet};

use super::data::reader::Catalog;
use super::data::types::{Prereq, Research, Unit, NO_INDEX};
use super::fixed;
use super::units::{Owner, Position, ResearchJob, Train};

pub const MAX_PLAYERS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoTarget,
    NoTrain,
    InvalidOrderTarget,
    ResearchBusy,
    Prerequisite,
    CannotAfford,
    CapacityBlocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CancelTrain { unit: usize },
    ResumeTrain { unit: usize },
    Research { unit: usize, research: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    AddResources { player: u8, gold: i32, gas: i32 },
    Spawn { player: u8, kind: u32, x: i32, y: i32, rally: (i64, i64) },
    ApplyResearch { research: usize, unit: usize },
    SetResearch { player: u8, research: usize, on: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitRow {
    pub alive: bool,
    pub owner: Owner,
    pub kind: u32,
    pub pos: Position,
    pub train: Option<Train>,
    pub hold: bool,
    pub research: Option<ResearchJob>,
}

#[derive(Clone, Debug)]
pub struct Purse {
    pub gold: [i32; MAX_PLAYERS],
    pub gas: [i32; MAX_PLAYERS],
}

impl Default for Purse {
    fn default() -> Self {
        Purse { gold: [0; MAX_PLAYERS], gas: [0; MAX_PLAYERS] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Req {
    Unit(usize),
    Research(usize),
}

#[derive(Clone, Debug, Default)]
struct Snapshot {
    tick: u32,
    kinds: BTreeSet<usize>,
    used: i64,
    provided: i64,
}

#[derive(Default)]
pub struct Production {
    seeded: bool,
    watch: Vec<usize>,
    watching: BTreeSet<usize>,
    researched: BTreeSet<(u8, usize)>,
    done_order: BTreeMap<u8, Vec<usize>>,
    snapshots: BTreeMap<u8, Snapshot>,
}

fn product_of(cat: &Catalog, kind: usize) -> Option<usize> {
    cat.units.get(kind)?.product_index().filter(|&p| p < cat.units.len())
}

fn unit(cat: &Catalog, kind: usize) -> Option<&Unit> {
    cat.units.get(kind)
}

fn radius_q16(cat: &Catalog, kind: usize) -> i64 {
    i64::from(cat.units[kind].radius) * 65_536 / 1000
}

fn provided(cat: &Catalog, kind: usize) -> i64 {
    cat.unit_ext.get(kind).map_or(0, |e| i64::from(e.capacity_provided))
}

fn ext_rally(cat: &Catalog, kind: usize) -> (i64, i64) {
    cat.unit_ext.get(kind).map_or((0, 0), |e| (i64::from(e.rally_x) * 65_536 / 1000, i64::from(e.rally_y) * 65_536 / 1000))
}

fn prereqs(cat: &Catalog, target_kind: u8, target: usize) -> Vec<Req> {
    cat.prereqs
        .iter()
        .filter(|q: &&Prereq| q.target_kind == target_kind && q.target as usize == target)
        .filter_map(|q| {
            if q.requirement_kind == 0 {
                (q.requirement != NO_INDEX && (q.requirement as usize) < cat.units.len()).then_some(Req::Unit(q.requirement as usize))
            } else {
                ((q.requirement as usize) < cat.research.len()).then_some(Req::Research(q.requirement as usize))
            }
        })
        .collect()
}

fn capacity_cap(cat: &Catalog, snap: &Snapshot) -> i64 {
    let econ = cat.econ;
    (i64::from(econ.capacity_base) + snap.provided).min(i64::from(econ.capacity_max))
}

impl Production {
    fn watch_add(&mut self, u: usize) {
        if self.watching.insert(u) {
            self.watch.push(u);
        }
    }

    fn is_done(&self, p: u8, r: usize) -> bool {
        self.researched.contains(&(p, r))
    }

    fn register(&mut self, cat: &Catalog, rows: &mut [UnitRow], u: usize) {
        let row = &mut rows[u];
        row.train = None;
        row.hold = false;
        row.research = None;
        if product_of(cat, row.kind as usize).is_some() {
            self.watch_add(u);
        }
    }

    fn snapshot(&mut self, cat: &Catalog, rows: &[UnitRow], p: u8, now: u32) -> &mut Snapshot {
        let stale = self.snapshots.get(&p).is_none_or(|s| s.tick != now);
        if stale {
            let mut snap = Snapshot { tick: now, ..Snapshot::default() };
            for row in rows.iter().filter(|r| r.alive && r.owner.0 == p) {
                let kind = row.kind as usize;
                snap.kinds.insert(kind);
                snap.used += unit(cat, kind).map_or(0, |u| i64::from(u.capacity));
                snap.provided += provided(cat, kind);
            }
            for &b in &self.watch {
                let row = &rows[b];
                if let Some(job) = row.train {
                    if row.alive && row.owner.0 == p {
                        snap.used += unit(cat, job.kind as usize).map_or(0, |u| i64::from(u.capacity));
                    }
                }
            }
            self.snapshots.insert(p, snap);
        }
        self.snapshots.get_mut(&p).expect("the snapshot is stored")
    }

    fn check_requirements(&mut self, cat: &Catalog, rows: &[UnitRow], p: u8, now: u32, reqs: &[Req]) -> Result<(), Refusal> {
        let kinds = self.snapshot(cat, rows, p, now).kinds.clone();
        for req in reqs {
            let met = match *req {
                Req::Unit(k) => kinds.contains(&k),
                Req::Research(r) => self.is_done(p, r),
            };
            if !met {
                return Err(Refusal::Prerequisite);
            }
        }
        Ok(())
    }

    fn train_block(&mut self, cat: &Catalog, rows: &[UnitRow], purse: &Purse, p: u8, kind: usize, now: u32) -> Result<(), Refusal> {
        let unit = unit(cat, kind).ok_or(Refusal::InvalidOrderTarget)?;
        let pi = usize::from(p);
        if purse.gold[pi] < unit.resource_a || purse.gas[pi] < unit.gas {
            return Err(Refusal::CannotAfford);
        }
        self.check_requirements(cat, rows, p, now, &prereqs(cat, 0, kind))?;
        let snap = self.snapshot(cat, rows, p, now).clone();
        if snap.used + i64::from(unit.capacity) > capacity_cap(cat, &snap) {
            return Err(Refusal::CapacityBlocked);
        }
        Ok(())
    }

    fn complete_research(&mut self, rows: &[UnitRow], out: &mut Vec<Out>, p: u8, r: usize) {
        self.researched.insert((p, r));
        out.push(Out::SetResearch { player: p, research: r, on: true });
        self.done_order.entry(p).or_default().push(r);
        for (u, row) in rows.iter().enumerate() {
            if row.alive && row.owner.0 == p {
                out.push(Out::ApplyResearch { research: r, unit: u });
            }
        }
    }

    fn step_research(&mut self, rows: &mut [UnitRow], out: &mut Vec<Out>, cat: &Catalog, b: usize, p: u8) {
        let Some(job) = rows[b].research.as_mut() else { return };
        job.left -= 1;
        if job.left > 0 {
            return;
        }
        let r = job.research as usize;
        rows[b].research = None;
        let _ = cat;
        self.complete_research(rows, out, p, r);
    }

    fn finish_train(&mut self, cat: &Catalog, rows: &mut [UnitRow], out: &mut Vec<Out>, b: usize, p: u8, job: Train, map_w: i64) {
        rows[b].train = None;
        let building = rows[b].kind as usize;
        let (bx, by) = (i64::from(rows[b].pos.x), i64::from(rows[b].pos.y));
        let mut x = bx + radius_q16(cat, job.kind as usize) + radius_q16(cat, building);
        if x > map_w - 65_536 {
            x = map_w - 65_536;
        }
        out.push(Out::Spawn { player: p, kind: job.kind, x: x as i32, y: by as i32, rally: ext_rally(cat, building) });
    }

    fn step_train(&mut self, cat: &Catalog, rows: &mut [UnitRow], purse: &mut Purse, out: &mut Vec<Out>, b: usize, p: u8, now: u32, map_w: i64) {
        if rows[b].hold {
            return;
        }
        if let Some(mut job) = rows[b].train {
            job.left -= 1;
            rows[b].train = Some(job);
            if job.left <= 0 {
                self.finish_train(cat, rows, out, b, p, job, map_w);
            }
            return;
        }
        let Some(kind) = product_of(cat, rows[b].kind as usize) else { return };
        if self.train_block(cat, rows, purse, p, kind, now).is_ok() {
            let unit = cat.units[kind];
            let left = i64::from(unit.build_ticks).max(1) as i32;
            self.pay(purse, out, p, -unit.resource_a, -unit.gas);
            rows[b].train = Some(Train { kind: kind as u32, left });
            self.snapshot(cat, rows, p, now).used += i64::from(unit.capacity);
        }
    }

    fn pay(&mut self, purse: &mut Purse, out: &mut Vec<Out>, p: u8, gold: i32, gas: i32) {
        let pi = usize::from(p);
        purse.gold[pi] += gold;
        purse.gas[pi] += gas;
        out.push(Out::AddResources { player: p, gold, gas });
    }

    fn start_research(&mut self, cat: &Catalog, rows: &mut [UnitRow], purse: &mut Purse, out: &mut Vec<Out>, b: usize, r: usize, now: u32) -> Result<(), Refusal> {
        if !rows.get(b).is_some_and(|row| row.alive) {
            return Err(Refusal::NoTarget);
        }
        let info: Research = *cat.research.get(r).ok_or(Refusal::InvalidOrderTarget)?;
        let p = rows[b].owner.0;
        if rows[b].kind as usize != info.building as usize || self.is_done(p, r) {
            return Err(Refusal::InvalidOrderTarget);
        }
        if rows[b].research.is_some() {
            return Err(Refusal::ResearchBusy);
        }
        self.check_requirements(cat, rows, p, now, &prereqs(cat, 1, r))?;
        let pi = usize::from(p);
        if purse.gold[pi] < info.resource_a || purse.gas[pi] < info.gas {
            return Err(Refusal::CannotAfford);
        }
        self.pay(purse, out, p, -info.resource_a, -info.gas);
        rows[b].research = Some(ResearchJob { research: r as u16, left: info.time.max(1) });
        self.watch_add(b);
        Ok(())
    }

    fn cancel_train(&mut self, cat: &Catalog, rows: &mut [UnitRow], purse: &mut Purse, out: &mut Vec<Out>, b: usize) -> Result<(), Refusal> {
        if !rows.get(b).is_some_and(|row| row.alive) {
            return Err(Refusal::NoTarget);
        }
        let job = rows[b].train.ok_or(Refusal::NoTrain)?;
        let unit = *cat.units.get(job.kind as usize).ok_or(Refusal::InvalidOrderTarget)?;
        let p = rows[b].owner.0;
        self.pay(purse, out, p, unit.resource_a, unit.gas);
        rows[b].train = None;
        rows[b].hold = true;
        Ok(())
    }

    pub fn on_action(&mut self, cat: &Catalog, rows: &mut [UnitRow], purse: &mut Purse, out: &mut Vec<Out>, action: Action, now: u32) -> Result<(), Refusal> {
        match action {
            Action::CancelTrain { unit } => self.cancel_train(cat, rows, purse, out, unit),
            Action::ResumeTrain { unit } => {
                if let Some(row) = rows.get_mut(unit) {
                    row.hold = false;
                }
                Ok(())
            }
            Action::Research { unit, research } => self.start_research(cat, rows, purse, out, unit, research, now),
        }
    }

    pub fn on_spawned(&mut self, cat: &Catalog, rows: &mut [UnitRow], out: &mut Vec<Out>, unit: usize) {
        self.register(cat, rows, unit);
        let p = rows[unit].owner.0;
        let done: Vec<usize> = self.done_order.get(&p).cloned().unwrap_or_default();
        for r in done {
            if cat.research.get(r).is_some_and(|info| info.to_new) {
                out.push(Out::ApplyResearch { research: r, unit });
            }
        }
    }

    pub fn on_tick(&mut self, cat: &Catalog, rows: &mut [UnitRow], purse: &mut Purse, out: &mut Vec<Out>, now: u32, map_w_cells: i64) {
        if !self.seeded {
            self.seeded = true;
            for u in 0..rows.len() {
                if rows[u].alive {
                    self.register(cat, rows, u);
                }
            }
        }
        let map_w = map_w_cells << 16;
        for b in self.watch.clone() {
            if rows[b].alive {
                let p = rows[b].owner.0;
                self.step_research(rows, out, cat, b, p);
                if product_of(cat, rows[b].kind as usize).is_some() {
                    self.step_train(cat, rows, purse, out, b, p, now, map_w);
                }
                if product_of(cat, rows[b].kind as usize).is_none() && rows[b].research.is_none() {
                    self.watching.remove(&b);
                }
            } else {
                rows[b].train = None;
                rows[b].hold = false;
                rows[b].research = None;
                self.watching.remove(&b);
            }
        }
        let watching = &self.watching;
        self.watch.retain(|b| watching.contains(b));
    }
}
