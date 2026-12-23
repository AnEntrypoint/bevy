use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::status::effective_speed;

use super::action::{ChatCommand, RuleAction, SettingKey};
use super::bounty;
use super::game::{Game, PLAYERS, TICKS, WHOLE};
use super::leave;
use super::modes;
use super::rules::Pack;
use super::scoreboard;
use super::seat_colours;
use super::ui_fill;

const HOST: u8 = 0;
const TEAM_SLOTS: usize = 5;
const PICK: &str = "|c006699CC";
const WARN: &str = "|c00ff0303";
const NOTICE: &str = "|cffffcc00";
const ASK: &str = "|cff99ccff";
const TALK_SECONDS: f64 = 12.0;
const INFO_SECONDS: f64 = 20.0;
const STATS_SECONDS: f64 = 10.0;
const SWITCH_SECONDS: f64 = 20.0;
const VOTE_SECONDS: f64 = 60.0;
const WEATHER_SECONDS: f64 = 300.0;
const AFK_SECONDS: f64 = 15.0;
const AFK_TICKS: i64 = 300 * TICKS;
const KICK_VOTES_NEEDED: usize = 4;
const KICK_TIMER: &str = "chat_kick_vote";
const SWITCH_TIMER: &str = "chat_switch_vote";
const WEATHER_TIMER: &str = "chat_weather";
const WEATHER_KINDS: i64 = 4;
const WEATHER_RANDOM: i64 = 5;
const CAMERA_DEFAULT: i64 = 1650;
const CAMERA_RANGE: std::ops::RangeInclusive<i64> = 1_500_000..=3_000_000;
const CAMERA_MULTIPLIER_LIMIT: i64 = 3000;
pub const ROLL_DEFAULT: i64 = 100;
pub const ROLL_MAX: i64 = 2000;
pub const ROLL_USES: i64 = 20;
pub const ROLLS_SPENT: &str = "You have used this too much!";
pub const ROLL_RANGE: &str = "Roll value must be between 1 and 2000";
const ROLL_GAP_TICKS: i64 = TICKS;
const ROLL_MODULUS: i64 = 2_147_483_648;
const LEFT: &str = "Left";
pub const SPAM: &str = "Do not spam.";

pub const MUSIC_RANDOM: i32 = -1;
pub const MUSIC_UNKNOWN: i32 = -2;
pub const NAMES_NEXT: i32 = -1;
pub const CAMERA_DISTANCE_EVENT: &str = "camera_distance";
pub const CAMERA_LOCK_EVENT: &str = "camera_lock";

const NAMES_TEXT: [&str; 3] = ["Player's names restored to default", "Player's names turned into numbers", "Player's names turned into hero names"];
const WEATHER: [(&str, i32); 6] = [("off", 0), ("snow", 1), ("rain", 2), ("moonlight", 3), ("wind", 4), ("random", 5)];

pub static MUSIC: [(&str, &str); 22] = [
    ("nightelf1", "Sound\\Music\\mp3Music\\NightElf1.mp3"),
    ("nightelf2", "Sound\\Music\\mp3Music\\NightElf2.mp3"),
    ("nightelf3", "Sound\\Music\\mp3Music\\NightElf3.mp3"),
    ("human1", "Sound\\Music\\mp3Music\\Human1.mp3"),
    ("human2", "Sound\\Music\\mp3Music\\Human2.mp3"),
    ("human3", "Sound\\Music\\mp3Music\\Human3.mp3"),
    ("orc1", "Sound\\Music\\mp3Music\\Orc1.mp3"),
    ("orc2", "Sound\\Music\\mp3Music\\Orc2.mp3"),
    ("orc3", "Sound\\Music\\mp3Music\\Orc3.mp3"),
    ("undead1", "Sound\\Music\\mp3Music\\Undead1.mp3"),
    ("undead2", "Sound\\Music\\mp3Music\\Undead2.mp3"),
    ("undead3", "Sound\\Music\\mp3Music\\Undead3.mp3"),
    ("other1", "Sound\\Music\\mp3Music\\BloodElfTheme.mp3"),
    ("other2", "Sound\\Music\\mp3Music\\DarkAgents.mp3"),
    ("other3", "Sound\\Music\\mp3Music\\TragicConfrontation.mp3"),
    ("other4", "Sound\\Music\\mp3Music\\SadMystery.mp3"),
    ("other5", "Sound\\Music\\mp3Music\\IllidansTheme.mp3"),
    ("other6", "Sound\\Music\\mp3Music\\Tension.mp3"),
    ("other7", "Sound\\Music\\mp3Music\\ArthasTheme.mp3"),
    ("other8", "Sound\\Music\\mp3Music\\NightElfDefeat.mp3"),
    ("other9", "Sound\\Music\\mp3Music\\NightElfVictory.mp3"),
    ("special", "Sound\\Music\\mp3Music\\PH1.mp3"),
];

