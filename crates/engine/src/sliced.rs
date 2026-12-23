use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

pub async fn pause() {
    let mut paused = false;
    poll_fn(|_| if std::mem::replace(&mut paused, true) { Poll::Ready(()) } else { Poll::Pending }).await;
}

pub fn at_once<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut context) {
            return done;
        }
    }
}

pub struct Work<T>(Pin<Box<dyn Future<Output = T> + Send + Sync>>);

impl<T> Work<T> {
    pub fn new(work: impl Future<Output = T> + Send + Sync + 'static) -> Work<T> {
        Work(Box::pin(work))
    }

    pub fn step(&mut self) -> Option<T> {
        match self.0.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(done) => Some(done),
            Poll::Pending => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn count(to: u32) -> u32 {
        let mut sum = 0;
        for n in 1..=to {
            sum += n;
            pause().await;
        }
        sum
    }

    #[test]
    fn work_stops_at_every_pause_and_ends_with_the_result_of_one_go() {
        let mut work = Work::new(count(4));
        let steps = (0..4).filter(|_| work.step().is_none()).count();
        assert_eq!((steps, work.step()), (4, Some(10)));
        assert_eq!(at_once(count(4)), 10);
    }
}
