use crate::clock::WorldClock;
use crate::place::Place;
use crate::wind::{Air, air, carried, direction, noise, salt, seconds};

pub const EASE_TICKS: u64 = 256;
const WHOLE: u16 = u16::MAX;

pub const WGSL: &str = include_str!("wgsl/weather.wgsl");

pub const TRAVEL_MPS: f64 = 12.0;
pub const BANK_M: f64 = 2600.0;
pub const SHRED_M: f64 = 620.0;
pub const BANK_SHARE: f64 = 0.7;
pub const CLOUD_SPREAD: f64 = 0.35;
pub const RAIN_FROM: f64 = 0.25;
pub const RAIN_FULL: f64 = 0.65;
const SALT_OFFSET: i32 = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sky {
    pub cloud: f64,
    pub rain: f64,
    pub haze: f64,
    pub gust: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climate {
    pub name: &'static str,
    pub cloud: f64,
    pub rain: f64,
    pub haze: f64,
    pub gust: f64,
    pub wind: f64,
    pub sea: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Front {
    pub from: u8,
    pub to: u8,
    pub since: u64,
    held: [u16; FRONTS.len()],
}

pub const FRONTS: [Climate; 5] = [
    Climate { name: "fair", cloud: 0.3, rain: 0.0, haze: 0.12, gust: 0.7, wind: 1.0, sea: 1.0 },
    Climate { name: "overcast", cloud: 0.8, rain: 0.0, haze: 0.3, gust: 0.7, wind: 1.1, sea: 1.1 },
    Climate { name: "rain", cloud: 0.95, rain: 0.6, haze: 0.5, gust: 0.9, wind: 1.3, sea: 1.25 },
    Climate { name: "storm", cloud: 1.0, rain: 1.0, haze: 0.7, gust: 1.2, wind: 1.9, sea: 1.7 },
    Climate { name: "fog", cloud: 0.6, rain: 0.0, haze: 1.0, gust: 0.3, wind: 0.35, sea: 0.7 },
];

fn known(kind: u8) -> u8 {
    if usize::from(kind) < FRONTS.len() { kind } else { 0 }
}

impl Default for Front {
    fn default() -> Front {
        Front::steady(0)
    }
}

impl Front {
    pub fn steady(kind: u8) -> Front {
        let kind = known(kind);
        let mut held = [0; FRONTS.len()];
        held[usize::from(kind)] = WHOLE;
        Front { from: kind, to: kind, since: 0, held }
    }

    pub fn turned(self, kind: u8, clock: WorldClock) -> Front {
        let kind = known(kind);
        if kind == self.to {
            return self;
        }
        let shares = self.shares(clock, 0.0);
        let mut held = shares.map(|share| (share * f64::from(WHOLE)) as u16);
        let spare = WHOLE - held.iter().sum::<u16>();
        if let Some(most) = held.iter_mut().max() {
            *most += spare;
        }
        Front { from: self.to, to: kind, since: clock.tick, held }
    }

    pub fn shares(self, clock: WorldClock, fraction: f64) -> [f64; FRONTS.len()] {
        let to = usize::from(self.to);
        let passed = if clock.tick < self.since { 0.0 } else { (clock.tick - self.since) as f64 + fraction };
        let mut shares = [0.0; FRONTS.len()];
        if self.held[to] == WHOLE || passed >= EASE_TICKS as f64 {
            shares[to] = 1.0;
            return shares;
        }
        let part = passed / EASE_TICKS as f64;
        let come = part * part * (3.0 - 2.0 * part);
        for (share, held) in shares.iter_mut().zip(self.held) {
            *share = f64::from(held) / f64::from(WHOLE) * (1.0 - come);
        }
        shares[to] += come;
        shares
    }

    pub fn climate(self, clock: WorldClock, fraction: f64) -> Climate {
        let shares = self.shares(clock, fraction);
        let blend = |part: fn(&Climate) -> f64| FRONTS.iter().zip(shares).map(|(climate, share)| part(climate) * share).sum::<f64>();
        Climate {
            name: FRONTS[usize::from(self.to)].name,
            cloud: blend(|c| c.cloud),
            rain: blend(|c| c.rain),
            haze: blend(|c| c.haze),
            gust: blend(|c| c.gust),
            wind: blend(|c| c.wind),
            sea: blend(|c| c.sea),
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&[self.from, self.to]);
        out.extend_from_slice(&self.since.to_le_bytes());
        for held in self.held {
            out.extend_from_slice(&held.to_le_bytes());
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<Front> {
        let (&[from, to], rest) = input.split_first_chunk::<2>()?;
        let (since, mut rest) = rest.split_first_chunk::<8>()?;
        let mut held = [0; FRONTS.len()];
        for share in &mut held {
            let (bytes, after) = rest.split_first_chunk::<2>()?;
            *share = u16::from_le_bytes(*bytes);
            rest = after;
        }
        let whole = held.iter().map(|share| u32::from(*share)).sum::<u32>() == u32::from(WHOLE);
        if !whole || known(from) != from || known(to) != to {
            return None;
        }
        *input = rest;
        Some(Front { from, to, since: u64::from_le_bytes(*since), held })
    }
}

pub fn phases(clock: WorldClock, fraction: f64, direction: [f64; 3]) -> Air<2> {
    air(seconds(clock, fraction), direction, TRAVEL_MPS, [BANK_M, SHRED_M])
}

pub fn over(clock: WorldClock, fraction: f64, front: Front, direction: [f64; 3]) -> Sky {
    let (seconds, salt, front) = (seconds(clock, fraction), salt(clock.seed).wrapping_add(SALT_OFFSET), front.climate(clock, fraction));
    let layer = |size: f64, index: i32| noise(carried(seconds, direction, TRAVEL_MPS, size), salt.wrapping_add(index));
    let bank = layer(BANK_M, 0) * BANK_SHARE + layer(SHRED_M, 1) * (1.0 - BANK_SHARE);
    let pour = ((bank - RAIN_FROM) / (RAIN_FULL - RAIN_FROM)).clamp(0.0, 1.0);
    Sky {
        cloud: (front.cloud + CLOUD_SPREAD * (2.0 * bank - 1.0)).clamp(0.0, 1.0),
        rain: front.rain * pour * pour * (3.0 - 2.0 * pour),
        haze: (front.haze * (0.8 + 0.4 * bank)).clamp(0.0, 1.0),
        gust: front.gust * (0.7 + 0.6 * bank),
    }
}

pub fn at(clock: WorldClock, front: Front, place: Place) -> Sky {
    over(clock, 0.0, front, direction(place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::tests::{constant, parse_wgsl, walks_over_every_edge_and_corner};

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constants() {
        parse_wgsl(&format!("{}{WGSL}", include_str!("wgsl/field.wgsl")), "");
        for (name, value) in [("BANK_M", BANK_M), ("SHRED_M", SHRED_M), ("BANK_SHARE", BANK_SHARE), ("CLOUD_SPREAD", CLOUD_SPREAD), ("RAIN_FROM", RAIN_FROM), ("RAIN_FULL", RAIN_FULL)] {
            assert_eq!(constant(WGSL, &format!("WEATHER_{name}")), value, "{name}");
        }
        assert_eq!(constant(WGSL, "WEATHER_SALT_OFFSET"), f64::from(SALT_OFFSET));
    }

    #[test]
    fn each_front_has_its_own_sky_and_an_unknown_one_is_fair() {
        let clock = WorldClock { seed: 9, tick: 40_000 };
        let mean = |kind: u8| {
            let skies: Vec<Sky> = (0..400).map(|n| at(clock, Front::steady(kind), Place { face: 1, u: n * 230_000, v: n * 71_000 })).collect();
            assert!(skies.iter().all(|sky| [sky.cloud, sky.rain, sky.haze].iter().all(|c| (0.0..=1.0).contains(c))));
            let sum = |part: fn(&Sky) -> f64| skies.iter().map(part).sum::<f64>() / 400.0;
            [sum(|sky| sky.cloud), sum(|sky| sky.rain), sum(|sky| sky.haze), sum(|sky| sky.gust)]
        };
        let (fair, storm, fog) = (mean(0), mean(3), mean(4));
        assert_eq!(fair[1], 0.0);
        assert!(storm[0] > fair[0] + 0.4 && storm[1] > 0.3 && storm[3] > fair[3] && fog[2] > storm[2]);
        assert_eq!(mean(250), fair);
    }

    #[test]
    fn the_sky_is_one_field_over_every_edge_and_corner() {
        for (index, walk) in walks_over_every_edge_and_corner().iter().enumerate() {
            for (kind, tick) in [(2, 0), (3, 9000), (4, 7_000_000)] {
                let skies: Vec<[f64; 4]> = walk.iter().map(|place| at(WorldClock { seed: 9, tick }, Front::steady(kind), *place)).map(|sky| [sky.cloud, sky.rain, sky.haze, sky.gust]).collect();
                for (step, pair) in skies.windows(2).enumerate() {
                    for (value, name) in ["cloud", "rain", "haze", "gust"].iter().enumerate() {
                        assert!((pair[1][value] - pair[0][value]).abs() < 0.01, "walk {index} front {kind} step {step}: {name} {pair:?}");
                    }
                }
            }
        }
    }

    fn clock(tick: u64) -> WorldClock {
        WorldClock { seed: 9, tick }
    }

    fn values(front: Front, tick: u64) -> [f64; 6] {
        let c = front.climate(clock(tick), 0.0);
        [c.cloud, c.rain, c.haze, c.gust, c.wind, c.sea]
    }

    #[test]
    fn a_front_eases_and_one_that_comes_in_the_middle_does_not_jump() {
        let turns = [(100, 3), (180, 4), (230, 0), (231, 3), (300, 2), (310, 4)];
        let mut front = Front::default();
        let mut before = values(front, 99);
        for tick in 100..700 {
            if let Some((_, kind)) = turns.iter().find(|(at, _)| *at == tick) {
                let turned = front.turned(*kind, clock(tick));
                assert_eq!((turned.from, turned.to, turned.since), (front.to, *kind, tick));
                for (new, old) in values(turned, tick).into_iter().zip(values(front, tick)) {
                    assert!((new - old).abs() < 2e-4, "tick {tick}: {new} against {old}");
                }
                front = turned;
            }
            let now = values(front, tick);
            assert!(now.iter().zip(before).all(|(new, old)| (new - old).abs() < 0.0095), "tick {tick}: {before:?} to {now:?}");
            before = now;
        }
        assert_eq!(front.climate(clock(310 + EASE_TICKS), 0.0), FRONTS[4]);
        assert_ne!(front.climate(clock(309 + EASE_TICKS), 0.0), FRONTS[4]);
        assert_eq!(front.turned(4, clock(400)), front, "the same front again must not start over");
    }

    #[test]
    fn calm_lasts_for_ever_and_an_unknown_front_is_calm() {
        for tick in [0, 1, EASE_TICKS / 2, u64::MAX] {
            assert_eq!(Front::default().climate(clock(tick), 0.3), FRONTS[0]);
        }
        assert_eq!(Front::steady(77), Front::default());
        assert_eq!(Front::default().turned(77, clock(5)), Front::default());
    }

    #[test]
    fn a_front_round_trips_and_a_broken_one_is_refused() {
        let front = Front::default().turned(3, clock(50)).turned(1, clock(120));
        let mut bytes = Vec::new();
        front.encode(&mut bytes);
        let input = &mut bytes.as_slice();
        assert_eq!((Front::decode(input), input.len()), (Some(front), 0));
        assert_eq!(Front::decode(&mut &bytes[..bytes.len() - 1]), None);
        for (at, value) in [(0, 5), (1, 9), (10, bytes[10] ^ 1)] {
            let mut bad = bytes.clone();
            bad[at] = value;
            assert_eq!(Front::decode(&mut bad.as_slice()), None, "byte {at}");
        }
    }

    #[test]
    fn showers_pass_over_a_place() {
        let rain: Vec<f64> = (0..200).map(|n| at(WorldClock { seed: 4, tick: n * 320 }, Front::steady(2), Place { face: 0, u: 9_000_000, v: 9_000_000 }).rain).collect();
        assert!(rain.iter().any(|r| *r < 0.1) && rain.iter().any(|r| *r > 0.4), "{rain:?}");
    }
}
