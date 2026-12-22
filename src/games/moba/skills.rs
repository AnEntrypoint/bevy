use super::game::Game;

const ABILITY_SLOTS: usize = 8;

fn may_learn(character_level: i64, spent: i64, gate: i64) -> bool {
    character_level > spent && character_level >= gate
}

pub fn on_skill_up(g: &mut Game, unit: usize, slot: usize) -> bool {
    let Some(gate) = g.skill_gate(unit, slot) else { return false };
    let spent: i64 = (0..ABILITY_SLOTS).map(|at| g.skill_rank(unit, at)).sum();
    may_learn(g.character_level(unit), spent, gate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_point_needs_a_free_point_and_the_rank_gate() {
        assert!(may_learn(1, 0, 1));
        assert!(!may_learn(1, 1, 1), "the level's point is spent");
        assert!(!may_learn(5, 3, 6), "the ultimate waits for level six");
        assert!(may_learn(6, 5, 6));
    }
}
