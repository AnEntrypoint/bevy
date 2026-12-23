use std::collections::{BTreeMap, VecDeque};

pub const DATAGRAM_OVERHEAD: usize = 85;
pub const TAIL_JITTERS_MAX: f64 = 12.0;
const TAIL_CHANCE: f64 = 0.04;
const QUEUE_MAX_MS: f64 = 4000.0;
const RETRIES_MAX: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub every_ms: f64,
    pub lasts_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub delay_ms: f64,
    pub jitter_ms: f64,
    pub loss: f64,
    pub burst: f64,
    pub duplicate: f64,
    pub reorder: f64,
    pub bytes_per_second: f64,
    pub cuts: Option<Cut>,
}

pub const GOOD: Profile =
    Profile { delay_ms: 20.0, jitter_ms: 5.0, loss: 0.001, burst: 1.0, duplicate: 0.0, reorder: 0.0, bytes_per_second: f64::INFINITY, cuts: None };
pub const LOSSY: Profile = Profile { delay_ms: 100.0, jitter_ms: 30.0, loss: 0.05, burst: 1.5, reorder: 0.02, ..GOOD };
pub const AWFUL: Profile = Profile { delay_ms: 300.0, jitter_ms: 125.0, loss: 0.2, burst: 4.0, duplicate: 0.01, reorder: 0.02, ..GOOD };
pub const THIN: Profile = Profile { delay_ms: 150.0, jitter_ms: 50.0, loss: 0.03, bytes_per_second: 2000.0, ..GOOD };
pub const FLAP: Profile =
    Profile { delay_ms: 100.0, jitter_ms: 20.0, loss: 0.02, cuts: Some(Cut { every_ms: 60_000.0, lasts_ms: 10_000.0 }), ..GOOD };
pub const MEASURED: Profile =
    Profile { delay_ms: 150.0, jitter_ms: 110.0, loss: 0.05, burst: 2.0, reorder: 0.01, bytes_per_second: 130_000.0, ..GOOD };

pub const PROFILES: [(&str, Profile); 6] =
    [("good", GOOD), ("lossy", LOSSY), ("awful", AWFUL), ("thin", THIN), ("flap", FLAP), ("measured", MEASURED)];

impl Profile {
    pub fn is_cut(&self, at_ms: f64) -> bool {
        self.cuts.is_some_and(|cut| at_ms.rem_euclid(cut.every_ms) >= cut.every_ms - cut.lasts_ms)
    }
}

#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed)
    }

    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn chance(&mut self, probability: f64) -> bool {
        self.unit() < probability
    }
}

#[derive(Clone, Debug)]
struct Path {
    profile: Profile,
    random: Random,
    losing: bool,
    free_at: f64,
    severed_until: f64,
}

impl Path {
    fn new(seed: u64, profile: Profile) -> Path {
        Path { profile, random: Random::new(seed), losing: false, free_at: 0.0, severed_until: f64::NEG_INFINITY }
    }

    fn is_cut(&self, at_ms: f64) -> bool {
        at_ms < self.severed_until || self.profile.is_cut(at_ms)
    }

    fn drops(&mut self) -> bool {
        let Profile { loss, burst, .. } = self.profile;
        let run = burst.max(1.0);
        self.losing = if self.losing { !self.random.chance(1.0 / run) } else { self.random.chance(loss / (run * (1.0 - loss).max(0.01))) };
        self.losing
    }

    fn departs(&mut self, now_ms: f64, bytes: usize) -> Option<f64> {
        let start = self.free_at.max(now_ms);
        if start - now_ms > QUEUE_MAX_MS {
            return None;
        }
        self.free_at = start + (bytes + DATAGRAM_OVERHEAD) as f64 / self.profile.bytes_per_second * 1000.0;
        Some(self.free_at)
    }

    fn travel(&mut self) -> f64 {
        let Profile { delay_ms, jitter_ms, reorder, .. } = self.profile;
        let mut travel = delay_ms + jitter_ms * (self.random.unit() + self.random.unit() - 1.0);
        if self.random.chance(TAIL_CHANCE) {
            travel += jitter_ms * (1.0 / self.random.unit().max(1e-9).sqrt()).min(TAIL_JITTERS_MAX);
        }
        if self.random.chance(reorder) {
            travel += self.random.unit() * (delay_ms + jitter_ms);
        }
        travel.max(1.0)
    }

    fn arrival(&mut self, now_ms: f64, bytes: usize) -> Option<f64> {
        if self.is_cut(now_ms) {
            return None;
        }
        let departed = self.departs(now_ms, bytes)?;
        let dropped = self.drops();
        let at = departed + self.travel();
        (!dropped && !self.is_cut(at)).then_some(at)
    }
}

#[derive(Clone, Debug)]
pub struct LossyLink {
    path: Path,
    flying: BTreeMap<(u64, u64), Vec<u8>>,
    sent: u64,
    dropped: u64,
}

fn micros(ms: f64) -> u64 {
    (ms.max(0.0) * 1000.0) as u64
}

impl LossyLink {
    pub fn new(seed: u64, profile: Profile) -> LossyLink {
        LossyLink { path: Path::new(seed, profile), flying: BTreeMap::new(), sent: 0, dropped: 0 }
    }

    pub fn send(&mut self, now_ms: f64, bytes: Vec<u8>) {
        self.sent += 1;
        let Some(at) = self.path.arrival(now_ms, bytes.len()) else {
            self.dropped += 1;
            return;
        };
        if self.path.random.chance(self.path.profile.duplicate) {
            let again = at + self.path.random.unit() * self.path.travel();
            self.flying.insert((micros(again), self.sent * 2 + 1), bytes.clone());
        }
        self.flying.insert((micros(at), self.sent * 2), bytes);
    }