static GAME_INFO: [(&str, &[&str]); 41] = [
    ("lm", &["|c006699CCLeague Mode|r:\t\t\tBoth Sides will take turns picking heroes."]),
    ("xl", &["|c006699CCExtended League|r:\t\t\tBoth Sides will take turns picking heroes.", "\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\tEach team captain can pick 4 heroes to remove from the pool."]),
    ("dm", &["|c006699CCDeath Match|r:\t\t\t\tWhen you die, you must pick a new hero."]),
    ("mm", &["|c006699CCMirror Match|r:\t\t\tAfter one minute, each team will have the same heroes."]),
    ("ap", &["|c006699CCAll Pick|r:\t\t\t\t\t\t\t\tYou may pick a hero from any tavern."]),
    ("rd", &["|c006699CCRandom Draft|r:\t\t\t\t\t\t\t\tYou may pick a hero draft style from the heroes available."]),
    ("sd", &["|c006699CCSingle Draft|r:\t\t\t\t\t\t\t\tYou may pick a hero from one of the three options."]),
    ("ar", &["|c006699CCAll Random|r:\t\t\t\t\tYou will be given a random hero from any tavern."]),
    ("vr", &["|c006699CCVote Random|r:\t\t\t\tYou will be given a random hero from the voted groupset."]),
    ("tr", &["|c006699CCTeam Random|r:\t\tYou will be given a random hero from your taverns."]),
    ("rv", &["|c006699CCReverse|r:\t\t\t\t\t\t\t\tYou pick a hero for your opponent."]),
    ("sp", &["|c006699CCShuffle Players|r:\t\tAll players will be shuffled across both sides."]),
    ("aa", &["|c006699CCAll Agility|r:\t\t\t\t\t\tOnly Agility heroes will be allowed."]),
    ("as", &["|c006699CCAll Strength|r:\t\t\t\tOnly Strength heroes will be allowed."]),
    ("ai", &["|c006699CCAll Intelligence|r:\t\tOnly Intelligence heroes will be allowed."]),
    ("ro", &["|c006699CCRange Only|r:\t\tOnly range heroes are available"]),
    ("mo", &["|c006699CCMelee Only|r:\t\tOnly melee heroes are available"]),
    ("du", &["|c006699CCDuplicate Mode|r:\tThe same heroes may be picked or randomed multiple times."]),
    ("id", &["|c006699CCItem Drop|r:\t\t\t\t\t\tWhen you die, a random inventory slot will drop an item."]),
    ("np", &["|c006699CCNo Powerups|r:\t\t\t\tPowerups are disabled."]),
    ("sc", &["|c006699CCSuper Creeps|r:\t\t\t\tSiege Golems, Scary Fish, and Ancient Hydras", "\t\t\t\t\t\t\t\t\t\t\t\t\t\tcan spawn randomly with creep spawns."]),
    ("em", &["|c006699CCEasy Mode|r:\t\t\t\t\tAll players get more gold and XP. Towers are weaker."]),
    ("sh", &["|c006699CCSame Hero|r:\t\t\t\t\tAll players will be given the same hero that %s|r has."]),
    ("om", &["|c006699CCOnly Mid|r:\t\t\t\t\tOnly middle towers can be destroyed"]),
    ("nb", &["|c006699CCNo Bot|r:\t\t\t\t\tCreeps won't spawn from the bottom lane"]),
    ("nm", &["|c006699CCNo Mid|r:\t\t\t\t\tCreeps won't spawn from the middle lane"]),
    ("nt", &["|c006699CCNo Top|r:\t\t\t\t\tCreeps won't spawn from the top lane"]),
    ("ns", &["|c006699CCNo Swap|r:\t\t\t\t\tSwapping heroes is not allowed"]),
    ("nr", &["|c006699CCNo Repick|r:\t\t\t\t\tRepicking heroes is not allowed"]),
    ("pm", &["|c006699CCPool Mode|r:\t\t\t\t\tAllows allies to pool each other items"]),
    ("oi", &["|c006699CCObserver Info|r:\t\t\t\t\tDisables extra information for Observers"]),
    ("mi", &["|c006699CCMini Hereos|r:\t\t\t\t\tCreates minature models of the heroes"]),
    ("fr", &["|c006699CCFast Respawn|r:\t\t\t\t\tReduces death times by 50%"]),
    ("cm", &["|c006699CCCaptains Mode|r:\t\t\t\t\tA captain from each side will ban and pick heroes."]),
    ("er", &["|c006699CCExperimental Runes|r:\t\t\t\t\tA different system for spawning runes"]),
    ("cd", &["|c006699CCCaptains Draft|r:\t\t\t\t\tCaptains draft heroes from a limited pool"]),
    ("cp", &["|c006699CCCapture Point|r:\t\t\t\t\tCapture Points will appear at the 10 minute mark. The more heroes the faster the capture rate."]),
    ("zm", &["|c006699CCZoom Mode|r:\t\t\t\t\tObservers will view the game from a zoomed out state."]),
    ("so", &["|c006699CCSwitch On|r:\t\t\t\t\t\t\t\tPlayers may swap heroes by chat request."]),
    ("x", &["|c006699CCExtended|r:\t\t\t\t\t\t\t\tCaptains Draft uses a 42 hero pool and 6 bans."]),
    ("normal", &["|c006699CCNormal Mode|r:\t\t\t\tNo mode has been specified"]),
];

#[derive(Clone, Copy, Default)]
struct Roll {
    count: i64,
    ready: i64,
}

struct Vote {
    target: u8,
    accepted: BTreeSet<u8>,
}

struct Switch {
    from: u8,
    to: u8,
    accepted: BTreeSet<u8>,
}

#[derive(Default)]
pub struct State {
    activity: BTreeMap<u8, i64>,
    left_at: BTreeMap<u8, String>,
    rolls: BTreeMap<u8, Roll>,
    seed: i64,
    vote: Option<Vote>,
    switch: Option<Switch>,
    free_camera: BTreeSet<u8>,
    flagged: BTreeSet<u8>,
    weather_kind: Option<i64>,
    rolled_next: BTreeMap<u8, i64>,
}

impl ChatCommand {
    pub fn code(self) -> (u8, i32) {
        match self {
            ChatCommand::GameInfo => (0, 0),
            ChatCommand::Matchup => (1, 0),
            ChatCommand::CreepStats => (2, 0),
            ChatCommand::TeamCreepStats => (3, 0),
            ChatCommand::CreepStatsPanel(n) => (4, i32::from(n)),
            ChatCommand::ShowDeny(n) => (5, i32::from(n)),
            ChatCommand::DenyInfo => (6, 0),
            ChatCommand::Courier => (7, 0),
            ChatCommand::AutoDeliver(n) => (8, i32::from(n)),
            ChatCommand::SecretStop(n) => (9, i32::from(n)),
            ChatCommand::DoubleHold => (10, 0),
            ChatCommand::MoveSpeed => (11, 0),
            ChatCommand::Yes => (12, 0),
            ChatCommand::FreeCamera => (13, 0),
            ChatCommand::Camera(n) => (14, n),
            ChatCommand::Names(n) => (15, n),
            ChatCommand::Weather(n) => (16, n),
            ChatCommand::Music(n) => (17, n),
            ChatCommand::Share(n) => (18, n),
            ChatCommand::Unshare(n) => (19, n),
            ChatCommand::RemoveShare(n) => (20, n),
            ChatCommand::Drop(n) => (21, n),
            ChatCommand::KickAfk(n) => (22, n),
            ChatCommand::Random(n) => (23, n),
            ChatCommand::Repick => (24, 0),
            ChatCommand::RollHero => (25, 0),
            ChatCommand::SwapList => (26, 0),
            ChatCommand::Swap(n) => (27, n),
            ChatCommand::SwapAll => (28, 0),
            ChatCommand::SwapCancel => (29, 0),
            ChatCommand::SwitchList => (30, 0),
            ChatCommand::Switch(n) => (31, n),
            ChatCommand::SwitchAccept => (32, 0),
            ChatCommand::SwitchReject => (33, 0),
            ChatCommand::Roll(n) => (34, n),
            ChatCommand::ScoreDetails(n) => (35, i32::from(n)),
        }
    }

