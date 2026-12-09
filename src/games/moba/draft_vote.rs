use std::collections::BTreeMap;

use crate::engine::combat::credit::rand_below;

pub const HALF: usize = 5;
pub const SENTINEL_LAST: usize = 59;

pub fn partner(seat: usize) -> usize {
    if seat <= HALF {
        seat + HALF
    } else {
        seat - HALF
    }
}

#[derive(Debug, Default)]
pub struct Vote {
    pub picked: BTreeMap<usize, &'static str>,
    pub used: Vec<&'static str>,
    pub closed: bool,
}

impl Vote {
    pub fn press(&mut self, seat: usize, hero: &'static str, pool: &[&'static str], seated: &[usize]) -> Result<(), &'static str> {
        if self.closed {
            return Err("draft-closed");
        }
        if self.picked.contains_key(&seat) {
            return Err("draft-picked");
        }
        if !pool.contains(&hero) || self.used.contains(&hero) {
            return Err("draft-taken");
        }
        if !seated.contains(&partner(seat)) {
            return Err("draft-taken");
        }
        self.picked.insert(seat, hero);
        self.used.push(hero);
        Ok(())
    }

    pub fn finish(&self, seated: &[usize], pool: &[&'static str], rng: &mut u64) -> BTreeMap<usize, &'static str> {
        let mut out = BTreeMap::new();
        let mut used = self.used.clone();
        for (&seat, &hero) in &self.picked {
            let p = partner(seat);
            if seated.contains(&p) {
                out.insert(p, hero);
            }
        }
        for &seat in seated {
            if out.contains_key(&seat) {
                continue;
            }
            let side = if seat <= HALF { 0 } else { 1 };
            let in_side: Vec<&'static str> = pool
                .iter()
                .enumerate()
                .filter(|(idx, h)| {
                    let i = *idx;
                    (side == 0 && i < SENTINEL_LAST || side == 1 && i >= SENTINEL_LAST) && !used.contains(*h)
                })
                .map(|(_, h)| *h)
                .collect();
            let free: Vec<&'static str> = if in_side.is_empty() {
                pool.iter().copied().filter(|h| !used.contains(h)).collect()
            } else {
                in_side
            };
            if !free.is_empty() {
                let h = free[rand_below(rng, free.len() as u32) as usize];
                used.push(h);
                out.insert(seat, h);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> Vec<&'static str> {
        (0..70).map(|i| Box::leak(format!("h{i:02}").into_boxed_str()) as &'static str).collect()
    }

    #[test]
    fn a_pick_goes_to_the_partner_seat_and_closing_refuses_more_picks() {
        let pool = pool();
        let seated: Vec<usize> = (1..=10).collect();
        let mut vote = Vote::default();
        vote.press(1, "h00", &pool, &seated).unwrap();
        assert_eq!(vote.press(1, "h01", &pool, &seated), Err("draft-picked"));
        assert_eq!(vote.press(2, "h00", &pool, &seated), Err("draft-taken"), "a hero is taken once");
        let mut rng = 9_u64;
        let result = vote.finish(&seated, &pool, &mut rng);
        assert_eq!(result[&6], "h00", "seat 1 picks for seat 6");
        assert_eq!(result.len(), 10, "every seated seat gets a hero");
        let mut heroes: Vec<&str> = result.values().copied().collect();
        heroes.sort();
        heroes.dedup();
        assert_eq!(heroes.len(), 10, "no hero is given twice");
        vote.closed = true;
        assert_eq!(vote.press(2, "h02", &pool, &seated), Err("draft-closed"));
    }

    #[test]
    fn a_seat_with_no_seated_partner_cannot_pick() {
        let pool = pool();
        let seated: Vec<usize> = vec![1];
        let mut vote = Vote::default();
        assert_eq!(vote.press(1, "h00", &pool, &seated), Err("draft-taken"));
    }
}
