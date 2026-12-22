use super::game::Game;

const UNTIL: &str = "speed_lock_until";
const VALUE: &str = "speed_lock_value";

pub fn hold(g: &mut Game, unit: usize, speed: i64, until_tick: i64) {
    g.set_counter(unit, UNTIL, until_tick);
    g.set_counter(unit, VALUE, speed);
}

pub fn speed(g: &Game, unit: usize) -> Option<i64> {
    if g.counter(unit, UNTIL) <= g.ticks() {
        return None;
    }
    Some(g.counter(unit, VALUE) * g.rule("speed_point_q16"))
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::{hold, speed};

    #[test]
    fn a_held_speed_lasts_until_its_tick() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(speed(&g, hero), None);
        let until = g.ticks() + 5;
        hold(&mut g, hero, 550, until);
        assert_eq!(speed(&g, hero), Some(550 * 64));
        g.w.ticks = until as u32;
        assert_eq!(speed(&g, hero), None);
    }
}
