#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchLayout {
    pub stick: Circle,
    pub buttons: Vec<Circle>,
}

pub fn touch_layout(width: f32, height: f32, buttons: usize) -> TouchLayout {
    let r = (height * 0.12).min(width * 0.1);
    let stick = Circle { x: r * 1.6, y: height - r * 1.6, r };
    let br = r * 0.6;
    let step = br * 2.4;
    let buttons = (0..buttons)
        .map(|i| Circle { x: width - br * 1.6 - step * i as f32, y: height - br * 1.6, r: br })
        .collect();
    TouchLayout { stick, buttons }
}

pub fn inside(c: Circle, width: f32, height: f32) -> bool {
    c.x - c.r >= 0.0 && c.y - c.r >= 0.0 && c.x + c.r <= width && c.y + c.r <= height
}

pub fn overlaps(a: Circle, b: Circle) -> bool {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt() < a.r + b.r
}

pub fn goggles_mark(width: f32, height: f32) -> Circle {
    Circle { x: width / 2.0, y: height / 2.0, r: width.min(height) * 0.01 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_ring_and_buttons_fit_the_screen_without_overlap() {
        let (w, h) = (800.0, 600.0);
        let layout = touch_layout(w, h, 3);
        assert!(inside(layout.stick, w, h));
        assert_eq!(layout.buttons.len(), 3);
        for b in &layout.buttons {
            assert!(inside(*b, w, h));
            assert!(!overlaps(layout.stick, *b));
        }
        for (i, a) in layout.buttons.iter().enumerate() {
            for b in layout.buttons.iter().skip(i + 1) {
                assert!(!overlaps(*a, *b));
            }
        }
    }

    #[test]
    fn the_goggles_mark_sits_at_the_centre_of_the_view() {
        let mark = goggles_mark(800.0, 600.0);
        assert_eq!((mark.x, mark.y), (400.0, 300.0));
        assert!(mark.r > 0.0);
    }
}
