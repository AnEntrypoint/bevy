pub const CURRENT_CORE: u8 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Core {
    Current,
    Legacy,
}

pub fn core_of(config: &str) -> Result<u8, String> {
    for line in config.lines() {
        if let Some(value) = line.trim().strip_prefix("engine:") {
            return value.trim().parse::<u8>().map_err(|e| e.to_string());
        }
    }
    Ok(CURRENT_CORE)
}

pub fn load_core(core: u8) -> Result<Core, String> {
    match core {
        7 => Ok(Core::Current),
        2 | 6 => Ok(Core::Legacy),
        n => Err(format!("engine core {n} is not supported")),
    }
}

pub fn own_script_only(source: &str) -> bool {
    !(source.contains("://") || source.starts_with('/') || source.starts_with("//") || source.split('/').any(|p| p == "..") || source.contains('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_with_engine_core_two_loads_on_the_legacy_reader() {
        let config = "name: old world\nengine: 2\n";
        let core = core_of(config).expect("reads the core");
        assert_eq!(load_core(core), Ok(Core::Legacy));
        assert_eq!(core_of("name: new"), Ok(CURRENT_CORE));
        assert!(load_core(9).is_err());
    }

    #[test]
    fn code_comes_only_from_the_worlds_own_files() {
        assert!(own_script_only("lib/door.js"));
        assert!(!own_script_only("https://cdn.example/door.js"));
        assert!(!own_script_only("/etc/passwd"));
        assert!(!own_script_only("../other/world/lib.js"));
        assert!(!own_script_only("lib\\door.js"));
    }
}
