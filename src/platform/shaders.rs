const HELPERS: &str = include_str!("shaders/helpers.wgsl");
const TERRAIN: &str = include_str!("shaders/terrain.wgsl");

pub fn terrain_source() -> String {
    format!("{HELPERS}\n{TERRAIN}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terrain_shader_has_both_entry_points_and_uses_the_shared_helper() {
        let src = terrain_source();
        assert!(src.contains("@vertex") && src.contains("fn vs_main("));
        assert!(src.contains("@fragment") && src.contains("fn fs_main("));
        assert!(src.contains("fn lambert("), "the helper is defined once");
        assert!(src.matches("lambert(").count() >= 2, "the fragment stage calls the helper");
        assert_eq!(src.matches('{').count(), src.matches('}').count(), "braces balance");
    }
}
