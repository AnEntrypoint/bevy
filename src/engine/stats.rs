use super::refusal::Refusal;

pub const REFUSAL_KINDS: usize = 55;

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub deaths: usize,
    pub vision_refreshes: usize,
    pub casts: usize,
    pub casts_refused: usize,
    pub refused_by: [usize; REFUSAL_KINDS],
    pub last_refusal: Refusal,
    pub buffs_dropped: usize,
    pub summoned: usize,
    pub missiles_lost: usize,
    pub ability_damage: i32,
}

impl Default for Stats {
    fn default() -> Stats {
        Stats {
            deaths: 0,
            vision_refreshes: 0,
            casts: 0,
            casts_refused: 0,
            refused_by: [0; REFUSAL_KINDS],
            last_refusal: Refusal::NoTarget,
            buffs_dropped: 0,
            summoned: 0,
            missiles_lost: 0,
            ability_damage: 0,
        }
    }
}
