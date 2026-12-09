use crate::engine::combat::credit::rand_below;
use crate::games::moba::draft_captains::captain_seat;

pub const STANDARD_TURNS: [usize; 10] = [1, 1, 1, 1, 1, 2, 2, 2, 2, 1];
pub const EXTENDED_TURNS: [usize; 12] = [1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 1];
pub const STANDARD_BANS: usize = 4;
pub const EXTENDED_BANS: usize = 6;
pub const STANDARD_POOL: usize = 28;
pub const EXTENDED_POOL: usize = 42;
pub const STANDARD_RESERVE: i64 = 150;
pub const EXTENDED_RESERVE: i64 = 180;
pub const FLOOR: i64 = 6;

#[derive(Debug)]
pub struct CardDraft {
    pub cards: Vec<&'static str>,
    pub taken: Vec<&'static str>,
    pub picks: [Vec<&'static str>; 2],
    pub bans: [Vec<&'static str>; 2],
    pub turns: Vec<usize>,
    pub ban_turns: usize,
    pub first: usize,
    pub turn: usize,
    pub side: usize,
    pub left: usize,
    pub reserve: [i64; 2],
    pub done: bool,
}

impl CardDraft {
    pub fn setup(extended: bool, pool: &[&'static str], rng: &mut u64) -> Result<CardDraft, &'static str> {
        let (turns, bans, size, reserve) = if extended {
            (EXTENDED_TURNS.to_vec(), EXTENDED_BANS, EXTENDED_POOL, EXTENDED_RESERVE)
        } else {
            (STANDARD_TURNS.to_vec(), STANDARD_BANS, STANDARD_POOL, STANDARD_RESERVE)
        };
        if pool.len() < size {
            return Err("pool too small");
        }
        let mut rest: Vec<&'static str> = pool.to_vec();
        let mut cards = Vec::with_capacity(size);
        while cards.len() < size {
            let idx = rand_below(rng, rest.len() as u32) as usize;
            cards.push(rest.swap_remove(idx));
        }
        Ok(CardDraft {
            cards,
            taken: Vec::new(),
            picks: [Vec::new(), Vec::new()],
            bans: [Vec::new(), Vec::new()],
            turns,
            ban_turns: bans,
            first: 0,
            turn: 0,
            side: 0,
            left: 0,
            reserve: [reserve, reserve],
            done: false,
        })
    }

    pub fn open(&mut self, present: [bool; 2], rng: &mut u64) {
        self.first = rand_below(rng, 2) as usize;
        self.turn = 1;
        self.side = self.first;
        self.left = self.turns[0];
        self.absent(present, rng);
    }

    fn is_ban(&self) -> bool {
        self.turn <= self.ban_turns
    }

    fn apply(&mut self, hero: &'static str) {
        if self.is_ban() {
            self.bans[self.side].push(hero);
        } else {
            self.picks[self.side].push(hero);
        }
        self.taken.push(hero);
        self.left -= 1;
    }

    fn auto(&mut self, rng: &mut u64) -> bool {
        let free: Vec<&'static str> = self.cards.iter().copied().filter(|c| !self.taken.contains(c)).collect();
        if free.is_empty() {
            return false;
        }
        let h = free[rand_below(rng, free.len() as u32) as usize];
        self.apply(h);
        true
    }

    fn absent(&mut self, present: [bool; 2], rng: &mut u64) {
        while self.left > 0 && !present[self.side] {
            if !self.auto(rng) {
                break;
            }
        }
    }

    pub fn second(&mut self, present: [bool; 2], rng: &mut u64) {
        if self.done {
            return;
        }
        let side = self.side;
        self.reserve[side] = (self.reserve[side] - 1).max(0);
        if self.left < 1 {
            self.turn += 1;
            self.side = 1 - side;
            self.reserve[self.side] = self.reserve[self.side].max(FLOOR);
            if self.turn > self.turns.len() {
                self.done = true;
                return;
            }
            self.left = self.turns[self.turn - 1];
            self.absent(present, rng);
        } else if self.reserve[side] == 0 {
            self.auto(rng);
        }
    }

    pub fn press(&mut self, seat: usize, hero: &'static str) -> Result<(), &'static str> {
        if self.done {
            return Err("draft-closed");
        }
        if self.left < 1 || seat != captain_seat(self.side) {
            return Err("draft-turn");
        }
        if !self.cards.contains(&hero) || self.taken.contains(&hero) {
            return Err("draft-taken");
        }
        self.apply(hero);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> Vec<&'static str> {
        (0..60).map(|i| Box::leak(format!("c{i:02}").into_boxed_str()) as &'static str).collect()
    }

    fn run_to_end(d: &mut CardDraft, rng: &mut u64) {
        let mut seconds = 0;
        while !d.done {
            d.second([false, false], rng);
            seconds += 1;
            assert!(seconds < 800, "the draft finishes");
        }
    }

    #[test]
    fn every_standard_turn_is_played_and_the_bans_and_picks_add_up() {
        let pool = pool();
        let mut rng = 0x7D_u64;
        let mut d = CardDraft::setup(false, &pool, &mut rng).unwrap();
        assert_eq!(d.cards.len(), STANDARD_POOL);
        d.open([false, false], &mut rng);
        run_to_end(&mut d, &mut rng);
        let total: usize = STANDARD_TURNS.iter().sum();
        assert_eq!(d.bans[0].len() + d.bans[1].len(), STANDARD_BANS);
        assert_eq!(d.picks[0].len() + d.picks[1].len(), total - STANDARD_BANS);
        assert_eq!(d.taken.len(), total);
    }

    #[test]
    fn every_extended_turn_is_played_with_six_bans_and_a_pool_of_forty_two() {
        let pool = pool();
        let mut rng = 0xE7_u64;
        let mut d = CardDraft::setup(true, &pool, &mut rng).unwrap();
        assert_eq!(d.cards.len(), EXTENDED_POOL);
        assert_eq!(d.reserve, [EXTENDED_RESERVE, EXTENDED_RESERVE]);
        d.open([false, false], &mut rng);
        run_to_end(&mut d, &mut rng);
        let total: usize = EXTENDED_TURNS.iter().sum();
        assert_eq!(d.bans[0].len() + d.bans[1].len(), EXTENDED_BANS);
        assert_eq!(d.taken.len(), total);
        assert_eq!(d.picks[0].len() + d.picks[1].len(), total - EXTENDED_BANS);
    }

    #[test]
    fn only_the_captain_on_turn_can_press_and_a_taken_card_is_refused() {
        let pool = pool();
        let mut rng = 3_u64;
        let mut d = CardDraft::setup(false, &pool, &mut rng).unwrap();
        d.open([true, true], &mut rng);
        let first = d.first;
        let card = d.cards[0];
        assert_eq!(d.press(captain_seat(1 - first), card), Err("draft-turn"));
        assert_eq!(d.press(captain_seat(first), "not-a-card"), Err("draft-taken"));
        d.press(captain_seat(first), card).unwrap();
        assert_eq!(d.press(captain_seat(first), d.cards[1]), Err("draft-turn"), "the one ban ends the turn");
    }

    #[test]
    fn an_empty_reserve_plays_the_turn_for_the_captain() {
        let pool = pool();
        let mut rng = 5_u64;
        let mut d = CardDraft::setup(false, &pool, &mut rng).unwrap();
        d.open([true, true], &mut rng);
        d.reserve[d.side] = 1;
        d.second([true, true], &mut rng);
        assert_eq!(d.taken.len(), 1, "the reserve ran out, so a card was played for the captain");
    }

    #[test]
    fn a_pool_smaller_than_the_draft_is_refused() {
        let mut rng = 1_u64;
        assert!(CardDraft::setup(true, &pool()[..10], &mut rng).is_err());
    }
}
