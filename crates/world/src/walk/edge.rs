use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use super::Walker;
use crate::breakage::fixed::div_round;
use crate::place::{Place, Spot};
use crate::sea::{self, FACES, RADIUS_M};

const PROBE_MM: i32 = 10_000;
const LEAST_DEPTH: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lens {
    pub at: Place,
    columns: [[i64; 2]; 2],
}

pub fn span_mm() -> i32 {
    (RADIUS_M * FRAC_PI_2 * 1000.0) as i32
}

pub fn seen_from(place: Place, face: u8) -> Option<Place> {
    let [normal, u, v] = FACES.get(usize::from(place.face)).copied()?;
    let tan = [place.u, place.v].map(|mm| libm::tan(f64::from(mm) / 1000.0 / RADIUS_M - FRAC_PI_4));
    let position = [0, 1, 2].map(|k| normal[k] + tan[0] * u[k] + tan[1] * v[k]);
    if usize::from(face) >= FACES.len() || sea::local(usize::from(face), position)[2] < LEAST_DEPTH {
        return None;
    }
    let [u, v] = sea::chart_m(usize::from(face), position, RADIUS_M).map(|m| libm::round(m * 1000.0) as i32);
    Some(Place { face, u, v })
}

fn within(place: Place, margin_mm: i32) -> bool {
    let reach = -margin_mm..=span_mm() + margin_mm;
    reach.contains(&place.u) && reach.contains(&place.v)
}

pub fn neighbours(place: Place, reach_mm: i32) -> Vec<Place> {
    if within(place, -reach_mm) {
        return Vec::new();
    }
    (0..FACES.len() as u8).filter(|&face| face != place.face).filter_map(|face| seen_from(place, face)).filter(|&seen| within(seen, reach_mm)).collect()
}

impl Lens {
    pub fn new(from: Place, face: u8) -> Option<Lens> {
        let at = seen_from(from, face)?;
        let column = |du: i32, dv: i32| seen_from(from.moved(du, dv), face).map(|to| [i64::from(to.u - at.u), i64::from(to.v - at.v)]);
        Some(Lens { at, columns: [column(PROBE_MM, 0)?, column(0, PROBE_MM)?] })
    }

    pub fn carry(&self, [u, v]: [i32; 2]) -> [i32; 2] {
        [0, 1].map(|k| div_round(self.columns[0][k] * i64::from(u) + self.columns[1][k] * i64::from(v), i64::from(PROBE_MM)) as i32)
    }
}

pub fn rehomed(walker: Walker) -> Walker {
    let place = walker.spot.place;
    if within(place, 0) {
        return walker;
    }
    let Some(lens) = neighbours(place, 0).first().and_then(|home| Lens::new(place, home.face)) else { return walker };
    let [u, v] = lens.carry([walker.velocity[0], walker.velocity[2]]);
    Walker { spot: Spot { place: lens.at, ..walker.spot }, velocity: [u, walker.velocity[1], v], ..walker }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_keeps_its_spot_when_seen_from_the_next_face_and_back() {
        for face in 0..6 {
            for (u, v) in [(span_mm() + 900, 33_000_000), (-900, 70_000_000), (20_000_000, span_mm() + 5), (60_000_000, -4_000)] {
                let place = Place { face, u, v };
                let found = neighbours(place, 0);
                assert_eq!(found.len(), 1, "{place:?} lies on {found:?}");
                let back = seen_from(found[0], face).unwrap();
                assert!((back.u - u).abs() <= 2 && (back.v - v).abs() <= 2, "{place:?} came back as {back:?}");
            }
            assert!(neighbours(Place { face, u: 50_000_000, v: 40_000_000 }, 16_000).is_empty());
            assert_eq!(neighbours(Place { face, u: 3_000, v: 3_000 }, 16_000).len(), 2);
        }
    }

    #[test]
    fn a_walker_over_the_edge_goes_on_the_same_way_on_the_next_face() {
        for face in 0..6 {
            let place = Place { face, u: span_mm() + 60, v: 33_000_000 };
            let walker = Walker { spot: Spot { place, height_mm: 700 }, velocity: [3000, -5, 400], yaw_q16: 9, grounded: true };
            let home = rehomed(walker);
            assert_ne!(home.spot.place.face, face);
            assert!(within(home.spot.place, 0));
            let ahead = home.spot.place.moved(home.velocity[0], home.velocity[2]);
            let expected = seen_from(place.moved(3000, 400), home.spot.place.face).unwrap();
            assert!(ahead.distance2(&expected) <= 9, "{ahead:?} against {expected:?}");
            assert_eq!((home.spot.height_mm, home.velocity[1], home.yaw_q16, home.grounded), (700, -5, 9, true));
            assert_eq!(rehomed(home), home);
        }
    }
}
