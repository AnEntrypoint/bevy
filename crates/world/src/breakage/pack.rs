use std::ops::RangeInclusive;

const RUN_MAX: usize = 128;
const INLINE_MAX: u64 = 62;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Guess {
    Row,
    Line,
    Plane,
}

pub(super) fn fold(v: i32) -> u64 {
    u64::from(((v << 1) ^ (v >> 31)) as u32)
}

pub(super) fn unfold(v: u64) -> Option<i32> {
    let v = u32::try_from(v).ok()?;
    Some((v >> 1) as i32 ^ -((v & 1) as i32))
}

pub fn take_byte(input: &mut &[u8]) -> Option<u8> {
    let (&first, rest) = input.split_first()?;
    *input = rest;
    Some(first)
}

pub fn put_uint(out: &mut Vec<u8>, value: u64) {
    let mut v = value;
    while v >= 128 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn take_uint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for shift in (0..64).step_by(7) {
        let byte = take_byte(input)?;
        let part = u64::from(byte & 127);
        if shift == 63 && part > 1 {
            return None;
        }
        value |= part << shift;
        if byte < 128 {
            return Some(value);
        }
    }
    None
}

pub fn put_int(out: &mut Vec<u8>, value: i32) {
    put_uint(out, fold(value));
}

pub fn take_int(input: &mut &[u8], range: RangeInclusive<i32>) -> Option<i32> {
    unfold(take_uint(input)?).filter(|v| range.contains(v))
}

pub fn put_ints(out: &mut Vec<u8>, values: &[i32]) {
    for &v in values {
        put_int(out, v);
    }
}

pub fn take_ints<const N: usize>(input: &mut &[u8], range: RangeInclusive<i32>) -> Option<[i32; N]> {
    let mut values = [0; N];
    for v in &mut values {
        *v = take_int(input, range.clone())?;
    }
    Some(values)
}

pub fn put_mask(out: &mut Vec<u8>, mask: &[bool]) {
    let mut at = 0;
    let mut wanted = false;
    while at < mask.len() {
        let run = mask[at..].iter().take_while(|&&m| m == wanted).count();
        put_uint(out, run as u64);
        at += run;
        wanted = !wanted;
    }
}

pub fn take_mask(input: &mut &[u8], length: usize) -> Option<Vec<bool>> {
    let mut mask = Vec::with_capacity(length);
    let mut wanted = false;
    while mask.len() < length {
        let run = usize::try_from(take_uint(input)?).ok()?;
        if run > length - mask.len() || (run == 0 && (wanted || !mask.is_empty())) {
            return None;
        }
        mask.resize(mask.len() + run, wanted);
        wanted = !wanted;
    }
    Some(mask)
}

pub fn put_bits(out: &mut Vec<u8>, mask: &[bool]) {
    out.extend(mask.chunks(8).map(|bits| bits.iter().enumerate().fold(0, |byte, (n, &bit)| byte | u8::from(bit) << n)));
}

pub fn take_bits(input: &mut &[u8], length: usize) -> Option<Vec<bool>> {
    let (bytes, rest) = input.split_at_checked(length.div_ceil(8))?;
    *input = rest;
    Some((0..length).map(|n| bytes[n / 8] >> (n % 8) & 1 == 1).collect())
}

fn put_residuals(out: &mut Vec<u8>, values: &[i32]) {
    let mut at = 0;
    while at < values.len() {
        let zeros = values[at..].iter().take(RUN_MAX).take_while(|&&v| v == 0).count();
        let first = fold(values[at]);
        let second = values.get(at + 1).map(|&v| fold(v));
        if zeros >= 2 || (zeros == 1 && second.is_none()) {
            out.push(zeros as u8 - 1);
            at += zeros;
        } else if let Some(second) = second.filter(|&s| s < 8 && first < 8) {
            out.push(0x80 | (first as u8) << 3 | second as u8);
            at += 2;
        } else {
            if first <= INLINE_MAX {
                out.push(0xc0 | first as u8);
            } else {
                out.push(0xff);
                put_uint(out, first);
            }
            at += 1;
        }
    }
}

fn take_residuals(input: &mut &[u8], count: usize) -> Option<Vec<i32>> {
    let mut values = Vec::with_capacity(count);
    while values.len() < count {
        let token = take_byte(input)?;
        match token {
            0..=0x7f => values.resize(values.len() + usize::from(token) + 1, 0),
            0x80..=0xbf => values.extend([unfold(u64::from(token >> 3 & 7))?, unfold(u64::from(token & 7))?]),
            0xff => values.push(unfold(take_uint(input)?)?),
            _ => values.push(unfold(u64::from(token & 0x3f))?),
        }
    }
    (values.len() == count).then_some(values)
}