    pub fn arrive(&mut self, now_ms: f64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(first) = self.flying.first_entry() {
            if first.key().0 > micros(now_ms) {
                break;
            }
            out.push(first.remove());
        }
        out
    }

    pub fn sever_until(&mut self, until_ms: f64) {
        self.path.severed_until = until_ms;
    }

    pub fn sent(&self) -> u64 {
        self.sent
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[derive(Clone, Debug)]
pub struct ReliableLink {
    path: Path,
    flying: VecDeque<(f64, Vec<u8>)>,
    last_at: f64,
}

impl ReliableLink {
    pub fn new(seed: u64, profile: Profile) -> ReliableLink {
        ReliableLink { path: Path::new(seed, profile), flying: VecDeque::new(), last_at: 0.0 }
    }

    pub fn send(&mut self, now_ms: f64, bytes: Vec<u8>) {
        let wait = 2.0 * (self.path.profile.delay_ms + self.path.profile.jitter_ms) + 200.0;
        let mut at = now_ms;
        for _ in 0..RETRIES_MAX {
            if let Some(arrival) = self.path.arrival(at, bytes.len()) {
                at = arrival;
                break;
            }
            at += wait;
        }
        self.last_at = self.last_at.max(at);
        self.flying.push_back((self.last_at, bytes));
    }

    pub fn arrive(&mut self, now_ms: f64) -> Vec<Vec<u8>> {
        let ready = self.flying.iter().take_while(|(at, _)| *at <= now_ms).count();
        self.flying.drain(..ready).map(|(_, bytes)| bytes).collect()
    }

    pub fn sever_until(&mut self, until_ms: f64) {
        self.path.severed_until = until_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrivals(seed: u64, profile: Profile, packets: u32, every_ms: f64) -> Vec<(u32, f64)> {
        let mut link = LossyLink::new(seed, profile);
        let mut out = Vec::new();
        for step in 0..packets + 20_000 {
            let now = f64::from(step) * every_ms;
            if step < packets {
                link.send(now, step.to_le_bytes().to_vec());
            }
            for bytes in link.arrive(now) {
                let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                out.push((id, now - f64::from(id) * every_ms));
            }
        }
        out
    }

    #[test]
    fn a_seed_repeats_its_schedule_and_another_seed_does_not() {
        assert_eq!(arrivals(7, AWFUL, 500, 60.0), arrivals(7, AWFUL, 500, 60.0));
        assert_ne!(arrivals(7, AWFUL, 500, 60.0), arrivals(8, AWFUL, 500, 60.0));
    }

    #[test]
    fn loss_matches_the_profile_and_comes_in_runs() {
        let mut path = Path::new(3, AWFUL);
        let fates: Vec<bool> = (0..200_000).map(|_| path.drops()).collect();
        let lost = fates.iter().filter(|lost| **lost).count() as f64;
        let runs = fates.windows(2).filter(|pair| !pair[0] && pair[1]).count() as f64;
        assert!((lost / fates.len() as f64 - AWFUL.loss).abs() < 0.02, "loss {}", lost / fates.len() as f64);
        assert!((lost / runs - AWFUL.burst).abs() < 0.4, "run {}", lost / runs);
    }

    #[test]
    fn delay_has_a_heavy_tail_and_packets_overtake_each_other() {
        let seen = arrivals(5, MEASURED, 20_000, 60.0);
        let mut late: Vec<f64> = seen.iter().map(|(_, late)| *late).collect();
        late.sort_by(f64::total_cmp);
        let at = |share: f64| late[(late.len() as f64 * share) as usize];
        assert!((at(0.5) - MEASURED.delay_ms).abs() < 70.0, "median {}", at(0.5));
        assert!(at(0.999) > MEASURED.delay_ms + 4.0 * MEASURED.jitter_ms, "tail {}", at(0.999));
        assert!(seen.windows(2).any(|pair| pair[1].0 < pair[0].0));
    }

    #[test]
    fn a_thin_link_queues_what_exceeds_its_rate() {
        let mut link = LossyLink::new(1, Profile { loss: 0.0, jitter_ms: 0.0, ..THIN });
        for _ in 0..4 {
            link.send(0.0, vec![0; 1000 - DATAGRAM_OVERHEAD]);
        }
        assert_eq!(link.arrive(THIN.delay_ms + 499.0).len(), 0);
        assert_eq!(link.arrive(THIN.delay_ms + 501.0).len(), 1);
        assert_eq!(link.arrive(THIN.delay_ms + 2001.0).len(), 3);
    }

    #[test]
    fn nothing_crosses_a_cut_and_the_reliable_link_delivers_after_it_in_order() {
        let steady = Profile { loss: 0.0, ..FLAP };
        let mut link = LossyLink::new(1, steady);
        link.send(55_000.0, vec![1]);
        assert!(link.arrive(100_000.0).is_empty());
        link.send(100_500.0, vec![2]);
        assert_eq!(link.arrive(103_000.0), vec![vec![2]]);
        let mut reliable = ReliableLink::new(1, Profile { loss: 0.3, ..FLAP });
        for id in 0..50u8 {
            reliable.send(49_000.0 + f64::from(id) * 40.0, vec![id]);
        }
        let before = reliable.arrive(59_999.0).len();
        assert!(before < 50, "{before} crossed");
        assert_eq!(before + reliable.arrive(200_000.0).len(), 50);
    }

    #[test]
    fn the_reliable_link_never_reorders() {
        let mut reliable = ReliableLink::new(9, AWFUL);
        for id in 0..200u8 {
            reliable.send(f64::from(id) * 20.0, vec![id]);
        }
        let got: Vec<u8> = reliable.arrive(1e9).into_iter().flatten().collect();
        assert_eq!(got, (0..200).collect::<Vec<u8>>());
    }
}
