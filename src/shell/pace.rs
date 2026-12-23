use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bevy::platform::time::Instant;

const SLICE: Duration = Duration::from_millis(8);
const CROWD: usize = 8;
const CROWD_SLICE: Duration = Duration::from_millis(24);
const SHARE_OF_A_FRAME: u32 = 3;
const LONGEST_SLICE: Duration = Duration::from_secs(1);

enum Window {
    Shut,
    Granted(Duration),
    Until(Instant),
}

struct Pace {
    window: Window,
    waiting: Vec<Waker>,
    granted_at: Option<Instant>,
}

fn slice_after(frame: Duration, waiting: usize) -> Duration {
    let least = if waiting > CROWD { CROWD_SLICE } else { SLICE };
    (frame / SHARE_OF_A_FRAME).clamp(least, LONGEST_SLICE)
}

thread_local! {
    static PACE: RefCell<Pace> = const { RefCell::new(Pace { window: Window::Shut, waiting: Vec::new(), granted_at: None }) };
}

fn has_time() -> bool {
    PACE.with_borrow_mut(|pace| {
        let now = Instant::now();
        if let Window::Granted(length) = pace.window {
            pace.window = Window::Until(now + length);
        }
        matches!(pace.window, Window::Until(end) if now < end)
    })
}

#[derive(Default)]
struct NextFrame {
    parked: bool,
}

impl Future for NextFrame {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        if self.parked {
            return Poll::Ready(());
        }
        self.parked = true;
        PACE.with_borrow_mut(|pace| pace.waiting.push(context.waker().clone()));
        Poll::Pending
    }
}

pub async fn rest() {
    while !has_time() {
        NextFrame::default().await;
    }
}

pub fn grant_slice() {
    let woken = PACE.with_borrow_mut(|pace| {
        let now = Instant::now();
        let frame = pace.granted_at.replace(now).map_or(Duration::ZERO, |last| now - last);
        pace.window = Window::Granted(slice_after(frame, pace.waiting.len()));
        std::mem::take(&mut pace.waiting)
    });
    for waker in woken {
        waker.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::pin::pin;

    const STEP: Duration = Duration::from_millis(3);
    const STEPS: u32 = 12;

    async fn work(done: &Cell<u32>) {
        for _ in 0..STEPS {
            rest().await;
            std::thread::sleep(STEP);
            done.set(done.get() + 1);
        }
    }

    #[test]
    fn a_page_with_long_frames_gives_loading_a_third_of_its_time() {
        assert_eq!(slice_after(Duration::from_millis(16), 1), SLICE);
        assert_eq!(slice_after(Duration::from_millis(16), CROWD + 1), CROWD_SLICE);
        assert_eq!(slice_after(Duration::from_millis(1500), 1), Duration::from_millis(500));
        assert_eq!(slice_after(Duration::from_secs(60), 1), LONGEST_SLICE);
    }

    #[test]
    fn long_work_is_spread_over_frames_and_the_first_job_ends_first() {
        let (first, second) = (Cell::new(0), Cell::new(0));
        let (mut one, mut two) = (pin!(work(&first)), pin!(work(&second)));
        let mut context = Context::from_waker(Waker::noop());
        let (mut one_done, mut two_done) = (false, false);
        assert!(one.as_mut().poll(&mut context).is_pending() && two.as_mut().poll(&mut context).is_pending());
        assert_eq!((first.get(), second.get()), (0, 0), "nothing runs before a frame grants a slice");
        let mut frames = 0;
        while !(one_done && two_done) {
            grant_slice();
            frames += 1;
            let before = first.get() + second.get();
            one_done = one_done || one.as_mut().poll(&mut context).is_ready();
            two_done = two_done || two.as_mut().poll(&mut context).is_ready();
            let ran = first.get() + second.get() - before;
            assert!((1..=3).contains(&ran), "{ran} steps of {STEP:?} in one frame");
            assert!(second.get() == 0 || first.get() == STEPS, "the second job waits for the first");
            assert!(frames <= 2 * STEPS);
        }
        assert!(frames >= 2 * STEPS / 3);
    }
}