    pub fn from_code(code: u8, n: i32) -> Option<ChatCommand> {
        Some(match code {
            0 => ChatCommand::GameInfo,
            1 => ChatCommand::Matchup,
            2 => ChatCommand::CreepStats,
            3 => ChatCommand::TeamCreepStats,
            4 => ChatCommand::CreepStatsPanel(n != 0),
            5 => ChatCommand::ShowDeny(n != 0),
            6 => ChatCommand::DenyInfo,
            7 => ChatCommand::Courier,
            8 => ChatCommand::AutoDeliver(n != 0),
            9 => ChatCommand::SecretStop(n != 0),
            10 => ChatCommand::DoubleHold,
            11 => ChatCommand::MoveSpeed,
            12 => ChatCommand::Yes,
            13 => ChatCommand::FreeCamera,
            14 => ChatCommand::Camera(n),
            15 => ChatCommand::Names(n),
            16 => ChatCommand::Weather(n),
            17 => ChatCommand::Music(n),
            18 => ChatCommand::Share(n),
            19 => ChatCommand::Unshare(n),
            20 => ChatCommand::RemoveShare(n),
            21 => ChatCommand::Drop(n),
            22 => ChatCommand::KickAfk(n),
            23 => ChatCommand::Random(n),
            24 => ChatCommand::Repick,
            25 => ChatCommand::RollHero,
            26 => ChatCommand::SwapList,
            27 => ChatCommand::Swap(n),
            28 => ChatCommand::SwapAll,
            29 => ChatCommand::SwapCancel,
            30 => ChatCommand::SwitchList,
            31 => ChatCommand::Switch(n),
            32 => ChatCommand::SwitchAccept,
            33 => ChatCommand::SwitchReject,
            34 => ChatCommand::Roll(n),
            35 => ChatCommand::ScoreDetails(n != 0),
            _ => return None,
        })
    }
}

fn number(text: &str) -> i64 {
    let body = text.trim_start_matches(' ');
    let (sign, digits) = body.strip_prefix('-').map_or((1, body), |rest| (-1, rest));
    sign * digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |n, b| n.saturating_mul(10).saturating_add(i64::from(b - b'0')))
}

fn arg(n: i64) -> i32 {
    i32::try_from(n).unwrap_or(if n < 0 { i32::MIN } else { i32::MAX })
}

fn milli_number(text: &str) -> i64 {
    let whole = number(text) * 1000;
    let Some((before, after)) = text.split_once('.') else { return whole };
    let digits: Vec<i64> = after.bytes().take_while(u8::is_ascii_digit).take(3).map(|b| i64::from(b - b'0')).collect();
    let fraction = [100, 10, 1].iter().zip(&digits).map(|(scale, d)| scale * d).sum::<i64>();
    if before.contains('-') {
        whole - fraction
    } else {
        whole + fraction
    }
}

fn exact(low: &str) -> Option<ChatCommand> {
    Some(match low {
        "-gameinfo" => ChatCommand::GameInfo,
        "-matchup" | "-ma" => ChatCommand::Matchup,
        "-creepstats" | "-cs" => ChatCommand::CreepStats,
        "-csa" => ChatCommand::TeamCreepStats,
        "-cson" => ChatCommand::CreepStatsPanel(true),
        "-csoff" => ChatCommand::CreepStatsPanel(false),
        "-showdeny" => ChatCommand::ShowDeny(true),
        "-hidedeny" => ChatCommand::ShowDeny(false),
        "-denyinfo" | "-di" => ChatCommand::DenyInfo,
        "-courier" => ChatCommand::Courier,
        "-autodeliver" => ChatCommand::AutoDeliver(true),
        "-noautodeliver" => ChatCommand::AutoDeliver(false),
        "-secretstop" => ChatCommand::SecretStop(true),
        "-nosecretstop" => ChatCommand::SecretStop(false),
        "-hold" => ChatCommand::DoubleHold,
        "-ms" | "-movespeed" => ChatCommand::MoveSpeed,
        "-yes" => ChatCommand::Yes,
        "-w" => ChatCommand::FreeCamera,
        "-random" => ChatCommand::Random(0),
        "-random str" => ChatCommand::Random(1),
        "-random agi" => ChatCommand::Random(2),
        "-random int" => ChatCommand::Random(3),
        "-repick" => ChatCommand::Repick,
        "-rollhero" | "-rh" => ChatCommand::RollHero,
        "-swap" | "-swaphero" => ChatCommand::SwapList,
        "-swapall" => ChatCommand::SwapAll,
        "-swapcancel" => ChatCommand::SwapCancel,
        "-switch" => ChatCommand::SwitchList,
        "-switch accept" | "-ok" => ChatCommand::SwitchAccept,
        "-no" => ChatCommand::SwitchReject,
        _ => return None,
    })
}

fn parse_music(raw: &str) -> ChatCommand {
    let option = raw.get(7..).unwrap_or("");
    ChatCommand::Music(match option {
        "off" => 0,
        "random" => MUSIC_RANDOM,
        name => MUSIC.iter().position(|m| m.0 == name).map_or(MUSIC_UNKNOWN, |at| at as i32 + 1),
    })
}

fn parse_names(rest: &str) -> ChatCommand {
    if rest.is_empty() {
        return ChatCommand::Names(NAMES_NEXT);
    }
    let digits: String = rest.chars().take(2).collect();
    let mode = number(&digits);
    ChatCommand::Names(if (0..=2).contains(&mode) { arg(mode) } else { 0 })
}

fn parse_camera(rest: &str) -> Option<ChatCommand> {
    if rest.is_empty() {
        return None;
    }
    let value: String = rest.chars().skip(1).take(4).collect();
    Some(ChatCommand::Camera(arg(milli_number(&value))))
}

fn after(rest: &str) -> i32 {
    arg(number(rest.get(1..).unwrap_or("")))
}

pub fn action_of(raw: &str) -> Option<RuleAction> {
    if raw.eq_ignore_ascii_case("-bottle") {
        return Some(RuleAction::Setting { key: SettingKey::BottleAutoPickup, value: -1 });
    }
    parse(raw).map(RuleAction::Chat)
}

pub fn parse(raw: &str) -> Option<ChatCommand> {
    let low = raw.to_ascii_lowercase();
    if let Some(command) = exact(&low) {
        return Some(command);
    }
    if low == "-roll" || low.starts_with("-roll ") {
        return Some(ChatCommand::Roll(after(low.strip_prefix("-roll")?)));
    }
    if low.starts_with("-music") {
        return Some(parse_music(raw));
    }
    let tail = |prefix: &str| low.strip_prefix(prefix);
    if let Some(rest) = tail("-cam") {
        return parse_camera(rest);
    }
    if let Some(rest) = tail("-names") {
        return Some(parse_names(rest));
    }
    if let Some(rest) = tail("-weather") {
        let kind = rest.strip_prefix(' ')?;
        return WEATHER.iter().find(|w| w.0 == kind).map(|w| ChatCommand::Weather(w.1));
    }
    if let Some(rest) = tail("-unshare") {
        return Some(ChatCommand::Unshare(after(rest)));
    }
    if let Some(rest) = tail("-rmshare") {
        return Some(ChatCommand::RemoveShare(after(rest)));
    }
    if let Some(rest) = tail("-share") {
        return Some(ChatCommand::Share(after(rest)));
    }
    if let Some(rest) = tail("-drop") {
        return Some(ChatCommand::Drop(after(rest)));
    }
    if let Some(rest) = tail("-kickafk") {
        return Some(ChatCommand::KickAfk(after(rest)));
    }
    if let Some(rest) = tail("-switch") {
        return Some(ChatCommand::Switch(after(rest)));
    }
    tail("-swap").map(|rest| ChatCommand::Swap(arg(number(rest))))
}

