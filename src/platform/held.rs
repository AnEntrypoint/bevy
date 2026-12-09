#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub grip: [f32; 3],
    pub handles: Vec<[f32; 3]>,
    pub yaw: f32,
}

fn rotated(held: &Held, v: [f32; 3]) -> [f32; 3] {
    let (s, c) = held.yaw.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

pub fn frame_of(hand: [f32; 3], held: &Held) -> [f32; 3] {
    let g = rotated(held, held.grip);
    [hand[0] + g[0], hand[1] + g[1], hand[2] + g[2]]
}

pub fn handle_world(hand: [f32; 3], held: &Held, index: usize) -> Option<[f32; 3]> {
    let h = rotated(held, *held.handles.get(index)?);
    Some([hand[0] + h[0], hand[1] + h[1], hand[2] + h[2]])
}

pub fn letters(text: &str) -> Result<Vec<[f32; 2]>, String> {
    if text.is_empty() || text.chars().count() > 12 {
        return Err("letters: 1 to 12 characters".to_owned());
    }
    text.chars()
        .enumerate()
        .map(|(i, ch)| {
            if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
                Ok([i as f32, 0.0])
            } else {
                Err(format!("letters: {ch} is not A-Z or 0-9"))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn a_grip_stays_in_the_hand_and_turns_with_it() {
        let held = Held { grip: [1.0, 0.0, 0.0], handles: vec![[0.0, 0.5, 0.0]], yaw: 0.0 };
        assert!(close(frame_of([2.0, 0.0, 0.0], &held), [3.0, 0.0, 0.0]));
        let turned = Held { yaw: std::f32::consts::FRAC_PI_2, ..held.clone() };
        assert!(close(frame_of([0.0, 0.0, 0.0], &turned), [0.0, 0.0, -1.0]));
        assert!(close(handle_world([0.0; 3], &held, 0).unwrap(), [0.0, 0.5, 0.0]));
        assert!(handle_world([0.0; 3], &held, 1).is_none());
    }

    #[test]
    fn letters_place_each_character_and_refuse_other_characters() {
        let glyphs = letters("AB1").unwrap();
        assert_eq!(glyphs, vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]);
        assert!(letters("ab").is_err());
        assert!(letters("").is_err());
        assert!(letters("ABCDEFGHIJKLM").is_err());
    }
}
