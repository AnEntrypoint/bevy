use super::fixed::ONE;

pub const COST_STRAIGHT: i32 = ONE;
pub const COST_DIAGONAL: i32 = 92682;
pub const UNIT_DIAGONAL: i32 = 46341;
pub const NO_DIR: u8 = 255;
pub const DEFAULT_MAX_FIELDS: usize = 32;
pub const DEFAULT_TICK_BUDGET: usize = 4096;
pub const FIRST_BUILD_BUDGET: usize = 98304;
pub const MOVE_THRESHOLD: i32 = 4;
pub const REBUILD_CADENCE: u32 = 512;
pub const BLOCKED: u8 = 1;
pub const TREE: u8 = 8;
pub const SOLID: u8 = BLOCKED | TREE;

pub const NB_DX: [i32; 8] = [1, 1, 0, -1, -1, -1, 0, 1];
pub const NB_DY: [i32; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
pub const NB_COST: [i32; 8] = [
    COST_STRAIGHT, COST_DIAGONAL, COST_STRAIGHT, COST_DIAGONAL,
    COST_STRAIGHT, COST_DIAGONAL, COST_STRAIGHT, COST_DIAGONAL,
];
pub const NB_FX: [i32; 8] = [ONE, UNIT_DIAGONAL, 0, -UNIT_DIAGONAL, -ONE, -UNIT_DIAGONAL, 0, UNIT_DIAGONAL];
pub const NB_FY: [i32; 8] = [0, UNIT_DIAGONAL, ONE, UNIT_DIAGONAL, 0, -UNIT_DIAGONAL, -ONE, -UNIT_DIAGONAL];

#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub flags: Vec<u8>,
    pub heights: Vec<u8>,
    pub height_step: i32,
    pub tiles: Vec<u8>,
}

impl Grid {
    pub fn open(w: usize, h: usize) -> Grid {
        Grid { w, h, flags: vec![0; w * h], heights: vec![0; w * h], height_step: 1000, tiles: vec![0; w * h] }
    }

    pub fn elevation_milli(&self, x: i32, y: i32) -> i32 {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return 0;
        }
        let level = self.heights.get((y * w + x) as usize).copied().unwrap_or(0) as i32;
        level * self.height_step
    }

    pub fn walkable(&self, x: i32, y: i32) -> bool {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        self.flags[(y * w + x) as usize] & SOLID == 0
    }

    pub fn set_blocked(&mut self, x: i32, y: i32, blocked: bool) -> bool {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        let cell = &mut self.flags[(y * w + x) as usize];
        if blocked {
            *cell |= BLOCKED;
        } else {
            *cell &= !BLOCKED;
        }
        true
    }

    pub fn tile(&self, x: i32, y: i32) -> Option<u8> {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        self.tiles.get((y * w + x) as usize).copied()
    }
}
