use std::collections::BTreeMap;

use crate::engine::adapter::{apply_replay_command, load_native};
use crate::engine::hash::state_hash;
use crate::engine::replay::Recording;
use crate::engine::world::EngineWorld;
use crate::shell::seam::Engine;

use super::rules::MobaRules;

const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
const REPLAY: &str = include_str!("../../../testdata/moba/moba-mod-hosted.replay");

const INPUT_CODES: [&str; 1] = ["ui"];

#[derive(Debug, Default)]
pub struct Report {
    pub ticks: u32,
    pub checkpoints: usize,
    pub hash_mismatch: Option<(u32, u64, u64)>,
    pub command_mismatch: Option<(u32, Vec<(usize, Option<String>, Option<String>)>)>,
    pub unported: Vec<String>,
}

fn dump_trace(world: &EngineWorld, tick: u32) {
    let Ok(dir) = std::env::var("MOBA_TRACE_DIR") else { return };
    let mut out = String::new();
    for (label, bytes) in crate::engine::hash::state_hash_trace(world) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        out.push_str(&format!("{label}\t{hex}\n"));
    }
    let _ = std::fs::write(format!("{dir}/moba-trace-{tick}.txt"), out);
}

pub fn run() -> Result<Report, String> {
    let recording = Recording::parse(REPLAY).map_err(|e| format!("parse: {e:?}"))?;
    let oracle: BTreeMap<u32, u64> = recording.checks.iter().copied().collect();
    let last = *oracle.keys().last().ok_or("no checkpoints in the recording")?;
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
    let mut report = Report { checkpoints: oracle.len(), ..Report::default() };
    if oracle.get(&0).is_some_and(|&h| h != state_hash(&world)) {
        report.hash_mismatch = Some((0, state_hash(&world), oracle[&0]));
        return Ok(report);
    }
    let mut rules = MobaRules::default();
    for t in 0..last {
        for tokens in inputs.get(&t).into_iter().flatten() {
            apply_replay_command(&mut world, tokens).map_err(|e| format!("tick {t}: {e}"))?;
        }
        Engine::tick(&mut world, &[]).map_err(|e| format!("tick {t}: {e}"))?;
        report.ticks = t + 1;
        let got = state_hash(&world);
        if let Some(&want) = oracle.get(&(t + 1)) {
            if want != got && report.hash_mismatch.is_none() {
                report.hash_mismatch = Some((t + 1, got, want));
                dump_trace(&world, t + 1);
            }
        }
        rules.on_tick(&mut world);
        let want = recorded.get(&(t + 1)).cloned().unwrap_or_default();
        if rules.issued != want && report.command_mismatch.is_none() {
            let diffs: Vec<(usize, Option<String>, Option<String>)> = (0..rules.issued.len().max(want.len()))
                .filter(|&i| rules.issued.get(i) != want.get(i))
                .take(20)
                .map(|i| (i, rules.issued.get(i).cloned(), want.get(i).cloned()))
                .collect();
            report.command_mismatch = Some((t + 1, diffs));
        }
        if report.hash_mismatch.is_some() {
            break;
        }
    }
    report.unported = rules.unported.clone();
    Ok(report)
}

pub fn run_all() -> i32 {
    match run() {
        Ok(report) => {
            let pass = report.hash_mismatch.is_none() && report.command_mismatch.is_none();
            println!("MOBA {} ticks {} checkpoints {}", if pass { "PASS" } else { "FAIL" }, report.ticks, report.checkpoints);
            if let Some((t, got, want)) = report.hash_mismatch {
                println!("  hash tick {t}: {got:016x} vs oracle {want:016x}");
            }
            for note in &report.unported {
                println!("  unported: {note}");
            }
            if let Some((t, diffs)) = report.command_mismatch {
                for (index, issued, recorded) in diffs {
                    println!("  command difference tick {t} index {index}: issued {issued:?} recorded {recorded:?}");
                }
            }
            i32::from(!pass)
        }
        Err(e) => {
            println!("MOBA FAIL {e}");
            1
        }
    }
}
