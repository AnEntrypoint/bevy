use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use bevy::asset::io::{AssetReader, AssetReaderError, AssetSourceBuilder, PathStream, Reader, VecReader};
use bevy::asset::{AssetPath, UntypedAssetLoadFailedEvent};
use bevy::ecs::message::MessageReader;
use bevy::prelude::*;

const ROOT: &str = "assets";
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(120);
const ASKED_AT_ONCE: usize = 4;
const END_MARK_WITHIN: usize = 1024;
const OGG_HEAD: usize = 27;
const OGG_LAST_PAGE: u8 = 4;
const JPEG_END: &[u8] = &[0xff, 0xd9];
const PNG_END: &[u8] = b"IEND";

fn ogg_is_whole(mut rest: &[u8]) -> bool {
    loop {
        let Some((head, body)) = rest.split_at_checked(OGG_HEAD) else { return false };
        let Some((sizes, body)) = body.split_at_checked(usize::from(head[OGG_HEAD - 1])) else { return false };
        let length = sizes.iter().map(|&size| usize::from(size)).sum();
        let Some((_, after)) = body.split_at_checked(length) else { return false };
        if after.is_empty() {
            return head[5] & OGG_LAST_PAGE != 0;
        }
        rest = after;
    }
}

fn ends_with_mark(bytes: &[u8], mark: &[u8]) -> bool {
    bytes[bytes.len().saturating_sub(END_MARK_WITHIN)..].windows(mark.len()).any(|part| part == mark)
}

pub fn is_whole(path: &Path, bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    match path.extension().and_then(|kind| kind.to_str()) {
        Some("ogg") => ogg_is_whole(bytes),
        Some("jpg" | "jpeg") => ends_with_mark(bytes, JPEG_END),
        Some("png") => ends_with_mark(bytes, PNG_END),
        _ => true,
    }
}

struct WholeFiles<R>(R);

impl<R: AssetReader> AssetReader for WholeFiles<R> {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let mut bytes = Vec::new();
        let mut reader = self.0.read(path).await?;
        reader.read_to_end(&mut bytes).await?;
        if is_whole(path, &bytes) {
            return Ok(VecReader::new(bytes));
        }
        Err(io::Error::new(io::ErrorKind::UnexpectedEof, format!("only {} bytes of {} came", bytes.len(), path.display())).into())
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.0.read_meta(path).await
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        self.0.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.0.is_directory(path).await
    }
}

#[derive(Resource, Clone, Default)]
pub struct Tries(Arc<RwLock<HashMap<String, u32>>>);

impl Tries {
    fn of(&self, file: &str) -> u32 {
        self.0.read().unwrap_or_else(PoisonError::into_inner).get(file).copied().unwrap_or(0)
    }

    fn add(&self, file: &str) -> u32 {
        let mut held = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let tries = held.entry(file.to_owned()).or_default();
        *tries += 1;
        *tries
    }

