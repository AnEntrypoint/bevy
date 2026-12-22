use super::game::{Game, TICKS};

pub fn on_tick(g: &mut Game) {
    let day = g.rule("day_s") * TICKS;
    let night = g.rule("night_s") * TICKS;
    let phase = g.ticks() % (day + night);
    g.set_clock(phase >= day, phase, day, night);
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::on_tick;

    #[test]
    fn night_falls_after_four_minutes_and_ends_after_eight() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        for (tick, night) in [(1, false), (3839, false), (3840, true), (7679, true), (7680, false)] {
            g.w.ticks = tick;
            on_tick(&mut g);
            assert_eq!(g.is_night(), night, "tick {tick}");
        }
    }
}
