use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext, LoadState};
use bevy::audio::{AddAudioSource, AudioPlugin, AudioSource, ChannelCount, Sample, SampleRate, Source, Volume};
use bevy::prelude::*;

use super::match_view::LocalSeat;
use super::pace::rest;
use super::panels::Click;
use super::pick3d::SceneCamera;
use super::plugin::{playing, GameOut};
use super::seam::OutEvent;

pub const CLICK: &str = "ui_click";
const WANTED_AT_ONCE: [&str; 9] = [CLICK, "ui_confirm", "ui_error", "horn", "hit_flesh_1", "hit_flesh_2", "hit_flesh_3", "hit_metal_1", "hit_metal_2"];
const SOUNDS: [&str; 40] = [
    "aegis_acquired",
    "barracks_destroyed",
    "buyback",
    "cast_arcane_1",
    "cast_arcane_2",
    "cast_fire_1",
    "cast_nature_1",
    "courier_killed",
    "courier_purchased",
    "death_1",
    "death_2",
    "dominating",
    "double_kill",
    "firstblood",
    "godlike",
    "hit_flesh_1",
    "hit_flesh_2",
    "hit_flesh_3",
    "hit_metal_1",
    "hit_metal_2",
    "holyshit",
    "horn",
    "killing_spree",
    "megakill",
    "monsterkill",
    "rampage",
    "respawn",
    "roshan_slain",
    "rune",
    "tower_denied",
    "tower_destroyed",
    "triple_kill",
    "ui_buy",
    CLICK,
    "ui_confirm",
    "ui_error",
    "ui_levelup",
    "ultrakill",
    "unstoppable",
    "wickedsick",
];
const LEAF_BEDS: [&str; 10] = [
    "foliage_bed_01",
    "foliage_bed_02",
    "foliage_bed_03",
    "foliage_bed_04",
    "foliage_bed_05",
    "foliage_bed_06",
    "foliage_bed_07",
    "foliage_bed_08",
    "foliage_bed_09",
    "foliage_bed_10",
];
const BATTLE_SOUNDS: [&str; 3] = ["cast_", "death_", "hit_"];
const LEVEL: f32 = 0.3;
const LEAF_VOLUME: f32 = 0.05;
const LEAF_GAP_S: (f32, f32) = (13.0, 27.0);
const LEAF_SPEED: (f32, f32) = (0.85, 1.15);
const FAINTEST: f32 = 0.02;
const HEARD_FULLY_CELLS: f32 = 8.0;
const HEARD_UNTIL_CELLS: f32 = 28.0;
const MAX_VOICES: usize = 12;
const MAX_OF_ONE_SOUND: usize = 2;
const MOMENT_S: f32 = 0.5;
const NEWS_S: f32 = 3.0;
const SAMPLES_PER_STEP: usize = 4096;

#[derive(Asset, TypePath, Clone)]
pub struct Sound {
    channels: ChannelCount,
    rate: SampleRate,
    samples: Arc<[Sample]>,
}

pub struct Playing {
    sound: Sound,
    next: usize,
}

impl Iterator for Playing {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = self.sound.samples.get(self.next).copied()?;
        self.next += 1;
        Some(sample)
    }
}

impl Source for Playing {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.sound.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sound.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        let frames = self.sound.samples.len() / usize::from(self.sound.channels.get());
        Some(Duration::from_secs_f64(frames as f64 / f64::from(self.sound.rate.get())))
    }
}

impl Decodable for Sound {
    type Decoder = Playing;

    fn decoder(&self) -> Playing {
        Playing { sound: self.clone(), next: 0 }
    }
}

async fn breathe() {
    if cfg!(target_arch = "wasm32") {
        rest().await;
    }
}

async fn decode(bytes: Vec<u8>) -> io::Result<Sound> {
    if !bytes.starts_with(b"OggS") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the file is not an ogg sound"));
    }
    breathe().await;
    let mut decoder = AudioSource { bytes: bytes.into() }.decoder();
    let (channels, rate) = (decoder.channels(), decoder.sample_rate());
    let mut samples: Vec<Sample> = Vec::new();
    loop {
        breathe().await;
        let before = samples.len();
        samples.extend(Iterator::by_ref(&mut decoder).take(SAMPLES_PER_STEP));
        if samples.len() - before < SAMPLES_PER_STEP {
            break;
        }
    }
    Ok(Sound { channels, rate, samples: samples.into() })
}

#[derive(Default, TypePath)]
struct SoundLoader;

impl AssetLoader for SoundLoader {
    type Asset = Sound;
    type Settings = ();
    type Error = io::Error;

    async fn load(&self, reader: &mut dyn Reader, _settings: &(), _load_context: &mut LoadContext<'_>) -> io::Result<Sound> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        decode(bytes).await
    }

