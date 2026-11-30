use super::data::DuelData;
use bevy::prelude::*;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Resource, Default, Debug)]
pub struct DuelHashLog {
    pub ticks: Vec<(u64, u64)>,
}

pub fn data_hash(files: &[(&str, &str)]) -> u64 {
    files.iter().fold(FNV_OFFSET, |hash, (name, text)| {
        name.bytes().chain([0u8]).chain(text.bytes()).fold(hash, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME))
    })
}

pub fn record_tick(data: Res<DuelData>, mut log: ResMut<DuelHashLog>, mut tick: Local<u64>) {
    *tick += 1;
    log.ticks.push((*tick, data_hash(&data.files)));
}
