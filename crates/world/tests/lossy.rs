use jayzee_world::clock::TICK_MS;
use jayzee_world::lossy::{AWFUL, LOSSY, LossyLink, MEASURED, PROFILES, Profile, Random, ReliableLink};
use jayzee_world::stream::{BulkReceiver, BulkSender, History, PACKET_MAX, PacketKind, SharedClock, TickReceiver, TickSender, Uplink, UplinkReceiver, kind};
use std::collections::BTreeMap;

const STEPS_PER_TICK: u64 = 5;
const STEP_MS: f64 = TICK_MS / STEPS_PER_TICK as f64;
const TICKS_PER_MINUTE: u64 = 16 * 60;
const ORDER_BYTES: usize = 19;
const HASH_EVERY: u64 = 16;
const BYTES_PER_SECOND_MAX: f64 = 1510.0;

struct Bounds {
    median: f64,
    p99: f64,
    worst: f64,
    clock: f64,
    cycle: f64,
}

fn bounds(profile: &Profile) -> Bounds {
    let one_way = profile.delay_ms + profile.jitter_ms;
    let cycle = 2.0 * one_way + 400.0;
    let queue = if profile.bytes_per_second < 10_000.0 { 900.0 } else { 0.0 };
    let cut = profile.cuts.map_or(0.0, |cut| cut.lasts_ms);
    let steady = one_way + 4.0 * TICK_MS + queue;
    Bounds {
        median: steady + profile.loss * cycle,
        p99: steady + 4.0 * cycle + cut,
        worst: steady + 14.0 * cycle + queue + cut,
        clock: profile.jitter_ms + 2.0 * TICK_MS + queue,
        cycle,
    }
}

struct Client {
    id: u32,
    skew: f64,
    down: LossyLink,
    up: LossyLink,
    stream: TickReceiver,
    clock: SharedClock,
    clock_error: f64,
    uplink: Uplink,
    requests: UplinkReceiver,
    asked: u32,
    expected: u64,
    lags: Vec<f64>,
    down_bytes: usize,
}

struct Room {
    step: u64,
    host: TickSender,
    truth: Vec<Vec<u8>>,
    clients: Vec<Client>,
    random: Random,
    applied: BTreeMap<u32, u32>,
    ticking: bool,
}

impl Room {
    fn new(seed: u64) -> Room {
        Room {
            step: 0,
            host: TickSender::with_epoch(1, 0),
            truth: Vec::new(),
            clients: Vec::new(),
            random: Random::new(seed),
            applied: BTreeMap::new(),
            ticking: true,
        }
    }

    fn now(&self) -> f64 {
        self.step as f64 * STEP_MS
    }

    fn enter(&mut self, id: u32, profile: Profile, from_tick: u64) {
        assert!(self.host.join(id, from_tick));
        self.clients.push(Client {
            id,
            skew: f64::from(id) * 7919.0,
            down: LossyLink::new(self.random.bits(), profile),
            up: LossyLink::new(self.random.bits(), profile),
            stream: TickReceiver::new(from_tick),
            clock: SharedClock::new(),
            clock_error: 0.0,
            uplink: Uplink::new(1),
            requests: UplinkReceiver::new(),
            asked: 0,
            expected: from_tick,
            lags: Vec::new(),
            down_bytes: 0,
        });
    }

    fn take_requests(&mut self) -> Vec<u8> {
        let mut blob = Vec::new();
        for client in &mut self.clients {
            for (seq, bytes) in client.requests.by_ref() {
                let last = self.applied.entry(client.id).or_insert(0);
                assert_eq!(seq, *last + 1, "client {} request applied out of turn", client.id);
                assert_eq!(bytes[..4], seq.to_le_bytes());
                *last = seq;
                blob.extend_from_slice(&bytes);
            }
        }
        blob
    }