    pub fn address<'a>(&self, url: &'a str) -> Cow<'a, str> {
        let file = url.strip_prefix(ROOT).map_or(url, |file| file.trim_start_matches('/'));
        match self.of(file) {
            0 => Cow::Borrowed(url),
            tries => Cow::Owned(format!("{url}?again={tries}")),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn game_files(tries: &Tries) -> AssetSourceBuilder {
    let tries = tries.clone();
    AssetSourceBuilder::new(move || {
        let tries = tries.clone();
        Box::new(WholeFiles(bevy::asset::io::wasm::HttpWasmAssetReader::new(ROOT).with_request_mapper(move |url| tries.address(url))))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn game_files(_tries: &Tries) -> AssetSourceBuilder {
    AssetSourceBuilder::new(|| Box::new(WholeFiles(bevy::asset::io::file::FileAssetReader::new(ROOT))))
}

pub fn pause_after(tries: u32) -> Duration {
    FIRST_PAUSE.saturating_mul(1u32.checked_shl(tries.saturating_sub(1)).unwrap_or(u32::MAX)).min(LONGEST_PAUSE)
}

#[derive(Clone, Copy)]
enum Broken {
    WaitsUntil(Duration),
    AskedAt(Duration),
}

#[derive(Resource, Default)]
struct BrokenFiles(HashMap<AssetPath<'static>, Broken>);

pub struct AskAgainPlugin(pub Tries);

impl Plugin for AskAgainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.0.clone()).init_resource::<BrokenFiles>().add_systems(Update, ask_again);
    }
}

fn ask_again(time: Res<Time<Real>>, server: Res<AssetServer>, tries: Res<Tries>, mut failures: MessageReader<UntypedAssetLoadFailedEvent>, mut broken: ResMut<BrokenFiles>) {
    let now = time.elapsed();
    for failure in failures.read() {
        let pause = pause_after(tries.add(&failure.path.path().to_string_lossy()));
        broken.0.insert(failure.path.clone(), Broken::WaitsUntil(now + pause));
    }
    if broken.0.is_empty() {
        return;
    }
    broken.0.retain(|path, state| {
        if let Broken::AskedAt(asked) = *state {
            if now > asked + PATIENCE {
                *state = Broken::WaitsUntil(now);
            }
        }
        let wanted = server.get_path_ids(path);
        !wanted.is_empty() && !wanted.iter().all(|&id| server.is_loaded(id))
    });
    let asked = broken.0.values().filter(|state| matches!(state, Broken::AskedAt(_))).count();
    let mut due: Vec<(Duration, AssetPath<'static>)> =
        broken.0.iter().filter_map(|(path, state)| if let Broken::WaitsUntil(at) = *state { (at <= now).then(|| (at, path.clone())) } else { None }).collect();
    due.sort_by_key(|(at, _)| *at);
    for (_, path) in due.into_iter().take(ASKED_AT_ONCE.saturating_sub(asked)) {
        server.reload(path.clone());
        broken.0.insert(path, Broken::AskedAt(now));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use bevy::asset::io::AssetSourceId;
    use bevy::asset::{AssetLoader, LoadContext};
    use bevy::time::TimeUpdateStrategy;
    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::*;
    use crate::shell::scene_math::Unpacking;

    #[derive(Asset, TypePath)]
    struct Words(String);

    #[derive(Default, TypePath)]
    struct WordsLoader;

    impl AssetLoader for WordsLoader {
        type Asset = Words;
        type Settings = ();
        type Error = io::Error;

        async fn load(&self, reader: &mut dyn Reader, _settings: &(), _context: &mut LoadContext<'_>) -> io::Result<Words> {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            String::from_utf8(bytes).map(Words).map_err(io::Error::other)
        }

        fn extensions(&self) -> &[&str] {
            &["words"]
        }
    }

    struct BadLine {
        empty_answers: usize,
        asked: Arc<Mutex<Vec<PathBuf>>>,
    }

    impl AssetReader for BadLine {
        async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
            let mut asked = self.asked.lock().expect("the list");
            let before = asked.iter().filter(|held| held.as_path() == path).count();
            asked.push(path.to_owned());
            Ok(VecReader::new(if before < self.empty_answers { Vec::new() } else { b"melee creep".to_vec() }))
        }

        async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
            Err::<VecReader, _>(AssetReaderError::NotFound(path.to_owned()))
        }

        async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
            Err(AssetReaderError::NotFound(path.to_owned()))
        }

        async fn is_directory<'a>(&'a self, _path: &'a Path) -> Result<bool, AssetReaderError> {
            Ok(false)
        }
    }

    #[test]
    fn a_file_that_comes_empty_is_asked_for_again_after_growing_pauses_until_it_arrives_in_the_same_handle() {
        const READS_PER_RELOAD: usize = 2;
        const RELOADS: usize = 3;
        const EMPTY: usize = 1 + READS_PER_RELOAD * (RELOADS - 1);
        const FRAME: Duration = Duration::from_millis(250);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let line = asked.clone();
        let mut app = App::new();
        app.register_asset_source(AssetSourceId::Default, AssetSourceBuilder::new(move || Box::new(WholeFiles(BadLine { empty_answers: EMPTY, asked: line.clone() }))))
            .add_plugins((MinimalPlugins, AssetPlugin { meta_check: bevy::asset::AssetMetaCheck::Never, ..default() }, AskAgainPlugin(Tries::default())))
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .init_asset::<Words>()
            .init_asset_loader::<WordsLoader>();
        let handle: Handle<Words> = app.world().resource::<AssetServer>().load("creep.words");
        let mut asked_at = Vec::new();
        let given_up = std::time::Instant::now() + Duration::from_secs(120);
        while std::time::Instant::now() < given_up {
            app.update();
            std::thread::sleep(Duration::from_millis(2));
            let count = asked.lock().expect("the list").len();
            while count > asked_at.len() {
                asked_at.push(app.world().resource::<Time<Real>>().elapsed());
            }
            if app.world().resource::<Assets<Words>>().get(&handle).is_some() {
                break;
            }
        }
        assert_eq!(app.world().resource::<Assets<Words>>().get(&handle).map(|words| words.0.as_str()), Some("melee creep"));
        assert_eq!(asked_at.len(), EMPTY + 1, "{asked_at:?}");
        let reloads: Vec<Duration> = asked_at[..1].iter().chain(asked_at[1..].iter().step_by(READS_PER_RELOAD)).copied().collect();
        for (at, pair) in reloads.windows(2).enumerate() {
            assert!(pair[1] - pair[0] + FRAME >= pause_after(at as u32 + 1), "{asked_at:?}");
        }
        assert_eq!(reloads.len(), RELOADS + 1);
        for _ in 0..20 {
            app.update();
        }
        assert!(app.world().resource::<BrokenFiles>().0.is_empty(), "a file that came is not asked for again");
    }

    #[test]
    fn the_pauses_double_and_end_at_a_minute() {
        assert_eq!([1, 2, 3, 6, 7, 40, u32::MAX].map(|tries| pause_after(tries).as_secs()), [1, 2, 4, 32, 60, 60, 60]);
    }

    #[test]
    fn a_file_asked_for_again_gets_an_address_no_cache_has_seen() {
        let tries = Tries::default();
        let url = "assets/rts/models/melee-creep-skinned.glb.zst";
        assert_eq!(tries.address(url), url);
        tries.add("rts/models/melee-creep-skinned.glb.zst");
        tries.add("rts/models/melee-creep-skinned.glb.zst");
        assert_eq!(tries.address(url), format!("{url}?again=2"));
        assert_eq!(tries.address("assets/sounds/horn.ogg"), "assets/sounds/horn.ogg");
    }

    #[test]
    fn every_sound_of_the_game_is_whole_and_no_cut_one_is() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("web/game/assets/sounds");
        let mut sounds = 0;
        for entry in std::fs::read_dir(folder).expect("the sounds") {
            let path = entry.expect("a file").path();
            if path.extension().is_none_or(|kind| kind != "ogg") {
                continue;
            }
            sounds += 1;
            let bytes = std::fs::read(&path).expect("a sound");
            assert!(is_whole(&path, &bytes), "{}", path.display());
            for kept in (0..bytes.len()).step_by(bytes.len() / 40 + 1).chain([bytes.len() - 1]) {
                assert!(!is_whole(&path, &bytes[..kept]), "{kept} bytes of {} pass", path.display());
            }
        }
        assert!(sounds > 40);
    }

    #[test]
    fn a_picture_without_its_end_is_not_whole() {
        let jpeg = [&[0xff, 0xd8][..], &[7; 5000], JPEG_END].concat();
        let png = [&b"\x89PNG"[..], &[7; 5000], PNG_END, &[0xae, 0x42, 0x60, 0x82]].concat();
        for (name, bytes) in [("a.jpg", &jpeg), ("a.png", &png)] {
            assert!(is_whole(Path::new(name), bytes));
            assert!(!is_whole(Path::new(name), &bytes[..bytes.len() / 2]) && !is_whole(Path::new(name), &[]));
        }
        assert!(is_whole(Path::new("a.glb.zst"), &[1]) && !is_whole(Path::new("a.glb.zst"), &[]));
    }

    #[test]
    fn a_cut_packed_model_is_an_error_and_never_a_short_model() {
        let model: Vec<u8> = (0..300_000u32).map(|at| (at.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let packed = compress_to_vec(model.as_slice(), CompressionLevel::Fastest);
        let unpack = |bytes: &[u8]| {
            let mut unpacking = Unpacking::new(bytes)?;
            while unpacking.step()? {}
            Ok::<Vec<u8>, String>(unpacking.out)
        };
        assert_eq!(unpack(&packed), Ok(model));
        for kept in (4..packed.len()).step_by(packed.len() / 60 + 1).chain([packed.len() - 1]) {
            assert!(unpack(&packed[..kept]).is_err(), "{kept} of {} bytes unpack", packed.len());
        }
    }
}