    fn extensions(&self) -> &[&str] {
        &["ogg"]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cue {
    name: &'static str,
    volume: f32,
    speed: f32,
    patience: f32,
}

impl Cue {
    fn of(name: &'static str, volume: f32) -> Cue {
        let brief = in_battle(name) || name.starts_with("ui_");
        Cue { name, volume, speed: 1.0, patience: if brief { MOMENT_S } else { NEWS_S } }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Voice {
    name: &'static str,
    volume: f32,
}

#[derive(Resource, Default)]
pub struct SoundBank {
    kept: BTreeMap<&'static str, Handle<Sound>>,
    asked: Vec<Cue>,
}

impl SoundBank {
    pub fn play(&mut self, name: &str) {
        if let Some(name) = packaged(name) {
            self.asked.push(Cue::of(name, 1.0));
        }
    }

    fn source(&mut self, name: &'static str, assets: &AssetServer) -> &Handle<Sound> {
        self.kept.entry(name).or_insert_with(|| assets.load(format!("sounds/{name}.ogg")))
    }
}

pub struct SoundViewPlugin;

impl Plugin for SoundViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SoundBank>();
        if !app.is_plugin_added::<AudioPlugin>() {
            return;
        }
        app.add_audio_source::<Sound>()
            .init_asset_loader::<SoundLoader>()
            .add_systems(Startup, fetch_first_sounds)
            .add_systems(Update, (hear_events, hear_clicks, stir_leaves.run_if(playing), play_cues).chain());
    }
}

pub fn packaged(name: &str) -> Option<&'static str> {
    SOUNDS.into_iter().find(|&sound| sound == name)
}

fn in_battle(name: &str) -> bool {
    BATTLE_SOUNDS.iter().any(|family| name.starts_with(family))
}

fn loudness(cells: f32) -> f32 {
    let near = 1.0 - (cells - HEARD_FULLY_CELLS) / (HEARD_UNTIL_CELLS - HEARD_FULLY_CELLS);
    near.clamp(0.0, 1.0).powi(2)
}

fn heard_by<'a>(events: impl Iterator<Item = &'a OutEvent>, seat: u8, ear: Option<Vec2>) -> BTreeMap<&'static str, f32> {
    let mut heard = BTreeMap::new();
    for event in events {
        let OutEvent::Sound { to, name, at } = event else { continue };
        let Some(name) = packaged(name).filter(|_| to.is_none_or(|to| to == seat)) else { continue };
        let volume = match (at, ear) {
            (&Some((x, y)), Some(ear)) => loudness(ear.distance(Vec2::new(x as f32, y as f32) / jayzee_engine::fixed::ONE as f32)),
            _ => 1.0,
        };
        if volume >= FAINTEST {
            let loudest = heard.entry(name).or_insert(volume);
            *loudest = volume.max(*loudest);
        }
    }
    heard
}

fn weight(name: &str, volume: f32) -> f32 {
    let news = !in_battle(name) && !LEAF_BEDS.contains(&name);
    volume + f32::from(u8::from(news))
}

#[derive(Debug, PartialEq)]
enum Room {
    Free,
    InPlaceOf(Entity),
    None,
}

fn room_for(cue: &Cue, voices: &[(Entity, Voice)]) -> Room {
    if voices.iter().filter(|(_, voice)| voice.name == cue.name).count() >= MAX_OF_ONE_SOUND {
        return Room::None;
    }
    if voices.len() < MAX_VOICES {
        return Room::Free;
    }
    let least = voices.iter().map(|(entity, voice)| (*entity, weight(voice.name, voice.volume))).min_by(|a, b| a.1.total_cmp(&b.1));
    match least {
        Some((entity, least)) if least < weight(cue.name, cue.volume) => Room::InPlaceOf(entity),
        _ => Room::None,
    }
}

fn fetch_first_sounds(assets: Res<AssetServer>, mut bank: ResMut<SoundBank>) {
    for name in WANTED_AT_ONCE {
        bank.source(name, &assets);
    }
}

fn hear_events(seat: Option<Res<LocalSeat>>, camera: Option<Res<SceneCamera>>, mut bank: ResMut<SoundBank>, mut events: MessageReader<GameOut>) {
    let Some(seat) = seat else { return };
    let ear = camera.map(|camera| camera.centre);
    for (name, volume) in heard_by(events.read().map(|out| &out.0), seat.0, ear) {
        bank.asked.push(Cue::of(name, volume));
    }
}

fn hear_clicks(mut bank: ResMut<SoundBank>, buttons: Query<&Interaction, (Changed<Interaction>, With<Click>)>) {
    if buttons.iter().any(|interaction| *interaction == Interaction::Pressed) {
        bank.play(CLICK);
    }
}

fn mixed(seed: u32) -> u32 {
    let mut word = seed.wrapping_add(0x9E37_79B9);
    word = (word ^ (word >> 16)).wrapping_mul(0x85EB_CA6B);
    word = (word ^ (word >> 13)).wrapping_mul(0xC2B2_AE35);
    word ^ (word >> 16)
}

fn between((least, most): (f32, f32), chance: u32) -> f32 {
    least + (most - least) * (chance >> 16) as f32 / 65535.0
}