    fn host_tick(&mut self, mut blob: Vec<u8>) {
        let tick = self.truth.len() as u64;
        if tick.is_multiple_of(HASH_EVERY) {
            blob.extend_from_slice(&self.random.bits().to_le_bytes());
        }
        assert!(self.host.push(tick, blob.clone()));
        self.truth.push(blob);
    }

    fn advance(&mut self) {
        let now = self.now();
        for client in &mut self.clients {
            for packet in client.up.arrive(now) {
                match kind(&packet) {
                    Some(PacketKind::TicksAck) => {
                        self.host.on_ack(client.id, &packet);
                    }
                    Some(PacketKind::Requests) => client.requests.accept(&packet).unwrap(),
                    other => panic!("client sent {other:?}"),
                }
            }
        }
        if self.step.is_multiple_of(STEPS_PER_TICK) {
            let requests = self.take_requests();
            if self.ticking {
                self.host_tick(requests);
            }
            for client in &mut self.clients {
                for packet in self.host.packet(client.id, now).into_iter().chain(client.requests.ack()) {
                    assert!(packet.len() <= PACKET_MAX);
                    client.down_bytes += packet.len();
                    client.down.send(now, packet);
                }
            }
        }
        for client in &mut self.clients {
            let local = now + client.skew;
            for packet in client.down.arrive(now) {
                match kind(&packet) {
                    Some(PacketKind::Ticks) => client.stream.accept(&packet).unwrap(),
                    Some(PacketKind::RequestsAck) => {
                        client.uplink.on_ack(&packet);
                    }
                    other => panic!("host sent {other:?}"),
                }
            }
            for (tick, bytes) in client.stream.by_ref() {
                assert_eq!(tick, client.expected, "client {} skipped or repeated a tick", client.id);
                assert_eq!(bytes, self.truth[tick as usize], "client {} tick {tick}", client.id);
                client.expected += 1;
                client.lags.push(now - tick as f64 * TICK_MS);
            }
            if self.ticking && self.random.chance(STEP_MS / 2000.0) {
                client.asked += 1;
                let mut request = client.asked.to_le_bytes().to_vec();
                request.resize(ORDER_BYTES, client.id as u8);
                client.uplink.push(request).unwrap();
            }
            for packet in client.stream.ack(local).into_iter().chain(client.uplink.packet(local)) {
                assert!(packet.len() <= PACKET_MAX);
                client.up.send(now, packet);
            }
            if let Some(sample) = client.stream.clock_sample() {
                client.clock.sample(sample);
            }
            if let Some(shared) = client.clock.read(local)
                && self.ticking
                && now > 40_000.0
            {
                client.clock_error = client.clock_error.max((shared - now).abs());
            }
        }
        self.step += 1;
    }

    fn run(&mut self, ms: f64) {
        let end = self.now() + ms;
        while self.now() < end {
            self.advance();
        }
    }

    fn settle(&mut self, ms: f64) {
        self.ticking = false;
        self.run(ms);
        for client in &self.clients {
            assert_eq!(client.expected, self.truth.len() as u64, "client {} never caught up", client.id);
            assert_eq!(client.stream.behind(), 0);
            assert_eq!(client.uplink.unacked(), 0, "client {} still has requests", client.id);
        }
    }
}

fn percentile(sorted: &[f64], share: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * share) as usize]
}

