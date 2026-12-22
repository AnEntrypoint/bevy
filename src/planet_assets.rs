use std::io;
use std::path::Path;

pub(crate) const TREE_PACK: &str = "planet-trees.bin";
pub(crate) const TERRAIN_PACK: &str = "planet-terrain.bin";

pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read(path)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let missing = || io::Error::new(io::ErrorKind::NotFound, path.display().to_string());
        let key = key_of(path).ok_or_else(missing)?;
        PACKS.with_borrow(|packs| packs.iter().find_map(|(_, bytes)| find(bytes, &key).map(<[u8]>::to_vec))).ok_or_else(missing)
    }
}

pub(crate) fn exists(path: &Path) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        path.is_file()
    }
    #[cfg(target_arch = "wasm32")]
    {
        key_of(path).is_some_and(|key| PLANET_ASSET_KEYS.contains(&key.as_str()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn load(_pack: &'static str) {}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn load(pack: &'static str) {
    if PACKS.with_borrow(|packs| packs.iter().any(|(name, _)| *name == pack)) {
        return;
    }
    if let Some(bytes) = crate::planet_lod::offload::fetch_asset(pack).await {
        install(pack, bytes);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn install(pack: &'static str, bytes: Vec<u8>) {
    PACKS.with_borrow_mut(|packs| {
        packs.retain(|(name, _)| *name != pack);
        packs.push((pack, bytes));
    });
}

pub(crate) fn unload(_pack: &'static str) {
    #[cfg(target_arch = "wasm32")]
    PACKS.with_borrow_mut(|packs| packs.retain(|(name, _)| *name != _pack));
}

#[cfg(target_arch = "wasm32")]
include!(concat!(env!("OUT_DIR"), "/planet_asset_keys.rs"));

#[cfg(target_arch = "wasm32")]
thread_local! {
    static PACKS: std::cell::RefCell<Vec<(&'static str, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(target_arch = "wasm32")]
fn key_of(path: &Path) -> Option<String> {
    Some(path.to_str()?.replace('\\', "/").split_once("assets/planet/")?.1.to_owned())
}

#[cfg(any(target_arch = "wasm32", test))]
fn take<'a>(bytes: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (head, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    Some(head)
}

#[cfg(any(target_arch = "wasm32", test))]
fn take_block<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?) as usize;
    take(bytes, length)
}

#[cfg(any(target_arch = "wasm32", test))]
fn find<'a>(mut pack: &'a [u8], key: &str) -> Option<&'a [u8]> {
    if take(&mut pack, 4)? != b"PKG1" {
        return None;
    }
    let count = u32::from_le_bytes(take(&mut pack, 4)?.try_into().ok()?);
    (0..count).find_map(|_| {
        let name = take_block(&mut pack)?;
        let content = take_block(&mut pack)?;
        (name == key.as_bytes()).then_some(content)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packs_hold_every_file_the_browser_reads_byte_for_byte() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/planet"));
        let out = std::env::temp_dir().join(format!("planet-packs-{}", std::process::id()));
        std::fs::create_dir_all(&out).unwrap();
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/pack-planet-assets.cjs");
        assert!(std::process::Command::new("node").args([Path::new(script), root, &out]).status().unwrap().success());
        for (pack, folder, extension) in [(TREE_PACK, "vegetation", Some("veg")), (TERRAIN_PACK, "textures", None)] {
            let bytes = std::fs::read(out.join(pack)).unwrap();
            let mut files = 0;
            for entry in std::fs::read_dir(root.join(folder)).unwrap() {
                let path = entry.unwrap().path();
                if !path.is_file() || extension.is_some_and(|wanted| path.extension().is_none_or(|found| found != wanted)) {
                    continue;
                }
                let key = format!("{folder}/{}", path.file_name().unwrap().to_str().unwrap());
                assert!(find(&bytes, &key) == Some(std::fs::read(&path).unwrap().as_slice()), "{key} differs in {pack}");
                files += 1;
            }
            assert!(files > 0);
            assert_eq!(find(&bytes, "vegetation/tree_layers.bin").is_some(), pack == TREE_PACK);
            assert!(find(&bytes, "vegetation/none.veg").is_none());
            assert!(find(&bytes[..bytes.len() / 2], "textures/snow-normals.jpg").is_none() || pack == TERRAIN_PACK);
        }
        std::fs::remove_dir_all(&out).unwrap();
    }
}
