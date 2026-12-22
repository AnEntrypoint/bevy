use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

pub const PATCH_JOB: u32 = 0;
pub const CHUNK_JOB: u32 = 1;
pub const LAND_JOB: u32 = 2;
pub const COLLIDER_JOB: u32 = 3;

const JOB_HEADER_WORDS: usize = 3;
const RESULT_HEADER_BYTES: usize = 8;

#[derive(Default)]
struct Outcome {
    result: Option<Option<Vec<u8>>>,
    waker: Option<Waker>,
}

pub struct JobResult(Rc<RefCell<Outcome>>);

impl Future for JobResult {
    type Output = Option<Vec<u8>>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut outcome = self.0.borrow_mut();
        match outcome.result.take() {
            Some(result) => Poll::Ready(result),
            None => {
                outcome.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

struct Sent {
    worker: usize,
    weight: u32,
    outcome: Rc<RefCell<Outcome>>,
}

#[derive(Default)]
struct Worker {
    ready: bool,
    load: u32,
    outbox: Vec<u32>,
}

#[derive(Default)]
pub struct JobQueue {
    workers: Vec<Worker>,
    sent: HashMap<u32, Sent>,
    next_id: u32,
    built: u32,
    flush_asked: bool,
}

impl JobQueue {
    fn worker(&mut self, index: usize) -> &mut Worker {
        if self.workers.len() <= index {
            self.workers.resize_with(index + 1, Worker::default);
        }
        &mut self.workers[index]
    }

    pub fn worker_ready(&mut self, index: usize) {
        self.worker(index).ready = true;
    }

    pub fn any_ready(&self) -> bool {
        self.workers.iter().any(|worker| worker.ready)
    }

    pub fn lease(&mut self, weight: u32) -> Option<usize> {
        let (index, worker) = self.workers.iter_mut().enumerate().filter(|(_, worker)| worker.ready).min_by_key(|(_, worker)| worker.load)?;
        worker.load += weight;
        Some(index)
    }

    pub fn release(&mut self, index: usize, weight: u32) {
        let worker = self.worker(index);
        worker.load = worker.load.saturating_sub(weight);
    }

    pub fn submit(&mut self, kind: u32, payload: &[u32], weight: u32) -> Option<(JobResult, bool)> {
        let worker = self.lease(weight)?;
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        let outbox = &mut self.workers[worker].outbox;
        outbox.extend_from_slice(&[id, kind, payload.len() as u32]);
        outbox.extend_from_slice(payload);
        let outcome = Rc::new(RefCell::new(Outcome::default()));
        self.sent.insert(id, Sent { worker, weight, outcome: outcome.clone() });
        Some((JobResult(outcome), !std::mem::replace(&mut self.flush_asked, true)))
    }

    pub fn take_outbox(&mut self, index: usize) -> Vec<u32> {
        self.flush_asked = false;
        std::mem::take(&mut self.worker(index).outbox)
    }

    #[must_use]
    pub fn accept(&mut self, mut packed: &[u8]) -> Vec<Waker> {
        let mut wakers = Vec::new();
        while let Some((id, result, rest)) = next_result(packed) {
            packed = rest;
            self.built += u32::from(result.is_some());
            wakers.extend(self.settle(id, result.map(<[u8]>::to_vec)));
        }
        wakers
    }

    #[must_use]
    pub fn worker_lost(&mut self, index: usize) -> Vec<Waker> {
        *self.worker(index) = Worker::default();
        let lost: Vec<u32> = self.sent.iter().filter(|(_, sent)| sent.worker == index).map(|(id, _)| *id).collect();
        lost.into_iter().filter_map(|id| self.settle(id, None)).collect()
    }

    fn settle(&mut self, id: u32, result: Option<Vec<u8>>) -> Option<Waker> {
        let sent = self.sent.remove(&id)?;
        self.release(sent.worker, sent.weight);
        let mut outcome = sent.outcome.borrow_mut();
        outcome.result = Some(result);
        outcome.waker.take()
    }

    pub fn pending(&self) -> usize {
        self.sent.len()
    }

    pub fn built(&self) -> u32 {
        self.built
    }
}

fn next_result(packed: &[u8]) -> Option<(u32, Option<&[u8]>, &[u8])> {
    let (header, rest) = packed.split_at_checked(RESULT_HEADER_BYTES)?;
    let word = |at: usize| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
    let (id, length) = (word(0), word(4));
    if length == u32::MAX {
        return Some((id, None, rest));
    }
    let (bytes, rest) = rest.split_at_checked(length as usize)?;
    Some((id, Some(bytes), rest))
}

pub fn push_result(packed: &mut Vec<u8>, id: u32, result: Option<&[u8]>) {
    packed.extend_from_slice(&id.to_le_bytes());
    packed.extend_from_slice(&result.map_or(u32::MAX, |bytes| bytes.len() as u32).to_le_bytes());
    packed.extend_from_slice(result.unwrap_or_default());
}

#[derive(Default)]
pub struct JobInbox {
    words: Vec<u32>,
    at: usize,
}

impl JobInbox {
    pub fn queue(&mut self, words: &[u32]) {
        if self.at == self.words.len() {
            self.words.clear();
            self.at = 0;
        }
        self.words.extend_from_slice(words);
    }

    pub fn next(&mut self) -> Option<(u32, u32, Vec<u32>)> {
        let header = self.words.get(self.at..self.at + JOB_HEADER_WORDS)?;
        let (id, kind, length) = (header[0], header[1], header[2] as usize);
        let start = self.at + JOB_HEADER_WORDS;
        let payload = self.words.get(start..start + length)?.to_vec();
        self.at = start + length;
        Some((id, kind, payload))
    }
}

pub fn float_words(values: &[f64]) -> Vec<u32> {
    values.iter().flat_map(|value| [(value.to_bits() >> 32) as u32, value.to_bits() as u32]).collect()
}

pub fn words_float(words: &[u32]) -> f64 {
    f64::from_bits((u64::from(words[0]) << 32) | u64::from(words[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll(job: &mut JobResult) -> Poll<Option<Vec<u8>>> {
        Pin::new(job).poll(&mut Context::from_waker(Waker::noop()))
    }

    fn run_all(queue: &mut JobQueue, worker: usize) -> Vec<(u32, u32, Vec<u32>)> {
        let mut inbox = JobInbox::default();
        inbox.queue(&queue.take_outbox(worker));
        std::iter::from_fn(|| inbox.next()).collect()
    }

    #[test]
    fn jobs_reach_the_least_loaded_worker_and_every_result_reaches_its_own_job() {
        let mut queue = JobQueue::default();
        assert!(queue.submit(PATCH_JOB, &[1], 1).is_none(), "no worker is ready");
        queue.worker_ready(1);
        queue.worker_ready(0);
        let mut jobs: Vec<JobResult> = Vec::new();
        for n in 0..5u32 {
            let (job, flush) = queue.submit(CHUNK_JOB, &vec![n; n as usize], 1).unwrap();
            assert_eq!(flush, n == 0, "one flush is asked for per batch");
            jobs.push(job);
        }
        let sent = [run_all(&mut queue, 0), run_all(&mut queue, 1)];
        assert_eq!((sent[0].len(), sent[1].len()), (3, 2));
        assert!(jobs.iter_mut().all(|job| poll(job).is_pending()));
        let mut packed = Vec::new();
        for (id, kind, payload) in sent[1].iter().chain(&sent[0]).rev() {
            assert_eq!(*kind, CHUNK_JOB);
            let answer: Vec<u8> = payload.iter().map(|word| *word as u8 + 10).collect();
            push_result(&mut packed, *id, (payload.len() != 3).then_some(answer.as_slice()));
        }
        assert_eq!(queue.accept(&packed).len(), 5);
        for (n, job) in jobs.iter_mut().enumerate() {
            let expected = (n != 3).then(|| vec![n as u8 + 10; n]);
            assert_eq!(poll(job), Poll::Ready(expected));
        }
        assert_eq!((queue.pending(), queue.built()), (0, 4));
        assert!(queue.submit(PATCH_JOB, &[], 1).unwrap().1, "a new batch asks for its own flush");
    }

    #[test]
    fn a_lost_worker_fails_its_jobs_and_takes_no_more() {
        let mut queue = JobQueue::default();
        queue.worker_ready(0);
        queue.worker_ready(1);
        let (mut first, _) = queue.submit(PATCH_JOB, &[1], 1).unwrap();
        let (mut second, _) = queue.submit(PATCH_JOB, &[2], 1).unwrap();
        assert!(poll(&mut first).is_pending() && poll(&mut second).is_pending());
        assert_eq!(queue.worker_lost(0).len(), 1);
        assert_eq!(poll(&mut first), Poll::Ready(None));
        assert!(poll(&mut second).is_pending());
        assert_eq!(queue.lease(1), Some(1));
        assert_eq!(queue.lease(1), Some(1), "only the living worker is picked however loaded it is");
        let _ = queue.worker_lost(1);
        assert_eq!(poll(&mut second), Poll::Ready(None));
        assert!(!queue.any_ready());
    }

    #[test]
    fn a_heavy_lease_steers_jobs_to_the_other_workers() {
        let mut queue = JobQueue::default();
        (0..2).for_each(|index| queue.worker_ready(index));
        let heavy = queue.lease(1_000).unwrap();
        for _ in 0..10 {
            drop(queue.submit(PATCH_JOB, &[], 1).unwrap());
        }
        assert_eq!(run_all(&mut queue, heavy).len(), 0);
        assert_eq!(run_all(&mut queue, 1 - heavy).len(), 10);
        queue.release(heavy, 1_000);
        assert_eq!(queue.lease(1), Some(heavy));
    }

    #[test]
    fn floats_cross_as_words_bit_for_bit() {
        for value in [0.1, -63_600.5, f64::MIN_POSITIVE, 1e300] {
            assert_eq!(words_float(&float_words(&[value])).to_bits(), value.to_bits());
        }
    }
}
