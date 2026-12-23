use super::fixed;
use super::world::EngineWorld;

pub const MISSILE_CAP: usize = 128;

#[derive(Clone)]
pub struct Missiles {
    pub alive: Vec<u8>,
    pub timer: Vec<i32>,
    pub caster: Vec<i32>,
    pub ability: Vec<i32>,
    pub target: Vec<i32>,
    pub x: Vec<i32>,
    pub y: Vec<i32>,
    pub lost: u32,
}

impl Default for Missiles {
    fn default() -> Self {
        Missiles {
            alive: vec![0; MISSILE_CAP],
            timer: vec![0; MISSILE_CAP],
            caster: vec![-1; MISSILE_CAP],
            ability: vec![-1; MISSILE_CAP],
            target: vec![-1; MISSILE_CAP],
            x: vec![0; MISSILE_CAP],
            y: vec![0; MISSILE_CAP],
            lost: 0,
        }
    }
}

impl Missiles {
    pub fn free(&self) -> Option<usize> {
        self.alive.iter().position(|&a| a == 0)
    }
}

pub fn launch_missile(w: &EngineWorld, missiles: &mut Missiles, caster: usize, ability: usize, tx: i32, ty: i32, target: i32) -> bool {
    let Some(k) = missiles.free() else { return false };
    let speed = w.cat.abilities[ability].projectile_speed;
    let step = i64::from(fixed::from_milli(speed).max(1));
    let dx = (i64::from(w.pos_x[caster]) - i64::from(tx)).abs();
    let dy = (i64::from(w.pos_y[caster]) - i64::from(ty)).abs();
    let ticks = ((dx + dy + step - 1) / step).clamp(1, i64::from(i32::MAX)) as i32;
    missiles.alive[k] = 1;
    missiles.timer[k] = ticks;
    missiles.caster[k] = caster as i32;
    missiles.ability[k] = ability as i32;
    missiles.target[k] = target;
    missiles.x[k] = tx;
    missiles.y[k] = ty;
    true
}

pub fn tick_projectiles(w: &mut EngineWorld, missiles: &mut Missiles) {
    for k in 0..MISSILE_CAP {
        if missiles.alive[k] == 0 {
            continue;
        }
        missiles.timer[k] -= 1;
        if missiles.timer[k] > 0 {
            continue;
        }
        missiles.alive[k] = 0;
        let c = missiles.caster[k];
        let live = usize::try_from(c).ok().filter(|&u| u < w.n && w.alive[u] != 0);
        match live {
            Some(caster) => {
                let (ability, tx, ty, t) = (missiles.ability[k] as usize, missiles.x[k], missiles.y[k], missiles.target[k]);
                w.apply_effects(caster, ability, tx, ty, t);
            }
            None => {
                missiles.lost += 1;
                w.stats.missiles_lost += 1;
            }
        }
    }
}
