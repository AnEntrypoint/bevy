use crate::hash::mix3;
use std::f64::consts::TAU;

pub const WGSL: &str = include_str!("wgsl/surf.wgsl");

pub const GRAVITY: f64 = 9.81;
pub const SWASH_M: f64 = 0.5;
pub const FROM_M: f64 = 6.5;
pub const FULL_M: f64 = 3.2;
pub const BREAK_SHARE: f64 = 0.78;
pub const HELD_SHARE: f64 = 1.15;
pub const SPENT_SHARE: f64 = 0.48;
pub const TROUGH: f64 = 0.16;
pub const HOLLOW: f64 = 0.5;
pub const LEAN: f64 = 0.35;
pub const REACH: f64 = 1.2;
pub const FALL: f64 = 0.8;
pub const THICK: f64 = 2.2;
pub const HANG: f64 = 1.35;
pub const EARLY_S: f64 = 1.3;
pub const RISE_S: f64 = 0.35;
pub const SINK_S: f64 = 0.45;
pub const LEAST_SLOPE: f64 = 0.03;
pub const MOST_SLOPE: f64 = 0.6;
pub const GATHER: f64 = 0.86;
pub const GATHER_M: f64 = 3.5;
pub const FACE_SHARE: f64 = 0.3;
pub const UNEVEN: f64 = 0.4;
pub const HANGS_FROM: f64 = 3.0;
pub const HANGS_FULL: f64 = 6.0;
pub const STANDS_BEFORE_S: f64 = 1.5;
pub const RIM_FROM: f64 = 0.25;
pub const RIM_TO: f64 = 0.45;
pub const PERIOD_S: f64 = 7.0;
pub const STEEPEST: f64 = 1.0 / 7.0;
pub const SIGNIFICANT_M: f64 = 1.1;
pub const LOWEST_M: f64 = 0.25;
pub const HELD: usize = 8;
const UNEVEN_SHARE: f64 = 0.12;
const PAST_S: f64 = 3.0;
const BEATS: [f64; 5] = [-0.0917, -0.0389, 0.0171, 0.0613, 0.1129];
const SALT: i32 = 0x5f;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breaker {
    pub number: i64,
    pub arrives_ms: i64,
    pub height_mm: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Form {
    pub rise: f64,
    pub forward: f64,
    pub tossed: f64,
    pub drop: f64,
    pub thrown: f64,
    pub leaned: f64,
    pub foam: f64,
    pub near: f64,
    pub gathered: f64,
    pub height: f64,
    pub wide: f64,
    pub front: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rim {
    pub tip: f64,
    pub within: f64,
    pub share: f64,
}

fn share_of(seed: u64, number: i64, kind: i32) -> f64 {
    let salt = mix3(seed as i32, (seed >> 32) as i32, SALT.wrapping_add(kind)) as i32;
    f64::from(mix3(number as i32, (number >> 32) as i32, salt)) / 4_294_967_296.0
}

fn grouped(seed: u64, number: i64) -> f64 {
    let (mut along, mut across) = (0.0, 0.0);
    for (index, beat) in BEATS.iter().enumerate() {
        let angle = TAU * (beat * number as f64 + share_of(seed, index as i64, 1));
        along += libm::cos(angle);
        across += libm::sin(angle);
    }
    libm::sqrt((along * along + across * across) / BEATS.len() as f64)
}

pub fn longest_m(height_m: f64) -> f64 {
    pace(height_m / BREAK_SHARE) * PERIOD_S
}

pub fn breaker(seed: u64, number: i64, sea: f64) -> Breaker {
    let uneven = UNEVEN_SHARE * (2.0 * share_of(seed, number, 0) - 1.0);
    let wanted = (SIGNIFICANT_M * std::f64::consts::FRAC_1_SQRT_2 * grouped(seed, number) * sea).max(LOWEST_M);
    let height = wanted.min(STEEPEST * longest_m(wanted));
    Breaker { number, arrives_ms: libm::round((number as f64 + uneven) * PERIOD_S * 1000.0) as i64, height_mm: libm::round(height * 1000.0) as i32 }
}

pub fn breakers(seed: u64, seconds: f64, sea: f64) -> [Breaker; HELD] {
    let since_ms = (seconds - PAST_S) * 1000.0;
    let mut first = libm::floor((seconds - PAST_S) / PERIOD_S) as i64 - 1;
    while (breaker(seed, first, sea).arrives_ms as f64) <= since_ms {
        first += 1;
    }
    std::array::from_fn(|index| breaker(seed, first + index as i64, sea))
}

impl Breaker {
    pub fn due_s(&self, seconds: f64) -> f64 {
        self.arrives_ms as f64 / 1000.0 - seconds
    }

    pub fn height_m(&self) -> f64 {
        f64::from(self.height_mm) / 1000.0
    }
}

fn smoothstep(low: f64, high: f64, value: f64) -> f64 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bell(at: f64) -> f64 {
    let c = libm::cosh(at.clamp(-12.0, 12.0));
    1.0 / (c * c)
}

pub fn pace(depth: f64) -> f64 {
    libm::sqrt(GRAVITY * (depth + SWASH_M).max(0.02))
}

pub fn arrival(depth: f64, slope: f64) -> f64 {
    2.0 * pace(depth) / (GRAVITY * slope)
}

pub fn hang(breaker: f64) -> f64 {
    HANG * libm::sqrt(2.0 * breaker / GRAVITY)
}

pub fn plunges(slope: f64, breaker: f64) -> f64 {
    smoothstep(0.03, 0.06, slope) * (1.0 - smoothstep(0.35, 0.55, slope)) * smoothstep(0.4, 0.75, breaker)
}

pub fn lead(breaker: f64) -> f64 {
    (REACH + LEAN) * breaker / (hang(breaker) + RISE_S)
}

pub fn stands(slope: f64, due: f64, breaker: f64) -> bool {
    let since = arrival(breaker / BREAK_SHARE, slope.clamp(LEAST_SLOPE, MOST_SLOPE)) - due;
    (-STANDS_BEFORE_S..hang(breaker) + SINK_S).contains(&since)
}

pub fn ride(slope: f64, due: f64, breaker: f64) -> f64 {
    let breaks_at = breaker / BREAK_SHARE;
    let since = (arrival(breaks_at, slope) - due).max(0.0);
    let half_way = GRAVITY * slope * due.max(0.0) * 0.5;
    let run = (breaks_at + SWASH_M - half_way * half_way / GRAVITY) / slope;
    run.max(0.0) + lead(breaker) * since.min(hang(breaker) + SINK_S)
}

fn hollow(crest: f64) -> f64 {
    HOLLOW * 6.75 * crest * (1.0 - crest) * (1.0 - crest)
}

pub fn form(behind: f64, depth: f64, slope: f64, due: f64, breaker: f64) -> Form {
    let breaks_at = breaker / BREAK_SHARE;
    let since = arrival(breaks_at, slope) - due;
    let hang = hang(breaker);
    let wet = depth.max(0.0);
    let shoaled = breaker * libm::sqrt(libm::sqrt(breaks_at / depth.max(breaks_at))) * (1.0 - smoothstep(FULL_M, FROM_M, depth));
    let held = shoaled.min(HELD_SHARE * wet);
    let height = held + (held.min(SPENT_SHARE * wet) - held) * smoothstep(0.5 * hang, hang + 0.7, since);
    let deep = depth.max(0.25);
    let wide = libm::sqrt(4.0 * deep * deep * deep / (3.0 * height.max(0.05))).clamp(0.5, 4.5);
    let steep = 1.0 - smoothstep(breaks_at, 1.6 * breaks_at, depth);
    let is_front = behind < 0.0;
    let front = wide * (1.0 - 0.5 * steep);
    let crest = bell(behind / if is_front { front } else { wide * (1.0 + 0.35 * steep) });
    let trough = bell((behind + 2.6 * wide) / (1.5 * wide));
    let thrown = smoothstep(-RISE_S, hang, since) * (1.0 - smoothstep(hang, hang + SINK_S, since)) * plunges(slope, breaker);
    let leaned = smoothstep(-EARLY_S, 0.4 * hang, since) * (1.0 - smoothstep(hang, hang + SINK_S, since)) * plunges(slope, breaker);
    let (c2, c4) = (crest * crest, crest * crest * crest * crest);
    let c5 = c4 * crest;
    let (tossed, hollowed, drop) = if is_front {
        (REACH * c5, hollow(crest), FALL * c5 + THICK * c4 * c2 * (1.0 - crest))
    } else {
        (REACH * c4, 0.0, FALL * c5 * c4)
    };
    let grown = smoothstep(0.0, 0.8 * hang, since);
    let mixed = |from: f64, to: f64| from + (to - from) * grown;
    let topped = smoothstep(-0.2, 0.3 * hang, since) * smoothstep(if is_front { mixed(0.985, 0.88) } else { mixed(0.975, 0.6) }, mixed(0.995, 0.95), crest);
    let trailing = if is_front { smoothstep(0.12, 0.5, crest) } else { libm::exp(-behind / (2.2 * wide)) };
    let rolling = smoothstep(0.6 * hang, hang + 0.3, since) * trailing;
    let away = behind.abs();
    Form {
        rise: height * (crest - TROUGH * trough),
        forward: height * (thrown * tossed + leaned * (LEAN * c2 * crest - hollowed)),
        tossed: thrown * height * tossed,
        drop: thrown * thrown * height * drop,
        thrown,
        leaned,
        foam: topped.max(rolling) * smoothstep(0.2, 0.55, height) * (1.0 - smoothstep(2.5 * wide, 5.0 * wide, away)),
        near: (1.0 - smoothstep(1.6 * wide, 3.2 * wide, away)) * smoothstep(0.12, 0.4, height),
        gathered: smoothstep(-EARLY_S - 0.3, -0.6, since) * (1.0 - smoothstep(hang + SINK_S, hang + SINK_S + 0.8, since)) * plunges(slope, breaker),
        height,
        wide,
        front,
    }
}

pub fn rim(form: &Form, behind: f64, uneven: f64) -> Rim {
    let thrown = form.thrown * form.height;
    let front = form.front.max(0.1);
    let leaned = form.leaned * form.height;
    let bend = (thrown * 5.0 * REACH * (1.0 + uneven) + leaned * 3.0 * LEAN).max(1e-4);
    let foremost = -(0.5 * front).min(front * front / (2.0 * bend));
    let crest = bell(foremost / front);
    let tip = thrown * REACH * (1.0 + uneven) * crest.powi(5) + leaned * (LEAN * crest.powi(3) - hollow(crest)) - foremost;
    let ahead = form.forward + form.tossed * uneven - behind;
    Rim {
        tip,
        within: (tip - ahead) / form.height.max(0.05),
        share: smoothstep(HANGS_FROM, HANGS_FULL, bend / front) * (1.0 - smoothstep(RIM_FROM, RIM_TO, (behind - foremost).abs() / front)),
    }
}

fn chance(cell: [i32; 2], salt: i32) -> f64 {
    let mut h = (cell[0] as u32).wrapping_mul(1_597_334_673) ^ (cell[1] as u32).wrapping_mul(3_812_015_801) ^ (salt as u32).wrapping_mul(2_654_435_769);
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(3_266_489_917);
    h ^= h >> 16;
    f64::from(h & 0xffff) / 65_535.0
}

fn wander(low: [i32; 2], node: [f64; 2], parts: i32, salt: i32) -> f64 {
    let at = node.map(|n| n * f64::from(parts));
    let whole = at.map(libm::floor);
    let [x, y] = [0, 1].map(|n| low[n] * parts + whole[n] as i32);
    let [u, v] = [0, 1].map(|n| {
        let f = at[n] - whole[n];
        f * f * f * (f * (f * 6.0 - 15.0) + 10.0)
    });
    let row = |y: i32| chance([x, y], salt) * (1.0 - u) + chance([x + 1, y], salt) * u;
    (row(y) * (1.0 - v) + row(y + 1) * v) * 2.0 - 1.0
}

pub fn uneven(low: [i32; 2], node: [f64; 2], breaker: f64) -> f64 {
    let salt = libm::round(breaker * 1000.0) as i32;
    UNEVEN * (0.65 * wander(low, node, 3, salt) + 0.35 * wander(low, node, 7, salt))
}

pub fn footing(behind: f64, front: f64) -> f64 {
    behind * (1.0 - smoothstep(1.0, 2.0, behind.abs() / front.max(0.1)))
}

pub fn gathering(behind: f64, steep: f64, gathered: f64) -> f64 {
    let past = behind + FACE_SHARE * steep;
    let part = past / GATHER_M;
    let square = part * part;
    let inside = (1.0 - square * square).max(0.0);
    past * GATHER * gathered * inside * inside
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::tests::{constant, parse_wgsl};

    const SLOPE: f64 = 0.1;

    fn crest_depth(due: f64, slope: f64) -> f64 {
        (GRAVITY * slope * due * 0.5).powi(2) / GRAVITY - SWASH_M
    }

    fn across(behind: f64, slope: f64, due: f64, breaker: f64) -> [f64; 2] {
        let form = form(behind, crest_depth(due, slope) + behind * slope, slope, due, breaker);
        [form.forward - behind, form.rise - form.drop]
    }

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constants() {
        parse_wgsl(WGSL, "");
        let pairs = [
            ("GRAVITY", GRAVITY),
            ("SWASH_M", SWASH_M),
            ("FROM_M", FROM_M),
            ("FULL_M", FULL_M),
            ("BREAK_SHARE", BREAK_SHARE),
            ("HELD_SHARE", HELD_SHARE),
            ("SPENT_SHARE", SPENT_SHARE),
            ("TROUGH", TROUGH),
            ("HOLLOW", HOLLOW),
            ("LEAN", LEAN),
            ("REACH", REACH),
            ("FALL", FALL),
            ("THICK", THICK),
            ("HANG", HANG),
            ("EARLY_S", EARLY_S),
            ("RISE_S", RISE_S),
            ("SINK_S", SINK_S),
            ("LEAST_SLOPE", LEAST_SLOPE),
            ("MOST_SLOPE", MOST_SLOPE),
            ("GATHER", GATHER),
            ("GATHER_M", GATHER_M),
            ("FACE_SHARE", FACE_SHARE),
            ("UNEVEN", UNEVEN),
            ("HANGS_FROM", HANGS_FROM),
            ("HANGS_FULL", HANGS_FULL),
            ("RIM_FROM", RIM_FROM),
            ("RIM_TO", RIM_TO),
        ];
        for (name, value) in pairs {
            assert_eq!(constant(WGSL, &format!("SURF_{name}")), value, "{name}");
        }
    }

    #[test]
    fn heights_spread_like_a_real_sea_and_stay_under_the_steepest_wave() {
        for seed in [1, 1337, u64::MAX - 5] {
            let heights: Vec<f64> = (0..20_000).map(|n| breaker(seed, n, 1.0).height_m()).collect();
            let count = heights.len() as f64;
            let mean = heights.iter().sum::<f64>() / count;
            let spread = (heights.iter().map(|h| (h - mean).powi(2)).sum::<f64>() / count).sqrt();
            let over = |level: f64| heights.iter().filter(|h| **h > level).count() as f64 / count;
            assert!((0.55..0.85).contains(&mean) && spread > 0.2 * mean, "seed {seed}: mean {mean}, spread {spread}");
            assert!((0.05..0.25).contains(&over(SIGNIFICANT_M)), "seed {seed}: {} of the waves are over the significant height", over(SIGNIFICANT_M));
            assert!((0.001..0.06).contains(&over(1.3 * SIGNIFICANT_M)), "seed {seed}: {} are tall", over(1.3 * SIGNIFICANT_M));
            let near: f64 = heights.windows(2).map(|pair| (pair[0] - mean) * (pair[1] - mean)).sum::<f64>() / count / (spread * spread);
            assert!(near > 0.5, "seed {seed}: neighbours do not come in groups: {near}");
            for sea in [1.0, 1.7] {
                assert!((0..2000).map(|n| breaker(seed, n, sea).height_m()).all(|h| h <= STEEPEST * longest_m(h) + 1e-3 && h <= 3.2));
            }
        }
        assert!(breaker(1, 5, 9.0).height_m() < SIGNIFICANT_M * 9.0, "nothing limits a wave");
    }

    #[test]
    fn no_wave_stands_higher_than_its_depth_carries() {
        for breaker in [0.3, 0.8, 1.4, 2.2] {
            for slope in [0.04, 0.1, 0.3] {
                let mut tallest = 0.0f64;
                for n in 0..400 {
                    let due = f64::from(n) * 0.1;
                    let depth = crest_depth(due, slope);
                    let height = form(0.0, depth, slope, due, breaker).height;
                    tallest = tallest.max(height);
                    assert!(height <= HELD_SHARE * depth.max(0.0) + 1e-9);
                    if depth > breaker / BREAK_SHARE {
                        assert!(height <= BREAK_SHARE * depth + 1e-9, "{height} m stands unbroken in {depth} m");
                    }
                    let since = arrival(breaker / BREAK_SHARE, slope) - due;
                    if since > hang(breaker) + 0.7 {
                        assert!(height <= SPENT_SHARE * depth.max(0.0) + 1e-9, "a spent wave keeps {height} m in {depth} m");
                    }
                }
                assert!(tallest <= breaker && tallest > 0.85 * breaker, "a wave of {breaker} m on {slope} reached {tallest} m");
            }
        }
    }

    #[test]
    fn a_breaking_wave_throws_a_lip_over_its_own_face_and_a_deep_or_flat_one_does_not() {
        for breaker in [0.8, 1.2, 1.7] {
            let due = arrival(breaker / BREAK_SHARE, SLOPE) - 0.7 * hang(breaker);
            let points: Vec<[f64; 2]> = (-600..=600).map(|n| across(f64::from(n) * 0.005, SLOPE, due, breaker)).collect();
            let tip = points.iter().filter(|p| p[1] > 0.2 * breaker).map(|p| p[0]).fold(f64::MIN, f64::max);
            let hollow = points[..600].iter().filter(|p| p[1] > 0.15 * breaker && p[1] < 0.6 * breaker).map(|p| p[0]).fold(f64::MAX, f64::min);
            assert!(tip - hollow > 0.6 * breaker, "the lip of a {breaker} m wave hangs only {} m over", tip - hollow);
        }
        let far = arrival(5.0, SLOPE);
        assert_eq!(form(0.0, 5.0, SLOPE, far, 1.0).thrown, 0.0);
        assert_eq!(form(0.0, 1.0, 0.03, arrival(1.0, 0.03), 0.9).thrown, 0.0);
    }

    #[test]
    fn foam_on_the_lip_runs_ahead_of_the_wave_and_of_the_water_in_its_face() {
        for breaker in [0.8, 1.2, 1.7] {
            let breaks = arrival(breaker / BREAK_SHARE, SLOPE);
            for part in [0.1, 0.5, 0.9] {
                let due = breaks - part * hang(breaker);
                let step = 0.01;
                let foam = (ride(SLOPE, due - step, breaker) - ride(SLOPE, due, breaker)) / step;
                let depth = crest_depth(due, SLOPE);
                let wave = pace(depth);
                let form = form(-0.4, depth, SLOPE, due, breaker);
                let face = wave * form.rise / (depth + form.rise);
                assert!(foam > wave + 0.8, "foam at {foam} m/s on a wave of {wave} m/s");
                assert!(foam > 1.6 * face, "foam at {foam} m/s, the face at {face} m/s");
                assert!(super::form(0.0, depth, SLOPE, due, breaker).foam > 0.2 || part < 0.2);
            }
        }
    }

    #[test]
    fn foam_starts_as_a_fine_line_on_the_crest_and_never_hangs_down_the_face() {
        for breaker in [0.8, 1.2, 1.7] {
            let breaks = arrival(breaker / BREAK_SHARE, SLOPE);
            let foamed = |due: f64| -> f64 { (-400..=400).map(|n| f64::from(n) * 0.005).filter(|at| form(*at, crest_depth(due, SLOPE) + at * SLOPE, SLOPE, due, breaker).foam > 0.05).count() as f64 * 0.005 };
            assert!(foamed(breaks) < 0.5 * breaker && foamed(breaks) > 0.05, "a {breaker} m wave starts with {} m of foam", foamed(breaks));
            assert!(foamed(breaks - 0.9 * hang(breaker)) > 2.0 * foamed(breaks));
            for part in [0.0, 0.2, 0.5] {
                let due = breaks - part * hang(breaker);
                let depth = crest_depth(due, SLOPE);
                let top = form(0.0, depth, SLOPE, due, breaker);
                for n in 0..400 {
                    let at = -f64::from(n) * 0.005;
                    let here = form(at, depth + at * SLOPE, SLOPE, due, breaker);
                    assert!(here.foam < 0.05 || here.rise > 0.8 * top.rise, "foam hangs {} m down the face of a {breaker} m wave", top.rise - here.rise);
                }
            }
        }
    }

    const FINE_M: f64 = 0.01;

    fn through_a_break(slope: f64, breaker: f64, mut seen: impl FnMut(f64, &[(f64, Form)])) {
        let breaks = arrival(breaker / BREAK_SHARE, slope);
        for frame in -40..=(60.0 * hang(breaker)) as i32 {
            let since = f64::from(frame) / 60.0;
            let depth = crest_depth(breaks - since, slope);
            let water: Vec<(f64, Form)> = (-300..300).map(|n| f64::from(n) * FINE_M).map(|behind| (behind, form(behind, depth + behind * slope, slope, breaks - since, breaker))).collect();
            seen(since, &water);
        }
    }

    fn turned_over(slope: f64, breaker: f64, under: impl Fn(f64, &Form) -> f64) -> f64 {
        let breaks = arrival(breaker / BREAK_SHARE, slope);
        let mut most = 0.0f64;
        for frame in 0..(40.0 * hang(breaker)) as i32 {
            let due = breaks - f64::from(frame) / 40.0;
            let depth = crest_depth(due, slope);
            let lip: Vec<[f64; 2]> = (-300..600)
                .map(|n| {
                    let behind = f64::from(n) * 0.002;
                    let form = form(behind, depth + behind * slope, slope, due, breaker);
                    let held = smoothstep(0.2, 1.2, depth + under(behind, &form) * slope);
                    [form.forward * held - behind, form.rise - form.drop * held]
                })
                .collect();
            let tip = (0..lip.len()).max_by(|a, b| lip[*a][0].total_cmp(&lip[*b][0])).unwrap();
            for back in 1..40 {
                let at = lip[tip][0] - f64::from(back) * 0.01;
                let level = |pair: &[[f64; 2]]| (pair[0][0].min(pair[1][0]) <= at && at <= pair[0][0].max(pair[1][0])).then(|| 0.5 * (pair[0][1] + pair[1][1]));
                let below = lip[..=tip].windows(2).rev().find_map(level);
                let above = lip[tip..].windows(2).find_map(level);
                if let (Some(below), Some(above)) = (below, above) {
                    most = most.max(below - above);
                }
            }
        }
        most
    }

    #[test]
    fn a_thin_lip_stands_on_the_ground_under_its_crest_and_is_not_turned_inside_out() {
        for slope in [0.2, 0.285] {
            for breaker in [0.916, 1.075] {
                let [whole, torn] = [turned_over(slope, breaker, |behind, form| behind - footing(behind, form.front)), turned_over(slope, breaker, |behind, _| behind)];
                assert!(whole < 0.007, "the underside of a {breaker} m lip on {slope} lies {whole} m over its top");
                assert!(torn > 0.009 && torn > 2.0 * whole, "a lip that fades with the ground under each of its points is turned over by only {torn} m, so this test shows nothing");
            }
        }
    }

    #[test]
    fn a_wave_stands_from_before_it_breaks_until_it_has_crashed_and_the_shore_rests_between_waves() {
        for slope in [0.1, 0.2, 0.285] {
            let mut calm = 0;
            for tick in 0..6000 {
                let seconds = 100.0 + f64::from(tick) * 0.05;
                let waves = breakers(1337, seconds, 1.0);
                let standing = waves.iter().any(|wave| stands(slope, wave.due_s(seconds), wave.height_m()));
                let breaking = waves.iter().any(|wave| {
                    let since = arrival(wave.height_m() / BREAK_SHARE, slope) - wave.due_s(seconds);
                    since > -RISE_S && since < hang(wave.height_m())
                });
                assert!(standing || !breaking, "a wave breaks at {seconds} s and nothing stands");
                calm += i32::from(!standing);
            }
            assert!(calm > 2400, "only {calm} of 6000 moments are calm");
        }
    }

    #[test]
    fn the_tip_is_the_foremost_water_of_a_hanging_lip_and_nothing_lies_beyond_it() {
        for slope in [0.06, 0.1, 0.285] {
            for breaker in [0.8, 1.1, 1.7] {
                for run in [-UNEVEN, 0.0, UNEVEN] {
                    let mut hung = 0;
                    through_a_break(slope, breaker, |since, water| {
                        for (behind, form) in water {
                            let rim = rim(form, *behind, run);
                            assert!(rim.share <= 0.0 || rim.within > -0.01, "water lies {} beyond the tip {since} s after a {breaker} m wave breaks", rim.within);
                        }
                        let least = water.iter().map(|(behind, form)| rim(form, *behind, run)).filter(|rim| since > 0.5 * hang(breaker) && rim.share > 0.5).map(|rim| rim.within).fold(f64::MAX, f64::min);
                        if least < f64::MAX {
                            assert!(least < 0.05, "the tip hangs {least} in front of all water");
                            hung += 1;
                        }
                    });
                    assert!(hung > 5);
                }
            }
        }
    }

    #[test]
    fn the_edge_of_the_lip_runs_ahead_and_behind_in_slow_lengths_that_every_peer_knows() {
        for breaker in [0.812, 1.398] {
            let along = |n: i32| uneven([4711, -3], [2.0 + f64::from(n) * 0.1 / 18.0, 5.3], breaker);
            let runs: Vec<f64> = (0..4000).map(along).collect();
            let (least, most) = runs.iter().fold((f64::MAX, f64::MIN), |(low, high), run| (low.min(*run), high.max(*run)));
            assert!(least > -UNEVEN && most < UNEVEN && most - least > 0.35, "{least} to {most}");
            assert!(runs.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.035));
            let turns = runs.windows(3).filter(|run| (run[1] - run[0]) * (run[2] - run[1]) < 0.0).count();
            assert!(400.0 / turns as f64 > 1.2, "the edge turns {turns} times in 400 m");
            assert!((uneven([4711, -3], [5.25, 1.75], breaker) - uneven([4709, -2], [7.25, 0.75], breaker)).abs() < 1e-9);
        }
        assert_ne!(uneven([1, 1], [2.2, 2.2], 1.1), uneven([1, 1], [2.2, 2.2], 1.101));
    }

    #[test]
    fn the_surface_has_no_step_across_a_wave_or_from_moment_to_moment() {
        for breaker in [0.5, 1.0, 1.8] {
            for n in 0..300 {
                let due = f64::from(n) * 0.05;
                let mut last = across(-14.0, SLOPE, due, breaker);
                for m in 1..=2800 {
                    let next = across(-14.0 + f64::from(m) * 0.01, SLOPE, due, breaker);
                    assert!((next[0] - last[0]).hypot(next[1] - last[1]) < 0.09, "a step at {due} s, {} m", -14.0 + f64::from(m) * 0.01);
                    last = next;
                }
                for behind in [-1.0, -0.2, 0.0, 0.5, 3.0] {
                    let (now, soon) = (across(behind, SLOPE, due, breaker), across(behind, SLOPE, due + 0.002, breaker));
                    assert!((now[0] - soon[0]).hypot(now[1] - soon[1]) < 0.03);
                }
            }
        }
    }

    #[test]
    fn every_peer_holds_the_same_waves_and_a_wave_keeps_its_height_and_time() {
        for (seed, seconds) in [(3, 0.0), (1337, 91_234.5), (u64::MAX, 4.0e6), (9, -2.0)] {
            let (here, there) = (breakers(seed, seconds, 1.0), breakers(seed, seconds, 1.0));
            assert_eq!(here, there);
            assert!(here.windows(2).all(|pair| pair[1].number == pair[0].number + 1 && pair[1].arrives_ms > pair[0].arrives_ms));
            assert!(here[0].due_s(seconds) > -PAST_S && here[0].due_s(seconds) < PERIOD_S * 1.3);
            assert!(here[HELD - 1].due_s(seconds) > 45.0);
            let later = breakers(seed, seconds + 10.0, 1.0);
            for wave in later.iter().filter(|wave| wave.number <= here[HELD - 1].number) {
                assert!(here.contains(wave));
            }
        }
        assert_ne!(breakers(1, 50.0, 1.0), breakers(2, 50.0, 1.0));
    }
}
