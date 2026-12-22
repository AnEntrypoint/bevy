use super::game::Game;

fn pulls(g: &Game) -> Vec<(usize, i64, i64)> {
    (0..g.unit_count())
        .filter(|&unit| g.alive(unit))
        .filter_map(|unit| {
            let (x, y) = g.position(g.taunter(unit)?);
            Some((unit, x, y))
        })
        .collect()
}

pub fn on_tick(g: &mut Game) {
    for (unit, x, y) in pulls(g) {
        g.cmd_order(unit, x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn a_taunted_unit_is_pulled_to_its_taunter_and_no_other_unit_is() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        assert!(pulls(&f.game()).is_empty());
        f.game().apply_status(foe, "taunt", 10);
        f.w.spell.taunter[foe] = caster as i32;
        let (x, y) = f.game().position(caster);
        assert_eq!(pulls(&f.game()), [(foe, x, y)]);
    }
}