fn play_ten_minutes(name: &str, profile: Profile, seed: u64) {
    let mut room = Room::new(seed);
    for id in 1..=9 {
        room.enter(id, profile, 0);
    }
    room.run(600_000.0);
    let seconds = room.now() / 1000.0;
    let limits = bounds(&profile);
    let rates: Vec<f64> = room.clients.iter().map(|client| client.down_bytes as f64 / seconds).collect();
    room.settle(60_000.0);
    assert_eq!(room.truth.len() as u64, 10 * TICKS_PER_MINUTE);
    assert!(room.clients.iter().map(|client| client.down.dropped()).sum::<u64>() > 0, "{name}: the link lost nothing");
    for (client, rate) in room.clients.iter().zip(rates) {
        let mut lags = client.lags.clone();
        lags.sort_by(f64::total_cmp);
        let (median, p99, worst) = (percentile(&lags, 0.5), percentile(&lags, 0.99), percentile(&lags, 1.0));
        println!("{name} client {}: lag {median:.0} / {p99:.0} / {worst:.0} ms, {rate:.0} B/s, clock {:.0} ms", client.id, client.clock_error);
        assert_eq!(lags.len(), room.truth.len());
        assert!(rate <= BYTES_PER_SECOND_MAX, "{name}: {rate} B/s");
        assert!(median >= profile.delay_ms / 2.0, "{name}: median {median} is faster than the link");
        assert!(median <= limits.median, "{name}: median {median} over {}", limits.median);
        assert!(p99 <= limits.p99, "{name}: p99 {p99} over {}", limits.p99);
        assert!(worst <= limits.worst, "{name}: worst {worst} over {}", limits.worst);
        assert!(client.clock_error <= limits.clock, "{name}: clock {} over {}", client.clock_error, limits.clock);
        assert_eq!(room.applied.get(&client.id).copied().unwrap_or(0), client.asked);
        assert!(client.asked > 200);
    }
}

fn play(name: &str, seed: u64) {
    let (_, profile) = PROFILES.into_iter().find(|(known, _)| *known == name).unwrap();
    play_ten_minutes(name, profile, seed);
}

#[test]
fn ten_minutes_on_a_good_link() {
    play("good", 1);
}

#[test]
fn ten_minutes_on_a_lossy_link() {
    play("lossy", 2);
}

#[test]
fn ten_minutes_on_an_awful_link() {
    play("awful", 3);
}

#[test]
fn ten_minutes_on_a_thin_link() {
    play("thin", 4);
}

#[test]
fn ten_minutes_on_a_link_that_is_cut_every_minute() {
    play("flap", 5);
}

#[test]
fn ten_minutes_on_the_measured_link() {
    play("measured", 6);
}

#[test]
fn a_ten_second_cut_costs_little_and_is_caught_up_within_two_cycles() {
    for (name, profile) in [("lossy", LOSSY), ("measured", MEASURED), ("awful", AWFUL)] {
        let mut room = Room::new(21);
        for id in 1..=9 {
            room.enter(id, profile, 0);
        }
        room.run(30_000.0);
        let until = room.now() + 10_000.0;
        for client in &mut room.clients {
            client.down.sever_until(until);
            client.up.sever_until(until);
        }
        let before: Vec<usize> = room.clients.iter().map(|client| client.down_bytes).collect();
        room.run(10_000.0);
        for (client, before) in room.clients.iter().zip(before) {
            assert!(client.stream.next_tick() + 150 <= room.truth.len() as u64, "{name}: the cut did not cut");
            assert!(client.down_bytes - before < 15_100, "{name}: {} bytes into a cut", client.down_bytes - before);
        }
        let cycle = bounds(&profile).cycle;
        let mut caught_up = vec![None; room.clients.len()];
        let start = room.now();
        while room.now() - start < 30_000.0 {
            room.advance();
            let now = room.now();
            for (client, caught_up) in room.clients.iter().zip(&mut caught_up) {
                if caught_up.is_none() && (room.truth.len() as u64 - client.expected) as f64 * TICK_MS < 2.0 * cycle {
                    *caught_up = Some(now - start);
                }
            }
        }
        for caught_up in caught_up {
            let ms = caught_up.unwrap_or(f64::INFINITY);
            assert!(ms <= 2000.0 + 5.0 * cycle, "{name}: caught up after {ms} ms");
        }
        room.settle(30_000.0);
    }
}

