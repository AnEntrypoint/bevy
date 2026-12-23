use super::game::Game;

pub fn hero(g: &Game, level: i64) -> i64 {
    (g.rule("respawn_base_x10") + g.rule("respawn_per_level_x10") * level).div_euclid(10)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pending {
    pub free: bool,
    pub due: Option<i64>,
}

pub fn schedule(pending: &mut Pending, free: bool, due_after: impl Fn(i64) -> Option<i64>, now: i64) {
    pending.free = free;
    pending.due = due_after(now);
}

pub fn due(pending: &mut Pending, now: i64, clear: impl Fn() -> bool, due_after: impl Fn(i64) -> Option<i64>) -> bool {
    if pending.due.is_none_or(|at| now < at) {
        return false;
    }
    if pending.free || clear() {
        pending.due = None;
        return true;
    }
    pending.due = due_after(now);
    false
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::{due, hero, schedule, Pending};

    #[test]
    fn a_hero_waits_five_seconds_and_three_point_eight_more_a_level() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let g = Game { w: &mut w, r: &mut r };
        assert_eq!(hero(&g, 1), 8);
        assert_eq!(hero(&g, 2), 12);
        assert_eq!(hero(&g, 25), 100);
    }

    #[test]
    fn a_blocked_respawn_waits_for_its_next_mark_and_a_free_one_does_not() {
        let next = |now: i64| Some(now + 10);
        let mut pending = Pending::default();
        schedule(&mut pending, false, next, 0);
        assert!(!due(&mut pending, 9, || true, next));
        assert!(!due(&mut pending, 10, || false, next));
        assert_eq!(pending.due, Some(20));
        assert!(due(&mut pending, 20, || true, next));
        assert!(!due(&mut pending, 40, || true, next));
        schedule(&mut pending, true, next, 40);
        assert!(due(&mut pending, 50, || false, next));
    }
}
