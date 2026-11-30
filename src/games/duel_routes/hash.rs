use bevy::prelude::*;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Resource, Default, Debug)]
pub struct DuelHashLog {
    pub ticks: Vec<(u64, u64)>,
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct DuelState {
    pub hash: u64,
}

pub fn mix(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME))
}

pub fn data_hash(files: &[(&str, &str)]) -> u64 {
    files.iter().fold(FNV_OFFSET, |hash, (name, text)| mix(hash, name.as_bytes().iter().chain([0u8].iter()).chain(text.as_bytes()).copied().collect::<Vec<u8>>().as_slice()))
}

pub fn initial_state(files: &[(&str, &str)], seed: u64) -> u64 {
    mix(data_hash(files), &seed.to_le_bytes())
}

pub fn record_tick(mut state: ResMut<DuelState>, mut log: ResMut<DuelHashLog>, tick: Res<super::orders::DuelTick>) {
    state.hash = mix(state.hash, &tick.0.to_le_bytes());
    log.ticks.push((tick.0, state.hash));
}
