pub struct Paint {
    w: usize,
    h: usize,
    tiles: Vec<u8>,
    undo: Vec<Vec<(usize, u8, u8)>>,
    redo: Vec<Vec<(usize, u8, u8)>>,
}

impl Paint {
    pub fn new(w: usize, h: usize, tiles: Vec<u8>) -> Result<Self, &'static str> {
        if tiles.len() != w * h {
            return Err("tile count does not match the grid size");
        }
        Ok(Self { w, h, tiles, undo: Vec::new(), redo: Vec::new() })
    }

    pub fn tile_at(&self, x: usize, y: usize) -> Option<u8> {
        (x < self.w && y < self.h).then(|| self.tiles[y * self.w + x])
    }

    pub fn tiles(&self) -> &[u8] {
        &self.tiles
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    pub fn stroke(&mut self, cells: &[(i32, i32)], tile: u8) -> usize {
        let mut edits = Vec::new();
        for &(x, y) in cells {
            if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
                continue;
            }
            let i = y as usize * self.w + x as usize;
            let old = self.tiles[i];
            if old != tile && !edits.iter().any(|&(j, _, _)| j == i) {
                edits.push((i, old, tile));
            }
        }
        let changed = edits.len();
        if changed > 0 {
            for &(i, _, new) in &edits {
                self.tiles[i] = new;
            }
            self.undo.push(edits);
            self.redo.clear();
        }
        changed
    }

    pub fn undo(&mut self) -> bool {
        let Some(edits) = self.undo.pop() else { return false };
        for &(i, old, _) in &edits {
            self.tiles[i] = old;
        }
        self.redo.push(edits);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edits) = self.redo.pop() else { return false };
        for &(i, _, new) in &edits {
            self.tiles[i] = new;
        }
        self.undo.push(edits);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Paint;

    fn grid() -> Paint {
        Paint::new(3, 2, vec![0; 6]).expect("grid")
    }

    #[test]
    fn a_grid_must_match_its_size() {
        assert!(Paint::new(3, 2, vec![0; 5]).is_err());
    }

    #[test]
    fn a_stroke_paints_in_bounds_cells_and_ignores_the_rest() {
        let mut p = grid();
        let changed = p.stroke(&[(0, 0), (2, 1), (3, 0), (-1, 1)], 7);
        assert_eq!(changed, 2);
        assert_eq!(p.tile_at(0, 0), Some(7));
        assert_eq!(p.tile_at(2, 1), Some(7));
        assert_eq!(p.tile_at(1, 0), Some(0));
        assert_eq!(p.tile_at(3, 0), None);
    }

    #[test]
    fn painting_the_same_tile_records_nothing() {
        let mut p = grid();
        assert_eq!(p.stroke(&[(1, 1)], 0), 0);
        assert!(!p.undo());
    }

    #[test]
    fn a_stroke_is_one_undo_step_and_undo_then_redo_round_trips() {
        let mut p = grid();
        p.stroke(&[(0, 0), (1, 0), (0, 0)], 4);
        p.stroke(&[(2, 1)], 9);
        assert_eq!(p.tiles(), &[4, 4, 0, 0, 0, 9]);
        assert!(p.undo());
        assert_eq!(p.tiles(), &[4, 4, 0, 0, 0, 0]);
        assert!(p.undo());
        assert_eq!(p.tiles(), &[0; 6]);
        assert!(!p.undo());
        assert!(p.redo());
        assert!(p.redo());
        assert_eq!(p.tiles(), &[4, 4, 0, 0, 0, 9]);
        assert!(!p.redo());
    }

    #[test]
    fn a_new_stroke_clears_the_redo_history() {
        let mut p = grid();
        p.stroke(&[(0, 0)], 3);
        p.undo();
        p.stroke(&[(1, 0)], 5);
        assert!(!p.redo());
        assert_eq!(p.tiles(), &[0, 5, 0, 0, 0, 0]);
    }
}
