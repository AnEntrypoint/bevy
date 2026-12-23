use std::collections::BTreeMap;

use jayzee_engine::adapter::{apply_replay_command, load_native};
use jayzee_engine::hash::{state_hash, state_hash_trace};
use jayzee_engine::replay::Recording;
use jayzee_engine::world::EngineWorld;
use crate::shell::seam::Engine;

use super::rules::MobaRules;

pub struct Pack {
    pub name: &'static str,
    pub image: &'static [u8],
    pub rules: &'static str,
    pub replay: &'static str,
}

pub const MOBA: Pack = Pack {
    name: "MOBA",
    image: include_bytes!("../../../testdata/moba/moba.osdt"),
    rules: include_str!("../../../testdata/moba/attr_rules.txt"),
    replay: include_str!("../../../testdata/moba/moba-mod-hosted.replay"),
};

pub const BOTA: Pack = Pack {
    name: "BOTA",
    image: include_bytes!("../../../testdata/bota/bota.osdt"),
    rules: include_str!("../../../testdata/bota/attr_rules.txt"),
    replay: include_str!("../../../testdata/bota/bota-mod-hosted.replay"),
};

const INPUT_CODES: [&str; 6] = ["ui", "ta", "tg", "tm", "sg", "sw"];

#[derive(Debug, Default)]
pub struct Report {
    pub ticks: u32,
    pub checkpoints: usize,
    pub hash_mismatch: Option<(u32, u64, u64)>,
    pub command_mismatch: Option<(u32, Vec<(usize, Option<String>, Option<String>)>)>,
    pub unported: Vec<String>,
    pub armour_notes: Vec<String>,
}

fn dump_trace(world: &EngineWorld, tick: u32) {
    let Ok(dir) = std::env::var("MOBA_TRACE_DIR") else { return };
    let mut out = String::new();
    for (label, bytes) in jayzee_engine::hash::state_hash_trace(world) {
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        out.push_str(&format!("{label}\t{hex}\n"));
    }
    let _ = std::fs::write(format!("{dir}/moba-trace-{tick}.txt"), out);
}

fn differences(issued: &[String], recorded: &[String]) -> Vec<(usize, Option<String>, Option<String>)> {
    (0..issued.len().max(recorded.len()))
        .filter(|&i| issued.get(i) != recorded.get(i))
        .take(20)
        .map(|i| (i, issued.get(i).cloned(), recorded.get(i).cloned()))
        .collect()
}

pub fn run(pack: &Pack) -> Result<Report, String> {
    let recording = Recording::parse(pack.replay).map_err(|e| format!("parse: {e:?}"))?;
    let oracle: BTreeMap<u32, u64> = recording.checks.iter().copied().collect();
    let last = *oracle.keys().last().ok_or("no checkpoints in the recording")?;
    let mut world: EngineWorld = load_native(pack.image, pack.rules, recording.header.max_units)?;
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
    let start = state_hash(&world);
    if start != recording.header.init {
        report.hash_mismatch = Some((0, start, recording.header.init));
        return Ok(report);
    }
    if oracle.get(&0).is_some_and(|&h| h != state_hash(&world)) {
        report.hash_mismatch = Some((0, state_hash(&world), oracle[&0]));
        return Ok(report);
    }
    let mut rules = MobaRules::default();
    let setup: Vec<String> = inputs.remove(&0).unwrap_or_default().iter().map(|tokens| tokens.join(" ")).collect();
    let issued = rules.load(&mut world);
    if issued != setup {
        report.command_mismatch = Some((0, differences(&issued, &setup)));
    }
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
            let diffs = differences(&rules.issued, &want);
            for (_, issued, _) in &diffs {
                if let Some(text) = issued.as_deref().filter(|s| s.starts_with("sq ")) {
                    let unit: usize = text.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
                    if unit < world.n && report.armour_notes.len() < 12 {
                        let name = usize::try_from(world.type_of[unit]).ok().and_then(|k| world.cat.units.get(k)).map(|d| world.cat.name(d.name).to_owned()).unwrap_or_default();
                        let attr = world.attributed.kind_def(world.type_of[unit]).map_or(0, |d| d.armor);
                        report.armour_notes.push(format!("unit {unit} {name} player {} base armor {} S_ARMOR {} S_ARMOR_X100 {} attr armor {} issued {text}", world.player[unit], world.armor[unit], jayzee_engine::status::stat(&world, unit, jayzee_engine::spell::S_ARMOR), jayzee_engine::status::stat(&world, unit, jayzee_engine::spell::S_ARMOR_X100), attr));
                    }
                }
            }
            report.command_mismatch = Some((t + 1, diffs));
        }
        if report.hash_mismatch.is_some() {
            break;
        }
    }
    report.unported = rules.unported.clone();
    Ok(report)
}