fn carry(room: &mut Room, profile: Profile, sender: &mut BulkSender, receiver: &mut BulkReceiver, until: impl Fn(&BulkReceiver) -> bool) -> (usize, f64) {
    let mut down = ReliableLink::new(room.random.bits(), profile);
    let mut up = ReliableLink::new(room.random.bits(), profile);
    let start = room.now();
    let mut chunks = 0;
    while !until(receiver) {
        let now = room.now();
        assert!(now - start < 180_000.0, "bulk stuck at {:?}", receiver.progress());
        for ack in up.arrive(now) {
            sender.on_ack(&ack);
        }
        while let Some(chunk) = sender.packet(now) {
            assert!(chunk.len() <= PACKET_MAX);
            chunks += 1;
            down.send(now, chunk);
        }
        for chunk in down.arrive(now) {
            receiver.accept(&chunk).unwrap();
        }
        if let Some(ack) = receiver.ack() {
            up.send(now, ack);
        }
        room.advance();
    }
    (chunks, room.now() - start)
}

#[test]
fn a_joiner_at_minute_ten_replays_the_history_and_goes_live() {
    for (name, profile) in [("lossy", LOSSY), ("measured", MEASURED)] {
        let mut room = Room::new(31);
        for id in 1..=8 {
            room.enter(id, profile, 0);
        }
        room.run(600_000.0);
        let first_live = room.host.next_tick();
        let mut sender = BulkSender::new(1, first_live, room.host.history(0).unwrap()).unwrap();
        let mut receiver = BulkReceiver::new();
        room.enter(9, profile, first_live);

        let total = sender.chunks() as usize;
        assert!(total >= 20, "{total} chunks is no history");
        let half = total as u32 / 2;
        let (first, _) = carry(&mut room, profile, &mut sender, &mut receiver, |receiver| receiver.progress().0 >= half);
        assert_eq!(receiver.finish(), None);
        assert!(sender.resume(&receiver.request().unwrap()));
        let (second, ms) = carry(&mut room, profile, &mut sender, &mut receiver, |receiver| receiver.progress().0 == total as u32);
        assert!(second <= total - half as usize + total / 4, "{name}: {second} chunks after {first} of {total}");
        assert!(ms < 60_000.0, "{name}: {ms} ms");

        let (tick, bytes) = receiver.finish().unwrap();
        assert_eq!(tick, first_live);
        let history = History::read(&bytes).unwrap();
        assert_eq!(history.end(), first_live);
        let replayed: Vec<Vec<u8>> = history.map(|(_, bytes)| bytes).collect();
        assert_eq!(replayed[..], room.truth[..first_live as usize]);

        room.run(20_000.0);
        let joiner = room.clients.last().unwrap();
        let lag = (room.truth.len() as u64 - joiner.expected) as f64 * TICK_MS;
        assert!(lag <= bounds(&profile).p99, "{name}: joiner is {lag} ms behind");
        room.settle(30_000.0);
    }
}

#[test]
fn a_joiner_from_a_snapshot_starts_at_its_tick_after_older_ticks_are_forgotten() {
    let mut room = Room::new(41);
    room.enter(1, AWFUL, 0);
    room.run(60_000.0);
    let tick = room.host.next_tick();
    let snapshot: Vec<u8> = (0..40_000u32).map(|i| (i % 249) as u8).collect();
    let mut sender = BulkSender::new(2, tick, snapshot.clone()).unwrap();
    let mut receiver = BulkReceiver::new();
    room.enter(2, AWFUL, tick);
    carry(&mut room, AWFUL, &mut sender, &mut receiver, |receiver| receiver.progress().1 > 0 && receiver.progress().0 == receiver.progress().1);
    assert_eq!(receiver.finish(), Some((tick, snapshot)));
    room.run(30_000.0);
    room.host.forget(tick);
    assert!(!room.host.join(3, tick - 1));
    room.settle(60_000.0);
    assert!(room.clients[0].down.sent() > room.clients[0].down.dropped());
    assert_eq!(room.clients[1].lags.len() as u64, room.truth.len() as u64 - tick);
}
