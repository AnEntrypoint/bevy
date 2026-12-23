use super::chart::Chart;
use crate::height::Planet;
use jayzee_world::place::{Ground, Place};
use jayzee_world::sand::{OFF_FACE_MM, Sand};
use jayzee_world::walk::edge;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};

pub const LATTICE_MM: i32 = 500;
const CACHED_POSTS: usize = 1 << 17;

type Post = (u8, i32, i32);
type HeightAt = dyn Fn(u8, f64, f64) -> f64 + Send + Sync;

#[derive(Clone)]
pub struct PlanetGround {
    height_m: Arc<HeightAt>,
    face: RangeInclusive<i32>,
    posts: Arc<Mutex<HashMap<Post, i32>>>,
}

impl PlanetGround {
    pub fn new(planet: Arc<Planet>, chart: Chart) -> PlanetGround {
        PlanetGround { face: 0..=chart.face_span_mm(), ..PlanetGround::sampled(move |face, u, v| planet.height(chart.dir(face, u, v).to_array(), chart.radius_m)) }
    }

    pub fn sampled(height_m: impl Fn(u8, f64, f64) -> f64 + Send + Sync + 'static) -> PlanetGround {
        PlanetGround { height_m: Arc::new(height_m), face: i32::MIN / 2..=i32::MAX / 2, posts: Arc::default() }
    }

    fn post_mm(&self, posts: &mut HashMap<Post, i32>, post: Post) -> i64 {
        if let Some(&height) = posts.get(&post) {
            return i64::from(height);
        }
        let (face, i, j) = post;
        let at = |index: i32| f64::from(index) * f64::from(LATTICE_MM);
        let height = libm::floor((self.height_m)(face, at(i), at(j)) * 1000.0 + 0.5) as i32;
        if posts.len() >= CACHED_POSTS {
            posts.clear();
        }
        posts.insert(post, height);
        i64::from(height)
    }
}

pub struct GroundPastEdges<'a> {
    pub ground: &'a dyn Ground,
    pub sand: &'a Sand,
}

const EDGE_ROUNDING_MM: i32 = 2;

impl Ground for GroundPastEdges<'_> {
    fn height_mm(&self, at: Place) -> i32 {
        let own = self.ground.height_mm(at);
        if own != OFF_FACE_MM {
            return own;
        }
        let span = edge::span_mm();
        let homes = edge::neighbours(at, EDGE_ROUNDING_MM).into_iter().map(|home| Place { u: home.u.clamp(0, span), v: home.v.clamp(0, span), ..home });
        homes.map(|home| self.sand.height_mm(self.ground, home)).find(|height| *height != OFF_FACE_MM).unwrap_or(OFF_FACE_MM)
    }
}

impl Ground for PlanetGround {
    fn height_mm(&self, at: Place) -> i32 {
        if at.face >= 6 || !self.face.contains(&at.u) || !self.face.contains(&at.v) {
            return OFF_FACE_MM;
        }
        let (i, j) = (at.u.div_euclid(LATTICE_MM), at.v.div_euclid(LATTICE_MM));
        let (fu, fv) = (i64::from(at.u.rem_euclid(LATTICE_MM)), i64::from(at.v.rem_euclid(LATTICE_MM)));
        let step = i64::from(LATTICE_MM);
        let mut posts = self.posts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut corner = |di: i32, dj: i32| self.post_mm(&mut posts, (at.face, i + di, j + dj));
        let near = corner(0, 0) * (step - fu) + corner(1, 0) * fu;
        let far = corner(0, 1) * (step - fu) + corner(1, 1) * fu;
        (near * (step - fv) + far * fv + step * step / 2).div_euclid(step * step) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globe::GlobeWorld;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn the_ground_is_the_planets_height_at_the_lattice_posts() {
        let globe = GlobeWorld::default();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = PlanetGround::new(globe.planet.clone(), chart);
        for face in 0..6u8 {
            let place = Place { face, u: 31_000_000, v: 70_000_500 };
            let exact = globe.planet.height(chart.dir(face, f64::from(place.u), f64::from(place.v)).to_array(), chart.radius_m) * 1000.0;
            assert!((f64::from(ground.height_mm(place)) - exact).abs() <= 1.0, "face {face}");
        }
    }

    #[test]
    fn past_the_face_edge_there_is_no_ground() {
        let globe = GlobeWorld::default();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = PlanetGround::new(globe.planet.clone(), chart);
        let span = chart.face_span_mm();
        assert_ne!(ground.height_mm(Place { face: 1, u: span, v: 0 }), OFF_FACE_MM);
        for (u, v) in [(span + 1, 0), (-1, 0), (0, span + 1), (0, -1)] {
            assert_eq!(ground.height_mm(Place { face: 1, u, v }), OFF_FACE_MM);
        }
    }

    #[test]
    fn a_walker_reads_the_next_faces_ground_and_its_dug_sand_past_an_edge() {
        let globe = GlobeWorld::default();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = PlanetGround::new(globe.planet.clone(), chart);
        assert_eq!(chart.face_span_mm(), edge::span_mm());
        let past = Place { face: 0, u: chart.face_span_mm() + 3_000, v: 33_000_000 };
        let home = edge::neighbours(past, 0)[0];
        let mut sand = Sand::new();
        let read = |sand: &Sand| GroundPastEdges { ground: &ground, sand }.height_mm(past);
        assert_eq!(ground.height_mm(past), OFF_FACE_MM);
        assert_eq!(read(&sand), ground.height_mm(home));
        sand.dig(&ground, home, 600, 300);
        assert!(read(&sand) < ground.height_mm(home) - 100);
    }

    #[test]
    fn heights_do_not_depend_on_what_was_asked_before() {
        let bumps = |_: u8, u: f64, v: f64| (u * 0.0013).sin() + (v * 0.0021).cos();
        let (fresh, warm) = (PlanetGround::sampled(bumps), PlanetGround::sampled(bumps));
        for step in 0..400 {
            warm.height_mm(Place { face: 0, u: step * 97 - 9_000, v: step * 31 });
        }
        for step in 0..100 {
            let at = Place { face: 0, u: step * 211 - 9_000, v: step * 57 };
            assert_eq!(fresh.height_mm(at), warm.height_mm(at));
        }
    }

    #[test]
    fn a_slope_is_followed_between_the_posts_on_both_sides_of_zero() {
        let ground = PlanetGround::sampled(|_, u, v| (u * 0.2 + v * 0.1) / 1000.0);
        for (u, v) in [(-750, 0), (-1, 250), (0, 0), (333, -125), (1250, 1750)] {
            let expected = f64::from(u) * 0.2 + f64::from(v) * 0.1;
            assert!((f64::from(ground.height_mm(Place { face: 0, u, v })) - expected).abs() <= 1.0, "{u} {v}");
        }
    }

    #[test]
    fn a_cell_asked_twice_probes_the_planet_once() {
        let probes = Arc::new(AtomicUsize::new(0));
        let counted = probes.clone();
        let ground = PlanetGround::sampled(move |_, _, _| {
            counted.fetch_add(1, Ordering::Relaxed);
            1.0
        });
        for offset in 0..50 {
            assert_eq!(ground.height_mm(Place { face: 2, u: 100 + offset, v: 100 }), 1000);
        }
        assert_eq!(probes.load(Ordering::Relaxed), 4);
    }
}
