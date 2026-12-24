use super::gpu::ShoreTier;

pub const LATE_MOST_S: f64 = 1.0;
pub const REST_LEAST_S: f64 = 1.0;
pub const REST_MOST_S: f64 = 16.0;
pub const KEPT_S: f64 = 30.0;
pub const LATE_LONG_S: f64 = 5.0;
const LATE_FADES_S: f64 = 1.5;
const LATE_HIDDEN_S: f64 = 0.3;
const CATCH_UP_SHARE: f64 = 0.1;
const STEADY_STEPS: f64 = 0.75;
const SLOW_SHARE: f64 = 1.05;
const PACE_FRAMES: f64 = 20.0;
const FRAME_MOST_S: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keeps {
    Time,
    Yields,
    Rests,
}

#[derive(Clone, Copy, Debug)]
pub struct Pace {
    tier: ShoreTier,
    keeps: Keeps,
    owed_s: f64,
    late_s: f64,
    last_steps: u32,
    frame_s: f64,
    sea_s: Option<f64>,
    jumped: bool,
    rest_left_s: f64,
    next_rest_s: f64,
    kept_s: f64,
}

impl Pace {
    pub fn new(tier: ShoreTier) -> Pace {
        Pace {
            tier,
            keeps: Keeps::Time,
            owed_s: 0.0,
            late_s: 0.0,
            last_steps: 0,
            frame_s: 0.0,
            sea_s: None,
            jumped: false,
            rest_left_s: 0.0,
            next_rest_s: REST_LEAST_S,
            kept_s: 0.0,
        }
    }

    pub fn behind_s(&self) -> f64 {
        self.owed_s + self.late_s
    }

    pub fn yields(&self) -> bool {
        self.keeps == Keeps::Yields
    }

    pub fn rests(&self) -> bool {
        self.keeps == Keeps::Rests
    }

    pub fn forget(&mut self) {
        (self.owed_s, self.late_s, self.last_steps) = (0.0, 0.0, 0);
        if self.yields() {
            self.keeps = Keeps::Time;
        }
    }

    pub fn wake(&mut self) {
        self.keeps = Keeps::Time;
        self.forget();
    }

    pub fn measure(&mut self, delta_s: f64, sea_s: f64) {
        self.frame_s += (delta_s.min(FRAME_MOST_S) - self.frame_s) / PACE_FRAMES;
        self.jumped = self.sea_s.is_some_and(|last| (sea_s - last - delta_s).abs() > LATE_MOST_S);
        self.sea_s = Some(sea_s);
    }

    pub fn steps(&mut self, delta_s: f64, due: bool, strength: f64) -> Option<u32> {
        if self.rests() {
            self.rest_left_s -= delta_s;
            if self.rest_left_s > 0.0 || self.is_slow() {
                return None;
            }
            self.wake();
        }
        let steps = self.owed(delta_s, due);
        let hidden = strength <= 0.0;
        let behind_s = self.behind_s();
        if self.jumped || delta_s > LATE_MOST_S || behind_s > 2.0 * LATE_LONG_S || (hidden && (self.yields() || (self.is_slow() && behind_s > LATE_HIDDEN_S))) {
            self.rest();
            return None;
        }
        let gives_way = behind_s > LATE_LONG_S || (self.is_slow() && (self.yields() || behind_s > LATE_FADES_S));
        self.keeps = if gives_way { Keeps::Yields } else { Keeps::Time };
        self.kept_s = if strength >= 1.0 { self.kept_s + delta_s } else { 0.0 };
        if self.kept_s >= KEPT_S {
            self.next_rest_s = REST_LEAST_S;
        }
        Some(steps)
    }

    fn is_slow(&self) -> bool {
        self.frame_s > f64::from(self.tier.most_steps()) * self.tier.step_s() * SLOW_SHARE
    }

    fn rest(&mut self) {
        self.forget();
        self.keeps = Keeps::Rests;
        self.kept_s = 0.0;
        self.rest_left_s = self.next_rest_s;
        self.next_rest_s = (self.next_rest_s * 2.0).min(REST_MOST_S);
    }

