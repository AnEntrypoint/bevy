use std::collections::HashMap;

const FEWEST_CORNERS: usize = 300;
const MOST_UNIQUE_PERCENT: usize = 85;

pub fn welded(bytes: &[u8], stride: usize) -> Option<Vec<u32>> {
    let count = bytes.len().checked_div(stride)?;
    if count < FEWEST_CORNERS {
        return None;
    }
    let mut first = HashMap::with_capacity(count);
    let index: Vec<u32> = bytes.chunks_exact(stride).zip(0u32..).map(|(corner, at)| *first.entry(corner).or_insert(at)).collect();
    (first.len() * 100 <= count * MOST_UNIQUE_PERCENT).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::welded;

    fn corners(values: impl Iterator<Item = u32>) -> Vec<u8> {
        values.flat_map(u32::to_le_bytes).collect()
    }

    #[test]
    fn equal_corners_point_at_the_first_of_them() {
        let bytes = corners((0..600).map(|k| k % 7));
        let index = welded(&bytes, 4).unwrap();
        assert_eq!(index.len(), 600);
        assert!(index.iter().zip(0u32..).all(|(of, at)| *of == at % 7));
    }

    #[test]
    fn a_mesh_that_shares_little_or_is_small_is_left_alone() {
        assert!(welded(&corners(0..600), 4).is_none());
        assert!(welded(&corners((0..90).map(|k| k % 3)), 4).is_none());
        assert!(welded(&[], 0).is_none());
    }
}