fn tell(g: &mut Game, player: u8, text: &str, seconds: f64) {
    g.message(Some(player), text, seconds);
}

fn tell_all(g: &mut Game, text: &str, seconds: f64) {
    g.message(None, text, seconds);
}

pub fn touch(g: &mut Game, player: u8) {
    let now = g.ticks();
    g.r.m.chat.activity.insert(player, now);
}

fn idle_ticks(g: &Game, player: u8) -> i64 {
    g.ticks() - g.r.m.chat.activity.get(&player).copied().unwrap_or(0)
}

fn mark_left(g: &mut Game, player: u8) {
    let seconds = g.ticks() / TICKS;
    g.r.m.chat.left_at.insert(player, format!("{}:{:02}", seconds / 60, seconds % 60));
}

fn left_text(g: &Game, player: u8) -> String {
    g.r.m.chat.left_at.get(&player).map_or_else(|| " ".to_owned(), |at| format!(" {WARN}({LEFT} at {at}|r{WARN})|r"))
}

fn raw_id(player: u8) -> i64 {
    let at = i64::from(player);
    if usize::from(player) < TEAM_SLOTS {
        at + 1
    } else {
        at + 2
    }
}

fn player_of_raw(raw: i64) -> Option<u8> {
    let slots = TEAM_SLOTS as i64;
    if (1..=slots).contains(&raw) {
        return u8::try_from(raw - 1).ok();
    }
    if (slots + 2..=2 * slots + 1).contains(&raw) {
        return u8::try_from(raw - 2).ok();
    }
    None
}

fn has_left(g: &Game, player: u8) -> bool {
    g.r.m.units.left.contains(&player)
}

fn active(g: &Game, player: u8) -> bool {
    g.seat_start(player).is_some() && !g.is_computer(player) && !has_left(g, player)
}

fn side_players(g: &Game, side: i64) -> Vec<u8> {
    (0..PLAYERS).filter(|&q| g.seat_start(q).is_some() && g.team(q) == side).collect()
}

fn both_sides(g: &Game) -> Vec<u8> {
    let mut out = side_players(g, 0);
    out.extend(side_players(g, 1));
    out
}

fn at_slot(list: &[u8], index: i64) -> Option<u8> {
    let at = usize::try_from(index).ok()?.checked_sub(1).filter(|&i| i < TEAM_SLOTS)?;
    list.get(at).copied()
}

fn ally_at(g: &Game, player: u8, index: i64) -> Option<u8> {
    at_slot(&side_players(g, g.team(player)), index)
}

fn rival_at(g: &Game, player: u8, index: i64) -> Option<u8> {
    at_slot(&side_players(g, 1 - g.team(player)), index)
}

fn hero_label(g: &Game, unit: usize) -> String {
    ui_fill::hero_name(g.r.pack, &g.unit_kind(unit))
}

fn hero_name_of(g: &mut Game, player: u8) -> Option<String> {
    bounty::hero_of(g, player).map(|hero| hero_label(g, hero))
}

fn tint(player: u8) -> String {
    format!("|cff{:06x}", seat_colours::colour_of(player))
}

fn named(g: &Game, player: u8) -> String {
    format!("{}{}|r", tint(player), g.player_name(player))
}

fn coloured(g: &mut Game, viewer: u8, player: u8) -> String {
    let shown = match g.setting(viewer, "names") {
        1 => raw_id(player).to_string(),
        2 => hero_name_of(g, player).unwrap_or_else(|| "No Hero".to_owned()),
        _ => g.player_name(player),
    };
    format!("{}{shown}|r", tint(player))
}

fn names(g: &mut Game, player: u8, wanted: i32) {
    let mode = if wanted == NAMES_NEXT { (g.setting(player, "names") + 1).rem_euclid(3) } else { i64::from(wanted).clamp(0, 2) };
    g.set_setting(player, "names", mode);
    tell(g, player, NAMES_TEXT[mode as usize], 8.0);
}

fn game_info(g: &mut Game, player: u8) {
    let codes = modes::codes(g);
    let on = |code: &str| codes.iter().any(|c| c == code);
    let mut any = false;
    for (code, lines) in &GAME_INFO {
        let shown = match *code {
            "ns" | "nr" => on("ns") || on("nr"),
            "normal" => !any,
            code => on(code),
        };
        if !shown {
            continue;
        }
        any = true;
        for line in *lines {
            let text = if *code == "sh" { line.replace("%s", &coloured(g, player, HOST)) } else { (*line).to_owned() };
            tell(g, player, &text, INFO_SECONDS);
        }
    }
}

fn matchup(g: &mut Game, player: u8) {
    tell(g, player, " ", INFO_SECONDS);
    for q in side_players(g, 1 - g.team(player)) {
        if let Some(hero) = bounty::hero_of(g, q) {
            let text = format!("{} controls {} (Level {}){}", coloured(g, player, q), hero_label(g, hero), g.character_level(hero), left_text(g, q));
            tell(g, player, &text, INFO_SECONDS);
        }
    }
    tell(g, player, " ", INFO_SECONDS);
}

fn stats_line(g: &mut Game, player: u8) -> String {
    let hero = bounty::hero_of(g, player);
    let count = |key: &str| hero.map_or(0, |h| g.counter(h, key));
    format!("Creeps Killed: {} Creeps Denied: {} Neutrals Killed: {}", count("st_creep"), count("st_deny"), count("st_neutral"))
}

fn creep_stats(g: &mut Game, player: u8) {
    let text = format!("\t{}", stats_line(g, player));
    tell(g, player, &text, STATS_SECONDS);
}

fn team_creep_stats(g: &mut Game, player: u8) {
    for q in side_players(g, g.team(player)) {
        let text = format!("\t{}: {}", coloured(g, player, q), stats_line(g, q));
        tell(g, player, &text, STATS_SECONDS);
    }
}

