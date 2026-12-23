use super::inventory::{STAT_MOVE_SPEED, STAT_SPEED_PCT};

const ONE_LACE: [&str; 1] = ["wind_lace"];
const ONE_PAIR_OF_BOOTS: [&str; 11] = [
    "boots", "travel_boots", "travel_boots_2", "phase_boots", "power_treads", "power_treads_strength", "power_treads_intelligence",
    "arcane_boots", "tranquil_boots", "tranquil_boots_broken", "guardian_greaves",
];
const ONE_YASHA: [&str; 2] = ["yasha", "sange_and_yasha"];
const FAMILIES: [&[&str]; 3] = [&ONE_LACE, &ONE_PAIR_OF_BOOTS, &ONE_YASHA];

pub fn is_speed(stat: usize) -> bool {
    stat == STAT_MOVE_SPEED || stat == STAT_SPEED_PCT
}

pub fn family_of(item: &str) -> Option<usize> {
    FAMILIES.iter().position(|names| names.contains(&item))
}

#[derive(Default)]
pub struct BestPerFamily {
    flat: [i32; FAMILIES.len()],
    percent: [i32; FAMILIES.len()],
}

impl BestPerFamily {
    pub fn offer(&mut self, family: usize, flat: i32, percent: i32) {
        self.flat[family] = self.flat[family].max(flat);
        self.percent[family] = self.percent[family].max(percent);
    }

    pub fn flat(&self) -> i32 {
        self.flat.iter().sum()
    }

    pub fn percent(&self) -> i32 {
        self.percent.iter().sum()
    }
}