struct Playback {
    world: EngineWorld,
    rules: MobaRules,
}

impl Playback {
    fn start(image: &[u8], rules: &str, max_units: usize) -> Result<Playback, String> {
        Ok(Playback { world: load_native(image, rules, max_units)?, rules: MobaRules::default() })
    }

    fn advance(&mut self, tick: u32, inputs: &[Vec<String>]) -> Result<(), String> {
        for tokens in inputs {
            apply_replay_command(&mut self.world, tokens).map_err(|e| format!("tick {tick}: {e}"))?;
        }
        Engine::tick(&mut self.world, &[]).map_err(|e| format!("tick {tick}: {e}"))
    }
}

const CATALOGUE_LABEL: &str = "cat_digest_cap_as_u64";
const RULES_LABEL: &str = "crate_digest_attr_bytes_attributed_rules";
const DIGEST_BYTES: usize = 8;

fn same_but_for_the_pack(old: &EngineWorld, new: &EngineWorld) -> Result<(), String> {
    let (old, new) = (state_hash_trace(old), state_hash_trace(new));
    if old.len() != new.len() {
        return Err(format!("{} state fields against {}", old.len(), new.len()));
    }
    for ((label, was), (other, is)) in old.iter().zip(&new) {
        let same = match label.as_str() {
            RULES_LABEL => true,
            CATALOGUE_LABEL => was.get(DIGEST_BYTES..) == is.get(DIGEST_BYTES..),
            _ => was == is,
        };
        if label != other || !same {
            return Err(format!("the state differs in {label}"));
        }
    }
    Ok(())
}

