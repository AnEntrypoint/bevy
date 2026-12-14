use std::collections::BTreeMap;

use crate::engine::adapter::load_native;
use crate::engine::replay_commands::decode_command_line;
use crate::engine::bots::Bots;
use crate::engine::replay::Recording;
use crate::engine::world::EngineWorld;
use crate::shell::lobby::{Action, Lobby};
use crate::shell::rules::host_bot_orders;
use crate::shell::seam::Engine;

const DUEL_IMAGE: &[u8] = include_bytes!("../testdata/duel-routes/duel-routes.osdt");
const DUEL_RULES: &str = include_str!("../testdata/duel-routes/attr_rules.txt");
const DUEL_REPLAY: &str = include_str!("../testdata/duel-routes/duel-routes.replay");
const DUEL_HASHES: &str = include_str!("../testdata/duel-routes/duel-routes.hashes");
const PROD_IMAGE: &[u8] = include_bytes!("../testdata/production-routes/production-routes.osdt");
const PROD_REPLAY: &str = include_str!("../testdata/production-routes/production-routes-mod.replay");
const PROD_HASHES: &str = include_str!("../testdata/production-routes/production-routes-mod.hashes");
const STRESS_IMAGE: &[u8] = include_bytes!("../testdata/stress-routes/stress-routes.osdt");
const STRESS_RULES: &str = include_str!("../testdata/stress-routes/attr_rules.txt");
const STRESS_REPLAY: &str = include_str!("../testdata/stress-routes/stress-routes.replay");
const STRESS_HASHES: &str = include_str!("../testdata/stress-routes/stress-routes.hashes");

const BOT_MATCH_TICKS: u32 = 1280;
const BOT_MATCH_UNITS: usize = 1024;
const MOBA_IMAGE: &[u8] = include_bytes!("../testdata/moba/moba.osdt");
const MOBA_RULES: &str = include_str!("../testdata/moba/attr_rules.txt");

pub struct Case {
    pub name: &'static str,
    pub image: &'static [u8],
    pub rules: &'static str,
    pub replay: &'static str,
    pub hashes: &'static str,
}

pub const CASES: [Case; 3] = [
    Case { name: "duel", image: DUEL_IMAGE, rules: DUEL_RULES, replay: DUEL_REPLAY, hashes: DUEL_HASHES },
    Case { name: "production", image: PROD_IMAGE, rules: DUEL_RULES, replay: PROD_REPLAY, hashes: PROD_HASHES },
    Case { name: "stress", image: STRESS_IMAGE, rules: STRESS_RULES, replay: STRESS_REPLAY, hashes: STRESS_HASHES },
];

#[derive(Default, Debug)]
pub struct CaseReport {
    pub checked: u32,
    pub missing: u32,
    pub start_mismatch: bool,
    pub checkpoint_mismatches: Vec<(u32, u64, u64)>,
    pub mismatches: Vec<(u32, u64, u64)>,
    pub error: Option<String>,
}

impl CaseReport {
    pub fn passed(&self) -> bool {
        self.error.is_none() && !self.start_mismatch && self.mismatches.is_empty() && self.checkpoint_mismatches.is_empty() && self.missing == 0 && self.checked > 0
    }
}

pub fn parse_oracle(text: &str) -> Result<BTreeMap<u32, u64>, String> {
    let mut rows = BTreeMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let tick: u32 = parts.next().ok_or("oracle row without a tick")?.parse().map_err(|_| format!("bad tick in {line}"))?;
        let hash = u64::from_str_radix(parts.next().ok_or("oracle row without a hash")?, 16).map_err(|_| format!("bad hash in {line}"))?;
        rows.insert(tick, hash);
    }
    Ok(rows)
}

fn apply_due(world: &mut EngineWorld, now: u32, commands: &mut std::iter::Peekable<std::slice::Iter<'_, crate::engine::replay::Command>>) -> Result<(), String> {
    while let Some(cmd) = commands.peek() {
        if cmd.tick < now {
            return Err(format!("command at tick {} arrived after tick {now}", cmd.tick));
        }
        if cmd.tick != now {
            break;
        }
        let line = cmd.tokens.join(" ");
        let typed = decode_command_line(&line).ok_or_else(|| format!("tick {now}: undecodable command {line}"))?;
        typed.apply(world);
        commands.next();
    }
    Ok(())
}

pub fn check_case(case: &Case) -> CaseReport {
    let mut report = CaseReport::default();
    let outcome = (|| -> Result<(), String> {
        let recording = Recording::parse(case.replay).map_err(|e| format!("parse: {e:?}"))?;
        let oracle = parse_oracle(case.hashes)?;
        let last = *oracle.keys().last().ok_or("no oracle rows")?;
        let checkpoints: BTreeMap<u32, u64> = recording.checks.iter().copied().collect();
        let mut world: EngineWorld = load_native(case.image, case.rules, recording.header.max_units)?;
        let mut commands = recording.commands.iter().peekable();
        report.start_mismatch = recording.header.init != world.hash();
        apply_due(&mut world, 0, &mut commands)?;
        while world.tick_number() < last {
            let now = world.tick_number();
            apply_due(&mut world, now, &mut commands)?;
            Engine::tick(&mut world, &[]).map_err(|e| format!("tick {now}: {e}"))?;
            let reached = world.tick_number();
            let got = world.hash();
            report.checked += 1;
            match oracle.get(&reached) {
                None => report.missing += 1,
                Some(&want) if want != got => report.mismatches.push((reached, got, want)),
                Some(_) => {}
            }
            if let Some(&want) = checkpoints.get(&reached) {
                if want != got {
                    report.checkpoint_mismatches.push((reached, got, want));
                }
            }
        }
        Ok(())
    })();
    report.error = outcome.err();
    report
}

