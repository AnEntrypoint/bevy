use jayzee_engine::hits::HitRecord;

use super::game::Game;

const GUISE: &str = "treant_nature_s_guise";
const GUISE_TICKS_PER_RANK: i64 = 240;

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability != GUISE {
        return;
    }
    let target = g.cast_target(caster).unwrap_or(caster);
    let until = g.ticks() + GUISE_TICKS_PER_RANK * g.rank_of(caster, GUISE);
    g.set_counter(target, "guise_until", until);
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let Ok(attacker) = usize::try_from(hit.attacker) else { return };
    let expires = g.counter(attacker, "guise_until");
    if expires == 0 {
        return;
    }
    g.set_counter(attacker, "guise_until", 0);
    if g.ticks() < expires {
        g.clear_status(attacker, "invisibility");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn a_hit_by_a_guised_unit_ends_its_invisibility() {
        let mut f = Field::duel();
        let caster = f.caster;
        let until = f.game().ticks() + 100;
        f.game().apply_status(caster, "invisibility", 100);
        let hit = f.attack(1);
        on_hit(&mut f.game(), &hit);
        assert!(f.game().status_left(caster, "invisibility") > 0, "invisibility from elsewhere stays");
        f.game().set_counter(caster, "guise_until", until);
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.game().status_left(caster, "invisibility"), 0);
        assert_eq!(f.game().counter(caster, "guise_until"), 0);
    }
}
