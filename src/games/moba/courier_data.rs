pub const DRAWS: i64 = 10;

const HOMES: [(i64, i64); 10] = [
    (46000, 275125),
    (273000, 63000),
    (46000, 272344),
    (273000, 66000),
    (46000, 269563),
    (273000, 69000),
    (46000, 266000),
    (273000, 72000),
    (46000, 263000),
    (272000, 75000),
];

const GROUND_ORDER: [&str; 12] = [
    "courier",
    "courier_penguin",
    "courier_raccoon",
    "courier_crab",
    "courier_seal",
    "courier_skink",
    "courier_dog",
    "courier_dune_worm",
    "courier_carrion_beetle",
    "courier_fel_boar",
    "courier_rabbit",
    "courier_pack_horse",
];

const FLYING_ORDER: [&str; 7] = [
    "courier_flying",
    "courier_zeppelin",
    "courier_vulture",
    "courier_owl",
    "courier_viper",
    "courier_frost_wyrm",
    "courier_flying_panda",
];

const RANDOM_GROUND: [(i64, &str); 3] = [(1, "courier_mini_pudge"), (2, "courier_grunt"), (2, "courier_pandaren")];

const TECHIES: &str = "courier_mini_techies";

const AFTER_SPECIAL: [(&str, &str); 4] = [
    ("courier_mini_pudge", TECHIES),
    ("courier_grunt", TECHIES),
    ("courier_pandaren", TECHIES),
    (TECHIES, "courier_rabbit"),
];

pub fn home(player: u8) -> Option<(i64, i64)> {
    HOMES.get(usize::from(player)).copied()
}

pub fn is_flying(kind: &str) -> bool {
    FLYING_ORDER.contains(&kind)
}

pub fn is_courier_kind(kind: &str) -> bool {
    GROUND_ORDER.contains(&kind) || is_flying(kind) || AFTER_SPECIAL.iter().any(|&(special, _)| special == kind)
}

fn following(order: &[&'static str], kind: &str) -> Option<&'static str> {
    order.iter().position(|&held| held == kind).map(|at| order[(at + 1) % order.len()])
}

pub fn next_kind(kind: &str, draw: &mut dyn FnMut(i64) -> i64) -> Option<&'static str> {
    if let Some(&(_, after)) = AFTER_SPECIAL.iter().find(|&&(special, _)| special == kind) {
        return Some(after);
    }
    if let Some(next) = following(&FLYING_ORDER, kind) {
        return Some(next);
    }
    let mut chosen = following(&GROUND_ORDER, kind)?;
    for (odds, rare) in RANDOM_GROUND {
        if draw(DRAWS) < odds {
            chosen = rare;
        }
    }
    Some(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ground_courier_steps_through_its_order_unless_a_rare_skin_is_drawn() {
        let mut never = |_: i64| DRAWS - 1;
        assert_eq!(next_kind("courier", &mut never), Some("courier_penguin"));
        assert_eq!(next_kind("courier_pack_horse", &mut never), Some("courier"));
        let mut always = |_: i64| 0;
        assert_eq!(next_kind("courier", &mut always), Some("courier_pandaren"), "the last rare skin drawn wins");
    }

    #[test]
    fn flying_and_special_skins_step_without_a_draw() {
        let mut forbidden = |_: i64| panic!("no draw is made");
        assert_eq!(next_kind("courier_flying_panda", &mut forbidden), Some("courier_flying"));
        assert_eq!(next_kind("courier_grunt", &mut forbidden), Some(TECHIES));
        assert_eq!(next_kind(TECHIES, &mut forbidden), Some("courier_rabbit"));
        assert_eq!(next_kind("axe", &mut forbidden), None);
    }

    #[test]
    fn every_seat_has_a_home_on_its_own_side_of_the_map() {
        for player in 0..10u8 {
            let (x, _) = home(player).expect("a home per seat");
            assert_eq!(x < 100_000, player % 2 == 0, "seat {player}");
        }
        assert_eq!(home(10), None);
        assert!(is_courier_kind("courier_mini_techies") && !is_flying("courier"));
    }
}
