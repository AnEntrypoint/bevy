use super::ground::{self, GroundItem};
use super::inventory::{self, Bank, ItemVerdict, ITEM_COMPONENTS, ITEM_FLAG_NEUTRAL, ITEM_FLAG_NO_DROP, INV_SLOTS, MAIN_SLOTS, NEUTRAL_SLOT, NO_TAKE, STASH_SLOTS, item_kind};
use super::refusal::Refusal;
use super::world::{EngineWorld, MAX_PLAYERS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRequest {
    Acquire { unit: usize, item: usize },
    Release { unit: usize, slot: usize },
    TakeOut { unit: usize, slot: usize },
    Carry { caster: usize, target: usize },
}

fn unit_is_live(w: &EngineWorld, unit: usize) -> bool {
    unit < w.n && w.alive[unit] != 0
}

fn unit_is_attributed(w: &EngineWorld, unit: usize) -> bool {
    unit < w.n && w.is_attributed(unit) && unit_is_live(w, unit) && w.type_of[unit] >= 0
}

pub fn claimable_pool(w: &EngineWorld, unit: usize) -> Vec<(u32, u32)> {
    let inv = bank_of(w, unit, false);
    let stash = bank_of(w, unit, true);
    inv[..NEUTRAL_SLOT].iter().chain(stash[..STASH_SLOTS].iter()).copied().collect()
}

fn bank_of(w: &EngineWorld, unit: usize, stash: bool) -> Bank {
    let base = unit * INV_SLOTS;
    std::array::from_fn(|s| {
        if stash {
            (w.stash_kind[base + s], w.stash_count[base + s])
        } else {
            (w.inv_kind[base + s], w.inv_count[base + s])
        }
    })
}

fn write_banks(w: &mut EngineWorld, unit: usize, inv: &Bank, stash: &Bank) {
    let base = unit * INV_SLOTS;
    for s in 0..INV_SLOTS {
        w.inv_kind[base + s] = inv[s].0;
        w.inv_count[base + s] = inv[s].1;
        w.stash_kind[base + s] = stash[s].0;
        w.stash_count[base + s] = stash[s].1;
    }
}

fn place_item(kind: u32, count: u32, stack_max: u32, inv: &mut Bank, stash: &mut Bank) -> bool {
    for bank in [&mut inv[..MAIN_SLOTS], &mut stash[..STASH_SLOTS]] {
        let same = (stack_max > 0)
            .then(|| bank.iter().position(|&(k, n)| k == kind && n > 0 && n + count <= stack_max))
            .flatten();
        if let Some(s) = same {
            bank[s].1 += count;
            return true;
        }
        if let Some(s) = bank.iter().position(|&(_, n)| n == 0) {
            bank[s] = (kind, count);
            return true;
        }
    }
    false
}

impl EngineWorld {
    fn trade_unit_ok(&mut self, unit: usize) -> bool {
        if !unit_is_live(self, unit) {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        true
    }

    pub fn buy_item(&mut self, unit: usize, item: usize) -> bool {
        if !self.trade_unit_ok(unit) {
            return false;
        }
        if item >= self.cat.items.len() {
            self.refuse(Refusal::NoItem);
            return false;
        }
        self.item_requests.push(ItemRequest::Acquire { unit, item });
        true
    }

    pub fn sell_item(&mut self, unit: usize, slot: usize) -> bool {
        if !self.trade_unit_ok(unit) || slot >= INV_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        if self.inv_count[unit * INV_SLOTS + slot] == 0 {
            self.refuse(Refusal::NoItem);
            return false;
        }
        self.item_requests.push(ItemRequest::Release { unit, slot });
        true
    }

    pub fn unstash(&mut self, unit: usize, slot: usize) -> bool {
        if !self.trade_unit_ok(unit) || slot >= STASH_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        if self.stash_count[unit * INV_SLOTS + slot] == 0 {
            self.refuse(Refusal::NoItem);
            return false;
        }
        self.item_requests.push(ItemRequest::TakeOut { unit, slot });
        true
    }

    pub fn pack_stash(&mut self, unit: usize) -> usize {
        if !self.trade_unit_ok(unit) {
            return 0;
        }
        let mut moved = 0;
        for slot in 0..STASH_SLOTS {
            if self.stash_count[unit * INV_SLOTS + slot] > 0 && self.unstash_slot(unit, slot) {
                moved += 1;
            }
        }
        moved
    }

    pub fn apply_verdict(&mut self, verdict: &ItemVerdict) -> bool {
        match *verdict {
            ItemVerdict::Acquire { unit, item, allow, deny, debit, takes } => self.apply_acquire(unit, item, allow, deny, debit, takes),
            ItemVerdict::Release { unit, slot, allow, deny, credit } => self.apply_release(unit, slot, allow, deny, credit),
            ItemVerdict::TakeOut { unit, slot, allow, deny } => self.apply_take_out(unit, slot, allow, deny),
        }
    }

    fn apply_acquire(&mut self, unit: usize, item: usize, allow: bool, deny: Refusal, debit: i32, takes: [u32; ITEM_COMPONENTS]) -> bool {
        if !self.trade_unit_ok(unit) {
            return false;
        }
        if !allow {
            self.refuse(deny);
            return false;
        }
        let Some(def) = self.cat.items.get(item).copied() else {
            self.refuse(Refusal::NoItem);
            return false;
        };
        if debit < 0 {
            self.refuse(Refusal::NoItem);
            return false;
        }
        let mut inv = bank_of(self, unit, false);
        let mut stash = bank_of(self, unit, true);
        for component in takes.iter().copied().take_while(|&t| t != NO_TAKE) {
            if component as usize >= self.cat.items.len() {
                self.refuse(Refusal::NoItem);
                return false;
            }
            let kind = item_kind(component as usize);
            let held = inv[..NEUTRAL_SLOT].iter_mut().chain(stash[..STASH_SLOTS].iter_mut()).find(|(k, n)| *k == kind && *n > 0);
            match held {
                Some(slot) => {
                    slot.1 -= 1;
                    if slot.1 == 0 {
                        slot.0 = 0;
                    }
                }
                None => {
                    self.refuse(Refusal::MissingComponent);
                    return false;
                }
            }
        }
        let p = self.player[unit] as usize;
        let count = u32::from(def.charges).max(1);
        if !place_item(item_kind(item), count, u32::from(def.stack_max), &mut inv, &mut stash) {
            self.refuse(Refusal::InventoryFull);
            return false;
        }
        self.resource_a[p] -= debit;
        let attributed = unit_is_attributed(self, unit);
        inventory::change_items(self, unit, attributed, |w| write_banks(w, unit, &inv, &stash));
        true
    }

    fn apply_release(&mut self, unit: usize, slot: usize, allow: bool, deny: Refusal, credit: i32) -> bool {
        if !self.trade_unit_ok(unit) || slot >= INV_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        if !allow {
            self.refuse(deny);
            return false;
        }
        let key = unit * INV_SLOTS + slot;
        if self.inv_count[key] == 0 || credit < 0 {
            self.refuse(Refusal::NoItem);
            return false;
        }
        let p = self.player[unit] as usize;
        self.resource_a[p] += credit;
        let attributed = unit_is_attributed(self, unit);
        inventory::change_items(self, unit, attributed, |w| {
            w.inv_kind[key] = 0;
            w.inv_count[key] = 0;
        });
        true
    }

    fn apply_take_out(&mut self, unit: usize, slot: usize, allow: bool, deny: Refusal) -> bool {
        if !self.trade_unit_ok(unit) || slot >= STASH_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        if !allow {
            self.refuse(deny);
            return false;
        }
        if self.stash_count[unit * INV_SLOTS + slot] == 0 {
            self.refuse(Refusal::NoItem);
            return false;
        }
        if !self.unstash_slot(unit, slot) {
            self.refuse(Refusal::InventoryFull);
            return false;
        }
        true
    }

    fn unstash_slot(&mut self, unit: usize, slot: usize) -> bool {
        let base = unit * INV_SLOTS;
        let (kind, count) = (self.stash_kind[base + slot], self.stash_count[base + slot]);
        let Some(def) = inventory::item_def(self, kind) else {
            return false;
        };
        let stack_max = u32::from(def.stack_max);
        let target = if def.flags & ITEM_FLAG_NEUTRAL != 0 {
            (self.inv_count[base + NEUTRAL_SLOT] == 0).then_some(NEUTRAL_SLOT)
        } else {
            (0..MAIN_SLOTS)
                .find(|&s| stack_max > 0 && self.inv_kind[base + s] == kind && self.inv_count[base + s] + count <= stack_max)
                .or_else(|| (0..MAIN_SLOTS).find(|&s| self.inv_count[base + s] == 0))
        };
        let Some(s) = target else {
            return false;
        };
        let attributed = unit_is_attributed(self, unit);
        inventory::change_items(self, unit, attributed, |w| {
            w.inv_kind[base + s] = kind;
            w.inv_count[base + s] += count;
            w.stash_kind[base + slot] = 0;
            w.stash_count[base + slot] = 0;
        });
        true
    }

    pub fn grant_item(&mut self, unit: usize, item: usize, count: u32) -> bool {
        if item >= self.cat.items.len() || !unit_is_live(self, unit) {
            return false;
        }
        let attributed = unit_is_attributed(self, unit);
        inventory::inventory_add(self, unit, item_kind(item), count, attributed)
    }

    pub fn replace_item(&mut self, unit: usize, slot: usize, kind: u32, count: u32) -> Result<(), Refusal> {
        let attributed = unit_is_attributed(self, unit);
        inventory::replace_item(self, unit, slot, kind, count, attributed).map_err(|r| self.reject(r))
    }

    pub fn set_item_owner(&mut self, unit: usize, slot: usize, player: usize) -> Result<(), Refusal> {
        let holds_item = unit < self.cap && slot < INV_SLOTS && self.inv_count[unit * INV_SLOTS + slot] != 0;
        if holds_item && player >= MAX_PLAYERS {
            return Err(self.reject(Refusal::InvalidPlayer));
        }
        inventory::set_item_owner(self, unit, slot, player).map_err(|r| self.reject(r))
    }

    pub fn set_item_charges(&mut self, unit: usize, slot: usize, count: u32) -> Result<(), Refusal> {
        if !unit_is_live(self, unit) || slot >= INV_SLOTS {
            return Err(self.reject(Refusal::NoItem));
        }
        let at = unit * INV_SLOTS + slot;
        if self.inv_kind[at] == 0 {
            return Err(self.reject(Refusal::NoItem));
        }
        let attributed = unit_is_attributed(self, unit);
        inventory::change_items(self, unit, attributed, |w| {
            w.inv_count[at] = count;
            if count == 0 {
                w.inv_kind[at] = 0;
                w.item_cd[at] = 0;
            }
        });
        inventory::touch(self, unit);
        Ok(())
    }

    pub fn place_ground_item(&mut self, item: usize, count: u32, x: i32, y: i32) -> Result<u32, Refusal> {
        ground::place_ground_item(self, item, count, x, y).map_err(|r| self.reject(r))
    }

    pub fn drop_item_to_ground(&mut self, unit: usize, slot: usize, x: i32, y: i32) -> Result<u32, Refusal> {
        if !unit_is_live(self, unit) || slot >= INV_SLOTS {
            return Err(self.reject(Refusal::NoItem));
        }
        let (kind, count) = inventory::inventory_slot(self, unit, slot);
        if kind == 0 || count == 0 || inventory::item_lock_left(self, unit, slot) > 0 || inventory::item_def(self, kind).is_some_and(|d| d.flags & ITEM_FLAG_NO_DROP != 0) {
            return Err(self.reject(Refusal::NoItem));
        }
        let owner = inventory::item_owner(self, unit, slot).map_or(0, |p| p as u8 + 1);
        let id = ground::push_ground(self, kind, count, x, y, owner).map_err(|r| self.reject(r))?;
        let at = unit * INV_SLOTS + slot;
        let attributed = unit_is_attributed(self, unit);
        inventory::change_items(self, unit, attributed, |w| {
            w.inv_kind[at] = 0;
            w.inv_count[at] = 0;
            w.item_cd[at] = 0;
        });
        inventory::touch(self, unit);
        Ok(id)
    }

    pub fn pickup_ground_item(&mut self, unit: usize, id: u32) -> Result<(), Refusal> {
        let Some(k) = self.ground.items.iter().position(|g| g.id == id) else {
            return Err(self.reject(Refusal::NoItem));
        };
        if !unit_is_live(self, unit) {
            return Err(self.reject(Refusal::NoItem));
        }
        let g = self.ground.items[k];
        let mut before = [0u32; INV_SLOTS];
        for (s, slot) in before.iter_mut().enumerate() {
            *slot = inventory::inventory_slot(self, unit, s).1;
        }
        let attributed = unit_is_attributed(self, unit);
        if !inventory::inventory_add(self, unit, g.kind, g.count, attributed) {
            return Err(self.reject(Refusal::InventoryFull));
        }
        if g.owner != 0 {
            if let Some(slot) = (0..INV_SLOTS).find(|&s| before[s] == 0 && inventory::inventory_slot(self, unit, s).1 > 0) {
                self.inv_owner[unit * INV_SLOTS + slot] = g.owner;
            }
        }
        self.ground.items.remove(k);
        inventory::touch(self, unit);
        Ok(())
    }

    pub fn remove_ground_item(&mut self, id: u32) -> Result<GroundItem, Refusal> {
        ground::remove_ground_item(self, id).map_err(|r| self.reject(r))
    }

    pub fn set_ground_item_count(&mut self, id: u32, count: u32) -> Result<(), Refusal> {
        ground::set_ground_item_count(self, id, count).map_err(|r| self.reject(r))
    }
}