fn double_hold(g: &mut Game, player: u8) {
    let on = g.setting(player, "doublehold") != 1;
    g.set_setting(player, "doublehold", i64::from(on));
    let text = if on { "Double Hold feature turned |c0000FF00ON|r" } else { "Double Hold feature turned |c00FF0000OFF|r" };
    tell(g, player, text, 10.0);
}

fn camera_distance(g: &mut Game, player: u8, zoom_q16: i64) {
    g.ui_event(CAMERA_DISTANCE_EVENT, Some(player), zoom_q16, 0, "");
}

fn camera(g: &mut Game, player: u8, value_milli: i64) {
    if value_milli <= 0 {
        camera_distance(g, player, WHOLE);
        tell(g, player, "Incorrect multiplier, camera changed to default.", 10.0);
    } else if value_milli < CAMERA_MULTIPLIER_LIMIT {
        camera_distance(g, player, WHOLE * 1000 / value_milli);
    } else if CAMERA_RANGE.contains(&value_milli) {
        camera_distance(g, player, WHOLE * CAMERA_DEFAULT * 1000 / value_milli);
    } else {
        tell(g, player, "Incorrect camera distance.", 10.0);
    }
}

fn free_camera(g: &mut Game, player: u8) {
    let free = g.r.m.chat.free_camera.insert(player);
    if !free {
        g.r.m.chat.free_camera.remove(&player);
    }
    g.ui_event(CAMERA_LOCK_EVENT, Some(player), i64::from(!free), 0, "");
    if free {
        camera_distance(g, player, WHOLE);
    }
}

fn move_speed(g: &mut Game, player: u8) {
    let bear_owner = match g.r.pack {
        Pack::Moba => "lone_druid",
        Pack::Bota => "gondola",
    };
    let points = g.rule("speed_point_q16").max(1);
    let units = g.units(Some(player));
    let mut lines = Vec::new();
    for &hero in units.iter().filter(|&&u| g.is_hero(u)) {
        let line = |unit: usize| format!("{} movespeed is {}", hero_label(g, unit), (2 * i64::from(effective_speed(g.w, unit)) + points).div_euclid(2 * points));
        lines.push(line(hero));
        if g.unit_kind(hero) == bear_owner {
            lines.extend(units.iter().filter(|&&u| g.unit_kind(u).contains("spirit_bear")).map(|&u| line(u)));
        }
    }
    if lines.is_empty() {
        lines.push("No Hero is selected".to_owned());
    }
    for line in lines {
        tell(g, player, &line, 10.0);
    }
}

fn roll_weather(g: &mut Game) {
    let kind = g.random(WEATHER_KINDS) + 1;
    g.r.m.chat.weather_kind = Some(kind);
    for q in 0..PLAYERS {
        if g.seat_start(q).is_some() && g.setting(q, "weather") == WEATHER_RANDOM {
            g.set_setting(q, "weather_kind", kind);
        }
    }
}

fn weather(g: &mut Game, player: u8, mode: i64) {
    if !(0..=WEATHER_RANDOM).contains(&mode) {
        return;
    }
    let kind = match g.r.m.chat.weather_kind {
        Some(kind) => kind,
        None => {
            let kind = g.random(WEATHER_KINDS) + 1;
            g.r.m.chat.weather_kind = Some(kind);
            g.timer(WEATHER_TIMER, WEATHER_SECONDS, Some(WEATHER_SECONDS), roll_weather);
            kind
        }
    };
    g.set_setting(player, "weather", mode);
    if mode == WEATHER_RANDOM {
        g.set_setting(player, "weather_kind", kind);
    }
}

fn music(g: &mut Game, player: u8, track: i32) {
    let tracks = MUSIC.len() as i64;
    let chosen = match i64::from(track) {
        n if (0..=tracks).contains(&n) => n,
        n if n == i64::from(MUSIC_RANDOM) => g.random(tracks) + 1,
        _ => {
            tell(g, player, "Command is used by typing -music theme. Where theme is one of the following: ", 10.0);
            let list: Vec<&str> = ["off", "random"].into_iter().chain(MUSIC.iter().map(|m| m.0)).collect();
            tell(g, player, &list.join(", "), 10.0);
            return;
        }
    };
    g.set_setting(player, "music", chosen);
}

fn share_target(g: &Game, player: u8, id: i32) -> Option<u8> {
    ally_at(g, player, i64::from(id)).filter(|&target| target != player)
}

fn set_grant(g: &mut Game, owner: u8, to: u8, on: bool) {
    let grants = g.r.m.units.shared.entry(owner).or_default();
    if on {
        grants.insert(to);
    } else {
        grants.remove(&to);
    }
    g.set_setting(owner, &format!("share{}", raw_id(to)), i64::from(on));
}

fn share(g: &mut Game, player: u8, id: i32, on: bool) {
    let Some(target) = share_target(g, player, id) else { return };
    set_grant(g, player, target, on);
    let what = if on { "|c006699CC Shared unit control with " } else { "|c006699CC Took unit control away from " };
    let text = format!("{what}{}|r ", coloured(g, player, target));
    tell(g, player, &text, 15.0);
}

fn remove_share(g: &mut Game, player: u8, id: i32) {
    if let Some(target) = share_target(g, player, id) {
        set_grant(g, target, player, false);
    }
}

fn kick(g: &mut Game, target: u8) {
    mark_left(g, target);
    leave::give_up(g, target);
}

fn vote_expired(g: &mut Game) {
    if g.r.m.chat.vote.take().is_some() {
        tell_all(g, "|c00ff0303Kick time has expired without enough votes.", 20.0);
    }
}

fn left_tag(g: &Game, player: u8) -> String {
    if has_left(g, player) {
        return format!("{WARN}[{LEFT}]|r");
    }
    String::new()
}

fn held_text(g: &mut Game, player: u8) -> String {
    hero_name_of(g, player).map_or_else(String::new, |hero| format!(" ({hero})"))
}

fn kick_candidates(g: &mut Game, player: u8) -> Vec<String> {
    let mut lines = Vec::new();
    for side in [0usize, 1] {
        for (slot, q) in side_players(g, side as i64).into_iter().take(TEAM_SLOTS).enumerate() {
            if q != HOST {
                let id = slot + 1 + side * TEAM_SLOTS;
                lines.push(format!("Type{PICK} -drop {id}|r to kick {}{}|r {}", coloured(g, player, q), held_text(g, q), left_tag(g, q)));
            }
        }
        if side == 0 {
            lines.push(" ".to_owned());
        }
    }
    lines
}