pub fn carry_over(old: (&[u8], &str), new: (&[u8], &str), replay: &str) -> Result<String, String> {
    let mut recording = Recording::parse(replay).map_err(|e| format!("parse: {e:?}"))?;
    let split = |cmd: &&jayzee_engine::replay::Command| INPUT_CODES.contains(&cmd.tokens.first().map_or("", String::as_str));
    let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
    let mut recorded: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for cmd in recording.commands.iter().filter(split) {
        inputs.entry(cmd.tick).or_default().push(cmd.tokens.clone());
    }
    for cmd in recording.commands.iter().filter(|cmd| !split(cmd)) {
        recorded.entry(cmd.tick).or_default().push(cmd.tokens.join(" "));
    }
    let max_units = recording.header.max_units;
    let mut was = Playback::start(old.0, old.1, max_units)?;
    let mut is = Playback::start(new.0, new.1, max_units)?;
    let matches = |tick: u32, world: &EngineWorld, want: u64| {
        let got = state_hash(world);
        if got == want { Ok(()) } else { Err(format!("tick {tick}: the old pack gives {got:016x}, the recording has {want:016x}")) }
    };
    if let Err(gap) = matches(0, &was.world, recording.header.init) {
        println!("PACK-CARRY START {gap}; the new recording starts from this engine's own hash");
    }
    same_but_for_the_pack(&was.world, &is.world)?;
    recording.header.init = state_hash(&is.world);
    let mut wanted: BTreeMap<u32, u64> = recording.checks.iter().copied().collect();
    let last = *wanted.keys().last().ok_or("no checkpoints in the recording")?;
    let mut checks = Vec::new();
    if let Some(want) = wanted.remove(&0) {
        matches(0, &was.world, want)?;
        checks.push((0, state_hash(&is.world)));
    }
    let setup: Vec<String> = inputs.remove(&0).unwrap_or_default().iter().map(|tokens| tokens.join(" ")).collect();
    if was.rules.load(&mut was.world) != setup || is.rules.load(&mut is.world) != setup {
        return Err("the setup commands differ from the recording".to_owned());
    }
    for tick in 0..last {
        let orders = inputs.get(&tick).map_or(&[][..], Vec::as_slice);
        was.advance(tick, orders)?;
        is.advance(tick, orders)?;
        if let Some(&want) = wanted.get(&(tick + 1)) {
            matches(tick + 1, &was.world, want)?;
            same_but_for_the_pack(&was.world, &is.world).map_err(|e| format!("tick {}: {e}", tick + 1))?;
            checks.push((tick + 1, state_hash(&is.world)));
        }
        was.rules.on_tick(&mut was.world);
        is.rules.on_tick(&mut is.world);
        let want = recorded.remove(&(tick + 1)).unwrap_or_default();
        if was.rules.issued != want || is.rules.issued != want {
            return Err(format!("tick {}: the commands differ from the recording", tick + 1));
        }
    }
    recording.checks = checks;
    Ok(recording.render())
}

pub fn carry_over_files(args: &[String]) -> i32 {
    let [old_image, old_rules, replay, new_image, new_rules, out] = args else {
        eprintln!("usage: pack-carry <old image> <old rules> <replay> <new image> <new rules> <new replay>");
        return 2;
    };
    let bytes = |path: &String| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let text = |path: &String| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let done = || -> Result<(), String> {
        let next = carry_over((&bytes(old_image)?, &text(old_rules)?), (&bytes(new_image)?, &text(new_rules)?), &text(replay)?)?;
        std::fs::write(out, next).map_err(|e| format!("{out}: {e}"))
    };
    match done() {
        Ok(()) => {
            println!("PACK-CARRY PASS {out}");
            0
        }
        Err(e) => {
            println!("PACK-CARRY FAIL {e}");
            1
        }
    }
}

pub fn run_all() -> i32 {
    run_pack(&MOBA)
}

pub fn run_bota_all() -> i32 {
    run_pack(&BOTA)
}

fn run_pack(pack: &Pack) -> i32 {
    match run(pack) {
        Ok(report) => {
            let pass = report.hash_mismatch.is_none() && report.command_mismatch.is_none();
            println!("{} {} ticks {} checkpoints {}", pack.name, if pass { "PASS" } else { "FAIL" }, report.ticks, report.checkpoints);
            if let Some((t, got, want)) = report.hash_mismatch {
                println!("  hash tick {t}: {got:016x} vs oracle {want:016x}");
            }
            for note in &report.unported {
                println!("  unported: {note}");
            }
            for note in &report.armour_notes {
                println!("  armour: {note}");
            }
            if let Some((t, diffs)) = report.command_mismatch {
                for (index, issued, recorded) in diffs {
                    println!("  command difference tick {t} index {index}: issued {issued:?} recorded {recorded:?}");
                }
            }
            i32::from(!pass)
        }
        Err(e) => {
            println!("{} FAIL {e}", pack.name);
            1
        }
    }
}

#[cfg(test)]
mod pack_witness_tests {
    #[test]
    fn the_moba_replay_matches_every_checkpoint_hash_and_command() {
        assert_eq!(super::run_all(), 0);
    }

    #[test]
    fn the_bota_replay_matches_every_checkpoint_hash_and_command() {
        assert_eq!(super::run_bota_all(), 0);
    }
}