pub(super) fn guess(values: &[i32], mask: &[bool], stride: usize, at: usize, by: Guess) -> i32 {
    let column = at % stride;
    let above = (at >= stride && mask[at - stride]).then(|| values[at - stride]);
    let line = (column >= 2 && mask[at - 1] && mask[at - 2]).then(|| 2 * values[at - 1] - values[at - 2]);
    let before = (column >= 1 && mask[at - 1]).then(|| values[at - 1]);
    let corner = (column >= 1 && at >= stride && mask[at - stride - 1]).then(|| values[at - stride - 1]);
    match by {
        Guess::Row => above.or(before),
        Guess::Line => line.or(above).or(before),
        Guess::Plane => match (above, before, corner) {
            (Some(above), Some(before), Some(corner)) => Some(above + before - corner),
            _ => above.or(before),
        },
    }
    .unwrap_or(0)
}

pub fn put_grid(out: &mut Vec<u8>, values: &[i32], mask: &[bool], stride: usize, by: Guess) {
    let residuals: Vec<i32> = (0..values.len())
        .filter(|&at| mask[at])
        .map(|at| values[at] - guess(values, mask, stride, at, by))
        .collect();
    put_residuals(out, &residuals);
}

pub fn take_grid(input: &mut &[u8], mask: &[bool], stride: usize, by: Guess, range: RangeInclusive<i32>) -> Option<Vec<i32>> {
    let residuals = take_residuals(input, mask.iter().filter(|&&m| m).count())?;
    let mut values = vec![0; mask.len()];
    let mut next = residuals.into_iter();
    for at in 0..mask.len() {
        if mask[at] {
            let value = guess(&values, mask, stride, at, by).checked_add(next.next()?)?;
            if !range.contains(&value) {
                return None;
            }
            values[at] = value;
        }
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_every_size_round_trip() {
        for v in [0, 1, -1, 63, 64, -64, 8191, i32::MAX, i32::MIN] {
            let mut bytes = Vec::new();
            put_int(&mut bytes, v);
            assert_eq!(take_int(&mut bytes.as_slice(), i32::MIN..=i32::MAX), Some(v));
        }
        for v in [0, 127, 128, u64::MAX] {
            let mut bytes = Vec::new();
            put_uint(&mut bytes, v);
            assert_eq!(take_uint(&mut bytes.as_slice()), Some(v));
        }
        assert_eq!(take_uint(&mut [255_u8; 12].as_slice()), None);
    }

    #[test]
    fn a_grid_round_trips_and_a_smooth_one_is_small() {
        let stride = 24;
        let values: Vec<i32> = (0..24 * 40).map(|at| (at % stride) * 14 - (at / stride) * 9 + if at % 131 == 0 { 700 } else { 0 }).collect();
        let mask: Vec<bool> = (0..values.len()).map(|at| at % 24 > 3 && at / 24 > 5).collect();
        for by in [Guess::Line, Guess::Plane, Guess::Row] {
            let mut bytes = Vec::new();
            put_mask(&mut bytes, &mask);
            put_grid(&mut bytes, &values, &mask, stride as usize, by);
            assert!(by == Guess::Row || bytes.len() < 400, "{} bytes", bytes.len());
            let mut input = bytes.as_slice();
            let taken = take_mask(&mut input, values.len()).unwrap();
            assert_eq!(taken, mask);
            let back = take_grid(&mut input, &taken, stride as usize, by, -2000..=2000).unwrap();
            assert!(input.is_empty());
            assert!((0..values.len()).all(|at| back[at] == if mask[at] { values[at] } else { 0 }));
        }
    }

    #[test]
    fn bits_round_trip_and_a_short_buffer_is_refused() {
        let mask: Vec<bool> = (0..75).map(|n| n % 7 < 3).collect();
        let mut bytes = Vec::new();
        put_bits(&mut bytes, &mask);
        assert_eq!(bytes.len(), 10);
        assert_eq!(take_bits(&mut bytes.as_slice(), 75), Some(mask));
        assert_eq!(take_bits(&mut &bytes[..9], 75), None);
    }

    #[test]
    fn a_run_past_the_end_is_refused() {
        let mut bytes = Vec::new();
        put_uint(&mut bytes, 5000);
        assert_eq!(take_mask(&mut bytes.as_slice(), 1024), None);
        assert_eq!(take_residuals(&mut [127_u8].as_slice(), 100), None);
    }
}