fn drop_player(g: &mut Game, player: u8, id: i32) {
    if player != HOST {
        return tell(g, player, "Only the host (Player 1) can kick players!", 30.0);
    }
    if g.r.m.chat.vote.is_some() {
        return tell(g, player, "There is already a kickrequest running. You need to wait till it has ended.", 30.0);
    }
    let (id, slots) = (i64::from(id), TEAM_SLOTS as i64);
    let target = if id > slots { at_slot(&side_players(g, 1), id - slots) } else { at_slot(&side_players(g, 0), id) };
    let Some(target) = target.filter(|&q| q != HOST) else {
        tell(g, player, "You have to choose a valid player: ", 10.0);
        tell(g, player, " ", 10.0);
        for line in kick_candidates(g, player) {
            tell(g, player, &line, 15.0);
        }
        return;
    };
    let text = format!(
        "{} has requested to kick player: {}{}.|r Type |c006699CC-yes|r to accept.",
        named(g, HOST),
        tint(target),
        g.player_name(target)
    );
    tell_all(g, &text, 20.0);
    g.r.m.chat.vote = Some(Vote { target, accepted: BTreeSet::from([HOST, target]) });
    g.timer(KICK_TIMER, VOTE_SECONDS, None, vote_expired);
}

fn yes(g: &mut Game, player: u8) {
    if g.seat_start(player).is_none() {
        return;
    }
    let Some(vote) = g.r.m.chat.vote.as_mut() else { return };
    if !vote.accepted.insert(player) {
        return;
    }
    let (target, votes) = (vote.target, vote.accepted.len() - 2);
    let text = format!("{} accepted the request. ({votes}/{KICK_VOTES_NEEDED})", named(g, player));
    tell_all(g, &text, 10.0);
    if votes >= KICK_VOTES_NEEDED {
        g.r.m.chat.vote = None;
        g.cancel_timer(KICK_TIMER);
        kick(g, target);
        let text = format!("{WARN}{} has been removed from the game.|r", g.player_name(target));
        tell_all(g, &text, 30.0);
    }
}

fn kick_afk(g: &mut Game, player: u8, id: i32) {
    let target = player_of_raw(i64::from(id)).filter(|q| g.r.m.chat.flagged.contains(q));
    let Some(target) = target else {
        for q in both_sides(g) {
            let idle = idle_ticks(g, q);
            if active(g, q) && idle > AFK_TICKS && g.r.m.chat.flagged.insert(q) {
                let minutes = idle as f64 / (TICKS * 60) as f64;
                let text = format!("{} has been afk for more than {minutes:.3} minutes", coloured(g, player, q));
                tell(g, player, &text, AFK_SECONDS);
                let text = format!("You may type {ASK}-kickafk {} |r to boot this player from the game", raw_id(q));
                tell(g, player, &text, AFK_SECONDS);
                tell(g, player, " ", AFK_SECONDS);
            }
        }
        return tell(g, player, " ", AFK_SECONDS);
    };
    if active(g, target) && g.team(player) == g.team(target) {
        tell(g, target, &format!("{WARN}has been booted for being afk too long!|r"), 3600.0);
        kick(g, target);
        let text = format!("{WARN}{} has been booted for being afk too long!|r", g.player_name(target));
        tell_all(g, &text, 30.0);
    }
}

fn repick(g: &mut Game, player: u8) {
    if modes::has(g, "nr") {
        tell(g, player, "Repicking has been disabled by the host", 10.0);
    } else if bounty::hero_of(g, player).is_some() {
        tell(g, player, "Too late to repick", 10.0);
    }
}

fn roster(g: &Game) -> Vec<String> {
    let cat = &g.w.cat;
    let playable = |k: usize| cat.unit_ext.get(k).is_some_and(|e| e.player_controlled && !e.form);
    cat.units.iter().enumerate().filter(|&(k, unit)| playable(k) && !cat.name(unit.model).is_empty()).map(|(_, unit)| cat.name(unit.name).to_owned()).collect()
}

fn roll_hero(g: &mut Game, player: u8) {
    let now = g.ticks();
    if g.r.m.chat.rolled_next.get(&player).is_some_and(|&at| at > now) {
        return tell(g, player, SPAM, 10.0);
    }
    g.r.m.chat.rolled_next.insert(player, now + ROLL_GAP_TICKS);
    let kinds = roster(g);
    if kinds.is_empty() {
        return;
    }
    let at = usize::try_from(g.random(kinds.len() as i64)).unwrap_or(0);
    let text = format!("You randomly rolled {}", ui_fill::hero_name(g.r.pack, kinds.get(at).map_or("", String::as_str)));
    tell(g, player, &text, 10.0);
}

fn swap(g: &mut Game, player: u8) {
    if modes::has(g, "ns") {
        return tell(g, player, "-swaphero has been disabled.", 10.0);
    }
    let lives = bounty::hero_of(g, player).is_some_and(|hero| g.alive(hero));
    let text = if lives { "Too late to use -swaphero." } else { "You must have a living hero in order to swap with someone." };
    tell(g, player, text, 10.0);
}

fn active_humans(g: &Game) -> Vec<u8> {
    both_sides(g).into_iter().filter(|&q| active(g, q)).collect()
}

fn switch_expired(g: &mut Game) {
    if g.r.m.chat.switch.take().is_some() {
        tell_all(g, &format!("{WARN}Switch time has expired without enough votes|r"), SWITCH_SECONDS);
    }
}

fn take_switch(g: &mut Game) -> Option<Switch> {
    let switch = g.r.m.chat.switch.take()?;
    g.cancel_timer(SWITCH_TIMER);
    Some(switch)
}

fn finish_switch(g: &mut Game) {
    let Some(Switch { from, to, .. }) = take_switch(g) else { return };
    let (team_from, team_to) = (g.team(from), g.team(to));
    g.set_team(from, team_to);
    g.set_team(to, team_from);
    let text = format!(
        "{PICK}The switch process between|r {} {PICK}and|r {} {PICK}has been completed successfully|r",
        coloured(g, from, from),
        coloured(g, from, to)
    );
    tell_all(g, " ", SWITCH_SECONDS);
    tell_all(g, &text, SWITCH_SECONDS);
    tell_all(g, " ", SWITCH_SECONDS);
}

fn switch_list(g: &mut Game, player: u8) {
    for index in 1..=TEAM_SLOTS as i64 {
        if let Some(q) = rival_at(g, player, index) {
            let text = format!("Type{PICK} -switch {index}|r to switch with {}{}|r {}", coloured(g, player, q), held_text(g, q), left_tag(g, q));
            tell(g, player, &text, 15.0);
        }
    }
}