#[cfg(test)]
mod mirror_tests {
    use std::collections::BTreeMap;

    use super::{MOBA, MobaRules};
    use jayzee_engine::adapter::{apply_replay_command, load_native};
    use jayzee_engine::avian_mirror::{Agreement, AvianMirror};
    use jayzee_engine::replay::Recording;
    use crate::shell::seam::Engine;

    const INPUT_CODES: [&str; 6] = ["ui", "ta", "tg", "tm", "sg", "sw"];

    fn replay_samples(until: u32, every: u32) -> Vec<(u32, Agreement)> {
        let recording = Recording::parse(MOBA.replay).expect("moba replay parses");
        let mut world = load_native(MOBA.image, MOBA.rules, recording.header.max_units).expect("moba image loads");
        let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
        for command in &recording.commands {
            if INPUT_CODES.contains(&command.tokens.first().map(String::as_str).unwrap_or("")) {
                inputs.entry(command.tick).or_default().push(command.tokens.clone());
            }
        }
        let mut rules = MobaRules::default();
        let mut mirror = AvianMirror::new();
        let mut samples = Vec::new();
        while world.tick_number() < until {
            let now = world.tick_number();
            for tokens in inputs.get(&now).into_iter().flatten() {
                apply_replay_command(&mut world, tokens).expect("command applies");
            }
            Engine::tick(&mut world, &[]).expect("tick");
            rules.on_tick(&mut world);
            if world.tick_number() % every == 0 {
                mirror.sync(&world);
                samples.push((world.tick_number(), mirror.check(&world)));
            }
        }
        samples
    }

    #[test]
    fn avian_neighbour_queries_agree_with_the_engine_on_the_moba_replay() {
        let samples = replay_samples(192, 32);
        assert!(!samples.is_empty());
        for (tick, agreement) in &samples {
            assert!(agreement.queries > 50, "tick {tick}: only {} queries", agreement.queries);
            assert_eq!(agreement.disagreements, 0, "tick {tick}: {agreement:?}");
        }
    }

    #[test]
    fn two_mirrors_of_the_same_replay_give_identical_query_hashes() {
        assert_eq!(replay_samples(96, 32), replay_samples(96, 32));
    }
}

#[cfg(test)]
mod purchase_tests {
    use std::collections::BTreeMap;

    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::inventory::inventory_count;
    use jayzee_engine::world::EngineWorld;

    use crate::games::moba::store::{self, sellable_in_reach, sold_in_reach};
    use crate::shell::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const ITEM_FLAG_NO_BUY: u16 = 4;
    const TILE: i32 = 65_536;

