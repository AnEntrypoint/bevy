use std::collections::BTreeMap;

use crate::platform::input::Detail;

pub const EXTENSIONS: [&str; 5] = ["png", "glb", "wgsl", "obj", "ktx2"];
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn asset_name(bytes: &[u8], ext: &str) -> Result<String, String> {
    if !EXTENSIONS.contains(&ext) {
        return Err(format!("extension {ext} is not stored"));
    }
    if bytes.len() > MAX_BYTES {
        return Err("asset is larger than 64 MiB".to_owned());
    }
    Ok(format!("{:016x}.{ext}", fnv1a(bytes)))
}

pub fn normalize_path(path: &str) -> Result<String, String> {
    if path.is_empty() || path.starts_with('/') || path.contains("..") || path.contains(' ') {
        return Err(format!("bad asset path: {path}"));
    }
    Ok(path.to_lowercase())
}

pub fn lod_for(distance: f32, detail: Detail) -> usize {
    let [near, far] = match detail {
        Detail::Low => [20.0, 60.0],
        Detail::Medium => [40.0, 120.0],
        Detail::High => [80.0, 240.0],
    };
    if distance < near {
        0
    } else if distance < far {
        1
    } else {
        2
    }
}

pub fn group_instances(items: &[(String, [f32; 3])]) -> BTreeMap<String, Vec<[f32; 3]>> {
    let mut groups: BTreeMap<String, Vec<[f32; 3]>> = BTreeMap::new();
    for (mesh, at) in items {
        groups.entry(mesh.clone()).or_default().push(*at);
    }
    groups
}

pub fn mesh_to_obj(positions: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32]) -> String {
    let mut out = String::new();
    for p in positions {
        out.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
    }
    for n in normals {
        out.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
    }
    for t in indices.chunks(3) {
        out.push_str(&format!("f {a}//{a} {b}//{b} {c}//{c}\n", a = t[0] + 1, b = t[1] + 1, c = t[2] + 1));
    }
    out
}

pub fn pack_interleaved(positions: &[[f32; 3]], normals: &[[f32; 3]]) -> Vec<f32> {
    positions
        .iter()
        .zip(normals)
        .flat_map(|(p, n)| [p[0], p[1], p[2], n[0], n[1], n[2]])
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl Surface {
    pub fn checker(w: usize, h: usize, a: [u8; 4], b: [u8; 4]) -> Surface {
        let pixels = (0..w * h)
            .map(|i| if ((i % w) + (i / w)) % 2 == 0 { a } else { b })
            .collect();
        Surface { w, h, pixels }
    }

    pub fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        let x = (u.clamp(0.0, 1.0) * (self.w as f32 - 1.0)).round() as usize;
        let y = (v.clamp(0.0, 1.0) * (self.h as f32 - 1.0)).round() as usize;
        self.pixels[y * self.w + x]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::terrain::Chunk;

    #[test]
    fn an_asset_is_named_by_its_content_and_extension() {
        let a = asset_name(b"tree", "glb").unwrap();
        assert_eq!(a, asset_name(b"tree", "glb").unwrap(), "the same bytes give the same name");
        assert_ne!(a, asset_name(b"rock", "glb").unwrap());
        assert!(a.ends_with(".glb") && a.len() == 16 + 4);
        assert!(asset_name(b"x", "exe").is_err());
        assert!(normalize_path("Props/Tree.GLB").unwrap() == "props/tree.glb");
        assert!(normalize_path("../secret").is_err());
        assert!(normalize_path("/abs/path").is_err());
        assert!(normalize_path("has space.png").is_err());
    }

    #[test]
    fn lod_steps_down_with_distance_and_detail_moves_the_steps() {
        assert_eq!(lod_for(10.0, Detail::Medium), 0);
        assert_eq!(lod_for(100.0, Detail::Medium), 1);
        assert_eq!(lod_for(300.0, Detail::Medium), 2);
        assert_eq!(lod_for(100.0, Detail::High), 1);
        assert_eq!(lod_for(100.0, Detail::Low), 2);
    }

    #[test]
    fn instances_group_by_mesh() {
        let items = vec![("rock".to_owned(), [0.0, 0.0, 0.0]), ("tree".to_owned(), [1.0, 0.0, 0.0]), ("rock".to_owned(), [2.0, 0.0, 0.0])];
        let groups = group_instances(&items);
        assert_eq!(groups["rock"].len(), 2);
        assert_eq!(groups["tree"], vec![[1.0, 0.0, 0.0]]);
    }

    #[test]
    fn a_chunk_exports_to_obj_and_packs_into_a_vertex_buffer() {
        let chunk = Chunk::flat(5, 1.0);
        let (p, n, i) = chunk.mesh();
        let obj = mesh_to_obj(&p, &n, &i);
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 25);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 32);
        assert!(obj.contains("f 1//1 6//6 2//2"));
        assert_eq!(pack_interleaved(&p, &n).len(), 25 * 6);
    }

    #[test]
    fn a_surface_samples_its_texels() {
        let s = Surface::checker(2, 2, [255, 0, 0, 255], [0, 0, 255, 255]);
        assert_eq!(s.sample(0.0, 0.0), [255, 0, 0, 255]);
        assert_eq!(s.sample(1.0, 0.0), [0, 0, 255, 255]);
        assert_eq!(s.pixels.len(), 4);
    }
}