fn request_switch(g: &mut Game, player: u8, target: u8) {
    g.r.m.chat.switch = Some(Switch { from: player, to: target, accepted: BTreeSet::from([player]) });
    g.timer(SWITCH_TIMER, VOTE_SECONDS, None, switch_expired);
    let (own, other) = (coloured(g, player, player), coloured(g, player, target));
    let ask = format!("{PICK}Type|r {WARN}-switch accept|r {PICK}or|r {WARN}-ok|r {PICK}to allow|r {own} {PICK}to switch with|r {other}");
    let veto = format!("{PICK}If you want veto this, type |r{WARN}-no|r");
    for q in active_humans(g) {
        if q != player {
            tell(g, q, &ask, SWITCH_SECONDS);
            tell(g, q, &veto, SWITCH_SECONDS);
        }
    }
    tell(g, player, &format!("{PICK}You have requested to switch places with|r {other}"), SWITCH_SECONDS);
}

fn accept_switch(g: &mut Game, player: u8) {
    if !g.r.m.chat.switch.as_mut().is_some_and(|s| s.accepted.insert(player)) {
        return;
    }
    let humans = active_humans(g);
    let total = humans.len();
    let accepted = g.r.m.chat.switch.as_ref().map_or(0, |s| humans.iter().filter(|&q| s.accepted.contains(q)).count());
    let text = format!("{}{PICK} has accepted the switch offer|r ({accepted}/{total})", coloured(g, player, player));
    tell_all(g, &text, SWITCH_SECONDS);
    if total - accepted < 2 && accepted >= total / 2 && (total != 2 || accepted > 1) {
        finish_switch(g);
    }
}

fn switch_command(g: &mut Game, player: u8, command: ChatCommand) {
    if !modes::has(g, "so") {
        return tell(g, player, "-switch has been disabled for this game.", 10.0);
    }
    let running = g.r.m.chat.switch.is_some();
    match command {
        ChatCommand::SwitchAccept if running => accept_switch(g, player),
        ChatCommand::SwitchReject if running => {
            take_switch(g);
            let text = format!("{} {WARN}has rejected the switch offer.", coloured(g, player, player));
            tell_all(g, &text, SWITCH_SECONDS);
        }
        ChatCommand::SwitchList if !running => switch_list(g, player),
        ChatCommand::Switch(index) if !running => {
            if let Some(target) = rival_at(g, player, i64::from(index)) {
                request_switch(g, player, target);
            }
        }
        _ => {}
    }
}

fn roll(g: &mut Game, player: u8, wanted: i64) {
    let now = g.ticks();
    let mut held = g.r.m.chat.rolls.get(&player).copied().unwrap_or_default();
    if held.ready > now {
        return tell(g, player, SPAM, 10.0);
    }
    held.ready = now + ROLL_GAP_TICKS;
    held.count += 1;
    g.r.m.chat.rolls.insert(player, held);
    if held.count > ROLL_USES {
        return tell(g, player, ROLLS_SPENT, 10.0);
    }
    let top = if wanted == 0 { ROLL_DEFAULT } else { wanted };
    if !(1..=ROLL_MAX).contains(&top) {
        return tell(g, player, ROLL_RANGE, 10.0);
    }
    let state = &mut g.r.m.chat;
    state.seed = (state.seed * 1_103_515_245 + 12_345 + now + i64::from(player)).rem_euclid(ROLL_MODULUS);
    let value = 1 + state.seed % top;
    tell_all(g, &format!("{} has rolled {value} out of {top}", seat_colours::name_of(player)), 5.0);
}

pub fn say(g: &mut Game, player: u8, text: &str) {
    touch(g, player);
    tell_all(g, &format!("{}: {text}", seat_colours::name_of(player)), TALK_SECONDS);
}

