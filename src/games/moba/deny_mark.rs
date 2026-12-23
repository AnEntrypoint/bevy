use super::game::{Game, TICKS};

const MARK: usize = 30;
const UNTIL: &str = "deny_mark_until";

#[derive(Default)]
pub struct State {
    pub marked: Vec<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { marked } = self;
        marked.retain(|&held| held != unit);
    }
}

fn span_of(ability: &str) -> Option<i64> {
    match ability {
        "doom_bringer_doom_basic" | "queenofpain_shadow_strike_qop" => Some(15 * TICKS),
        "viper_viper_strike" => Some(82),
        "warlock_shadow_word" => Some(11 * TICKS),
        _ => None,
    }
}

fn mark(g: &mut Game, target: usize, span: i64) {
    let now = g.ticks();
    let held = g.counter(target, UNTIL) > now;
    g.set_counter(target, UNTIL, now + span);
    if !held {
        g.add_stat(target, MARK, 1);
        g.r.m.deny_mark.marked.push(target);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    let Some(span) = span_of(ability) else { return };
    let Some(target) = g.cast_target(caster) else { return };
    if g.alive(target) && g.hostile(g.owner(caster), g.owner(target)) {
        mark(g, target, span);
    }
}

pub fn on_tick(g: &mut Game) {
    if g.r.m.deny_mark.marked.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut kept = Vec::new();
    for unit in std::mem::take(&mut g.r.m.deny_mark.marked) {
        if g.counter(unit, UNTIL) > now {
            kept.push(unit);
        } else {
            g.add_stat(unit, MARK, -1);
            g.set_counter(unit, UNTIL, 0);
        }
    }
    g.r.m.deny_mark.marked = kept;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn a_mark_is_carried_once_for_its_span_and_then_removed() {
        let mut f = Field::duel();
        let foe = f.foe;
        let base = f.game().stat_value(foe, MARK);
        let span = span_of("viper_viper_strike").expect("viper strike marks");
        mark(&mut f.game(), foe, span);
        f.w.ticks += 10;
        mark(&mut f.game(), foe, span);
        assert_eq!(f.game().stat_value(foe, MARK), base + 1, "a second cast only extends the mark");
        f.w.ticks += span as u32 - 1;
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(foe, MARK), base + 1);
        f.w.ticks += 1;
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(foe, MARK), base);
    }
}
