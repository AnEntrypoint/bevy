use super::data::types::Effect;
use super::inventory::{change_items, item_kind, replace_item};
use super::world::{EngineWorld, INV_SLOTS};

const FORM_SPEND_CHARGE: i32 = 1;

impl EngineWorld {
    pub(crate) fn item_form_effect(&mut self, caster: usize, eff: Effect) {
        let using = self.expiry.casting_slot;
        if using < 0 || using as usize >= INV_SLOTS {
            return;
        }
        let key = caster * INV_SLOTS + using as usize;
        let Some(form) = usize::try_from(eff.p0).ok().filter(|&f| f < self.cat.items.len()) else {
            return;
        };
        if self.inv_count[key] == 0 {
            return;
        }
        let attributed = self.unit_attributed(caster);
        if eff.p1 == FORM_SPEND_CHARGE && self.inv_count[key] > 1 {
            change_items(self, caster, attributed, |w| w.inv_count[key] -= 1);
            return;
        }
        let count = if eff.p2 > 0 { eff.p2 as u32 } else { u32::from(self.cat.items[form].charges).max(1) };
        let lock = self.ticks.saturating_add(eff.p3 as u32);
        if replace_item(self, caster, using as usize, item_kind(form), count, attributed).is_err() {
            return;
        }
        if eff.p3 > 0 {
            self.item_lock_until[key] = lock;
            self.item_lock_kind[key] = item_kind(form);
        }
    }

    fn unit_attributed(&self, unit: usize) -> bool {
        unit < self.n && self.is_attributed(unit) && self.alive[unit] != 0 && self.type_of[unit] >= 0
    }
}
