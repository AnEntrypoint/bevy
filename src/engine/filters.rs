use super::world::EngineWorld;

impl EngineWorld {
    pub fn meets_filter(&self, j: usize, required: u32) -> bool {
        j < self.n && (self.filter[j] & required) == required
    }

    pub fn filter_bits(&self, i: usize) -> u32 {
        self.filter.get(i).copied().unwrap_or(0)
    }
}
