use super::clock::{set_clock, ClockRules};
use super::data::{RULES, TESTDATA_MODULES};

#[test]
fn the_native_clock_writes_the_lua_clock_command_at_every_tick() {
    let rules = ClockRules::from_rules(RULES).expect("the day and night rules are read");
    assert_eq!((rules.day, rules.night), (4800, 4800));
    let lines: Vec<(u32, String)> = TESTDATA_MODULES
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let tick: u32 = parts.next()?.parse().ok()?;
            (parts.next()? == "clock").then(|| (tick, parts.next().unwrap_or_default().to_owned()))
        })
        .collect();
    assert_eq!(lines.len(), 1280, "the clock hook runs once per tick");
    for (i, (tick, line)) in lines.iter().enumerate() {
        assert_eq!(*tick as usize, i + 1, "the clock hook runs at tick {}", i + 1);
        assert_eq!(set_clock(*tick, &rules).encode(), *line, "the native clock at tick {tick}");
    }
}
