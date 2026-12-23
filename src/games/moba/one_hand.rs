use super::dispatch::ONE_HAND;
use super::game::{milli, Game, WHOLE};
use super::rules::Pack;
use super::targeting;
use crate::shell::controls::Aim;
use crate::shell::seam::OneHandAim;

const DIAGONAL: i64 = 46341;
const HALF_TURN: i64 = 32768;
const COMPASS: [(i64, i64); 8] = [
    (WHOLE, 0),
    (DIAGONAL, DIAGONAL),
    (0, WHOLE),
    (-DIAGONAL, DIAGONAL),
    (-WHOLE, 0),
    (-DIAGONAL, -DIAGONAL),
    (0, -WHOLE),
    (DIAGONAL, -DIAGONAL),
];

fn facing(g: &Game, hero: usize) -> (i64, i64) {
    let heading = g.unit_heading(hero);
    let gap = |&(x, y): &(i64, i64)| {
        let apart = (g.bearing(x, y).unwrap_or(0) - heading).abs();
        if apart > HALF_TURN { 2 * HALF_TURN - apart } else { apart }
    };
    COMPASS.into_iter().min_by_key(gap).unwrap_or(COMPASS[0])
}

pub fn aim(g: &Game, unit: usize, ability: usize, item: bool) -> Option<OneHandAim> {
    if !g.is_hero(unit) || !g.alive(unit) || g.setting(g.owner(unit), ONE_HAND) == 0 {
        return None;
    }
    let info = g.ability_info(ability)?;
    let kind = Aim::of(u8::try_from(info.target).ok()?)?;
    let range = milli(info.range);
    let target = targeting::best_in_range(g.w, unit, i32::try_from(range).unwrap_or(i32::MAX));
    let ahead = kind == Aim::Point && g.r.pack == Pack::Moba;
    let (x, y) = match target {
        Some(target) => g.position(target),
        None => {
            let (x, y) = g.position(unit);
            let (dx, dy) = if ahead { facing(g, unit) } else { (0, 0) };
            (x + (dx * range).div_euclid(WHOLE), y + (dy * range).div_euclid(WHOLE))
        }
    };
    let cells = |fixed: i64| fixed as f32 / WHOLE as f32;
    Some(OneHandAim { target: target.map(|unit| unit as u32), x: cells(x), y: cells(y), cursor_first: ahead && !item })
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    const EMPTY_GROUND: i64 = 160;

    fn alone(g: &mut Game) -> usize {
        let hero = fixture::hero(g, 0);
        assert!(g.w.set_position(hero, (EMPTY_GROUND * WHOLE) as i32, (EMPTY_GROUND * WHOLE) as i32));
        for other in 0..g.w.n {
            if other != hero && g.alive(other) && !g.is_hero(other) {
                g.w.alive[other] = 0;
            }
        }
        hero
    }

    fn ability(g: &Game, kind: Aim) -> usize {
        let fits = |&index: &usize| g.ability_info(index).is_some_and(|info| info.range > 3000 && u8::try_from(info.target).ok().and_then(Aim::of) == Some(kind));
        (0..g.w.cat.abilities.len()).find(fits).expect("an ability of the kind")
    }

    #[test]
    fn nothing_is_aimed_until_the_player_turns_one_hand_casting_on() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = alone(g);
        let spell = ability(g, Aim::Point);
        assert_eq!(aim(g, hero, spell, false), None);
        g.set_setting(0, ONE_HAND, 1);
        assert!(aim(g, hero, spell, false).is_some());
    }

    #[test]
    fn a_point_spell_with_no_target_lands_a_full_range_ahead_in_moba_and_at_the_hero_in_bota() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = alone(g);
        g.set_setting(0, ONE_HAND, 1);
        g.w.heading[hero] = i32::try_from(g.bearing(-WHOLE, 0).expect("a bearing")).expect("a heading") + 1500;
        let spell = ability(g, Aim::Point);
        let reach = g.ability_info(spell).expect("the ability").range as f32 / 1000.0;
        let here = EMPTY_GROUND as f32;
        let ahead = aim(g, hero, spell, false).expect("an aim");
        assert!((ahead.x - (here - reach)).abs() < 0.01 && (ahead.y - here).abs() < 0.01, "{ahead:?}");
        assert!(ahead.target.is_none() && ahead.cursor_first);
        assert!(!aim(g, hero, spell, true).expect("an aim").cursor_first, "an item ignores the cursor");
        g.r.pack = Pack::Bota;
        assert_eq!(aim(g, hero, spell, false), Some(OneHandAim { target: None, x: here, y: here, cursor_first: false }));
    }

    #[test]
    fn the_enemy_attacking_the_hero_is_chosen_before_a_nearer_one() {
        let (mut w, mut r) = fixture::world(&[0, 1, 3]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = alone(g);
        g.set_setting(0, ONE_HAND, 1);
        g.w.set_fog(false);
        let (near, far) = (fixture::hero(g, 1), fixture::hero(g, 3));
        let at = |cells: i64| ((EMPTY_GROUND + cells) * WHOLE) as i32;
        assert!(g.w.set_position(near, at(1), at(0)) && g.w.set_position(far, at(2), at(0)));
        let spell = ability(g, Aim::Unit);
        assert_eq!(aim(g, hero, spell, false).and_then(|a| a.target), Some(near as u32));
        g.w.attack_order[far] = hero as i32;
        let chosen = aim(g, hero, spell, false).expect("an aim");
        assert_eq!(chosen.target, Some(far as u32));
        assert_eq!((chosen.x, chosen.y), ((EMPTY_GROUND + 2) as f32, EMPTY_GROUND as f32));
        g.w.set_position(far, at(100), at(0));
        g.w.set_position(near, at(100), at(0));
        assert_eq!(aim(g, hero, spell, false).and_then(|a| a.target), None, "nobody is in range");
    }
}
