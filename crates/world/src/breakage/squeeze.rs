use super::pack::{Guess, fold, guess, take_byte, unfold};

const EVEN: u16 = 2048;
const SURE: u16 = 4096;
const SMALL: usize = 14;
const WIDTHS: usize = 10;
const WIDEST: usize = 32;
const FLUSHED: usize = 5;
const LEAST_RANGE: u32 = 1 << 24;
const FARTHEST: u32 = 1 << 28;

type Sizes = [u16; SMALL + WIDTHS];

pub trait Coder {
    fn bit(&mut self, odds: &mut u16, set: bool) -> Option<bool>;
}

pub struct Packer<'a> {
    out: &'a mut Vec<u8>,
    low: u64,
    range: u32,
    kept: u8,
    held: usize,
}

pub struct Unpacker<'a, 'b> {
    input: &'a mut &'b [u8],
    code: u32,
    range: u32,
}

fn learnt(odds: u16, set: bool) -> u16 {
    if set { odds - (odds >> 4) } else { odds + ((SURE - odds) >> 4) }
}

impl<'a> Packer<'a> {
    pub fn new(out: &'a mut Vec<u8>) -> Packer<'a> {
        Packer { out, low: 0, range: u32::MAX, kept: 0, held: 1 }
    }

    fn shift(&mut self) {
        let carry = (self.low >> 32) as u8;
        if carry > 0 || self.low < 0xff00_0000 {
            self.out.push(self.kept.wrapping_add(carry));
            self.out.extend(std::iter::repeat_n(0xff_u8.wrapping_add(carry), self.held - 1));
            self.held = 0;
            self.kept = (self.low >> 24) as u8;
        }
        self.held += 1;
        self.low = (self.low & 0x00ff_ffff) << 8;
    }

    pub fn finish(mut self) {
        (0..FLUSHED).for_each(|_| self.shift());
    }
}

impl Coder for Packer<'_> {
    fn bit(&mut self, odds: &mut u16, set: bool) -> Option<bool> {
        let bound = (self.range >> 12) * u32::from(*odds);
        if set {
            self.low += u64::from(bound);
            self.range -= bound;
        } else {
            self.range = bound;
        }
        *odds = learnt(*odds, set);
        while self.range < LEAST_RANGE {
            self.range <<= 8;
            self.shift();
        }
        Some(set)
    }
}

impl<'a, 'b> Unpacker<'a, 'b> {
    pub fn new(input: &'a mut &'b [u8]) -> Option<Unpacker<'a, 'b>> {
        take_byte(input).filter(|&first| first == 0)?;
        let mut code = 0;
        for _ in 1..FLUSHED {
            code = code << 8 | u32::from(take_byte(input)?);
        }
        Some(Unpacker { input, code, range: u32::MAX })
    }
}

impl Coder for Unpacker<'_, '_> {
    fn bit(&mut self, odds: &mut u16, _: bool) -> Option<bool> {
        let bound = (self.range >> 12) * u32::from(*odds);
        let set = self.code >= bound;
        if set {
            self.code -= bound;
            self.range -= bound;
        } else {
            self.range = bound;
        }
        *odds = learnt(*odds, set);
        while self.range < LEAST_RANGE {
            self.range <<= 8;
            self.code = self.code << 8 | u32::from(take_byte(self.input)?);
        }
        Some(set)
    }
}

fn number(coder: &mut impl Coder, sizes: &mut Sizes, value: i32) -> Option<i32> {
    let code = fold(value);
    let mut small = 0;
    while small < SMALL && coder.bit(&mut sizes[small], code > small as u64)? {
        small += 1;
    }
    if small < SMALL {
        return unfold(small as u64);
    }
    let over = (code + 1).saturating_sub(SMALL as u64).max(1);
    let width = over.ilog2() as usize;
    let mut digits = 0;
    while coder.bit(&mut sizes[SMALL + digits.min(WIDTHS - 1)], digits < width)? {
        digits += 1;
        if digits > WIDEST {
            return None;
        }
    }
    let mut read = 1_u64;
    for n in (0..digits).rev() {
        let mut even = EVEN;
        read = read << 1 | u64::from(coder.bit(&mut even, over >> n & 1 == 1)?);
    }
    unfold(read - 1 + SMALL as u64)
}

