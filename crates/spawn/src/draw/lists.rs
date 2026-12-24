use crate::memory::{DRAW, Memory, PropId};

pub const NOWHERE: u32 = u32::MAX;
const RESTS_AFTER: u32 = 24;
const REST_ROW: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
struct Spot {
    space: u32,
    at: [f64; 3],
    size: [f32; 3],
    stirred: u32,
}

const UNPLACED: Spot = Spot { space: NOWHERE, at: [0.0; 3], size: [1.0; 3], stirred: 0 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub level: u32,
    pub part: u32,
    pub form: u32,
    pub copies: u32,
    pub offset: u32,
    pub stride: u32,
    pub count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Form {
    pub reach: [f32; 3],
    pub levels: Vec<Level>,
    pub placed: Vec<Placed>,
    pub stamps: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    pub buffer: u32,
    pub offset: u32,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bounds {
    Form,
    Meters(f32),
    Endless,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub prop: Option<PropId>,
    pub flag: Option<u32>,
    pub bounds: Bounds,
    pub tall: bool,
    pub lods: Vec<f32>,
    pub single: u32,
    pub formless: bool,
    pub hidden: bool,
    pub over: bool,
    pub blended: bool,
    laid: bool,
    forms: Vec<u32>,
    items: Vec<Item>,
    index: Vec<u32>,
    versions: [u32; 5],
    gathered: bool,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    row: u32,
    form: u32,
    space: u32,
    at: [f64; 3],
    reach: f32,
    stirred: u32,
}

#[derive(Clone, Debug)]
pub struct View {
    pub space: u32,
    pub at: [f64; 3],
    pub forward: [f32; 3],
    pub planes: Vec<[f32; 4]>,
    pub scale: f32,
    pub flat: bool,
    pub glass: bool,
    pub deep: bool,
    pub moving: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub part: u32,
    pub form: u32,
    pub level: u32,
    pub first: u32,
    pub count: u32,
    pub copies: u32,
    pub offset: u32,
    pub stride: u32,
    pub copied: u32,
}

#[derive(Clone, Copy)]
struct Seen {
    part: u32,
    form: u32,
    level: u32,
    row: u32,
    key: u64,
}

#[derive(Default)]
pub struct Lists {
    parts: Vec<Option<Part>>,
    forms: Vec<Option<Form>>,
    spots: Vec<Spot>,
    riding: Vec<u32>,
    wrote: Vec<u32>,
    unseen: Vec<bool>,
    seen: Vec<Seen>,
    moved: Vec<u32>,
    pub wanted: Vec<[u32; 3]>,
    turn: u32,
    stamp: u64,
    pub said: u64,
    pub rows: Vec<[u32; 2]>,
    pub draws: Vec<Draw>,
}

fn put<T>(slots: &mut Vec<Option<T>>, id: u32, value: Option<T>) {
    let id = id as usize;
    if id >= slots.len() {
        slots.resize_with(id + 1, || None);
    }
    slots[id] = value;
}

const SAID: u64 = 0xcbf2_9ce4_8422_2325;

fn say(said: u64, word: u64) -> u64 {
    (said ^ word).wrapping_mul(0x0000_0100_0000_01b3)
}

fn from_near(far: f64) -> u64 {
    let bits = (far as f32).to_bits();
    u64::from(if bits >> 31 == 0 { bits | 1 << 31 } else { !bits })
}

fn from_far(far: f64) -> u64 {
    let bits = (far + 0.0).to_bits();
    if bits >> 63 == 0 { !(bits | 1 << 63) } else { bits }
}

fn long(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl Part {
    pub fn new(prop: Option<PropId>, bounds: Bounds) -> Self {
        Self { prop, flag: None, bounds, tall: false, lods: Vec::new(), single: 0, formless: false, hidden: false, over: false, blended: false, laid: false, forms: Vec::new(), items: Vec::new(), index: Vec::new(), versions: [0; 5], gathered: false }
    }

    pub fn give(&mut self, row: u32, form: u32) {
        let row = row as usize;
        if row >= self.forms.len() {
            self.forms.resize((row + 1).next_power_of_two(), 0);
        }
        if self.forms[row] != form {
            self.forms[row] = form;
            self.gathered = false;
        }
    }

    pub fn lay(&mut self, numbers: &[f64]) {
        self.laid = true;
        self.items = numbers
            .chunks_exact(6)
            .map(|n| Item { row: 0, form: n[0] as u32, space: n[1] as u32, at: [n[2], n[3], n[4]], reach: n[5] as f32, stirred: 0 })
            .collect();
    }

    fn form_of(&self, row: u32) -> u32 {
        if self.single != 0 { self.single } else { self.forms.get(row as usize).copied().unwrap_or(0) }
    }
}

impl Lists {
    pub fn part(&mut self, id: u32, part: Option<Part>) {
        let forms = self.parts.get_mut(id as usize).and_then(Option::take).map(|was| was.forms);
        put(&mut self.parts, id, part);
        if let (Some(forms), Some(Some(now))) = (forms, self.parts.get_mut(id as usize)) {
            now.forms = forms;
        }
    }

    pub fn part_mut(&mut self, id: u32) -> Option<&mut Part> {
        self.parts.get_mut(id as usize)?.as_mut()
    }

    pub fn form(&mut self, id: u32, mut form: Option<Form>) {
        self.stamp += 1;
        if let Some(form) = &mut form {
            let was = self.form_of(id);
            let placed = |nth: usize| form.placed.iter().any(|placed| placed.level as usize == nth);
            let many = form.placed.iter().map(|placed| placed.level as usize + 1).max().unwrap_or(0).max(form.levels.len());
            form.stamps = (0..many)
                .map(|nth| {
                    let stays = was.filter(|was| was.levels.get(nth) == form.levels.get(nth) && !placed(nth) && !was.placed.iter().any(|placed| placed.level as usize == nth));
                    stays.and_then(|was| was.stamps.get(nth)).copied().unwrap_or(self.stamp)
                })
                .collect();
        }
        let reach = |form: Option<&Form>| form.map(|form| form.reach);
        let changed = reach(self.form_of(id)) != reach(form.as_ref());
        put(&mut self.forms, id, form);
        if changed {
            for part in self.parts.iter_mut().flatten() {
                part.gathered = false;
            }
        }
    }

    pub fn form_of(&self, id: u32) -> Option<&Form> {
        self.forms.get(id as usize)?.as_ref()
    }

    pub fn hide(&mut self, row: u32, hidden: bool) {
        let at = row as usize;
        if at >= self.unseen.len() {
            self.unseen.resize((at + 1).next_power_of_two(), false);
        }
        self.unseen[at] = hidden;
    }

    fn set_spot(&mut self, memory: &Memory, row: u32) {
        let at = row as usize;
        if at >= self.spots.len() {
            self.spots.resize((at + 1).next_power_of_two(), UNPLACED);
        }
        let now = memory.place(row).map_or(UNPLACED, |place| Spot { space: place.space, at: place.at, size: memory.size(row), stirred: 0 });
        let was = self.spots[at];
        let moved = was.space != now.space || was.at != now.at || was.size != now.size;
        if moved {
            self.moved.push(row);
        }
        self.spots[at] = Spot { stirred: if moved { self.turn } else { was.stirred }, ..now };
    }

    pub fn begin(&mut self, memory: &mut Memory) {
        self.turn += 1;
        self.rows.clear();
        self.draws.clear();
        self.wanted.clear();
        self.moved.clear();
        let mut wrote = std::mem::take(&mut self.wrote);
        let at = memory.prop("at");
        for prop in [at, memory.prop("size"), memory.prop("rotation"), memory.prop("bone/rest")].into_iter().flatten() {
            memory.wrote_since(prop, DRAW, &mut wrote);
            for row in &wrote {
                self.set_spot(memory, *row);
                if prop != at.unwrap_or(prop) && self.spots[*row as usize].stirred != self.turn {
                    self.spots[*row as usize].stirred = self.turn;
                    self.moved.push(*row);
                }
                if at.is_some_and(|at| memory.u32_at(at, *row, 1) != 0) && !self.riding.contains(row) {
                    self.riding.push(*row);
                }
            }
        }
        self.wrote = wrote;
        let mut riding = std::mem::take(&mut self.riding);
        riding.retain(|row| at.is_some_and(|at| memory.u32_at(at, *row, 1) != 0));
        for row in &riding {
            self.set_spot(memory, *row);
        }
        self.riding = riding;
        for id in 0..self.parts.len() {
            let Some(mut part) = self.parts[id].take() else { continue };
            self.gather(memory, &mut part);
            self.parts[id] = Some(part);
        }
    }

    fn item(&self, memory: &Memory, part: &Part, prop: PropId, row: u32) -> Option<Item> {
        if part.flag.is_some_and(|offset| memory.u32_at(prop, row, offset) == 0) {
            return None;
        }
        let form = part.form_of(row);
        if form == 0 && !part.formless {
            return None;
        }
        let placed = memory.prop("at").is_some_and(|at| memory.has(at, row));
        let spot = if placed { self.spots.get(row as usize).copied().unwrap_or(UNPLACED) } else { UNPLACED };
        if placed && spot.space == NOWHERE {
            return None;
        }
        let reach = match part.bounds {
            Bounds::Endless => f32::INFINITY,
            Bounds::Meters(meters) => meters,
            Bounds::Form => self.form_of(form).map_or(f32::INFINITY, |form| {
                let size = if part.tall { [spot.size[1]; 3] } else { spot.size };
                long([form.reach[0] * size[0], form.reach[1] * size[1], form.reach[2] * size[2]])
            }),
        };
        Some(Item { row, form, space: spot.space, at: spot.at, reach, stirred: spot.stirred })
    }

    fn gather(&self, memory: &Memory, part: &mut Part) {
        if part.laid {
            return;
        }
        let version = |prop: Option<PropId>| prop.map_or(0, |prop| memory.version(prop));
        let versions = [version(part.prop), version(memory.prop("at")), version(memory.prop("size")), version(memory.prop("rotation")), version(memory.prop("bone/rest"))];
        if let (true, None, Some(prop)) = (part.gathered && versions == part.versions, part.flag, part.prop) {
            let whole = self.moved.iter().all(|row| {
                let Some(index) = part.index.get(*row as usize).copied().filter(|index| *index != 0) else { return !memory.has(prop, *row) || self.item(memory, part, prop, *row).is_none() };
                let Some(item) = self.item(memory, part, prop, *row) else { return false };
                part.items[index as usize - 1] = item;
                true
            });
            if whole {
                return;
            }
        } else if part.gathered && part.prop.is_none() {
            return;
        }
        let mut items = std::mem::take(&mut part.items);
        items.clear();
        part.index.clear();
        match part.prop {
            None => {
                let form = part.form_of(0);
                if form != 0 || part.formless {
                    items.push(Item { row: 0, form, space: NOWHERE, at: [0.0; 3], reach: f32::INFINITY, stirred: 0 });
                }
            }
            Some(prop) => {
                let mut rows = Vec::new();
                memory.rows_into(prop, &mut rows);
                part.index.resize(rows.last().map_or(0, |row| *row as usize + 1), 0);
                for row in rows {
                    if let Some(item) = self.item(memory, part, prop, row) {
                        items.push(item);
                        part.index[row as usize] = items.len() as u32;
                    }
                }
            }
        }
        part.items = items;
        part.versions = versions;
        part.gathered = true;
    }

    fn resolve(&self, form: u32, level: u32) -> (u32, bool) {
        let Some(form) = self.form_of(form).filter(|form| !form.levels.is_empty()) else { return (level, true) };
        let last = form.levels.len() as u32 - 1;
        let level = level.min(last);
        let built = |level: &u32| form.levels[*level as usize].buffer != 0;
        if built(&level) {
            return (level, true);
        }
        ((level + 1..=last).find(built).or_else(|| (0..level).rev().find(built)).unwrap_or(u32::MAX), false)
    }

    pub fn see(&mut self, view: &View, parts: &[u32], sorted: bool, phase: Option<bool>) -> (u32, u32) {
        let begin = self.draws.len() as u32;
        self.said = SAID;
        let mut seen = std::mem::take(&mut self.seen);
        seen.clear();
        for id in parts {
            let Some(Some(part)) = self.parts.get(*id as usize) else { continue };
            if part.hidden {
                continue;
            }
            let from = seen.len();
            for item in &part.items {
                if (item.space == NOWHERE && view.glass && !part.over) || (item.space != NOWHERE && item.space != view.space) || self.unseen.get(item.row as usize).copied().unwrap_or(false) {
                    continue;
                }
                let rests = self.turn.wrapping_sub(item.stirred) > RESTS_AFTER;
                if view.moving.is_some_and(|moving| moving == rests) {
                    continue;
                }
                let away = [0, 1, 2].map(|k| (item.at[k] - view.at[k]) as f32);
                if item.reach.is_finite() && view.planes.iter().any(|p| p[0] * away[0] + p[1] * away[1] + p[2] * away[2] + p[3] < -item.reach) {
                    continue;
                }
                let ahead = f64::from(away[0]) * f64::from(view.forward[0]) + f64::from(away[1]) * f64::from(view.forward[1]) + f64::from(away[2]) * f64::from(view.forward[2]);
                let wide = if view.flat { 2.0 * item.reach * view.scale } else { 2.0 * item.reach * view.scale / (long(away) - item.reach).max(1e-3) };
                let level = part.lods.iter().take_while(|least| wide < **least).count() as u32;
                let far = if item.space == NOWHERE && view.space != 0 { f64::MAX } else if view.space == 0 { -item.at[2] } else { ahead };
                self.said = say(say(self.said, u64::from(*id) << 32 | u64::from(item.form)), u64::from(level) << 32 | u64::from(item.row));
                self.said = say(self.said, u64::from(item.stirred));
                let key = if sorted {
                    from_far(far)
                } else {
                    let near = if view.deep { 0 } else { from_near(far) };
                    u64::from(item.form) << 36 | u64::from(level.min(15)) << 32 | near
                };
                seen.push(Seen { part: *id, form: item.form, level, row: item.row, key });
            }
            if !sorted {
                seen[from..].sort_unstable_by_key(|seen| seen.key);
            }
        }
        if sorted {
            seen.sort_by_key(|seen| (seen.key, seen.row));
        }
        let mut at = 0;
        while at < seen.len() {
            let one = seen[at];
            let first = self.rows.len() as u32;
            while at < seen.len() && (seen[at].part, seen[at].form, seen[at].level) == (one.part, one.form, one.level) {
                self.rows.push([seen[at].row, 0]);
                at += 1;
            }
            let count = self.rows.len() as u32 - first;
            let (level, whole) = self.resolve(one.form, one.level);
            let stamp = self.form_of(one.form).and_then(|form| form.stamps.get(level as usize)).copied().unwrap_or(0);
            self.said = say(say(self.said, u64::from(level)), stamp);
            if !whole {
                self.wanted.push([one.part, one.form, one.level]);
            }
            if level == u32::MAX {
                continue;
            }
            let blended = |id: u32| self.parts.get(id as usize).and_then(Option::as_ref).is_some_and(|part| part.blended);
            let fits = |id: u32| phase.is_none_or(|phase| blended(id) == phase);
            if fits(one.part) {
                self.draws.push(Draw { part: one.part, form: one.form, level, first, count, copies: REST_ROW, offset: 0, stride: 0, copied: 0 });
            }
            if let Some(Some(form)) = self.forms.get(one.form as usize) {
                for placed in form.placed.iter().filter(|placed| placed.level == level && fits(placed.part)) {
                    self.draws.push(Draw { part: placed.part, form: placed.form, level, first, count, copies: placed.copies, offset: placed.offset, stride: placed.stride, copied: placed.count });
                }
            }
        }
        self.seen = seen;
        (begin, self.draws.len() as u32 - begin)
    }

    pub fn level(&self, form: u32, level: u32) -> Option<Level> {
        let levels = &self.form_of(form)?.levels;
        levels.get((level as usize).min(levels.len().checked_sub(1)?)).copied()
    }
}

impl Draw {
    pub fn is_copied(&self) -> bool {
        self.copies != REST_ROW
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Kind, Many};
    use crate::memory::testing;

    fn ahead(space: u32) -> View {
        View { space, at: [0.0, 0.0, 0.0], forward: [0.0, 0.0, -1.0], planes: vec![[0.0, 0.0, -1.0, 0.0], [0.7, 0.0, -0.7, 0.0], [-0.7, 0.0, -0.7, 0.0]], scale: 500.0, flat: false, glass: false, deep: false, moving: None }
    }

    fn lists() -> Lists {
        let mut lists = Lists::default();
        lists.form(1, Some(Form { reach: [0.5; 3], levels: vec![Level { buffer: 1, offset: 0, count: 36 }, Level { buffer: 1, offset: 432, count: 12 }], placed: Vec::new(), ..Form::default() }));
        lists
    }

    fn put(lists: &mut Lists, part: u32, spots: &[(u32, [f64; 3])]) {
        let items = spots.iter().map(|(row, at)| Item { row: *row, form: 1, space: 1, at: *at, reach: 0.87, stirred: 0 }).collect();
        let mut own = Part::new(None, Bounds::Form);
        own.lods = vec![40.0];
        own.items = items;
        own.gathered = true;
        lists.part(part, Some(own));
        lists.turn = 100;
    }

    #[test]
    fn what_lies_behind_or_in_another_space_is_not_drawn_and_far_things_take_the_coarse_level() {
        let mut lists = lists();
        put(&mut lists, 0, &[(1, [0.0, 0.0, -5.0]), (2, [0.0, 0.0, 5.0]), (3, [0.0, 0.0, -100.0])]);
        assert_eq!(lists.see(&ahead(1), &[0], false, None), (0, 2));
        assert_eq!(lists.draws.iter().map(|d| (d.level, d.count, lists.rows[d.first as usize][0])).collect::<Vec<_>>(), [(0, 1, 1), (1, 1, 3)]);
        assert_eq!(lists.see(&ahead(2), &[0], false, None).1, 0);
    }

    #[test]
    fn sorted_parts_are_drawn_from_far_to_near_across_parts() {
        let mut lists = lists();
        put(&mut lists, 0, &[(1, [0.0, 0.0, -5.0]), (2, [0.0, 0.0, -9.0])]);
        put(&mut lists, 1, &[(3, [0.0, 0.0, -7.0])]);
        lists.see(&ahead(1), &[0, 1], true, None);
        assert_eq!(lists.rows.iter().map(|row| row[0]).collect::<Vec<_>>(), [2, 3, 1]);
    }

    #[test]
    fn solid_things_are_drawn_from_near_to_far_and_a_depth_only_view_keeps_its_groups_without_an_order() {
        let mut lists = lists();
        put(&mut lists, 0, &[(1, [0.0, 0.0, -90.0]), (2, [0.0, 0.0, -9.0]), (3, [0.0, 0.0, -80.0]), (4, [0.0, 0.0, -5.0])]);
        lists.see(&ahead(1), &[0], false, None);
        assert_eq!(lists.rows.iter().map(|row| row[0]).collect::<Vec<_>>(), [4, 2, 3, 1]);
        let (begin, count) = lists.see(&View { deep: true, ..ahead(1) }, &[0], false, None);
        let drawn = &lists.draws[begin as usize..(begin + count) as usize];
        let rows = |draw: &Draw| {
            let mut rows: Vec<_> = lists.rows[draw.first as usize..(draw.first + draw.count) as usize].iter().map(|row| row[0]).collect();
            rows.sort_unstable();
            (draw.level, rows)
        };
        assert_eq!(drawn.iter().map(rows).collect::<Vec<_>>(), [(0, vec![2, 4]), (1, vec![1, 3])]);
    }

    #[test]
    fn the_packed_orders_are_those_of_the_numbers() {
        let far = [-1e9, -2.5, -1e-7, 0.0, 1e-7, 0.5, 3.25, 1e9, f64::MAX];
        for (a, b) in far.iter().zip(&far[1..]) {
            assert!(from_near(*a) < from_near(*b) && from_far(*a) > from_far(*b), "{a} {b}");
        }
        assert_eq!(from_far(-0.0), from_far(0.0));
    }

    #[test]
    fn a_view_says_something_else_only_when_a_level_it_draws_is_made_anew() {
        let mut lists = lists();
        put(&mut lists, 0, &[(1, [0.0, 0.0, -100.0])]);
        let levels = |fine: u32, coarse: u32| vec![Level { buffer: fine, offset: 0, count: 36 }, Level { buffer: coarse, offset: 432, count: 12 }];
        let mut said = |fine: u32, coarse: u32, placed: Vec<Placed>| {
            lists.form(1, Some(Form { reach: [0.5; 3], levels: levels(fine, coarse), placed, ..Form::default() }));
            lists.see(&ahead(1), &[0], false, None);
            lists.said
        };
        let first = said(1, 1, Vec::new());
        assert_eq!(said(9, 1, Vec::new()), first);
        let other = said(9, 2, Vec::new());
        assert_ne!(other, first);
        let copies = || vec![Placed { level: 1, part: 7, form: 2, copies: 5, offset: 0, stride: 40, count: 60 }];
        let placed = said(9, 2, copies());
        assert_ne!(placed, other);
        assert_ne!(said(9, 2, copies()), placed);
    }

    #[test]
    fn a_form_brings_the_copies_placed_in_it() {
        let mut lists = lists();
        lists.form(1, Some(Form { reach: [0.5; 3], levels: Vec::new(), placed: vec![Placed { level: 0, part: 7, form: 2, copies: 5, offset: 0, stride: 40, count: 60 }], ..Form::default() }));
        put(&mut lists, 0, &[(1, [0.0, 0.0, -5.0]), (2, [0.0, 0.0, -6.0])]);
        lists.see(&ahead(1), &[0], false, None);
        let copied = lists.draws[1];
        assert!(copied.is_copied());
        assert_eq!((copied.part, copied.form, copied.count, copied.copied), (7, 2, 2, 60));
    }

    #[test]
    fn a_view_says_the_same_until_what_it_sees_changes() {
        let mut lists = lists();
        put(&mut lists, 0, &[(1, [0.0, 0.0, -5.0]), (2, [0.0, 0.0, 5.0])]);
        lists.see(&ahead(1), &[0], false, None);
        let said = lists.said;
        lists.see(&ahead(1), &[0], false, None);
        assert_eq!(lists.said, said);
        lists.parts[0].as_mut().unwrap().items[1].stirred = 9;
        lists.see(&ahead(1), &[0], false, None);
        assert_eq!(lists.said, said);
        lists.parts[0].as_mut().unwrap().items[0].stirred = 9;
        lists.see(&ahead(1), &[0], false, None);
        assert_ne!(lists.said, said);
    }

    #[test]
    fn a_level_that_is_not_built_is_asked_for_and_the_nearest_built_one_stands_in() {
        let mut lists = lists();
        lists.form(1, Some(Form { reach: [0.5; 3], levels: vec![Level::default(), Level { buffer: 1, offset: 0, count: 12 }], placed: Vec::new(), ..Form::default() }));
        put(&mut lists, 0, &[(1, [0.0, 0.0, -5.0])]);
        lists.see(&ahead(1), &[0], false, None);
        assert_eq!((lists.draws[0].level, lists.wanted.as_slice()), (1, [[0, 1, 0]].as_slice()));
    }

    #[test]
    fn a_thing_that_moves_is_drawn_where_it_stands_now() {
        let mut memory = testing::world();
        memory.make(1);
        memory.give("velocity", 1);
        memory.give("at", 1);
        let at = memory.prop("at").unwrap();
        memory.write(at, 1, 0, &[1, 0]);
        let mut lists = lists();
        let mut part = Part::new(memory.prop("velocity"), Bounds::Endless);
        part.single = 1;
        lists.part(0, Some(part));
        for x in [1.0, 2.0] {
            memory.set_at(1, [x, 0.0, -5.0]);
            while memory.tell() != 0 {}
            lists.begin(&mut memory);
        }
        assert_eq!(lists.parts[0].as_ref().unwrap().items[0].at, [2.0, 0.0, -5.0]);
    }

    #[test]
    fn a_part_of_a_yes_or_no_property_draws_only_where_it_is_yes() {
        let mut memory = testing::memory(&[("shown", &[("value", Kind::Bool, Many::One)])]);
        let prop = memory.prop("shown").unwrap();
        for row in [1, 2] {
            memory.make(row);
            memory.give("shown", row);
        }
        memory.write(prop, 2, 0, &[1]);
        let mut lists = lists();
        let mut part = Part::new(Some(prop), Bounds::Endless);
        part.flag = Some(0);
        part.single = 1;
        lists.part(0, Some(part));
        lists.begin(&mut memory);
        lists.see(&ahead(1), &[0], false, None);
        assert_eq!(lists.rows, [[2, 0]]);
    }
}
