pub const IMAGE: &[u8] = include_bytes!("../../../testdata/duel-routes/duel-routes.osdt");
pub const RULES: &str = include_str!("../../../testdata/duel-routes/attr_rules.txt");
pub const REPLAY: &str = include_str!("../../../testdata/duel-routes/duel-routes.replay");
pub const MOD_REPLAY: &str = include_str!("../../../testdata/duel-routes/duel-routes-mod.replay");
pub const HASHES: &str = include_str!("../../../testdata/duel-routes/duel-routes.hashes");
pub const MOD_HASHES: &str = include_str!("../../../testdata/duel-routes/duel-routes-mod.hashes");
pub const TESTDATA_MODULES: &str = include_str!("../../../testdata/duel-routes/duel-routes-mod.modules");
pub const TICK_RATE_HZ: f64 = 16.0;

pub fn parse_hashes(text: &str) -> Result<Vec<(u32, u64)>, String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut parts = line.split_whitespace();
            let tick = parts.next().ok_or("a hash line has no tick")?.parse::<u32>().map_err(|e| e.to_string())?;
            let hash = u64::from_str_radix(parts.next().ok_or("a hash line has no hash")?, 16).map_err(|e| e.to_string())?;
            Ok((tick, hash))
        })
        .collect()
}

pub const PROD_IMAGE: &[u8] = include_bytes!("../../../testdata/production-routes/production-routes.osdt");
pub const PROD_REPLAY: &str = include_str!("../../../testdata/production-routes/production-routes-mod.replay");
pub const PROD_HASHES: &str = include_str!("../../../testdata/production-routes/production-routes-mod.hashes");
pub const PROD_MODULES: &str = include_str!("../../../testdata/production-routes/production-routes-mod.modules");

pub const STRESS_IMAGE: &[u8] = include_bytes!("../../../testdata/stress-routes/stress-routes.osdt");
pub const STRESS_REPLAY: &str = include_str!("../../../testdata/stress-routes/stress-routes.replay");
pub const STRESS_HASHES: &str = include_str!("../../../testdata/stress-routes/stress-routes.hashes");
pub const STRESS_RULES: &str = include_str!("../../../testdata/stress-routes/attr_rules.txt");
