const QUICK_MS: f64 = 250.0;
const SLOW_MS: f64 = 1000.0;
const QUICK_TURNS: u32 = 8;
const SLOW_TURNS: u32 = 2;

#[derive(Default)]
pub struct Rhythm {
    turned_at: Option<f64>,
    quick: u32,
    slow: u32,
    slowed_down: bool,
}

impl Rhythm {
    pub fn turn(&mut self, now_ms: f64) {
        let Some(before) = self.turned_at.replace(now_ms) else { return };
        let frame_ms = now_ms - before;
        if frame_ms < QUICK_MS {
            (self.quick, self.slow) = (self.quick.saturating_add(1), 0);
        } else if frame_ms >= SLOW_MS && self.quick >= QUICK_TURNS {
            self.slow += 1;
        }
        if self.slow == SLOW_TURNS {
            (self.quick, self.slow, self.slowed_down) = (0, 0, true);
        }
    }

    pub fn take_slowed_down(&mut self) -> bool {
        std::mem::take(&mut self.slowed_down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slowed_down(frames_ms: &[(u32, f64)]) -> u32 {
        let (mut rhythm, mut now_ms, mut times) = (Rhythm::default(), 0.0, 0);
        rhythm.turn(now_ms);
        for &(count, frame_ms) in frames_ms {
            for _ in 0..count {
                now_ms += frame_ms;
                rhythm.turn(now_ms);
                times += u32::from(rhythm.take_slowed_down());
            }
        }
        times
    }

    #[test]
    fn only_a_page_that_was_quick_and_stays_slow_has_slowed_down() {
        assert_eq!(slowed_down(&[(100, 16.0), (100, 4000.0)]), 1);
        assert_eq!(slowed_down(&[(100, 16.0), (1, 4000.0), (100, 16.0), (1, 4000.0)]), 0, "one long frame is a hitch");
        assert_eq!(slowed_down(&[(100, 4000.0)]), 0, "it was never quick");
        assert_eq!(slowed_down(&[(100, 16.0), (100, 500.0)]), 0);
        assert_eq!(slowed_down(&[(100, 16.0), (5, 4000.0), (100, 40.0), (5, 4000.0)]), 2);
    }
}
