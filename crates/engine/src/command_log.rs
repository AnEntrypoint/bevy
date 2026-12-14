pub const ORDER_LOG_CAP: usize = 4096;
pub const CAST_LOG_CAP: usize = 1024;
pub const BLOCK_LOG_CAP: usize = 256;

#[derive(Clone, Debug, Default)]
pub struct CommandLog {
    pub order_tick: Vec<u32>,
    pub order_unit: Vec<i32>,
    pub order_kind: Vec<u8>,
    pub order_x: Vec<i32>,
    pub order_y: Vec<i32>,
    pub order_len: usize,
    pub order_dropped: u64,
    pub cast: Vec<(u32, u16)>,
    pub block: Vec<(u32, u32, u16)>,
}

impl CommandLog {
    pub fn new() -> Self {
        CommandLog {
            order_tick: vec![0; ORDER_LOG_CAP],
            order_unit: vec![0; ORDER_LOG_CAP],
            order_kind: vec![0; ORDER_LOG_CAP],
            order_x: vec![0; ORDER_LOG_CAP],
            order_y: vec![0; ORDER_LOG_CAP],
            ..Self::default()
        }
    }

    pub fn record_order(&mut self, tick: u32, unit: i32, kind: u8, x: i32, y: i32) {
        if self.order_len >= ORDER_LOG_CAP {
            self.order_dropped += 1;
            return;
        }
        let k = self.order_len;
        self.order_tick[k] = tick;
        self.order_unit[k] = unit;
        self.order_kind[k] = kind;
        self.order_x[k] = x;
        self.order_y[k] = y;
        self.order_len += 1;
    }

    pub fn order_record(&self, k: usize) -> Option<(u32, i32, u8, i32, i32)> {
        (k < self.order_len).then(|| (self.order_tick[k], self.order_unit[k], self.order_kind[k], self.order_x[k], self.order_y[k]))
    }

    pub fn push_cast(&mut self, unit: u32, ability: u16) {
        if self.cast.len() < CAST_LOG_CAP {
            self.cast.push((unit, ability));
        }
    }

    pub fn push_block(&mut self, target: u32, caster: u32, ability: u16) {
        if self.block.len() < BLOCK_LOG_CAP {
            self.block.push((target, caster, ability));
        }
    }

    pub fn take_casts(&mut self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.cast).into_iter().map(|(u, a)| (u as usize, a as usize)).collect()
    }

    pub fn take_blocks(&mut self) -> Vec<(usize, usize, usize)> {
        std::mem::take(&mut self.block).into_iter().map(|(t, c, a)| (t as usize, c as usize, a as usize)).collect()
    }
}