    fn owed(&mut self, delta_s: f64, due: bool) -> u32 {
        let (step_s, most) = (self.tier.step_s(), self.tier.most_steps());
        let caught_up = self.late_s.min(delta_s * CATCH_UP_SHARE);
        self.late_s -= caught_up;
        self.owed_s += delta_s + caught_up;
        let owed = self.owed_s / step_s;
        let steady = (owed - f64::from(self.last_steps)).abs() <= STEADY_STEPS;
        let wanted = if steady { self.last_steps } else { owed.round().max(0.0) as u32 };
        let steps = wanted.min(most).max(u32::from(due));
        self.last_steps = steps;
        self.owed_s -= f64::from(steps) * step_s;
        if self.owed_s > STEADY_STEPS * step_s {
            let over_s = (self.owed_s / step_s).round() * step_s;
            self.owed_s -= over_s;
            self.late_s += over_s;
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paced(pace: &mut Pace, delta_s: f64) -> u32 {
        pace.steps(delta_s, false, 1.0).expect("the pace has to keep time")
    }

    #[test]
    fn every_tier_keeps_real_time_down_to_thirty_frames_a_second() {
        for tier in ShoreTier::ALL {
            for rate in [144.0, 90.0, 60.0, 45.0, 30.0] {
                let mut pace = Pace::new(tier);
                let (frames, uneven) = ((rate * 20.0) as u32, 0.0005);
                let mut simulated = 0.0;
                for n in 0..frames {
                    let delta_s = 1.0 / rate + if n % 2 == 0 { uneven } else { -uneven };
                    pace.measure(delta_s, f64::from(n) / rate);
                    simulated += f64::from(paced(&mut pace, delta_s)) * tier.step_s();
                    assert!(pace.late_s <= 2.0 * tier.step_s(), "{tier:?} at {rate} frames a second is {} s late", pace.late_s);
                }
                let passed = f64::from(frames) / rate;
                assert!((simulated - passed).abs() < 3.0 * tier.step_s(), "{tier:?} at {rate} frames a second simulated {simulated} of {passed} s");
                assert!(!pace.is_slow(), "{tier:?} calls {rate} frames a second slow");
            }
        }
    }

    #[test]
    fn frames_of_one_step_with_a_little_jitter_take_one_step_each() {
        let mut pace = Pace::new(ShoreTier::Medium);
        for (n, uneven) in [0.002, -0.003, 0.001, 0.0, -0.001, 0.003, -0.002].into_iter().cycle().take(700).enumerate() {
            assert_eq!(paced(&mut pace, 1.0 / 60.0 + uneven), 1, "frame {n}");
        }
    }

    #[test]
    fn a_short_slow_stretch_slows_the_swell_with_the_water_and_the_delay_drifts_away() {
        for tier in ShoreTier::ALL {
            let mut pace = Pace::new(tier);
            let (mut real, mut simulated, mut swell) = (0.0, 0.0, 0.0);
            for delta_s in [0.05, 0.066, 0.1, 0.12, 0.07] {
                let steps = paced(&mut pace, delta_s);
                assert!(steps <= tier.most_steps(), "{tier:?} took {steps} steps in one frame");
                real += delta_s;
                simulated += f64::from(steps) * tier.step_s();
                let now = real - pace.behind_s();
                assert!((now - simulated).abs() < 1e-6, "{tier:?}: the swell is at {now} s and the water at {simulated} s");
                assert!(now - swell <= f64::from(tier.most_steps()) * tier.step_s() + 1e-6, "{tier:?}: the swell bunched up");
                swell = now;
            }
            let mut before = pace.behind_s();
            assert!(before > 0.2 && !pace.yields(), "{tier:?} is {before} s late after five slow frames");
            for _ in 0..300 {
                paced(&mut pace, 1.0 / 60.0);
                let behind = pace.behind_s();
                assert!(before - behind < 1.6 * tier.step_s(), "{tier:?} jumped from {before} to {behind} s late");
                before = behind;
            }
            assert!(before.abs() <= tier.step_s(), "{tier:?} is still {before} s late");
        }
    }

    #[test]
    fn a_page_that_keeps_failing_tries_less_and_less_often_until_it_holds() {
        let mut pace = Pace::new(ShoreTier::Medium);
        let mut rests = Vec::new();
        for _ in 0..9 {
            assert_eq!(pace.steps(LATE_MOST_S * 2.0, false, 1.0), None);
            let mut rested = 0;
            while pace.steps(0.25, false, 0.0).is_none() {
                rested += 1;
            }
            rests.push(f64::from(rested + 1) * 0.25);
        }
        assert_eq!(rests, [1.0, 2.0, 4.0, 8.0, 16.0, 16.0, 16.0, 16.0, 16.0]);
        for _ in 0..(KEPT_S * 60.0) as u32 + 2 {
            paced(&mut pace, 1.0 / 60.0);
        }
        assert_eq!(pace.next_rest_s, REST_LEAST_S);
    }

    #[test]
    fn a_sea_clock_that_jumps_rests_the_water_and_a_small_correction_does_not() {
        let mut pace = Pace::new(ShoreTier::Medium);
        let mut sea_s = 9000.0;
        for frame in 0..200 {
            sea_s += 1.0 / 60.0 + if frame == 100 { 0.4 } else { 0.0 };
            pace.measure(1.0 / 60.0, sea_s);
            paced(&mut pace, 1.0 / 60.0);
        }
        pace.measure(0.25, sea_s + 5.0);
        assert_eq!(pace.steps(0.25, false, 1.0), None);
        assert!(pace.rests() && pace.behind_s() == 0.0);
    }
}
