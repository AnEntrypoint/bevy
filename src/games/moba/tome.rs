use super::bounty;
use super::game::Game;

const ABILITY: &str = "item_tome_of_knowledge";
const USED: &str = "tomes_used";

fn team_tomes(g: &mut Game, team: i64) -> i64 {
    bounty::heroes(g).into_iter().filter(|&hero| g.team(g.owner(hero)) == team).map(|hero| g.counter(hero, USED)).sum()
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability != ABILITY || !g.is_hero(caster) {
        return;
    }
    let team = g.team(g.owner(caster));
    let before = team_tomes(g, team);
    let used = g.counter(caster, USED) + 1;
    g.set_counter(caster, USED, used);
    let xp = g.rule("tome_xp_base") + g.rule("tome_xp_per_team_tome") * before;
    g.cmd_add_xp(caster, xp);
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn each_tome_a_team_reads_raises_the_next_one() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (hero, foe) = (fixture::hero(g, 0), fixture::hero(g, 1));
        on_cast(g, hero, ABILITY);
        on_cast(g, hero, ABILITY);
        let team = g.team(0);
        assert_eq!(team_tomes(g, team), 2);
        assert_eq!(g.counter(foe, USED), 0);
        on_cast(g, foe, "item_tango");
        assert_eq!(g.counter(foe, USED), 0);
    }
}
