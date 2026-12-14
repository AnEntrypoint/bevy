use super::seam::PlayerId;
use crate::games::moba::draft_random::{RandomDraft, RD_STAGE_TICKS, START_TICKS};
use crate::games::moba::draft_single::{SingleDraft, SD_WINDOW_TICKS};

pub const DRAFT_SEED: u64 = 0x5EED_D12A_F700_0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Default,
    Random,
    Single,
    Captains,
    Vote,
    Cards,
}

impl Mode {
    pub fn from_code(code: u8) -> Mode {
        match code {
            1 => Mode::Random,
            2 => Mode::Single,
            3 => Mode::Captains,
            4 => Mode::Vote,
            5 => Mode::Cards,
            _ => Mode::Default,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Mode::Default => 0,
            Mode::Random => 1,
            Mode::Single => 2,
            Mode::Captains => 3,
            Mode::Vote => 4,
            Mode::Cards => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Default => "random pool",
            Mode::Random => "random draft (rd)",
            Mode::Single => "single draft (sd)",
            Mode::Captains => "captains (cm)",
            Mode::Vote => "random vote (rv)",
            Mode::Cards => "captains draft (cd)",
        }
    }

    pub fn needs_picks(self) -> bool {
        matches!(self, Mode::Captains | Mode::Vote | Mode::Cards)
    }
}

pub fn auto_draft(mode: Mode, seats: &[PlayerId], seed: u64) -> Option<Vec<(PlayerId, &'static str)>> {
    let mut rng = seed.max(1);
    match mode {
        Mode::Random => {
            let mut draft = RandomDraft::setup(&mut rng);
            let present = |seat: usize| seat >= 1 && seats.contains(&((seat - 1) as PlayerId));
            let mut out = Vec::new();
            for clock in 0..=START_TICKS + 6 * RD_STAGE_TICKS {
                out.extend(draft.tick(clock, &mut rng, &present));
                if draft.finished {
                    break;
                }
            }
            Some(out.into_iter().map(|(seat, hero)| ((seat - 1) as PlayerId, hero)).collect())
        }
        Mode::Single => {
            let seated: Vec<usize> = seats.iter().map(|&seat| usize::from(seat) + 1).collect();
            let mut draft = SingleDraft::setup(&seated, &mut rng);
            Some(draft.tick(SD_WINDOW_TICKS).into_iter().map(|(seat, hero)| ((seat - 1) as PlayerId, hero)).collect())
        }
        Mode::Default | Mode::Captains | Mode::Vote | Mode::Cards => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_codes_round_trip_and_unknown_codes_fall_back_to_the_default_pool() {
        for mode in [Mode::Default, Mode::Random, Mode::Single, Mode::Captains, Mode::Vote, Mode::Cards] {
            assert_eq!(Mode::from_code(mode.code()), mode);
        }
        assert_eq!(Mode::from_code(99), Mode::Default);
        assert!(Mode::Captains.needs_picks() && Mode::Vote.needs_picks() && Mode::Cards.needs_picks());
        assert!(!Mode::Random.needs_picks() && !Mode::Single.needs_picks());
    }

    #[test]
    fn the_single_draft_gives_each_seated_player_one_distinct_hero() {
        let seats: Vec<PlayerId> = vec![0, 2, 4, 6, 8];
        let picks = auto_draft(Mode::Single, &seats, DRAFT_SEED).expect("single draft settles by itself");
        let mut got: Vec<PlayerId> = picks.iter().map(|(seat, _)| *seat).collect();
        got.sort();
        assert_eq!(got, seats);
        let mut heroes: Vec<&str> = picks.iter().map(|(_, hero)| *hero).collect();
        heroes.sort();
        heroes.dedup();
        assert_eq!(heroes.len(), seats.len(), "no two seats share a hero");
    }

    #[test]
    fn the_random_draft_settles_with_distinct_heroes_and_the_same_picks_for_the_same_seed() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let first = auto_draft(Mode::Random, &seats, DRAFT_SEED).expect("random draft settles by itself");
        assert!(!first.is_empty());
        let mut heroes: Vec<&str> = first.iter().map(|(_, hero)| *hero).collect();
        heroes.sort();
        heroes.dedup();
        assert_eq!(heroes.len(), first.len());
        assert_eq!(auto_draft(Mode::Random, &seats, DRAFT_SEED), Some(first));
    }

    #[test]
    fn the_modes_that_need_picks_are_not_settled_here() {
        for mode in [Mode::Default, Mode::Captains, Mode::Vote, Mode::Cards] {
            assert!(auto_draft(mode, &[0, 1], DRAFT_SEED).is_none());
        }
    }
}
