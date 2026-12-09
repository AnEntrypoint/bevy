use crate::engine::combat::credit::rand_below;
use crate::games::moba::draft_captains::captain_seat;

pub const TURNS: [usize; 10] = [1, 1, 1, 1, 1, 2, 2, 2, 2, 1];
pub const BANS: usize = 4;
pub const POOL: usize = 28;
pub const RESERVE: i64 = 150;
pub const FLOOR: i64 = 6;

#[derive(Debug)]
pub struct CardDraft {
    pub cards: Vec<&'static str>,
    pub taken: Vec<&'static str>,
    pub picks: [Vec<&'static str>; 2],
    pub bans: [Vec<&'static str>; 2],
    pub first: usize,
    pub turn: usize,
    pub side: usize,
    pub left: usize,
    pub reserve: [i64; 2],
    pub done: bool,
}

impl CardDraft {
    pub fn setup(pool: &[&'static str], rng: &mut u64) -> Result<CardDraft, &'static str> {
        if pool.len() < POOL {
            return Err("pool too small");
        }
        let mut rest: Vec<&'static str> = pool.to_vec();
        let mut cards = Vec::with_capacity(POOL);
        while cards.len() < POOL {
            let idx = rand_below(rng, rest.len() as u32) as usize;
            cards.push(rest.swap_remove(idx));
        }
        Ok(CardDraft {
            cards,
            taken: Vec::new(),
            picks: [Vec::new(), Vec::new()],
            bans: [Vec::new(), Vec::new()],
            first: 0,
            turn: 0,
            side: 0,
            left: 0,
            reserve: [RESERVE, RESERVE],
            done: false,
        })
    }

    pub fn open(&mut self, present: [bool; 2], rng: &mut u64) {
        self.first = rand_below(rng, 2) as usize;
        self.turn = 1;
        self.side = self.first;
        self.left = TURNS[0];
        self.absent(present, rng);
    }

    fn is_ban(&self) -> bool {
        self.turn <= BANS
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
            if self.turn > TURNS.len() {
                self.done = true;
                return;
            }
            self.left = TURNS[self.turn - 1];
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
        (0..30).map(|i| Box::leak(format!("c{i:02}").into_boxed_str()) as &'static str).collect()
    }

    #[test]
    fn every_turn_is_played_and_the_bans_and_picks_add_up() {
        let pool = pool();
        let mut rng = 0x7D_u64;
        let mut d = CardDraft::setup(&pool, &mut rng).unwrap();
        assert_eq!(d.cards.len(), POOL);
        d.open([false, false], &mut rng);
        let mut seconds = 0;
        while !d.done {
            d.second([false, false], &mut rng);
            seconds += 1;
            assert!(seconds < 500, "the draft finishes");
        }
        assert_eq!(d.bans[0].len() + d.bans[1].len(), BANS);
        assert_eq!(d.picks[0].len() + d.picks[1].len(), TURNS.iter().sum::<usize>() - BANS);
        assert_eq!(d.taken.len(), TURNS.iter().sum::<usize>());
    }

    #[test]
    fn only_the_captain_on_turn_can_press_and_a_taken_card_is_refused() {
        let pool = pool();
        let mut rng = 3_u64;
        let mut d = CardDraft::setup(&pool, &mut rng).unwrap();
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
        let mut d = CardDraft::setup(&pool, &mut rng).unwrap();
        d.open([true, true], &mut rng);
        d.reserve[d.side] = 1;
        d.second([true, true], &mut rng);
        assert_eq!(d.taken.len(), 1, "the reserve ran out, so a card was played for the captain");
    }

    #[test]
    fn a_pool_smaller_than_the_draft_is_refused() {
        let mut rng = 1_u64;
        assert!(CardDraft::setup(&pool()[..10], &mut rng).is_err());
    }
}
