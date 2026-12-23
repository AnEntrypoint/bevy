use crate::clock::{TICKS_PER_SECOND, WorldClock};
use crate::place::Place;
use crate::tide;
use crate::weather::Front;
use crate::wind::{self, DIRECTION, seconds};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

pub const WGSL: &str = include_str!("wgsl/sea.wgsl");

pub const RADIUS_M: f64 = 63_600.0;
pub const SEAM_M: f64 = 24.0;
pub const OCTAVES: usize = 8;
pub const AMPLITUDE_M: f64 = 0.6;
pub const CHOPPINESS: f64 = 0.5;
pub const FREQ: f64 = 0.2;
pub const SPEED: f64 = 2.4;
pub const OCTAVE_ANGLE: f64 = 1.57079633;
pub const FREQ_GAIN: f64 = 1.9;
pub const AMP_GAIN: f64 = 0.45;
pub const CHOPPY_TO_ONE: f64 = 0.3;
pub const CREST_SHARPNESS: f64 = 0.65;
pub const FREQ_LF: f64 = 0.16;
pub const FOAM_BROAD_SCALE: f64 = 0.7;
pub const FOAM_SCALE: f64 = 4.0;
pub const UNIT_MEAN_M: f64 = f64::from_bits(0x3feb_adaa_373b_8ff2);
pub const LF_PHASE: usize = OCTAVES;
pub const FOAM_PHASE: usize = OCTAVES + 2;
pub const PHASES: usize = OCTAVES + 5;
const TIME_SCALE: [f64; 2] = [SPEED * 0.6, SPEED * 0.4];
const TIME_SKEW: f64 = 0.08;
const LF_DIRECTIONS: [[f64; 2]; 2] = [[0.866, 0.5], [-0.5, 0.866]];
const FOAM_BROAD_DRIFT: [f64; 2] = [0.02, -0.03];
const FOAM_DRIFT: [f64; 2] = [1.4, 0.9];
const FOAM_FINE_SHIFT: [f64; 2] = [1.3, 2.7];
const HASH_X: u32 = 1_597_334_673;
const HASH_Y: u32 = 3_812_015_801;
const SLOPE_STEP_MM: i32 = 250;
const SWELL_RATE: f64 = 0.692;
const WIND_DRIFT: f64 = 0.02;

