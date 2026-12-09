use crate::engine::combat::credit::rand_below;

pub const HALF: usize = 5;
const STEPS: [(Kind, char); 20] = [
    (Kind::Ban, 'A'), (Kind::Ban, 'B'), (Kind::Ban, 'A'), (Kind::Ban, 'B'),
    (Kind::Pick, 'A'), (Kind::Pick, 'B'), (Kind::Pick, 'B'), (Kind::Pick, 'A'),
    (Kind::Ban, 'A'), (Kind::Ban, 'B'), (Kind::Ban, 'A'), (Kind::Ban, 'B'),
    (Kind::Pick, 'B'), (Kind::Pick, 'A'), (Kind::Pick, 'B'), (Kind::Pick, 'A'),
    (Kind::Ban, 'A'), (Kind::Ban, 'B'),
    (Kind::Pick, 'B'), (Kind::Pick, 'A'),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ban,
    Pick,
}

pub fn captain_seat(side: usize) -> usize {
    side * HALF + 1
}

#[derive(Debug)]
pub struct Captains {
    pub first: usize,
    pub step: usize,
    pub picks: [Vec<&'static str>; 2],
    pub bans: [Vec<&'static str>; 2],
    pub taken: Vec<&'static str>,
    pub done: bool,
}

impl Captains {
    pub fn setup(rng: &mut u64) -> Captains {
        Captains {
            first: rand_below(rng, 2) as usize,
            step: 0,
            picks: [Vec::new(), Vec::new()],
            bans: [Vec::new(), Vec::new()],
            taken: Vec::new(),
            done: false,
        }
    }

    fn side_of_step(&self, k: usize) -> usize {
        if STEPS[k].1 == 'A' {
            self.first
        } else {
            1 - self.first
        }
    }

    pub fn current(&self) -> Option<(Kind, usize)> {
        if self.done {
            None
        } else {
            Some((STEPS[self.step].0, self.side_of_step(self.step)))
        }
    }

    fn apply(&mut self, hero: Option<&'static str>) {
        let (kind, _) = STEPS[self.step];
        let side = self.side_of_step(self.step);
        if let Some(h) = hero {
            self.taken.push(h);
            match kind {
                Kind::Pick => self.picks[side].push(h),
                Kind::Ban => self.bans[side].push(h),
            }
        }
        self.step += 1;
        if self.step == STEPS.len() {
            self.done = true;
        }
    }

    pub fn press(&mut self, seat: usize, hero: &'static str, pool: &[&'static str]) -> Result<(), &'static str> {
        let Some((_, side)) = self.current() else { return Err("draft-closed") };
        if seat != captain_seat(side) {
            return Err("draft-turn");
        }
        if !pool.contains(&hero) || self.taken.contains(&hero) {
            return Err("draft-taken");
        }
        self.apply(Some(hero));
        Ok(())
    }

    pub fn auto_turn(&mut self, pool: &[&'static str], rng: &mut u64) {
        let Some((kind, _)) = self.current() else { return };
        let free: Vec<&'static str> = pool.iter().copied().filter(|h| !self.taken.contains(h)).collect();
        match (kind, free.is_empty()) {
            (Kind::Pick, false) => {
                let h = free[rand_below(rng, free.len() as u32) as usize];
                self.apply(Some(h));
            }
            _ => self.apply(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POOL: [&str; 24] = [
        "h00", "h01", "h02", "h03", "h04", "h05", "h06", "h07", "h08", "h09", "h10", "h11",
        "h12", "h13", "h14", "h15", "h16", "h17", "h18", "h19", "h20", "h21", "h22", "h23",
    ];

    #[test]
    fn captains_mode_runs_twenty_steps_with_the_first_side_chosen_at_random() {
        let mut rng = 0xCA7_u64;
        let mut cm = Captains::setup(&mut rng);
        assert!(cm.first < 2);
        assert_eq!(cm.current(), Some((Kind::Ban, cm.first)));
        let mut pool_rng = 0x5EED_u64;
        while !cm.done {
            cm.auto_turn(&POOL, &mut pool_rng);
        }
        assert_eq!(cm.step, 20);
        assert_eq!(cm.picks[0].len(), 5);
        assert_eq!(cm.picks[1].len(), 5);
        assert_eq!(cm.bans[0].len(), 0, "an absent captain's ban records no hero");
        assert_eq!(cm.bans[1].len(), 0);
        assert_eq!(cm.taken.len(), 10);
    }

    #[test]
    fn only_the_captain_whose_turn_it_is_can_press_and_a_taken_hero_is_refused() {
        let mut rng = 1_u64;
        let mut cm = Captains { first: 0, ..Captains::setup(&mut rng) };
        assert_eq!(cm.press(captain_seat(1), "h00", &POOL), Err("draft-turn"));
        assert_eq!(cm.press(captain_seat(0), "not-in-pool", &POOL), Err("draft-taken"));
        cm.press(captain_seat(0), "h00", &POOL).unwrap();
        assert_eq!(cm.current(), Some((Kind::Ban, 1)));
        assert_eq!(cm.press(captain_seat(1), "h00", &POOL), Err("draft-taken"));
        assert_eq!(cm.bans[0], vec!["h00"]);
    }
}
