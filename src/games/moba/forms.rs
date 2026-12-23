use std::collections::BTreeSet;

use super::game::Game;
use super::rules::Pack;
use super::spells::by_rank;

const S_SPEED: usize = 3;
const NEVER_DUE: i64 = 2_000_000_000;

struct Form {
    ability: &'static str,
    moba_base: &'static str,
    bota_base: &'static str,
    form: &'static str,
    ticks: Option<[i64; 4]>,
    speed: Option<[i64; 4]>,
}

static FORMS: [Form; 2] = [
    Form {
        ability: "terrorblade_metamorphosis",
        moba_base: "terrorblade",
        bota_base: "lankdad",
        form: "terrorblade_demon_form",
        ticks: Some([640, 704, 768, 832]),
        speed: None,
    },
    Form {
        ability: "troll_warlord_berserker_rage",
        moba_base: "troll_warlord",
        bota_base: "ecce",
        form: "troll_warlord_melee_form",
        ticks: None,
        speed: Some([10, 20, 30, 40]),
    },
];

#[derive(Default)]
pub struct State {
    pub transformed: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { transformed } = self;
        transformed.remove(&unit);
    }
}

const WOLF: [&str; 3] = ["lycan_wolf_form", "lycan", "howard"];

pub fn own_kind(pack: Pack, kind: &str) -> &str {
    let worn = FORMS.iter().map(|form| [form.form, form.moba_base, form.bota_base]).chain([WOLF]).find(|[form, _, _]| *form == kind);
    match (worn, pack) {
        (Some([_, own, _]), Pack::Moba) | (Some([_, _, own]), Pack::Bota) => own,
        (None, _) => kind,
    }
}

fn base_kind(g: &Game, form: &Form) -> &'static str {
    if g.unit_index(form.bota_base).is_some() { form.bota_base } else { form.moba_base }
}

fn form_of_counter(index: i64) -> Option<&'static Form> {
    usize::try_from(index - 1).ok().and_then(|at| FORMS.get(at))
}

fn revert(g: &mut Game, unit: usize) {
    let index = g.counter(unit, "form_spec");
    g.set_counter(unit, "form_spec", 0);
    g.r.m.forms.transformed.remove(&unit);
    let Some(form) = form_of_counter(index) else { return };
    if !g.alive(unit) {
        return;
    }
    let speed = g.counter(unit, "form_speed");
    g.add_stat(unit, S_SPEED, -speed);
    g.set_counter(unit, "form_speed", 0);
    let base = base_kind(g, form);
    g.morph(unit, base);
}

pub fn return_to_base(g: &mut Game, unit: usize) {
    g.r.m.forms.transformed.remove(&unit);
    let kind = g.unit_kind(unit);
    if let Some(form) = FORMS.iter().find(|form| form.form == kind) {
        let base = base_kind(g, form);
        g.morph(unit, base);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    let Some(at) = FORMS.iter().position(|form| form.ability == ability) else { return };
    let form = &FORMS[at];
    let index = at as i64 + 1;
    let rank = g.rank_of(caster, ability);
    if rank == 0 {
        return;
    }
    if form.ticks.is_none() && g.counter(caster, "form_spec") == index {
        revert(g, caster);
        return;
    }
    if g.unit_kind(caster) != base_kind(g, form) || !g.morph(caster, form.form) {
        return;
    }
    let due = form.ticks.map_or(NEVER_DUE, |ticks| g.ticks() + by_rank(&ticks, rank));
    g.set_counter(caster, "form_spec", index);
    g.set_counter(caster, "form_due", due);
    if let Some(speed) = form.speed {
        let bonus = by_rank(&speed, rank);
        g.add_stat(caster, S_SPEED, bonus);
        g.set_counter(caster, "form_speed", bonus);
    }
    g.r.m.forms.transformed.insert(caster);
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    let transformed: Vec<usize> = g.r.m.forms.transformed.iter().copied().collect();
    for unit in transformed {
        if !g.alive(unit) {
            g.set_counter(unit, "form_spec", 0);
            g.r.m.forms.transformed.remove(&unit);
        } else if now >= g.counter(unit, "form_due") {
            revert(g, unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::hero_acronyms;
    use crate::games::moba::spells::field::Field;
    use crate::games::moba::turn_rates::turn_rate;

    #[test]
    fn a_form_ends_when_it_is_due_and_gives_back_its_speed_and_kind() {
        let mut f = Field::duel();
        let caster = f.caster;
        let base = f.game().stat_value(caster, S_SPEED);
        let due = f.game().ticks() + 5;
        let mut g = f.game();
        g.set_counter(caster, "form_spec", 1);
        g.set_counter(caster, "form_due", due);
        g.set_counter(caster, "form_speed", 20);
        g.add_stat(caster, S_SPEED, 20);
        g.r.m.forms.transformed.insert(caster);
        on_tick(&mut g);
        assert_eq!(g.stat_value(caster, S_SPEED), base + 20, "the form holds until it is due");
        f.w.ticks += 5;
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(caster, S_SPEED), base);
        assert_eq!(f.game().unit_kind(caster), "terrorblade");
        assert!(f.r.m.forms.transformed.is_empty());
    }

    #[test]
    fn each_pack_has_both_forms_and_a_hero_takes_them_keeping_its_abilities_and_name() {
        for (pack, heroes) in [(Pack::Moba, ["terrorblade", "troll_warlord"]), (Pack::Bota, ["lankdad", "ecce"])] {
            for (form, own) in FORMS.iter().zip(heroes) {
                let mut f = Field::in_pack(pack, own, heroes[usize::from(own == heroes[0])]);
                let hero = f.caster;
                f.teach(hero, form.ability, 1);
                let held = f.game().unit_abilities(hero).len();
                on_cast(&mut f.game(), hero, form.ability);
                let g = f.game();
                assert_eq!(g.unit_kind(hero), form.form, "{own}");
                assert_eq!(g.unit_abilities(hero).len(), held, "{own}");
                assert_eq!(g.rank_of(hero, form.ability), 1, "{own}");
                assert_eq!(g.unit_info(form.form).expect("the form is in the catalogue").melee, form.speed.is_some(), "{own}");
                assert_eq!(own_kind(pack, form.form), own);
                assert_eq!(hero_acronyms::shown(pack, form.form), hero_acronyms::shown(pack, own));
                assert_eq!(turn_rate(pack, form.form), turn_rate(pack, own));
                revert(&mut f.game(), hero);
                assert_eq!(f.game().unit_kind(hero), own);
            }
        }
    }

    #[test]
    fn only_the_base_hero_takes_the_form() {
        let mut f = Field::duel();
        f.learn("terrorblade_metamorphosis", 1);
        let caster = f.caster;
        let kind = f.game().unit_kind(caster);
        on_cast(&mut f.game(), caster, "terrorblade_metamorphosis");
        assert_eq!(f.game().unit_kind(caster), kind);
        assert_eq!(f.game().counter(caster, "form_spec"), 0);
    }
}