pub const FACES: [[[f64; 3]; 3]; 6] = [
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
    [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
    [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    [[0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeaPoint {
    pub height: f64,
    pub slope: [f64; 2],
    pub velocity: [f64; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Phase {
    pub angle: [f32; 2],
    pub part: [f32; 2],
    pub cell: [i32; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chart {
    pub face: u8,
    pub at_m: [f64; 2],
    pub weight: f64,
}

impl Phase {
    fn of(point: [f64; 2]) -> Phase {
        let base = point.map(libm::floor);
        Phase {
            angle: point.map(|c| (c - libm::floor(c / PI) * PI) as f32),
            part: [(point[0] - base[0]) as f32, (point[1] - base[1]) as f32],
            cell: base.map(|c| c as i64 as i32),
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn local(face: usize, position: [f64; 3]) -> [f64; 3] {
    let [normal, u, v] = FACES[face];
    [dot(position, u), dot(position, v), dot(position, normal)]
}

pub fn chart_m(face: usize, position: [f64; 3], radius: f64) -> [f64; 2] {
    let [u, v, normal] = local(face, position);
    [u, v].map(|c| radius * (libm::atan(c / normal) + FRAC_PI_4))
}

pub fn around(position: [f64; 3], radius: f64) -> [Chart; 3] {
    let reach = position.map(f64::abs);
    let mut order = [0usize, 1, 2];
    order.sort_by(|a, b| reach[*b].total_cmp(&reach[*a]));
    let own = reach[order[0]];
    if own <= 0.0 {
        return [Chart { weight: 1.0, ..Chart::default() }, Chart::default(), Chart::default()];
    }
    let near = |axis: usize| {
        let t = (radius * (own - reach[axis]) / (own + reach[axis]) / SEAM_M).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    };
    let shares = [1.0, near(order[1]), near(order[2])];
    let length = libm::sqrt(dot(shares, shares));
    [0, 1, 2].map(|k| {
        let face = order[k] * 2 + usize::from(position[order[k]] < 0.0);
        let at_m = if shares[k] > 0.0 { chart_m(face, position, radius) } else { [0.0; 2] };
        Chart { face: face as u8, at_m, weight: shares[k] / length }
    })
}

pub fn charts(place: Place) -> [Chart; 3] {
    let own = Chart { face: place.face, at_m: wind::metres(place), weight: 1.0 };
    let alone = [own, Chart::default(), Chart::default()];
    let span = RADIUS_M * FRAC_PI_2;
    let beyond = own.at_m.iter().any(|m| *m < -SEAM_M || *m > span + SEAM_M);
    let inside = own.at_m.iter().all(|m| *m > SEAM_M && *m < span - SEAM_M);
    let Some([normal, u, v]) = FACES.get(usize::from(place.face)).copied().filter(|_| !beyond && !inside) else { return alone };
    let tan = own.at_m.map(|m| libm::tan(m / RADIUS_M - FRAC_PI_4));
    let mut found = around([0, 1, 2].map(|k| normal[k] + tan[0] * u[k] + tan[1] * v[k]), RADIUS_M);
    for chart in found.iter_mut().filter(|chart| chart.weight > 0.0 && chart.face == place.face) {
        chart.at_m = own.at_m;
    }
    found
}

pub fn shift_m(seed: u64) -> [f64; 2] {
    let z = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let z = z ^ (z >> 31);
    [(z & 0xffff) as f64, ((z >> 16) & 0xffff) as f64]
}

fn octave_point(index: usize, freq: f64, seconds: f64, at_m: [f64; 2]) -> [f64; 2] {
    let angle = index as f64 * OCTAVE_ANGLE;
    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
    let late = seconds * (1.0 - index as f64 * TIME_SKEW);
    [(cos * at_m[0] + sin * at_m[1] + TIME_SCALE[0] * late) * freq, (cos * at_m[1] - sin * at_m[0] + TIME_SCALE[1] * late) * freq]
}

pub fn phases(seconds: f64, at_m: [f64; 2]) -> [Phase; PHASES] {
    let mut out = [Phase::default(); PHASES];
    let mut freq = FREQ;
    for (index, phase) in out.iter_mut().take(OCTAVES).enumerate() {
        *phase = Phase::of(octave_point(index, freq, seconds, at_m));
        freq *= FREQ_GAIN;
    }
    for k in 0..2 {
        let pace = seconds * TIME_SCALE[k];
        out[LF_PHASE + k] = Phase::of([at_m[0] * FREQ_LF + LF_DIRECTIONS[k][0] * pace, at_m[1] * FREQ_LF + LF_DIRECTIONS[k][1] * pace]);
    }
    let foam = [0, 1].map(|k| at_m[k] * FOAM_SCALE + FOAM_DRIFT[k] * seconds);
    out[FOAM_PHASE] = Phase::of([0, 1].map(|k| at_m[k] * FOAM_BROAD_SCALE + FOAM_BROAD_DRIFT[k] * seconds));
    out[FOAM_PHASE + 1] = Phase::of(foam);
    out[FOAM_PHASE + 2] = Phase::of([0, 1].map(|k| foam[k] * 0.5 + FOAM_FINE_SHIFT[k]));
    out
}

fn hash(x: i32, y: i32) -> f64 {
    f64::from(((x as u32).wrapping_mul(HASH_X) ^ (y as u32).wrapping_mul(HASH_Y)).wrapping_mul(HASH_X))
}

fn noise(point: [f64; 2]) -> f64 {
    let base = point.map(libm::floor);
    let [ix, iy] = base.map(|c| c as i64 as i32);
    let smooth = |f: f64| f * f * (3.0 - 2.0 * f);
    let (sx, sy) = (smooth(point[0] - base[0]), smooth(point[1] - base[1]));
    let corner = |dx: i32, dy: i32| hash(ix.wrapping_add(dx), iy.wrapping_add(dy));
    let low = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let high = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    (low + (high - low) * sy) / 4_294_967_296.0
}

fn crest(angle: [f64; 2], choppy: f64) -> f64 {
    let [x, y] = angle.map(|c| {
        let trough = 1.0 - libm::fabs(libm::sin(c));
        trough + (libm::fabs(libm::cos(c)) - trough) * trough
    });
    libm::pow(1.0 - libm::pow(x * y, CREST_SHARPNESS), choppy)
}

pub fn unit_height(seconds: f64, at_m: [f64; 2]) -> f64 {
    let (mut freq, mut amplitude, mut choppy, mut height) = (FREQ, AMPLITUDE_M, CHOPPINESS, 0.0);
    for index in 0..OCTAVES {
        let point = octave_point(index, freq, seconds, at_m);
        let lifted = noise(point);
        height += crest(point.map(|c| c + lifted), choppy) * amplitude;
        freq *= FREQ_GAIN;
        amplitude *= AMP_GAIN;
        choppy += (1.0 - choppy) * CHOPPY_TO_ONE;
    }
    height
}

fn raised(seed: u64, seconds: f64, place: Place) -> [(Chart, f64); 3] {
    let shift = shift_m(seed);
    charts(place).map(|chart| {
        let at_m = [chart.at_m[0] + shift[0], chart.at_m[1] + shift[1]];
        (chart, if chart.weight > 0.0 { chart.weight * (unit_height(seconds, at_m) - UNIT_MEAN_M) } else { 0.0 })
    })
}

fn swell_m(seed: u64, seconds: f64, place: Place) -> f64 {
    raised(seed, seconds, place).iter().map(|(_, rise)| rise).sum()
}

fn drift(place: Place, raised: &[(Chart, f64); 3], state: f64, blown: [f64; 3]) -> [f64; 2] {
    let mut carried = blown.map(|c| c * WIND_DRIFT);
    for (chart, rise) in raised.iter().filter(|(chart, _)| chart.weight > 0.0) {
        let [u, v] = chart.at_m.map(|m| libm::round(m * 1000.0) as i32);
        let flow = wind::in_world(Place { face: chart.face, u, v }, DIRECTION.map(|d| d * rise * state * SWELL_RATE));
        carried = [0, 1, 2].map(|k| carried[k] + flow[k]);
    }
    wind::on_face(place, carried)
}

pub fn height_m(clock: WorldClock, fraction: f64, front: Front, place: Place) -> f64 {
    tide::level_m(clock, fraction) + swell_m(clock.seed, seconds(clock, fraction), place) * front.climate(clock, fraction).sea
}

pub fn height_mm(clock: WorldClock, front: Front, place: Place) -> i32 {
    libm::round(height_m(clock, 0.0, front, place) * 1000.0) as i32
}

pub fn surface(clock: WorldClock, fraction: f64, front: Front, place: Place) -> SeaPoint {
    let (now, tick_s) = (seconds(clock, fraction), 1.0 / f64::from(TICKS_PER_SECOND));
    let [state, next_state] = [fraction, fraction + 1.0].map(|f| front.climate(clock, f).sea);
    let here = raised(clock.seed, now, place);
    let swell = here.iter().map(|(_, rise)| rise).sum::<f64>() * state;
    let step = f64::from(SLOPE_STEP_MM) / 1000.0;
    let slope = [(SLOPE_STEP_MM, 0), (0, SLOPE_STEP_MM)].map(|(du, dv)| (swell_m(clock.seed, now, place.moved(du, dv)) * state - swell) / step);
    let climb = (swell_m(clock.seed, now + tick_s, place) * next_state - swell) / tick_s;
    let along = drift(place, &here, state, wind::over(clock, fraction, front, wind::direction(place)));
    SeaPoint { height: tide::level_m(clock, fraction) + swell, slope, velocity: [along[0], climb, along[1]] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::SHADER_PERIOD_TICKS;
    use crate::wind::tests::{constant, parse_wgsl};

    const SPAN_MM: i32 = 99_902_646;
    const TEN_YEARS: u64 = 16 * 3600 * 24 * 3650;

    fn clock(tick: u64) -> WorldClock {
        WorldClock { seed: 21, tick }
    }

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constants() {
        parse_wgsl(WGSL, "@group(0) @binding(0) var<storage, read> phases: array<SeaPhase>;\nfn sea_phase(face: u32, index: u32) -> SeaPhase { return phases[face * 13u + index]; }");
        let pairs = [
            ("SEA_OCTAVES", OCTAVES as f64),
            ("SEA_FREQ", FREQ),
            ("SEA_AMP_M", AMPLITUDE_M),
            ("SEA_OCTAVE_ANGLE", OCTAVE_ANGLE),
            ("SEA_FREQ_GAIN", FREQ_GAIN),
            ("SEA_AMP_GAIN", AMP_GAIN),
            ("SEA_CHOPPY_TO_ONE", CHOPPY_TO_ONE),
            ("SEA_CREST_SHARPNESS", CREST_SHARPNESS),
            ("SEA_FREQ_LF", FREQ_LF),
            ("SEA_FOAM_BROAD_SCALE", FOAM_BROAD_SCALE),
            ("SEA_FOAM_SCALE", FOAM_SCALE),
            ("SEA_LF_PHASE", LF_PHASE as f64),
            ("SEA_FOAM_PHASE", FOAM_PHASE as f64),
            ("SEA_PHASES", PHASES as f64),
            ("SEA_SEAM_M", SEAM_M),
            ("SEA_HASH_X", f64::from(HASH_X)),
            ("SEA_HASH_Y", f64::from(HASH_Y)),
        ];
        for (name, value) in pairs {
            assert_eq!(constant(WGSL, name), value, "{name}");
        }
    }

    fn shader_height(phases: &[Phase; PHASES], offset: [f32; 2]) -> f64 {
        let (mut freq, mut amplitude, mut choppy, mut height) = (FREQ as f32, AMPLITUDE_M as f32, CHOPPINESS as f32, 0.0f32);
        for (index, phase) in phases.iter().take(OCTAVES).enumerate() {
            let (sin, cos) = (index as f32 * OCTAVE_ANGLE as f32).sin_cos();
            let d = [(cos * offset[0] + sin * offset[1]) * freq, (cos * offset[1] - sin * offset[0]) * freq];
            let p = [phase.part[0] + d[0], phase.part[1] + d[1]];
            let lattice = [0, 1].map(|k| f64::from(p[k]) + f64::from(phase.cell[k]));
            let lifted = noise(lattice) as f32;
            height += crest([0, 1].map(|k| f64::from(phase.angle[k] + d[k] + lifted)), f64::from(choppy)) as f32 * amplitude;
            freq *= FREQ_GAIN as f32;
            amplitude *= AMP_GAIN as f32;
            choppy += (1.0 - choppy) * CHOPPY_TO_ONE as f32;
        }
        f64::from(height)
    }

    #[test]
    fn the_shader_phases_hold_the_waves_to_two_millimetres_at_any_clock() {
        for tick in [0, 12_345, SHADER_PERIOD_TICKS - 1, SHADER_PERIOD_TICKS + 1, TEN_YEARS] {
            let (now, camera) = (seconds(clock(tick), 0.375), [81_234.567, 4_321.987]);
            let base = phases(now, camera);
            for n in 0..200 {
                let offset = [n as f32 * 0.83 - 70.0, n as f32 * -0.57 + 40.0];
                let want = unit_height(now, [camera[0] + f64::from(offset[0]), camera[1] + f64::from(offset[1])]);
                let got = shader_height(&base, offset);
                assert!((got - want).abs() < 2e-3, "tick {tick} offset {offset:?}: {got} against {want}");
            }
        }
    }

    #[test]
    fn the_sea_has_no_step_where_two_faces_meet() {
        for v in [1_000_000, 49_000_000, 98_000_000] {
            for face in 0..6 {
                let place = Place { face, u: SPAN_MM, v };
                let found = charts(place);
                let other = found.iter().find(|chart| chart.weight > 0.5 && chart.face != face).unwrap();
                let twin = Place { face: other.face, u: (other.at_m[0] * 1000.0).round() as i32, v: (other.at_m[1] * 1000.0).round() as i32 };
                let (here, there) = (height_mm(clock(5000), Front::default(), place), height_mm(clock(5000), Front::default(), twin));
                assert!((here - there).abs() <= 6, "face {face} v {v}: {here} mm against {there} mm on face {}", other.face);
                assert!((height_mm(clock(5000), Front::default(), place.moved(-30_000, 0)) - here).abs() < 2000);
            }
        }
        let corner = charts(Place { face: 4, u: SPAN_MM, v: SPAN_MM });
        assert!(corner.iter().all(|chart| (chart.weight - 1.0 / 3f64.sqrt()).abs() < 1e-3), "{corner:?}");
    }

    #[test]
    fn the_blend_fades_out_without_a_jump() {
        let heights: Vec<i32> = (0..400).map(|n| height_mm(clock(5000), Front::default(), Place { face: 0, u: SPAN_MM - n * 100, v: 30_000_000 })).collect();
        assert!(heights.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 250), "{heights:?}");
    }

    #[test]
    fn the_mean_is_the_level_of_the_tide() {
        let clock = clock(70_000);
        let mean = (0..4000).map(|n| f64::from(height_mm(clock, Front::default(), Place { face: 3, u: 1_000_000 + n * 7_013, v: 2_000_000 + n * 3_701 }))).sum::<f64>() / 4000.0;
        assert!((mean - f64::from(tide::level_mm(clock))).abs() < 30.0, "the mean sea is {mean} mm");
    }

    #[test]
    fn the_surface_point_agrees_with_the_height_and_moves_with_the_clock() {
        let place = Place { face: 1, u: 33_000_111, v: 44_000_222 };
        let (mut moved, storm) = (0, Front::steady(3));
        for tick in 6000..6100 {
            let point = surface(clock(tick), 0.0, storm, place);
            assert_eq!((point.height * 1000.0).round() as i32, height_mm(clock(tick), storm, place));
            let next = height_mm(clock(tick + 1), storm, place) - height_mm(clock(tick), storm, place);
            assert!((point.velocity[1] / 16.0 * 1000.0 - f64::from(next)).abs() < 2.0);
            moved += next.abs();
        }
        assert!(moved > 200, "the sea stood still: {moved} mm");
        let raised = |front: u8| (0..200).map(|n| (height_mm(clock(0), Front::steady(front), place.moved(n * 900, 0))).abs()).sum::<i32>();
        assert!(raised(3) > raised(0) * 3 / 2);
    }

    #[test]
    fn the_water_flows_the_same_way_on_both_sides_of_an_edge() {
        let flow = |place: Place| {
            let [u, _, v] = surface(clock(5000), 0.0, Front::steady(3), place).velocity;
            wind::in_world(place, [u, v])
        };
        let mut fastest = 0.0f64;
        for v in [1_000_000, 30_000_000, 49_000_000, 98_000_000] {
            for face in 0..6 {
                let place = Place { face, u: SPAN_MM, v };
                let other = charts(place).into_iter().find(|chart| chart.weight > 0.5 && chart.face != face).unwrap();
                let [tu, tv] = other.at_m.map(|m| (m * 1000.0).round() as i32);
                let (here, there) = (flow(place), flow(Place { face: other.face, u: tu, v: tv }));
                let apart = (0..3).map(|k| (here[k] - there[k]).abs()).fold(0.0, f64::max);
                assert!(apart < 0.02, "face {face} v {v}: {here:?} against {there:?} on face {}", other.face);
                fastest = fastest.max(here.iter().map(|c| c.abs()).fold(0.0, f64::max));
            }
        }
        assert!(fastest > 0.1, "the water stands still: {fastest}");
    }

    #[test]
    fn a_change_of_front_never_steps_the_water_by_a_centimetre() {
        let places: Vec<Place> = (0..60).map(|n| Place { face: 2, u: 9_000_000 + n * 1_700, v: 7_000_000 + n * 900 }).chain([Place { face: 4, u: SPAN_MM, v: SPAN_MM }, Place { face: 0, u: SPAN_MM, v: 40_000_000 }]).collect();
        let swells: Vec<f64> = places.iter().flat_map(|place| (0..12).map(|n| swell_m(21, f64::from(n) * 3.3, *place))).collect();
        let mut front = Front::steady(4);
        let mut before = front.climate(clock(99), 0.0).sea;
        for tick in 100..600 {
            if let Some((_, kind)) = [(100, 3), (228, 4), (300, 3)].into_iter().find(|(at, _)| *at == tick) {
                front = front.turned(kind, clock(tick));
            }
            let now = front.climate(clock(tick), 0.0).sea;
            for swell in &swells {
                assert!((swell * (now - before)).abs() < 0.01, "tick {tick}: {swell} m of swell from {before} to {now}");
            }
            before = now;
        }
        assert_eq!(height_mm(clock(600), front, places[0]), height_mm(clock(600), Front::steady(3), places[0]));
        assert_ne!(height_mm(clock(428), front, places[0]), height_mm(clock(428), Front::steady(3), places[0]));
    }

    #[test]
    fn a_seed_moves_the_sea_and_the_seed_of_a_lone_page_does_not() {
        assert_eq!(shift_m(0), [0.0, 0.0]);
        assert_ne!(shift_m(1), shift_m(2));
        assert_ne!(shift_m(1 << 40), shift_m(1 << 41));
    }
}