pub fn sheet<const N: usize>(coder: &mut impl Coder, mask: &mut [bool], mut grids: [&mut [i32]; N], stride: usize, rows: usize) -> Option<()> {
    let layer = stride * rows;
    let mut used = vec![false; mask.len() / stride];
    let (mut row_odds, mut mask_odds) = ([EVEN; 4], [EVEN; 16]);
    let mut sizes = [[[EVEN; SMALL + WIDTHS]; 4]; N];
    let mut last = [0; N];
    for row in 0..used.len() {
        let cells = row * stride..(row + 1) * stride;
        let about = usize::from(row >= 1 && used[row - 1]) | usize::from(row >= rows && used[row - rows]) << 1;
        used[row] = coder.bit(&mut row_odds[about], mask[cells.clone()].contains(&true))?;
        if !used[row] {
            continue;
        }
        for at in cells.clone() {
            let near = [
                at > cells.start && mask[at - 1],
                at >= stride && mask[at - stride],
                at >= layer && mask[at - layer],
                at + 1 < cells.end && at >= stride && mask[at + 1 - stride],
            ];
            let about = near.iter().enumerate().fold(0, |about, (n, &set)| about | usize::from(set) << n);
            mask[at] = coder.bit(&mut mask_odds[about], mask[at])?;
            if !mask[at] {
                continue;
            }
            for ((grid, sizes), last) in grids.iter_mut().zip(&mut sizes).zip(&mut last) {
                let expected = guess(grid, mask, stride, at, Guess::Plane);
                let off = number(coder, &mut sizes[*last], grid[at].wrapping_sub(expected))?;
                grid[at] = expected.checked_add(off).filter(|value| value.unsigned_abs() < FARTHEST)?;
                *last = match off.unsigned_abs() {
                    0 => 0,
                    1..=2 => 1,
                    3..=7 => 2,
                    _ => 3,
                };
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::mix3;

    const STRIDE: usize = 32;
    const ROWS: usize = 24;

    fn packed(mask: &[bool], values: &[i32]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut packer = Packer::new(&mut out);
        sheet(&mut packer, &mut mask.to_vec(), [values.to_vec().as_mut_slice()], STRIDE, ROWS).unwrap();
        packer.finish();
        out
    }

    fn unpacked(input: &mut &[u8], length: usize) -> Option<(Vec<bool>, Vec<i32>)> {
        let (mut mask, mut values) = (vec![false; length], vec![0; length]);
        sheet(&mut Unpacker::new(input)?, &mut mask, [values.as_mut_slice()], STRIDE, ROWS)?;
        Some((mask, values))
    }

    #[test]
    fn a_sheet_of_any_content_round_trips_and_a_short_one_is_refused() {
        let length = STRIDE * ROWS * 8;
        let rough = |at: usize, most: u32| (mix3(at as i32, 3, 9) % most) as i32;
        let kinds: [(&str, &dyn Fn(usize) -> i32); 4] = [
            ("still", &|_| 0),
            ("smooth", &|at| (at % STRIDE) as i32 * 3 - (at / STRIDE) as i32),
            ("rough", &|at| rough(at, 90) - 45),
            ("wild", &|at| rough(at, u32::MAX) >> 4),
        ];
        for (name, value) in kinds {
            for share in [0, 1, 50, 100] {
                let mask: Vec<bool> = (0..length).map(|at| (mix3(at as i32 / 5, 1, 2) % 100) < share).collect();
                let values: Vec<i32> = (0..length).map(|at| if mask[at] { value(at) } else { 0 }).collect();
                let bytes = packed(&mask, &values);
                let mut input = bytes.as_slice();
                assert!(unpacked(&mut input, length) == Some((mask, values)), "{name} at {share}%");
                assert!(input.is_empty(), "{name} at {share}%: {} bytes left", input.len());
                assert!(unpacked(&mut &bytes[..bytes.len() - 1], length).is_none(), "{name} at {share}%");
            }
        }
        let smooth: Vec<i32> = (0..length).map(|at| (at % STRIDE) as i32 * 3 - (at / STRIDE) as i32).collect();
        assert!(packed(&vec![true; length], &smooth).len() < length / 16);
    }

    #[test]
    fn noise_is_read_without_a_panic() {
        for seed in 0..200 {
            let mut bytes: Vec<u8> = (0..400).map(|n| mix3(seed, n, 5) as u8).collect();
            bytes[0] = 0;
            let _ = unpacked(&mut bytes.as_slice(), STRIDE * ROWS * 8);
        }
    }
}
