use crate::clock::WorldClock;
use crate::hash::mix3;
use crate::place::Place;
use crate::sea::{FACES, RADIUS_M, local};
use crate::weather::{self, Front};
use std::f64::consts::FRAC_PI_4;

pub const WGSL: &str = concat!(include_str!("wgsl/field.wgsl"), include_str!("wgsl/wind.wgsl"));

pub const DIRECTION: [f64; 2] = [-0.832_050_294_337_843_8, -0.554_700_196_225_229_2];
pub const AXIS: [f64; 3] = [0.3219858940164285, -0.7662537477830229, 0.5560398169761881];
pub const CALM_SINE: f64 = 0.1;
pub const MEAN_MPS: f64 = 7.0;
pub const FULL_MPS: f64 = 14.0;
pub const GUST_TRAVEL_MPS: f64 = 9.0;
pub const GUST_SHARE: f64 = 0.7;
pub const BROAD_SHARE: f64 = 0.68;
pub const VEER_RAD: f64 = 0.45;
pub const BROAD_M: f64 = 70.0;
pub const FINE_M: f64 = 21.0;
pub const VEER_M: f64 = 260.0;
const SALT: i32 = 0x57;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindQ {
    pub x: i32,
    pub z: i32,
    pub speed: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Phase {
    pub part: [f32; 3],
    pub cell: [i32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air<const LAYERS: usize> {
    pub turn: [[f32; 3]; 3],
    pub layers: [Phase; LAYERS],
}

impl Phase {
    pub fn of(point: [f64; 3]) -> Phase {
        let base = point.map(libm::floor);
        Phase { part: [0, 1, 2].map(|k| (point[k] - base[k]) as f32), cell: base.map(|c| c as i64 as i32) }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(v: [f64; 3]) -> f64 {
    libm::sqrt(dot(v, v))
}

fn face(place: Place) -> usize {
    usize::from(place.face) % FACES.len()
}

pub fn salt(seed: u64) -> i32 {
    mix3(seed as i32, (seed >> 32) as i32, SALT) as i32
}

pub fn noise(point: [f64; 3], salt: i32) -> f64 {
    let base = point.map(libm::floor);
    let cell = base.map(|c| c as i64 as i32);
    let share = [0, 1, 2].map(|k| {
        let f = point[k] - base[k];
        f * f * (3.0 - 2.0 * f)
    });
    let corner = |dx: i32, dy: i32, dz: i32| {
        let flat = mix3(cell[0].wrapping_add(dx), cell[1].wrapping_add(dy), salt);
        f64::from(mix3(flat as i32, cell[2].wrapping_add(dz), salt)) / 4_294_967_296.0
    };
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let sheet = |dz: i32| mix(mix(corner(0, 0, dz), corner(1, 0, dz), share[0]), mix(corner(0, 1, dz), corner(1, 1, dz), share[0]), share[1]);
    mix(sheet(0), sheet(1), share[2])
}

fn upstream(seconds: f64, speed_mps: f64, position: [f64; 3]) -> [f64; 3] {
    let angle = seconds * speed_mps / RADIUS_M;
    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
    let (side, rest) = (cross(AXIS, position), dot(AXIS, position) * (1.0 - cos));
    [0, 1, 2].map(|k| position[k] * cos - side[k] * sin + AXIS[k] * rest)
}

pub fn carried(seconds: f64, direction: [f64; 3], speed_mps: f64, size_m: f64) -> [f64; 3] {
    upstream(seconds, speed_mps, direction).map(|c| c * RADIUS_M / size_m)
}

pub fn air<const LAYERS: usize>(seconds: f64, direction: [f64; 3], speed_mps: f64, sizes: [f64; LAYERS]) -> Air<LAYERS> {
    let columns = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| upstream(seconds, speed_mps, axis).map(|c| c as f32));
    Air { turn: columns, layers: sizes.map(|size| Phase::of(carried(seconds, direction, speed_mps, size))) }
}

pub fn seconds(clock: WorldClock, fraction: f64) -> f64 {
    clock.seconds() + fraction / f64::from(crate::clock::TICKS_PER_SECOND)
}

pub fn metres(place: Place) -> [f64; 2] {
    [f64::from(place.u) / 1000.0, f64::from(place.v) / 1000.0]
}

pub fn direction(place: Place) -> [f64; 3] {
    let [normal, u, v] = FACES[face(place)];
    let [a, b] = metres(place).map(|m| libm::tan(m / RADIUS_M - FRAC_PI_4));
    let out = [0, 1, 2].map(|k| normal[k] + a * u[k] + b * v[k]);
    let size = length(out);
    out.map(|c| c / size)
}

pub fn on_face(place: Place, blown: [f64; 3]) -> [f64; 2] {
    let ([du, dv, dn], [wu, wv, wn]) = (local(face(place), direction(place)), local(face(place), blown));
    let rate = [(wu * dn - wn * du) / (dn * dn + du * du), (wv * dn - wn * dv) / (dn * dn + dv * dv)];
    let size = libm::sqrt(rate[0] * rate[0] + rate[1] * rate[1]);
    if size > 0.0 { rate.map(|c| c / size * length(blown)) } else { [0.0, 0.0] }
}

pub fn in_world(place: Place, blown: [f64; 2]) -> [f64; 3] {
    let ([_, u, v], here) = (FACES[face(place)], direction(place));
    let tan = metres(place).map(|m| libm::tan(m / RADIUS_M - FRAC_PI_4));
    let [a, b] = [0, 1].map(|k| (1.0 + tan[k] * tan[k]) * blown[k]);
    let slant = [0, 1, 2].map(|k| a * u[k] + b * v[k]);
    let up = dot(slant, here);
    let flat = [0, 1, 2].map(|k| slant[k] - here[k] * up);
    let size = length(flat);
    let speed = libm::sqrt(blown[0] * blown[0] + blown[1] * blown[1]);
    if size > 0.0 { flat.map(|c| c / size * speed) } else { [0.0; 3] }
}

pub fn phases(clock: WorldClock, fraction: f64, direction: [f64; 3]) -> Air<3> {
    air(seconds(clock, fraction), direction, GUST_TRAVEL_MPS, [BROAD_M, FINE_M, VEER_M])
}

pub fn over(clock: WorldClock, fraction: f64, front: Front, direction: [f64; 3]) -> [f64; 3] {
    let (seconds, salt) = (seconds(clock, fraction), salt(clock.seed));
    let layer = |size: f64, index: i32| noise(carried(seconds, direction, GUST_TRAVEL_MPS, size), salt.wrapping_add(index));
    let swell = (layer(BROAD_M, 0) * BROAD_SHARE + layer(FINE_M, 1) * (1.0 - BROAD_SHARE)) * 2.0 - 1.0;
    let veer = (layer(VEER_M, 2) * 2.0 - 1.0) * VEER_RAD;
    let gust = weather::over(clock, fraction, front, direction).gust;
    let around = cross(AXIS, direction);
    let sine = length(around);
    if sine <= 0.0 {
        return [0.0; 3];
    }
    let near = (sine / CALM_SINE).min(1.0);
    let calm = near * near * (3.0 - 2.0 * near);
    let speed = (MEAN_MPS * front.climate(clock, fraction).wind * (1.0 + gust * GUST_SHARE * swell)).max(0.0) * calm;
    let ahead = around.map(|c| c / sine);
    let aside = cross(direction, ahead);
    let (sin, cos) = (libm::sin(veer), libm::cos(veer));
    [0, 1, 2].map(|k| speed * (ahead[k] * cos + aside[k] * sin))
}

pub fn field(clock: WorldClock, fraction: f64, front: Front, place: Place) -> [f64; 2] {
    on_face(place, over(clock, fraction, front, direction(place)))
}

pub fn at(clock: WorldClock, front: Front, place: Place) -> WindQ {
    let [u, v] = field(clock, 0.0, front, place);
    let speed = libm::sqrt(u * u + v * v);
    let direction = if speed > 0.0 { [u / speed, v / speed] } else { DIRECTION };
    let [x, z] = direction.map(|c| libm::round(c * 1024.0) as i32);
    WindQ { x, z, speed: (libm::round(speed / FULL_MPS * 1024.0) as i32).clamp(0, 1024) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn parse_wgsl(source: &str, around: &str) {
        let source = format!("{source}\n{around}");
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap();
    }

    pub(crate) fn constant(source: &str, name: &str) -> f64 {
        let line = source.lines().find(|line| line.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("the shader has no constant {name}"));
        let value = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').trim_end_matches('u');
        value.parse().unwrap_or_else(|_| panic!("{name} is {value}"))
    }

    fn clock(tick: u64) -> WorldClock {
        WorldClock { seed: 77, tick }
    }

    #[test]
    fn the_shader_twin_parses_and_holds_the_same_constants() {
        parse_wgsl(WGSL, "");
        let pairs = [
            ("WIND_AXIS_X", AXIS[0]),
            ("WIND_AXIS_Y", AXIS[1]),
            ("WIND_AXIS_Z", AXIS[2]),
            ("WIND_CALM_SINE", CALM_SINE),
            ("WIND_MEAN_MPS", MEAN_MPS),
            ("WIND_GUST_SHARE", GUST_SHARE),
            ("WIND_BROAD_SHARE", BROAD_SHARE),
            ("WIND_VEER_RAD", VEER_RAD),
            ("WIND_BROAD_M", BROAD_M),
            ("WIND_FINE_M", FINE_M),
            ("WIND_VEER_M", VEER_M),
        ];
        for (name, value) in pairs {
            assert_eq!(constant(WGSL, name), value, "{name}");
        }
    }

    pub(crate) fn place_of(position: [f64; 3]) -> Place {
        let own = crate::sea::around(position, RADIUS_M)[0];
        let [u, v] = own.at_m.map(|m| (m * 1000.0).round() as i32);
        Place { face: own.face, u, v }
    }

    pub(crate) fn walks_over_every_edge_and_corner() -> Vec<Vec<Place>> {
        let walk = |points: Vec<[f64; 3]>| points.into_iter().map(place_of).collect::<Vec<Place>>();
        let mut walks = Vec::new();
        for (i, j, k) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
            for (si, sj) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                for along in [-0.6, 0.3] {
                    let mut middle = [0.0; 3];
                    (middle[i], middle[j], middle[k]) = (si, sj, along);
                    let mut step = [0.0; 3];
                    (step[i], step[j]) = (si, -sj);
                    let (size, stride) = (length(middle), length(step) * RADIUS_M);
                    walks.push(walk((-20..=20).map(|n| [0, 1, 2].map(|c| middle[c] / size + step[c] * f64::from(n) / stride)).collect()));
                }
            }
        }
        for corner in 0..8 {
            let sign = [0, 1, 2].map(|k| if corner >> k & 1 == 0 { 1.0 } else { -1.0 });
            let middle = sign.map(|c| c / 3f64.sqrt());
            let first = [sign[0] / 2f64.sqrt(), -sign[1] / 2f64.sqrt(), 0.0];
            let second = cross(middle, first);
            let ring = (0..=64).map(|n| (f64::from(n) * std::f64::consts::TAU / 64.0).sin_cos());
            walks.push(walk(ring.map(|(sin, cos)| [0, 1, 2].map(|k| middle[k] + (first[k] * cos + second[k] * sin) * 10.0 / RADIUS_M)).collect()));
        }
        walks
    }

    fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
        length([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
    }

    #[test]
    fn the_wind_is_one_field_over_every_edge_and_corner() {
        let walks = walks_over_every_edge_and_corner();
        assert_eq!(walks.len(), 32);
        for (index, walk) in walks.iter().enumerate() {
            let faces: std::collections::BTreeSet<u8> = walk.iter().map(|place| place.face).collect();
            assert_eq!(faces.len(), if index < 24 { 2 } else { 3 }, "walk {index} stays on {faces:?}");
            for tick in [0, 9000, 7_000_000] {
                let exact: Vec<[f64; 3]> = walk.iter().map(|place| in_world(*place, field(clock(tick), 0.0, Front::default(), *place))).collect();
                let whole: Vec<[f64; 3]> = walk
                    .iter()
                    .map(|place| {
                        let wind = at(clock(tick), Front::default(), *place);
                        in_world(*place, [wind.x, wind.z].map(|c| f64::from(c) / 1024.0 * f64::from(wind.speed) / 1024.0 * FULL_MPS))
                    })
                    .collect();
                for (step, pair) in exact.windows(2).enumerate() {
                    assert!(apart(pair[0], pair[1]) < 0.6, "walk {index} tick {tick} step {step}: {pair:?}");
                }
                for (step, pair) in whole.windows(2).enumerate() {
                    assert!(apart(pair[0], pair[1]) < 0.65, "walk {index} tick {tick} step {step}: {pair:?}");
                }
            }
        }
    }

    #[test]
    fn a_place_moved_along_its_wind_goes_where_the_wind_blows_in_the_world() {
        for place in [Place { face: 0, u: 9_000_000, v: 88_000_000 }, Place { face: 3, u: 50_000_000, v: 20_000_000 }, Place { face: 5, u: 90_000_000, v: 91_000_000 }] {
            let blown = over(clock(500), 0.0, Front::default(), direction(place));
            let [u, v] = field(clock(500), 0.0, Front::default(), place);
            assert!(((u * u + v * v).sqrt() - length(blown)).abs() < 1e-9);
            assert!(apart(in_world(place, [u, v]), blown) < 1e-9);
            let later = direction(place.moved((u * 10_000.0) as i32, (v * 10_000.0) as i32));
            let here = direction(place);
            let went = [0, 1, 2].map(|k| later[k] - here[k]);
            assert!(dot(went, blown) > 0.99999 * length(went) * length(blown), "{place:?}: {went:?} against {blown:?}");
        }
    }

    #[test]
    fn the_wind_dies_smoothly_at_the_two_poles_of_its_turn() {
        for pole in [AXIS, AXIS.map(|c| -c)] {
            assert!(length(over(clock(40), 0.0, Front::steady(3), pole)) < 1e-6);
        }
    }

    #[test]
    fn a_gust_reaches_a_place_downwind_as_late_as_it_travels() {
        let speed = |tick: u64, at: [f64; 3]| length(over(clock(tick), 0.0, Front::default(), at));
        let (mut followed, mut stood) = (0.0f64, 0.0f64);
        for n in 0..200 {
            let start = direction(Place { face: 4, u: 20_000_000 + n * 37_000, v: 60_000_000 + n * 11_000 });
            let later = upstream(-4.0, GUST_TRAVEL_MPS, start);
            followed += (speed(1064, later) - speed(1000, start)).abs();
            stood += (speed(1064, start) - speed(1000, start)).abs();
        }
        assert!(stood > 40.0, "the wind hardly changes at a place: {stood}");
        assert!(followed < stood * 0.1, "gusts do not travel downwind: {followed} against {stood}");
    }

    #[test]
    fn the_quantised_wind_is_the_field_and_a_storm_blows_harder() {
        for n in 0..100 {
            let place = Place { face: 2, u: 1_000_000 + n * 91_003, v: 70_000_000 - n * 53_001 };
            let [u, v] = field(clock(9000), 0.0, Front::default(), place);
            let quantised = at(clock(9000), Front::default(), place);
            let back = |c: i32| f64::from(c) / 1024.0 * f64::from(quantised.speed) / 1024.0 * FULL_MPS;
            assert!((back(quantised.x) - u).abs() < 0.03 && (back(quantised.z) - v).abs() < 0.03, "{quantised:?} against {u} {v}");
        }
        let total = |front: u8| (0..100).map(|n| at(clock(9000), Front::steady(front), Place { face: 0, u: n * 400_000, v: 0 }).speed).sum::<i32>();
        assert!(total(3) > total(0) * 3 / 2);
    }

    #[test]
    fn the_phases_give_the_shader_the_noise_of_the_clock_after_ten_years() {
        let late = clock(16 * 3600 * 24 * 3650);
        let camera = direction(Place { face: 4, u: 61_234_500, v: 9_876_250 });
        let air = phases(late, 0.25, camera);
        for (phase, size) in air.layers.into_iter().zip([BROAD_M, FINE_M, VEER_M]) {
            for step in 0..40 {
                let seen = direction(Place { face: 4, u: 61_234_500 + step * 1700, v: 9_876_250 - step * 900 });
                let offset = [0, 1, 2].map(|k| ((seen[k] - camera[k]) * RADIUS_M) as f32);
                let turned = [0, 1, 2].map(|k| air.turn[0][k] * offset[0] + air.turn[1][k] * offset[1] + air.turn[2][k] * offset[2]);
                let want = noise(carried(seconds(late, 0.25), seen, GUST_TRAVEL_MPS, size), 5);
                let shader = [0, 1, 2].map(|k| f64::from(phase.part[k] + turned[k] / size as f32) + f64::from(phase.cell[k]));
                assert!((noise(shader, 5) - want).abs() < 1e-4, "size {size} step {step}");
            }
        }
    }
}
