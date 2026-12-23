const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv(pub u64);

impl Default for Fnv {
    fn default() -> Fnv {
        Fnv(OFFSET)
    }
}

impl Fnv {
    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Fnv {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(PRIME);
        }
        self
    }

    pub fn u64(&mut self, v: u64) -> &mut Fnv {
        self.bytes(&v.to_le_bytes())
    }

    pub fn i32(&mut self, v: i32) -> &mut Fnv {
        self.bytes(&v.to_le_bytes())
    }
}

pub fn of(bytes: &[u8]) -> u64 {
    Fnv::default().bytes(bytes).0
}

pub fn mix3(a: i32, b: i32, c: i32) -> u32 {
    let mut h = a.wrapping_mul(0x27d4_eb2d_u32 as i32)
        ^ b.wrapping_add(0x1656_67b1).wrapping_mul(0x85eb_ca6b_u32 as i32)
        ^ c.wrapping_add(0x61c8_8647).wrapping_mul(0xc2b2_ae35_u32 as i32);
    h = (h ^ ((h as u32) >> 15) as i32).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ ((h as u32) >> 12) as i32).wrapping_mul(0x297a_2d39);
    (h ^ ((h as u32) >> 15) as i32) as u32
}
