use std::collections::BTreeMap;

use jayzee_engine::combat::credit::rand_below;
use jayzee_engine::draft_data::Roster;

pub const SD_WINDOW_TICKS: i64 = 120 * 16;
pub const HALF: usize = 5;
const GROUP_ORDER: [u8; 3] = [2, 1, 3];

pub type Assignment = (usize, &'static str);

#[derive(Debug, Default)]
pub struct SingleDraft {
    pub offers: BTreeMap<usize, Vec<&'static str>>,
    pub used: Vec<&'static str>,
    pub picked: BTreeMap<usize, &'static str>,
    pub finished: bool,
}

fn seat_at(side: usize, j: usize) -> usize {
    side * HALF + j
}

impl SingleDraft {
    fn offer(&mut self, roster: &Roster, group: u8, rng: &mut u64) -> Option<&'static str> {
        let list = roster.group(group);
        if list.is_empty() {
            return None;
        }
        let mut pick = list[rand_below(rng, list.len() as u32) as usize];
        let mut guard = 0;
        while self.used.contains(&pick) && guard < 4096 {
            pick = list[rand_below(rng, list.len() as u32) as usize];
            guard += 1;
        }
        self.used.push(pick);
        Some(pick)
    }

    pub fn setup(roster: &Roster, seated: &[usize], rng: &mut u64) -> SingleDraft {
        let mut draft = SingleDraft::default();
        for j in 1..=HALF {
            for side in 0..2 {
                let seat = seat_at(side, j);
                if seated.contains(&seat) {
                    let offered: Vec<&'static str> = GROUP_ORDER.iter().filter_map(|&g| draft.offer(roster, g, rng)).collect();
                    draft.offers.insert(seat, offered);
                }
            }
        }
        draft
    }

    fn all_picked(&self) -> bool {
        self.offers.keys().all(|seat| self.picked.contains_key(seat))
    }

    pub fn tick(&mut self, clock: i64) -> Vec<Assignment> {
        let mut out = Vec::new();
        if self.finished || (clock < SD_WINDOW_TICKS && !self.all_picked()) {
            return out;
        }
        for (&seat, offered) in &self.offers {
            if !self.picked.contains_key(&seat) {
                let hero = offered[0];
                self.picked.insert(seat, hero);
                out.push((seat, hero));
            }
        }
        self.finished = true;
        out
    }

    pub fn press(&mut self, seat: usize, hero: &str) -> Result<Option<Assignment>, &'static str> {
        if self.picked.contains_key(&seat) {
            return Err("draft-picked");
        }
        let Some(offered) = self.offers.get(&seat) else { return Err("draft-taken") };
        let Some(&card) = offered.iter().find(|&&h| h == hero) else { return Err("draft-taken") };
        self.picked.insert(seat, card);
        if self.all_picked() {
            self.finished = true;
        }
        Ok(Some((seat, card)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_engine::draft_data::{BOTA_ROSTER, HEROES, MOBA_ROSTER};

    #[test]
    fn single_draft_offers_one_hero_per_group_to_each_seat_and_settles_at_the_window() {
        assert_eq!(MOBA_ROSTER.groups.len(), MOBA_ROSTER.drafted().len(), "the group string covers the drafted heroes");
        assert_eq!(MOBA_ROSTER.barred_from_random(), Some("techies"), "the roster index matches oscraft's list");
        let mut rng = 0xD1CE_u64;
        let seated = [1usize, 6];
        let mut draft = SingleDraft::setup(&MOBA_ROSTER, &seated, &mut rng);
        for seat in seated {
            let offers = &draft.offers[&seat];
            assert_eq!(offers.len(), GROUP_ORDER.len(), "one offer per group");
            for (k, &hero) in offers.iter().enumerate() {
                let idx = HEROES.iter().position(|h| *h == hero).expect("offers come from the roster");
                assert_eq!(MOBA_ROSTER.group_of(idx), Some(GROUP_ORDER[k]), "offer k comes from group GROUP_ORDER[k]");
            }
        }
        let mut all: Vec<&str> = draft.offers.values().flatten().copied().collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), seated.len() * GROUP_ORDER.len(), "no hero is offered twice");

        assert!(draft.tick(0).is_empty(), "nothing before the window while seats are open");
        let offered = draft.offers[&1].clone();
        assert_eq!(draft.press(1, "not_offered"), Err("draft-taken"));
        assert_eq!(draft.press(1, offered[1]), Ok(Some((1, offered[1]))));
        assert_eq!(draft.press(1, offered[0]), Err("draft-picked"));

        let settled = draft.tick(SD_WINDOW_TICKS);
        assert_eq!(settled, vec![(6, draft.offers[&6][0])], "the window settles the open seat with its first offer");
        assert!(draft.finished);
        assert!(draft.tick(SD_WINDOW_TICKS + 1).is_empty());
    }

    #[test]
    fn bota_has_one_group_so_each_seat_is_offered_one_hero_of_its_own() {
        let seated: Vec<usize> = (1..=2 * HALF).collect();
        let draft = SingleDraft::setup(&BOTA_ROSTER, &seated, &mut 7);
        let mut offered: Vec<&str> = draft.offers.values().flatten().copied().collect();
        assert!(offered.iter().all(|hero| BOTA_ROSTER.heroes.contains(hero)));
        offered.sort();
        offered.dedup();
        assert_eq!((draft.offers.len(), offered.len()), (10, 10));
    }
}
