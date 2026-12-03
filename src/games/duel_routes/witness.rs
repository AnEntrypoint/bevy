use std::collections::BTreeMap;

use crate::engine::adapter::{apply_replay_command, load_native};
use crate::engine::hash::state_hash;
use crate::engine::replay::Recording;
use crate::engine::world::EngineWorld;
use crate::engine_check::parse_oracle;
use crate::shell::seam::Engine;

use super::rules::Rules;

const IMAGE: &[u8] = include_bytes!("../../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../../../testdata/duel-routes/duel-routes-mod.replay");
const HASHES: &str = include_str!("../../../testdata/duel-routes/duel-routes-mod.hashes");

const INPUT_CODES: [&str; 1] = ["oa"];

#[derive(Debug, Default)]
pub struct Report {
    pub ticks: u32,
    pub hash_mismatch: Option<(u32, u64, u64)>,
    pub command_mismatch: Option<(u32, Vec<String>, Vec<String>)>,
    pub diagnostic: String,
    pub first_diff: String,
}

pub fn run() -> Result<Report, String> {
    let recording = Recording::parse(REPLAY).map_err(|e| format!("parse: {e:?}"))?;
    let oracle: BTreeMap<u32, u64> = parse_oracle(HASHES)?;
    let last = *oracle.keys().last().ok_or("no oracle rows")?;
    let mut world: EngineWorld = load_native(IMAGE, RULES, recording.header.max_units)?;
    let mut recorded: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
    for cmd in &recording.commands {
        let code = cmd.tokens.first().map(String::as_str).unwrap_or("");
        if INPUT_CODES.contains(&code) {
            inputs.entry(cmd.tick).or_default().push(cmd.tokens.clone());
        } else {
            recorded.entry(cmd.tick).or_default().push(cmd.tokens.join(" "));
        }
    }
    let mut report = Report::default();
    if oracle.get(&0).is_some_and(|&h| h != state_hash(&world)) {
        report.hash_mismatch = Some((0, state_hash(&world), oracle[&0]));
        return Ok(report);
    }
    dump_trace(&world, 0);
    let mut rules = Rules::default();
    for t in 0..last {
        for tokens in inputs.get(&t).into_iter().flatten() {
            apply_replay_command(&mut world, tokens).map_err(|e| format!("tick {t}: {e}"))?;
        }
        Engine::tick(&mut world, &[]).map_err(|e| format!("tick {t}: {e}"))?;
        report.ticks = t + 1;
        if t < 2 {
            dump_trace(&world, t + 1);
        }
        let got = state_hash(&world);
        if let Some(&want) = oracle.get(&(t + 1)) {
            if want != got && report.hash_mismatch.is_none() {
                report.hash_mismatch = Some((t + 1, got, want));
                dump_trace(&world, t + 1);
            }
        }
        rules.on_tick(&mut world);
        let want = recorded.get(&(t + 1)).cloned().unwrap_or_default();
        if t + 1 == 1 {
            report.first_diff = first_difference(&rules.issued, &want);
        }
        if rules.issued != want && report.command_mismatch.is_none() {
            report.command_mismatch = Some((t + 1, rules.issued.clone(), want));
            report.diagnostic = super::harvest::describe(&world);
        }
        if report.hash_mismatch.is_some() {
            break;
        }
    }
    Ok(report)
}

fn first_difference(issued: &[String], want: &[String]) -> String {
    let n = issued.len().max(want.len());
    match (0..n).find(|&i| issued.get(i) != want.get(i)) {
        None => format!("tick 1 commands: issued {} recorded {} first difference: none", issued.len(), want.len()),
        Some(i) => format!("tick 1 commands: issued {} recorded {} first difference index {i}: issued {:?} recorded {:?}", issued.len(), want.len(), issued.get(i), want.get(i)),
    }
}

fn dump_trace(world: &EngineWorld, tick: u32) {
    let Ok(dir) = std::env::var("DUEL_TRACE_DIR") else { return };
    let path = format!("{dir}/bevy-trace-{tick}.txt");
    let mut out = String::new();
    for (label, bytes) in crate::engine::hash::state_hash_trace(world) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        out.push_str(&format!("{label}\t{hex}\n"));
    }
    let _ = std::fs::write(path, out);
}

pub fn run_all() -> i32 {
    match run() {
        Ok(report) => {
            let pass = report.hash_mismatch.is_none();
            println!("DUEL_ROUTES {} ticks {}", if pass { "PASS" } else { "FAIL" }, report.ticks);
            if let Some((t, got, want)) = report.hash_mismatch {
                println!("  hash tick {t}: {got:016x} vs oracle {want:016x}");
            }
            println!("  {}", report.first_diff);
            if let Some((t, got, want)) = report.command_mismatch {
                println!("  commands tick {t}: issued {got:?} vs recorded {want:?}");
            }
            print!("{}", report.diagnostic);
            i32::from(!pass)
        }
        Err(e) => {
            println!("DUEL_ROUTES FAIL {e}");
            1
        }
    }
}
