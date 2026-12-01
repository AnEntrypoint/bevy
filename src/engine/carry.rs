use super::world::EngineWorld;

pub fn carry_from(old: &EngineWorld, new: &mut EngineWorld) -> (usize, usize) {
    new.ticks = old.ticks;
    new.adopt_obstacles(old);
    let kinds = new.cat.items.len() as u32;
    new.ground.items = old.ground.items.iter().copied().filter(|g| g.kind <= kinds).collect();
    new.ground.next = old.ground.next;
    let mut carried = 0;
    for i in 0..new.n {
        if new.alive[i] == 0 {
            continue;
        }
        let same = i < old.n
            && old.alive[i] != 0
            && old.player[i] == new.player[i]
            && kind_name(old, i).is_some()
            && kind_name(old, i) == kind_name(new, i);
        if same {
            new.set_position(i, old.pos_x[i], old.pos_y[i]);
            new.set_health(i, old.hp[i], old.hp_max[i]);
            new.adopt_order_queue(old, i);
            carried += 1;
        } else {
            new.remove_unit(i);
        }
    }
    let alive_before = (0..old.n).filter(|&i| old.alive[i] != 0).count();
    (carried, alive_before.saturating_sub(carried))
}

fn kind_name(world: &EngineWorld, i: usize) -> Option<&str> {
    let ty = usize::try_from(*world.type_of.get(i)?).ok()?;
    Some(world.cat.name(world.cat.units.get(ty)?.name))
}
