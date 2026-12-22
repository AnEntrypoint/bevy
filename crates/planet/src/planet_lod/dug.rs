use super::patch::PatchRow;
use super::quadtree::NodeKey;
use super::stream::{KeyMap, KeySet};
use bevy::prelude::Resource;
use std::sync::Arc;

#[derive(Resource, Default)]
pub struct DugGround {
    wanted: KeySet,
    rows: KeyMap<Arc<PatchRow>>,
    holes: KeySet,
    dressed: KeySet,
    holding: bool,
    news: bool,
}

impl DugGround {
    pub fn want(&mut self, wanted: KeySet) {
        self.rows.retain(|key, _| wanted.contains(key));
        self.wanted = wanted;
    }

    pub fn open(&mut self, holes: KeySet) {
        self.news |= self.holding && self.holes != holes;
        self.holes = holes;
    }

    pub fn dress(&mut self, dressed: KeySet, holding: bool) {
        self.news |= self.holding != holding || (holding && self.dressed != dressed);
        self.dressed = dressed;
        self.holding = holding;
    }

    pub fn take_news(&mut self) -> bool {
        std::mem::take(&mut self.news)
    }

    pub fn holds_any(&self) -> bool {
        self.holding && !self.holes.is_empty()
    }

    pub fn holds(&self, key: &NodeKey) -> bool {
        self.holding && self.holes.contains(key) && !self.dressed.contains(key)
    }

    pub fn wants(&self, key: &NodeKey) -> bool {
        self.wanted.contains(key)
    }

    pub fn keep(&mut self, key: NodeKey, row: &PatchRow) {
        if self.wants(&key) && !self.rows.contains_key(&key) {
            self.rows.insert(key, Arc::new(row.clone()));
        }
    }

    pub fn row(&self, key: &NodeKey) -> Option<&Arc<PatchRow>> {
        self.rows.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;

    #[test]
    fn only_wanted_rows_are_kept_and_they_go_when_no_longer_wanted() {
        let key = |x: u32| NodeKey { face: 0, level: 13, x, y: 4 };
        let row = PatchRow { origin: DVec3::X, row: Vec::new(), min_elevation: 0.0, max_elevation: 1.0 };
        let mut dug = DugGround::default();
        dug.keep(key(1), &row);
        assert!(dug.row(&key(1)).is_none());
        dug.want([key(1), key(2)].into_iter().collect());
        dug.keep(key(1), &row);
        dug.keep(key(3), &row);
        assert!(dug.row(&key(1)).is_some() && dug.row(&key(3)).is_none());
        dug.want([key(2)].into_iter().collect());
        assert!(dug.row(&key(1)).is_none());
    }
}
