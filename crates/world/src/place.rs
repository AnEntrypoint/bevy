pub const CHUNK_MM: i32 = 32_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub face: u8,
    pub u: i32,
    pub v: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkKey {
    pub face: u8,
    pub i: i32,
    pub j: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyKey(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub place: Place,
    pub height_mm: i32,
}

impl Place {
    pub fn chunk(&self) -> ChunkKey {
        ChunkKey { face: self.face, i: self.u.div_euclid(CHUNK_MM), j: self.v.div_euclid(CHUNK_MM) }
    }

    pub fn moved(&self, du: i32, dv: i32) -> Place {
        Place { face: self.face, u: self.u + du, v: self.v + dv }
    }

    pub fn distance2(&self, other: &Place) -> i64 {
        if self.face != other.face {
            return i64::MAX;
        }
        let (du, dv) = (i64::from(self.u) - i64::from(other.u), i64::from(self.v) - i64::from(other.v));
        du * du + dv * dv
    }
}

impl ChunkKey {
    pub fn origin(&self) -> Place {
        Place { face: self.face, u: self.i * CHUNK_MM, v: self.j * CHUNK_MM }
    }
}

pub trait Ground {
    fn height_mm(&self, at: Place) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    pub corners: [[i32; 3]; 3],
    pub leaf: bool,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub material: u8,
    pub root: Spot,
    pub yaw_q16: i32,
    pub triangles: std::sync::Arc<[Triangle]>,
}

pub trait Shapes {
    fn shape(&self, body: BodyKey) -> Option<Shape>;
    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_left_of_the_origin_is_in_the_chunk_before_it() {
        assert_eq!(Place { face: 2, u: -1, v: 32_000 }.chunk(), ChunkKey { face: 2, i: -1, j: 1 });
    }
}