pub struct BotMatch {
    pub hashes: Vec<u64>,
    pub accepted: usize,
    pub bot_seats: usize,
    pub seats_with_units: usize,
}

pub fn run_bot_match(ticks: u32) -> Result<BotMatch, String> {
    let mut world = load_native(MOBA_IMAGE, MOBA_RULES, BOT_MATCH_UNITS)?;
    let mut lobby = Lobby::server();
    lobby.act(1, Action::Claim(0)).map_err(|e| e.to_owned())?;
    lobby.mark_world_ready();
    lobby.act(1, Action::FillBots).map_err(|e| e.to_owned())?;
    lobby.act(1, Action::Start).map_err(|e| e.to_owned())?;
    let bot_seats = lobby.bot_seats();
    let mut hooks = crate::engine::native_hooks::NativeHooks;
    let mut taken: Vec<&'static str> = Vec::new();
    for &seat in &bot_seats {
        let Some(hero) = crate::engine::draft::random_free_hero(&mut world, &taken) else { break };
        taken.push(hero);
        crate::engine::draft::seat_pick(&mut world, &mut hooks, seat, hero);
    }
    let mut bots = Bots::default();
    bots.sync(&bot_seats);
    let mut hashes = Vec::with_capacity(ticks as usize);
    let mut accepted = 0usize;
    for t in 0..ticks {
        let orders = host_bot_orders(&lobby, &mut world, &mut bots, t);
        accepted += orders.len();
        Engine::tick(&mut world, &orders).map_err(|e| format!("tick {t}: {e}"))?;
        hashes.push(world.hash());
    }
    let seats_with_units = bot_seats
        .iter()
        .filter(|&&seat| !world.units_of(seat).is_empty())
        .count();
    Ok(BotMatch { hashes, accepted, bot_seats: bot_seats.len(), seats_with_units })
}

pub fn run_all() -> i32 {
    let mut code = 0;
    for case in &CASES {
        let report = check_case(case);
        let verdict = if report.passed() { "PASS" } else { "FAIL" };
        println!("ENGINE {} {verdict} ticks {} mismatches {} checkpoint_mismatches {} missing {} start_mismatch {}{}", case.name, report.checked, report.mismatches.len(), report.checkpoint_mismatches.len(), report.missing, report.start_mismatch, report.error.as_ref().map(|e| format!(" error {e}")).unwrap_or_default());
        for (tick, got, want) in report.mismatches.iter().take(5) {
            println!("  tick {tick}: {got:016x} vs oracle {want:016x}");
        }
        if !report.passed() {
            code = 1;
        }
    }
    match (run_bot_match(BOT_MATCH_TICKS), run_bot_match(BOT_MATCH_TICKS)) {
        (Ok(first), Ok(second)) => {
            let deterministic = first.hashes == second.hashes;
            let passed = deterministic && first.accepted > 0 && first.seats_with_units == first.bot_seats && first.bot_seats > 0;
            println!("ENGINE bot-match {} ticks {BOT_MATCH_TICKS} bot_seats {} seats_with_units {} accepted_orders {} deterministic {deterministic}", if passed { "PASS" } else { "FAIL" }, first.bot_seats, first.seats_with_units, first.accepted);
            if !passed {
                code = 1;
            }
        }
        (Err(e), _) | (_, Err(e)) => {
            println!("ENGINE bot-match FAIL {e}");
            code = 1;
        }
    }
    code
}

#[cfg(test)]
mod oracle_tests {
    use super::*;

    fn assert_case_matches_the_oracle(name: &str) {
        let case = CASES.iter().find(|c| c.name == name).expect("the case exists");
        let report = check_case(case);
        assert!(report.error.is_none(), "{name}: {:?}", report.error);
        assert!(report.checked > 0, "{name}: no ticks were checked");
        assert!(!report.start_mismatch, "{name}: the start hash differs from the recording header");
        assert!(report.mismatches.is_empty(), "{name}: {} per-tick mismatches, first {:?}", report.mismatches.len(), report.mismatches.first());
        assert!(report.checkpoint_mismatches.is_empty(), "{name}: checkpoint mismatches {:?}", report.checkpoint_mismatches.first());
    }

    #[test]
    fn the_duel_routes_match_the_oracle_per_tick() {
        assert_case_matches_the_oracle("duel");
    }

    #[test]
    fn the_stress_routes_match_the_oracle_per_tick() {
        assert_case_matches_the_oracle("stress");
    }

    #[test]
    #[ignore = "bevy refuses production's first spawn (docs/ENGINE_PORT_PLAN.md); run with --ignored while it is open"]
    fn the_production_routes_match_the_oracle_per_tick() {
        assert_case_matches_the_oracle("production");
    }
}