fn stir_leaves(time: Res<Time<Real>>, mut bank: ResMut<SoundBank>, mut due: Local<f32>, mut turn: Local<u32>) {
    let now = time.elapsed_secs();
    if now < *due {
        return;
    }
    *turn = mixed(*turn ^ now.to_bits());
    let name = LEAF_BEDS[*turn as usize % LEAF_BEDS.len()];
    bank.asked.push(Cue { speed: between(LEAF_SPEED, mixed(*turn)), ..Cue::of(name, LEAF_VOLUME) });
    *due = now + between(LEAF_GAP_S, mixed(!*turn));
}

fn play_cues(mut commands: Commands, time: Res<Time<Real>>, assets: Res<AssetServer>, sounds: Res<Assets<Sound>>, mut bank: ResMut<SoundBank>, voices: Query<(Entity, &Voice)>) {
    if bank.asked.is_empty() {
        return;
    }
    let mut voices: Vec<(Entity, Voice)> = voices.iter().map(|(entity, voice)| (entity, *voice)).collect();
    for mut cue in std::mem::take(&mut bank.asked) {
        let source = bank.source(cue.name, &assets).clone();
        if !sounds.contains(&source) {
            cue.patience -= time.delta_secs();
            if cue.patience > 0.0 && !matches!(assets.load_state(&source), LoadState::Failed(_)) {
                bank.asked.push(cue);
            }
            continue;
        }
        match room_for(&cue, &voices) {
            Room::Free => {}
            Room::InPlaceOf(quietest) => {
                commands.entity(quietest).despawn();
                voices.retain(|(entity, _)| *entity != quietest);
            }
            Room::None => continue,
        }
        let voice = Voice { name: cue.name, volume: cue.volume };
        let settings = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cue.volume * LEVEL)).with_speed(cue.speed);
        voices.push((commands.spawn((voice, AudioPlayer(source), settings)).id(), voice));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::tasks::block_on;
    use std::path::PathBuf;

    const ONE: i64 = jayzee_engine::fixed::ONE as i64;

    fn sound(to: Option<u8>, name: &str, at: Option<(i64, i64)>) -> OutEvent {
        OutEvent::Sound { to, name: name.to_owned(), at }
    }

    #[test]
    fn every_sound_of_the_game_is_heard_by_its_listener() {
        for name in SOUNDS {
            assert_eq!(heard_by([sound(None, name, None)].iter(), 2, None).into_iter().collect::<Vec<_>>(), vec![(name, 1.0)]);
        }
        assert!(heard_by([sound(Some(3), CLICK, None), sound(None, "no_such_sound", None)].iter(), 2, None).is_empty());
    }

    #[test]
    fn every_sound_is_shipped_and_decodes() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/game/assets/sounds");
        for name in SOUNDS.into_iter().chain(LEAF_BEDS) {
            let bytes = std::fs::read(folder.join(format!("{name}.ogg"))).unwrap_or_else(|why| panic!("{name}: {why}"));
            let decoded = block_on(decode(bytes)).unwrap_or_else(|why| panic!("{name}: {why}"));
            let length = decoded.decoder().total_duration().expect("a decoded sound has a length").as_secs_f32();
            assert!((0.03..12.0).contains(&length), "{name} lasts {length} s");
            assert!(decoded.samples.iter().any(|sample| sample.abs() > 0.01), "{name} is silent");
        }
        assert!(block_on(decode(b"<!doctype html>".to_vec())).is_err(), "an error page is no sound");
    }

    #[test]
    fn a_far_sound_is_fainter_and_a_very_far_one_is_not_heard() {
        let at = |cells: i64| heard_by([sound(None, "death_1", Some((cells * ONE, 0)))].iter(), 0, Some(Vec2::ZERO)).get("death_1").copied();
        assert_eq!(at(4), Some(1.0));
        assert!(at(18).is_some_and(|volume| volume > FAINTEST && volume < 0.5));
        assert_eq!(at(60), None);
        assert_eq!(heard_by([sound(None, "firstblood", None)].iter(), 0, Some(Vec2::ZERO)).get("firstblood"), Some(&1.0));
    }

    #[test]
    fn a_full_house_makes_room_for_news_and_never_for_another_blow() {
        let mut world = World::new();
        let blows: Vec<&'static str> = SOUNDS.into_iter().filter(|name| in_battle(name)).collect();
        let voices: Vec<(Entity, Voice)> = (0..MAX_VOICES).map(|at| (world.spawn_empty().id(), Voice { name: blows[at % blows.len()], volume: if at == 3 { 0.2 } else { 0.6 } })).collect();
        assert_eq!(room_for(&Cue::of("rampage", 1.0), &voices[1..]), Room::Free);
        assert_eq!(room_for(&Cue::of("rampage", 1.0), &voices), Room::InPlaceOf(voices[3].0));
        assert_eq!(room_for(&Cue::of("death_1", 0.1), &voices), Room::None);
        let twice = [voices[0], voices[0]];
        assert_eq!(room_for(&Cue::of(voices[0].1.name, 1.0), &twice), Room::None);
    }
}
