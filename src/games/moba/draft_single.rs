use std::collections::BTreeMap;

use crate::engine::combat::credit::rand_below;
use crate::engine::draft_data::HEROES;

pub const SD_WINDOW_TICKS: i64 = 120 * 16;
pub const HALF: usize = 5;
const GROUP_ORDER: [u8; 3] = [2, 1, 3];
const GROUPS: &str = "2332312122323113233321332223111212211312312311323111321311322111213222213133112211212333231133333223333321313212";
const TECHIES_INDEX: usize = 22;

pub type Assignment = (usize, &'static str);

#[derive(Debug, Default)]
pub struct SingleDraft {
    pub offers: BTreeMap<usize, Vec<&'static str>>,
    pub used: Vec<&'static str>,
    pub picked: BTreeMap<usize, &'static str>,
    pub finished: bool,
}

fn group_of(index: usize) -> u8 {
    GROUPS.as_bytes()[index] - b'0'
}

fn group_list(group: u8) -> Vec<&'static str> {
    HEROES.iter().enumerate().filter(|(idx, _)| group_of(*idx) == group).map(|(_, h)| *h).collect()
}

fn seat_at(side: usize, j: usize) -> usize {
    side * HALF + j
}

impl SingleDraft {
    fn offer(&mut self, group: u8, rng: &mut u64) -> Option<&'static str> {
        let list = group_list(group);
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

    pub fn setup(seated: &[usize], rng: &mut u64) -> SingleDraft {
        let mut draft = SingleDraft::default();
        for j in 1..=HALF {
            for side in 0..2 {
                let seat = seat_at(side, j);
                if seated.contains(&seat) {
                    let offered: Vec<&'static str> = GROUP_ORDER.iter().filter_map(|&g| draft.offer(g, rng)).collect();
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

    #[test]
    fn single_draft_offers_one_hero_per_group_to_each_seat_and_settles_at_the_window() {
        assert_eq!(GROUPS.len(), HEROES.len(), "the group string covers the roster");
        assert_eq!(HEROES[TECHIES_INDEX], "techies", "the roster index matches oscraft's list");
        let mut rng = 0xD1CE_u64;
        let seated = [1usize, 6];
        let mut draft = SingleDraft::setup(&seated, &mut rng);
        for seat in seated {
            let offers = &draft.offers[&seat];
            assert_eq!(offers.len(), GROUP_ORDER.len(), "one offer per group");
            for (k, &hero) in offers.iter().enumerate() {
                let idx = HEROES.iter().position(|h| *h == hero).expect("offers come from the roster");
                assert_eq!(group_of(idx), GROUP_ORDER[k], "offer k comes from group GROUP_ORDER[k]");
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
}