    fn drafted_world() -> (EngineWorld, usize) {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let hero = (0..w.n)
            .find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0)
            .expect("a drafted hero of player 0");
        assert!(w.is_attributed(hero), "a drafted hero is attributed at spawn");
        let player = w.player[hero];
        let (bx, by) = w.base_of(player).expect("the player has a base");
        assert!(w.set_position(hero, bx, by), "the drafted hero walks to base");
        (w, hero)
    }

    fn sellable_item(w: &EngineWorld, hero: usize) -> usize {
        sellable_in_reach(w, hero)
            .into_iter()
            .find(|&i| {
                let def = &w.cat.items[i];
                def.cost > 0 && def.flags & ITEM_FLAG_NO_BUY == 0 && (def.stock_max == 0 || def.stock_initial > 0)
            })
            .expect("a sellable item in reach of the base")
    }

    fn buy_on_live_path(w: &mut EngineWorld, unit: usize, item: usize) {
        assert!(w.buy_item(unit, item), "the purchase is queued");
        let mut book = BTreeMap::new();
        store::on_tick(w, &mut book);
    }

    #[test]
    fn an_affordable_purchase_at_the_base_debits_gold_and_adds_the_item() {
        let (mut w, hero) = drafted_world();
        let item = sellable_item(&w, hero);
        let cost = w.cat.items[item].cost;
        let player = w.player[hero];
        w.add_resources(player, cost * 2, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before - cost, "the live store debits the price");
        assert_eq!(inventory_count(&w, hero, item as u32 + 1), 1, "the bought item is in the hero's inventory");
    }

    #[test]
    fn an_unaffordable_purchase_is_refused_and_keeps_gold() {
        let (mut w, hero) = drafted_world();
        let item = sellable_item(&w, hero);
        let player = w.player[hero];
        w.add_resources(player, 0, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before, "a refused purchase keeps gold");
        assert_eq!(inventory_count(&w, hero, item as u32 + 1), 0, "a refused purchase adds nothing");
    }

    #[test]
    fn a_hero_away_from_every_shop_that_sells_the_item_is_refused_as_out_of_reach() {
        let (mut w, hero) = drafted_world();
        let item = sellable_item(&w, hero);
        let name = w.cat.name(w.cat.items[item].name).to_owned();
        let cost = w.cat.items[item].cost;
        let player = w.player[hero];
        let (bx, by) = w.base_of(player).expect("the player has a base");
        let moved = [(40 * TILE, 0), (-40 * TILE, 0), (0, 40 * TILE), (0, -40 * TILE)]
            .into_iter()
            .any(|(dx, dy)| w.set_position(hero, bx + dx, by + dy) && !sold_in_reach(&w, hero, &name));
        assert!(moved, "some position is out of reach of every shop that sells the item");
        w.add_resources(player, cost * 2, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before, "an out-of-reach purchase keeps gold");
        assert_eq!(inventory_count(&w, hero, item as u32 + 1), 0, "an out-of-reach purchase adds nothing");
    }

    #[test]
    fn a_no_buy_item_is_refused() {
        let (mut w, hero) = drafted_world();
        let item = sellable_item(&w, hero);
        let cost = w.cat.items[item].cost;
        let player = w.player[hero];
        w.cat.items[item].flags |= ITEM_FLAG_NO_BUY;
        w.add_resources(player, cost * 2, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before, "a no-buy refusal keeps gold");
    }

    #[test]
    fn an_empty_stock_is_refused() {
        let (mut w, hero) = drafted_world();
        let item = sellable_item(&w, hero);
        let cost = w.cat.items[item].cost;
        let player = w.player[hero];
        w.cat.items[item].stock_max = 1;
        w.cat.items[item].stock_initial = 0;
        w.cat.items[item].stock_start_s = u16::MAX;
        w.cat.items[item].stock_time_s = u16::MAX;
        w.add_resources(player, cost * 2, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before, "an empty-stock refusal keeps gold");
    }

    #[test]
    fn a_held_component_is_claimed_and_discounts_the_price() {
        let (mut w, hero) = drafted_world();
        let (item, part) = sellable_in_reach(&w, hero)
            .into_iter()
            .find_map(|i| {
                let def = &w.cat.items[i];
                let part = def.components.iter().map(|&c| c as usize).find(|&c| c < w.cat.items.len())?;
                let sellable = def.flags & ITEM_FLAG_NO_BUY == 0 && (def.stock_max == 0 || def.stock_initial > 0);
                (sellable && w.cat.items[part].cost < def.cost).then_some((i, part))
            })
            .expect("a sellable item with a cheaper component");
        let player = w.player[hero];
        let cost = w.cat.items[item].cost;
        let part_cost = w.cat.items[part].cost;
        assert!(w.grant_item(hero, part, 1), "the hero holds the component");
        w.add_resources(player, cost, 0);
        let gold_before = w.gold(player);
        buy_on_live_path(&mut w, hero, item);
        assert_eq!(w.gold(player), gold_before - (cost - part_cost), "the claimed component discounts the price");
        assert_eq!(inventory_count(&w, hero, part as u32 + 1), 0, "the claimed component is consumed");
        assert_eq!(inventory_count(&w, hero, item as u32 + 1), 1, "the bought item is in the inventory");
    }
}
