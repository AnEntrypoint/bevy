use std::collections::BTreeMap;

use jayzee_engine::combat::credit::rand_below;
use jayzee_engine::draft_data::Roster;

pub const RD_POOL: usize = 24;
pub const RD_STAGE_TICKS: i64 = 20 * 16;
pub const START_TICKS: i64 = 15 * 16;
pub const HALF: usize = 5;
const ROUNDS: [(char, &[usize]); 6] = [('A', &[1]), ('B', &[1, 2]), ('A', &[2, 3]), ('B', &[3, 4]), ('A', &[4, 5]), ('B', &[5])];

#[derive(Debug, Default)]
pub struct RandomDraft {
    pub cards: Vec<&'static str>,
    pub taken: BTreeMap<&'static str, usize>,
    pub picked: BTreeMap<usize, &'static str>,
    pub pickers: Vec<usize>,
    pub stage: i64,
    pub first: usize,
    pub finished: bool,
}

pub type Assignment = (usize, &'static str);

fn seat_at(side: usize, j: usize) -> usize {
    side * HALF + j
}

impl RandomDraft {
    pub fn setup(roster: &Roster, rng: &mut u64) -> RandomDraft {
        let mut cards: Vec<&'static str> = Vec::new();
        let barred = roster.barred_from_random();
        let want = RD_POOL.min(roster.drafted().len() - usize::from(barred.is_some()));
        while cards.len() < want {
            let pick = roster.drafted()[rand_below(rng, roster.drafted().len() as u32) as usize];
            if Some(pick) != barred && !cards.contains(&pick) {
                cards.push(pick);
            }
        }
        RandomDraft { cards, stage: -1, ..RandomDraft::default() }
    }

    fn free_card(&self) -> Option<&'static str> {
        self.cards.iter().copied().find(|h| !self.taken.contains_key(h))
    }

    fn assign(&mut self, seat: usize, hero: &'static str, out: &mut Vec<Assignment>) {
        self.taken.insert(hero, seat);
        self.picked.insert(seat, hero);
        out.push((seat, hero));
    }

    fn settle(&mut self, seats: &[usize], out: &mut Vec<Assignment>) {
        for &seat in seats {
            if !self.picked.contains_key(&seat) {
                if let Some(card) = self.free_card() {
                    self.assign(seat, card, out);
                }
            }
        }
    }

    fn stage(&mut self, k: i64, rng: &mut u64, present: &dyn Fn(usize) -> bool, out: &mut Vec<Assignment>) {
        let pickers = std::mem::take(&mut self.pickers);
        self.settle(&pickers, out);
        self.stage = k;
        if k == 0 {
            self.first = rand_below(rng, 2) as usize;
        }
        if k as usize >= ROUNDS.len() {
            self.finished = true;
            return;
        }
        let (side_code, seats) = ROUNDS[k as usize];
        let side = if side_code == 'A' { self.first } else { 1 - self.first };
        self.pickers = seats.iter().map(|&j| seat_at(side, j)).collect();
        let absent: Vec<usize> = self.pickers.iter().copied().filter(|&seat| !present(seat) && !self.picked.contains_key(&seat)).collect();
        self.settle(&absent, out);
    }

    pub fn tick(&mut self, clock: i64, rng: &mut u64, present: &dyn Fn(usize) -> bool) -> Vec<Assignment> {
        let mut out = Vec::new();
        if self.finished || clock < START_TICKS || (clock - START_TICKS) % RD_STAGE_TICKS != 0 {
            return out;
        }
        self.stage((clock - START_TICKS) / RD_STAGE_TICKS, rng, present, &mut out);
        out
    }

    pub fn press(&mut self, seat: usize, hero: &str) -> Result<Option<Assignment>, &'static str> {
        if self.picked.contains_key(&seat) {
            return Err("draft-picked");
        }
        if !self.pickers.contains(&seat) {
            return Err("draft-turn");
        }
        let Some(&card) = self.cards.iter().find(|&&h| h == hero) else { return Err("draft-taken") };
        if self.taken.contains_key(card) {
            return Err("draft-taken");
        }
        let mut out = Vec::new();
        self.assign(seat, card, &mut out);
        Ok(out.pop())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_engine::draft_data::{BOTA_ROSTER, HEROES, MOBA_ROSTER};

    #[test]
    fn random_draft_deals_a_pool_then_settles_each_round_on_the_stage_timer() {
        let mut rng = 0x5EED_u64;
        let mut draft = RandomDraft::setup(&MOBA_ROSTER, &mut rng);
        assert_eq!(RandomDraft::setup(&BOTA_ROSTER, &mut 3).cards.len(), BOTA_ROSTER.heroes.len(), "bota deals all it has");
        assert_eq!(draft.cards.len(), RD_POOL);
        assert!(draft.cards.iter().all(|h| HEROES.contains(h) && *h != "techies"));
        let mut unique = draft.cards.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), RD_POOL, "the pool has no repeats");

        let absent = |_: usize| false;
        assert!(draft.tick(START_TICKS - 1, &mut rng, &absent).is_empty(), "nothing before the start");
        assert!(draft.press(1, draft.cards[0]).is_err(), "no picks before the first stage");

        let first_assigned = draft.tick(START_TICKS, &mut rng, &absent);
        assert!(draft.first <= 1);
        assert_eq!(draft.pickers, vec![seat_at(draft.first, 1)]);
        assert_eq!(first_assigned.len(), 1, "the absent first picker is settled with a card");
        assert!(draft.tick(START_TICKS + 1, &mut rng, &absent).is_empty(), "no stage between timer marks");

        let mut draft = RandomDraft { cards: draft.cards.clone(), ..RandomDraft::default() };
        draft.first = 0;
        draft.stage = -1;
        let present_all = |_: usize| true;
        draft.tick(START_TICKS, &mut rng, &present_all);
        let picker = draft.pickers[0];
        let other = if picker == 1 { 2 } else { 1 };
        assert_eq!(draft.press(other, draft.cards[0]), Err("draft-turn"));
        let first_card = draft.cards[0];
        assert!(matches!(draft.press(picker, first_card), Ok(Some((seat, h))) if seat == picker && h == first_card));
        assert_eq!(draft.press(picker, draft.cards[1]), Err("draft-picked"));
        assert_eq!(draft.press(3, first_card), Err("draft-turn"));

        for k in 1..=ROUNDS.len() as i64 {
            draft.tick(START_TICKS + k * RD_STAGE_TICKS, &mut rng, &present_all);
        }
        assert!(draft.finished, "six rounds finish the draft");
        assert!(draft.tick(START_TICKS + 10 * RD_STAGE_TICKS, &mut rng, &present_all).is_empty());
    }
}