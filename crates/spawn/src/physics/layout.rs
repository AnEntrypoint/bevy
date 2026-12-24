pub const VERSION: f64 = 1.0;
pub const HEAD: usize = 16;
pub const BODY: usize = 46;
pub const MANIFOLD: usize = 36;
pub const POINT: usize = 6;
pub const JOINT: usize = 44;

pub mod head {
    pub const VERSION: usize = 0;
    pub const BODIES: usize = 1;
    pub const MANIFOLDS: usize = 2;
    pub const JOINTS: usize = 3;
    pub const DT: usize = 4;
    pub const PARTS: usize = 5;
    pub const GRAVITY: usize = 6;
    pub const BOUNCE: usize = 9;
}

pub mod body {
    pub const X: usize = 0;
    pub const Q: usize = 3;
    pub const V: usize = 7;
    pub const W: usize = 10;
    pub const WENT: usize = 13;
    pub const TURNED: usize = 16;
    pub const INVERSE_MASS: usize = 13;
    pub const INVERSE_INERTIA: usize = 14;
    pub const DAMP: usize = 20;
    pub const PUSH: usize = 22;
    pub const TOLD: usize = 28;
    pub const BEAR: usize = 34;
    pub const BELT: usize = 35;
    pub const ROLL: usize = 38;
    pub const FRICTION: usize = 39;
    pub const RESTITUTION: usize = 40;
    pub const KIND: usize = 41;
    pub const LOCK: usize = 42;
    pub const ROUND: usize = 43;
}

pub mod manifold {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const COUNT: usize = 2;
    pub const NORMAL: usize = 3;
    pub const RUB: usize = 6;
    pub const TWIST: usize = 9;
    pub const POINTS: usize = 12;
}

pub mod point {
    pub const AT: usize = 0;
    pub const CLOSED: usize = 0;
    pub const GAP: usize = 3;
    pub const PUSH: usize = 4;
    pub const MOST: usize = 5;
}

pub mod joint {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const KIND: usize = 2;
    pub const ON: usize = 3;
    pub const NUMBERS: usize = 4;
}

pub const STATIC: u8 = 1;
pub const KINEMATIC: u8 = 2;
pub const DYNAMIC: u8 = 3;

pub const FLAT: u16 = 1;
pub const UPRIGHT: u16 = 2;
pub const TOLD: u16 = 4;
pub const MOVES_NOT: [u16; 3] = [8, 16, 32];
pub const TURNS_NOT: [u16; 3] = [64, 128, 256];

pub fn room(bodies: usize, manifolds: usize, joints: usize) -> usize {
    HEAD + bodies * BODY + manifolds * MANIFOLD + joints * JOINT
}
