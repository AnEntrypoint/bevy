use super::game::{milli, Game};
use super::spell_lib;
use super::trigger_spells::ranked;

const SPELL_MAGICAL: i64 = 38;
const ECHO_ABILITY: &str = "earthshaker_echo_slam";
const EMITTER_RADIUS: i64 = 9375;
const ECHO_RADIUS: i64 = 8984;
const ECHO_DAMAGE: [i64; 3] = [40, 55, 70];

fn echo_from(g: &mut Game, caster: usize, emitter: usize, damage: i64) {
    let (x, y) = g.position(emitter);
    g.spell_damage(caster, emitter, damage, SPELL_MAGICAL);
    for unit in spell_lib::enemies_at(g, caster, x, y, milli(ECHO_RADIUS)) {
        if unit != emitter && !spell_lib::held(g, unit, "spell_immunity") {
            g.spell_damage(caster, unit, damage, SPELL_MAGICAL);
        }
    }
}

fn echo_slam(g: &mut Game, caster: usize) {
    let rank = spell_lib::rank_of(g, caster, ECHO_ABILITY);
    let Some(damage) = ranked(&ECHO_DAMAGE, rank) else { return };
    let (x, y) = g.position(caster);
    let scepter = spell_lib::scepter(g, caster);
    for emitter in spell_lib::enemies_at(g, caster, x, y, milli(EMITTER_RADIUS)) {
        if spell_lib::held(g, emitter, "spell_immunity") {
            continue;
        }
        echo_from(g, caster, emitter, damage);
        if scepter && g.is_attributed(emitter) && g.alive(emitter) {
            echo_from(g, caster, emitter, damage);
        }
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == ECHO_ABILITY {
        echo_slam(g, caster);
    }
}

#[cfg(test)]
mod tests {
    use super::super::trigger_spells::rig::Rig;
    use super::*;

    fn lost(rig: &mut Rig) -> i32 {
        let (hero, foe) = (rig.hero, rig.foe);
        rig.toughen(foe);
        let before = rig.w.hp[foe];
        on_cast(&mut rig.game(), hero, ECHO_ABILITY);
        before - rig.w.hp[foe]
    }

    #[test]
    fn every_enemy_near_the_caster_echoes_onto_the_others() {
        let mut rig = Rig::new("earthshaker", "axe");
        let hero = rig.hero;
        rig.learn(hero, ECHO_ABILITY, 1);
        let alone = lost(&mut rig);
        assert!(alone > 0, "a lone enemy takes its own echo");
        let other = rig.second_foe("axe");
        rig.toughen(other);
        assert_eq!(lost(&mut rig), 2 * alone, "a second enemy adds its echo");
    }

    #[test]
    fn the_scepter_echoes_heroes_twice() {
        let mut rig = Rig::new("earthshaker", "axe");
        let hero = rig.hero;
        rig.learn(hero, ECHO_ABILITY, 1);
        let plain = lost(&mut rig);
        assert!(rig.w.set_upgrade_bit(hero, 0, true).is_ok());
        assert_eq!(lost(&mut rig), 2 * plain);
    }
}
