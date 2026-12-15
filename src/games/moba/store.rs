use jayzee_engine::api_items::ItemRequest;
use jayzee_engine::bots::within_shop_reach;
use jayzee_engine::inventory::{ItemVerdict, ITEM_COMPONENTS, NO_TAKE};
use jayzee_engine::refusal::Refusal;
use jayzee_engine::world::EngineWorld;

const ITEM_FLAG_NO_BUY: u16 = 4;

pub fn on_tick(w: &mut EngineWorld) -> Vec<String> {
    let mut log = Vec::new();
    for request in std::mem::take(&mut w.item_requests) {
        if let ItemRequest::Acquire { unit, item } = request {
            let verdict = acquire_verdict(w, unit, item);
            let (allow, deny) = match verdict {
                ItemVerdict::Acquire { allow, deny, .. } => (allow, deny),
                _ => (false, Refusal::Unset),
            };
            let applied = w.apply_verdict(&verdict);
            log.push(format!("u{unit}i{item} allow={allow} deny={deny:?} applied={applied}"));
        }
    }
    log
}

pub fn acquire_verdict(w: &EngineWorld, unit: usize, item: usize) -> ItemVerdict {
    let def = &w.cat.items[item];
    let player = w.player[unit];
    let (allow, deny, debit) = if def.flags & ITEM_FLAG_NO_BUY != 0 {
        (false, Refusal::NoItem, 0)
    } else if !within_shop_reach(w, unit, player) {
        (false, Refusal::OutOfReach, 0)
    } else if def.stock_max > 0 && def.stock_initial == 0 {
        (false, Refusal::NoItem, 0)
    } else if w.gold(player) < def.cost {
        (false, Refusal::CannotAfford, 0)
    } else {
        (true, Refusal::Unset, def.cost)
    };
    ItemVerdict::Acquire { unit, item, allow, deny, debit, takes: [NO_TAKE; ITEM_COMPONENTS] }
}
