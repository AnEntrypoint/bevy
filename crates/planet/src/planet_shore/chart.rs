use bevy::math::{DVec2, DVec3, IVec2};

pub const HALF_M: f64 = 40.0;
pub const SPAN_M: f64 = HALF_M * 2.0;
pub const SHIFT_CELLS: i32 = 8;
const REANCHOR_SPANS: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub up: DVec3,
    pub east: DVec3,
    pub north: DVec3,
}

impl Anchor {
    pub fn at(up: DVec3) -> Anchor {
        let up = up.normalize();
        let aside = if up.y.abs() < 0.99 { DVec3::Y } else { DVec3::X };
        let east = aside.cross(up).normalize();
        Anchor { up, east, north: up.cross(east) }
    }

    pub fn dir(&self, at_m: DVec2, radius: f64) -> DVec3 {
        (self.up + (self.east * at_m.x + self.north * at_m.y) / radius).normalize()
    }

    pub fn metres(&self, dir: DVec3, radius: f64) -> Option<DVec2> {
        let depth = dir.dot(self.up);
        (depth > 0.5 * dir.length()).then(|| DVec2::new(dir.dot(self.east), dir.dot(self.north)) * (radius / depth))
    }

    pub fn moved(&self, at_m: DVec2, radius: f64) -> Anchor {
        let up = self.dir(at_m, radius);
        let east = (self.east - up * self.east.dot(up)).normalize();
        Anchor { up, east, north: up.cross(east) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRect {
    pub low: IVec2,
    pub high: IVec2,
}

impl CellRect {
    pub fn window(origin: IVec2, size: i32) -> CellRect {
        CellRect { low: origin, high: origin + IVec2::splat(size) }
    }

    pub fn is_empty(&self) -> bool {
        self.high.x <= self.low.x || self.high.y <= self.low.y
    }

    pub fn width(&self) -> i32 {
        (self.high.x - self.low.x).max(0)
    }

    pub fn within(&self, other: &CellRect) -> CellRect {
        CellRect { low: self.low.max(other.low), high: self.high.min(other.high) }
    }

    pub fn joined(&self, other: &CellRect) -> CellRect {
        CellRect { low: self.low.min(other.low), high: self.high.max(other.high) }
    }

    pub fn cells(&self) -> impl Iterator<Item = IVec2> + use<> {
        let CellRect { low, high } = *self;
        (low.y..high.y).flat_map(move |y| (low.x..high.x).map(move |x| IVec2::new(x, y)))
    }
}

pub fn exposed(from: IVec2, to: IVec2, size: i32) -> Vec<CellRect> {
    let (old, new) = (CellRect::window(from, size), CellRect::window(to, size));
    let shared = old.within(&new);
    if shared.is_empty() {
        return vec![new];
    }
    [
        CellRect { low: new.low, high: IVec2::new(shared.low.x, new.high.y) },
        CellRect { low: IVec2::new(shared.high.x, new.low.y), high: new.high },
        CellRect { low: IVec2::new(shared.low.x, new.low.y), high: IVec2::new(shared.high.x, shared.low.y) },
        CellRect { low: IVec2::new(shared.low.x, shared.high.y), high: IVec2::new(shared.high.x, new.high.y) },
    ]
    .into_iter()
    .filter(|rect| !rect.is_empty())
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub anchor: Anchor,
    pub origin: IVec2,
    pub pattern_m: DVec2,
    pub size: i32,
}

impl Seat {
    pub fn at(dir: DVec3, size: i32) -> Seat {
        Seat { anchor: Anchor::at(dir), origin: IVec2::splat(-size / 2), pattern_m: DVec2::ZERO, size }
    }

    pub fn cell_m(&self) -> f64 {
        SPAN_M / f64::from(self.size)
    }

    pub fn centre_m(&self) -> DVec2 {
        (self.origin + IVec2::splat(self.size / 2)).as_dvec2() * self.cell_m()
    }

    pub fn cell_centre_m(&self, cell: IVec2) -> DVec2 {
        (cell.as_dvec2() + 0.5) * self.cell_m()
    }

    pub fn offset_m(&self, dir: DVec3, radius: f64) -> Option<DVec2> {
        self.anchor.metres(dir, radius).map(|at| at - self.centre_m())
    }

    pub fn aimed(&self, offset_m: DVec2) -> IVec2 {
        let steps = offset_m / (self.cell_m() * f64::from(SHIFT_CELLS));
        let settled = |step: f64| if step.abs() < 1.0 { 0 } else { step.round() as i32 };
        self.origin + IVec2::new(settled(steps.x), settled(steps.y)) * SHIFT_CELLS
    }

    pub fn pattern(&self, period_m: f64) -> DVec2 {
        let at = self.pattern_m + self.centre_m();
        DVec2::new(at.x.rem_euclid(period_m), at.y.rem_euclid(period_m))
    }

    pub fn reanchored(&self, radius: f64) -> Option<(Seat, IVec2)> {
        let spans = self.centre_m() / SPAN_M;
        if spans.abs().max_element() < REANCHOR_SPANS {
            return None;
        }
        let whole = spans.round();
        let shift = IVec2::new(whole.x as i32, whole.y as i32) * self.size;
        let shift_m = whole * SPAN_M;
        let seat = Seat { anchor: self.anchor.moved(shift_m, radius), origin: self.origin - shift, pattern_m: self.pattern_m + shift_m, size: self.size };
        Some((seat, shift))
    }
}