pub fn command(g: &mut Game, player: u8, command: ChatCommand) {
    match command {
        ChatCommand::GameInfo => game_info(g, player),
        ChatCommand::Matchup => matchup(g, player),
        ChatCommand::CreepStats => creep_stats(g, player),
        ChatCommand::TeamCreepStats => team_creep_stats(g, player),
        ChatCommand::CreepStatsPanel(on) => {
            g.set_setting(player, "creepstats", i64::from(on));
            g.set_setting(player, "showdeny", i64::from(on));
        }
        ChatCommand::ShowDeny(on) => g.set_setting(player, "showdeny", i64::from(on)),
        ChatCommand::DenyInfo => {
            tell(g, player, &format!("{NOTICE}-di functionality is on by default. Use -cson and -csoff to toggle it on and off.|r"), 2.0);
        }
        ChatCommand::Courier | ChatCommand::AutoDeliver(_) => {}
        ChatCommand::SecretStop(on) => g.set_setting(player, "secretstop", i64::from(on)),
        ChatCommand::DoubleHold => double_hold(g, player),
        ChatCommand::MoveSpeed => move_speed(g, player),
        ChatCommand::Yes => yes(g, player),
        ChatCommand::FreeCamera => free_camera(g, player),
        ChatCommand::Camera(milli) => camera(g, player, i64::from(milli)),
        ChatCommand::Names(mode) => names(g, player, mode),
        ChatCommand::Weather(mode) => weather(g, player, i64::from(mode)),
        ChatCommand::Music(track) => music(g, player, track),
        ChatCommand::Share(id) => share(g, player, id, true),
        ChatCommand::Unshare(id) => share(g, player, id, false),
        ChatCommand::RemoveShare(id) => remove_share(g, player, id),
        ChatCommand::Drop(id) => drop_player(g, player, id),
        ChatCommand::KickAfk(id) => kick_afk(g, player, id),
        ChatCommand::Random(_) => tell(g, player, "You cannot be assigned a random hero.", 10.0),
        ChatCommand::Repick => repick(g, player),
        ChatCommand::RollHero => roll_hero(g, player),
        ChatCommand::SwapList | ChatCommand::SwapAll | ChatCommand::SwapCancel | ChatCommand::Swap(_) => swap(g, player),
        ChatCommand::SwitchList | ChatCommand::Switch(_) | ChatCommand::SwitchAccept | ChatCommand::SwitchReject => switch_command(g, player, command),
        ChatCommand::Roll(top) => roll(g, player, i64::from(top)),
        ChatCommand::ScoreDetails(open) => scoreboard::refresh(g, open, player),
    }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    match action {
        RuleAction::PeerLeft { player } => mark_left(g, *player),
        RuleAction::Chat(typed) => {
            touch(g, player);
            command(g, player, *typed);
        }
        _ => touch(g, player),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::{self, fixture};

    fn heard(g: &mut Game) -> Vec<(Option<u8>, String)> {
        std::mem::take(&mut g.r.out)
            .into_iter()
            .filter_map(|out| match out {
                Out::Message { to, text, .. } => Some((to, text)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_typed_bottle_command_toggles_the_rune_pickup_setting() {
        assert!(matches!(action_of("-Bottle"), Some(RuleAction::Setting { key: SettingKey::BottleAutoPickup, value: -1 })));
        assert!(matches!(action_of("-ma"), Some(RuleAction::Chat(ChatCommand::Matchup))));
        assert!(action_of("-nothing").is_none());
    }

    #[test]
    fn typed_commands_read_as_their_command_and_argument() {
        assert_eq!(parse("-CS"), Some(ChatCommand::CreepStats));
        assert_eq!(parse("-names"), Some(ChatCommand::Names(NAMES_NEXT)));
        assert_eq!(parse("-names 2"), Some(ChatCommand::Names(2)));
        assert_eq!(parse("-names 7"), Some(ChatCommand::Names(0)));
        assert_eq!(parse("-cam 1.25"), Some(ChatCommand::Camera(1250)));
        assert_eq!(parse("-cam 2000"), Some(ChatCommand::Camera(2_000_000)));
        assert_eq!(parse("-cam"), None);
        assert_eq!(parse("-weather rain"), Some(ChatCommand::Weather(2)));
        assert_eq!(parse("-weather fog"), None);
        assert_eq!(parse("-music orc2"), Some(ChatCommand::Music(8)));
        assert_eq!(parse("-music polka"), Some(ChatCommand::Music(MUSIC_UNKNOWN)));
        assert_eq!(parse("-unshare 3"), Some(ChatCommand::Unshare(3)));
        assert_eq!(parse("-switch accept"), Some(ChatCommand::SwitchAccept));
        assert_eq!(parse("-switch 4"), Some(ChatCommand::Switch(4)));
        assert_eq!(parse("-swap 2"), Some(ChatCommand::Swap(2)));
        assert_eq!(parse("-roll"), Some(ChatCommand::Roll(0)));
        assert_eq!(parse("-roll 6"), Some(ChatCommand::Roll(6)));
        assert_eq!(parse("-nonsense"), None);
    }

    #[test]
    fn every_command_code_reads_back_as_the_same_command() {
        let known: Vec<ChatCommand> = (0..=u8::MAX).filter_map(|code| ChatCommand::from_code(code, 1)).collect();
        assert_eq!(known.len(), 36);
        for command in known {
            let (code, n) = command.code();
            assert_eq!(ChatCommand::from_code(code, n), Some(command));
        }
    }

    #[test]
    fn a_roll_needs_a_second_between_uses_and_a_range_up_to_two_thousand() {
        let (mut w, mut r) = fixture::world(&[]);
        let g = &mut Game { w: &mut w, r: &mut r };
        command(g, 0, ChatCommand::Roll(6));
        command(g, 0, ChatCommand::Roll(6));
        command(g, 1, ChatCommand::Roll(2001));
        let said = heard(g);
        assert!(said[0].0.is_none() && said[0].1.starts_with("Player 1 has rolled ") && said[0].1.ends_with(" out of 6"), "{said:?}");
        assert_eq!(said[1], (Some(0), SPAM.to_owned()));
        assert_eq!(said[2], (Some(1), "Roll value must be between 1 and 2000".to_owned()));
    }

    #[test]
    fn creep_stats_read_the_heros_counters() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        stats::add(g, hero, "st_creep", 9);
        stats::add(g, hero, "st_deny", 4);
        command(g, 0, ChatCommand::CreepStats);
        assert_eq!(heard(g), [(Some(0), "\tCreeps Killed: 9 Creeps Denied: 4 Neutrals Killed: 0".to_owned())]);
    }

    #[test]
    fn a_player_shares_control_with_an_ally_and_takes_it_back() {
        let (mut w, mut r) = fixture::world(&[0, 2]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let allies = side_players(g, g.team(0));
        let (at, &ally) = allies.iter().enumerate().find(|a| *a.1 != 0).expect("an ally");
        command(g, 0, ChatCommand::Share(at as i32 + 1));
        assert!(g.r.m.units.shared[&0].contains(&ally));
        command(g, 0, ChatCommand::Unshare(at as i32 + 1));
        assert!(!g.r.m.units.shared[&0].contains(&ally));
    }

    #[test]
    fn four_votes_beside_the_host_and_the_target_kick_a_player() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        command(g, 1, ChatCommand::Drop(1));
        assert!(g.r.m.chat.vote.is_none());
        command(g, 0, ChatCommand::Drop(6));
        let target = g.r.m.chat.vote.as_ref().map(|v| v.target).expect("a vote runs");
        let voters: Vec<u8> = both_sides(g).into_iter().filter(|&q| q != HOST && q != target).take(KICK_VOTES_NEEDED).collect();
        for (at, &q) in voters.iter().enumerate() {
            assert!(g.r.m.chat.vote.is_some(), "after {at} votes");
            command(g, q, ChatCommand::Yes);
            command(g, q, ChatCommand::Yes);
        }
        assert!(g.r.m.chat.vote.is_none());
        assert!(g.r.m.chat.left_at.contains_key(&target));
        assert!(heard(g).iter().any(|m| m.1.contains("(4/4)")));
    }

    #[test]
    fn an_accepted_switch_exchanges_the_teams_when_the_mode_allows_it() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        command(g, 0, ChatCommand::Switch(1));
        assert!(g.r.m.chat.switch.is_none());
        modes::set_codes(g, &["so"]).expect("a supported mode");
        let before = (g.team(0), g.team(1));
        command(g, 0, ChatCommand::Switch(1));
        assert!(g.r.m.chat.switch.is_some());
        for q in active_humans(g) {
            command(g, q, ChatCommand::SwitchAccept);
        }
        assert!(g.r.m.chat.switch.is_none());
        crate::games::moba::dispatch::apply_queued(g);
        assert_eq!((g.team(0), g.team(1)), (before.1, before.0));
    }

    #[test]
    fn a_camera_multiplier_and_a_camera_distance_both_become_a_zoom() {
        let (mut w, mut r) = fixture::world(&[]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for milli in [2000, 3_000_000, 0, 5_000_000] {
            command(g, 0, ChatCommand::Camera(milli));
        }
        let zooms: Vec<i64> = g
            .r
            .out
            .iter()
            .filter_map(|out| match out {
                Out::Event { name, x, .. } if name == CAMERA_DISTANCE_EVENT => Some(*x),
                _ => None,
            })
            .collect();
        assert_eq!(zooms, [WHOLE / 2, WHOLE * 1650 / 3000, WHOLE]);
    }

    #[test]
    fn hero_movement_speed_and_a_missing_hero_are_reported() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        command(g, 0, ChatCommand::MoveSpeed);
        command(g, 15, ChatCommand::MoveSpeed);
        let said = heard(g);
        assert!(said[0].1.contains(" movespeed is "));
        assert_eq!(said.last(), Some(&(Some(15), "No Hero is selected".to_owned())));
    }
}
