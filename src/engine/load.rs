use super::groups::mark_group;
use super::native_hooks::NativeHooks;
use super::spawn::spawn_for;
use super::world::EngineWorld;

const NEUTRAL_PLAYER: u8 = 0xFF;

pub fn place_units(w: &mut EngineWorld) -> Result<(), String> {
    let mut hooks = NativeHooks;
    for k in 0..w.cat.placements.len() {
        let p = w.cat.placements[k];
        let Some(i) = spawn_for(w, &mut hooks, p.player, p.unit as u32, p.x, p.y) else {
            return Err("placement refused: no slot, unknown unit or blocked cell".to_owned());
        };
        if p.player == NEUTRAL_PLAYER {
            mark_group(w, i);
        }
        if w.cat.unit_ext.get(p.unit).is_some_and(|e| e.player_controlled) {
            enroll_attributed(w, i, p.x, p.y);
        }
    }
    for k in 0..w.cat.starts.len() {
        let s = w.cat.starts[k];
        if w.set_team(s.player, s.team).is_err() {
            return Err("start team refused".to_owned());
        }
    }
    Ok(())
}

pub fn enroll_attributed(w: &mut EngineWorld, i: usize, x: i32, y: i32) {
    let h = &mut w.attributed;
    h.is_attributed[i] = 1;
    h.home_x[i] = x;
    h.home_y[i] = y;
    h.waiting[i] = 0;
    h.respawn_at[i] = 0;
    h.gold[i] = 0;
    h.mana_max[i] = 0;
    w.energy[i] = 0;
    w.refresh_passives(i);
    w.apply_attr_stats(i);
    w.hp[i] = w.hp_max[i];
}
