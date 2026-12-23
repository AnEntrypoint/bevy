#![recursion_limit = "512"]

use bevy::asset::io::AssetSourceId;
use bevy::asset::{AssetMetaCheck, AssetPlugin};
use bevy::prelude::*;
use bevy::window::{Window, WindowPlugin, WindowResolution};
use jayzee_engine::adapter::load_native;
use jayzee_engine::world::EngineWorld;
use bevy_jayzee::games::moba::live::MobaEngine;
use bevy_jayzee::games::moba::rules::Pack;
use bevy_jayzee::net::frames::WireOrder;
use bevy_jayzee::shell::seam::{ACT_ATTACK, ACT_BUY};
use bevy_jayzee::shell::controls;
use bevy_jayzee::shell::plugin::Outbox;
use bevy_jayzee::net::transport::{Loopback, Net, PeerChange, Transport};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use bevy_jayzee::shell::hud::{FILL_RECT, HudPlugin, HudText, START_RECT, remove_rect};
use bevy_jayzee::shell::lobby::Lobby;
use bevy_jayzee::shell::controls::Selection;
use bevy_jayzee::shell::match_view::{BoardArea, LOCAL_PLAYER, LocalSeat, MatchViewPlugin, Outcome, map_bounds, visible_units};
use bevy_jayzee::shell::chat_view::Notices;
use bevy_jayzee::shell::panels::{GOOD, InviteLink, PageRequest, Span, query_with_game};
use bevy_jayzee::shell::lobby::Action;
use bevy_jayzee::shell::plugin::{AppState, EngineMaker, HashCheck, Incarnation, KnownHost, LOCAL_PEER, LobbyNet, Replay, ShellPlugin, SimPaused};
use bevy_jayzee::shell::seam::{Engine, EngineHandle, MAX_SEATS};
use bevy_jayzee::shell::whole_files::{game_files, AskAgainPlugin, Tries};
use wasm_bindgen::prelude::*;

mod catch_up;
#[cfg(feature = "planet")]
mod environment;
mod frame_split;
mod models;
mod pack_sum;
mod page_state;
#[cfg(feature = "planet")]
mod planet_worker;
mod scene;
#[cfg(feature = "gpu")]
mod shader_warm;
#[allow(dead_code)]
#[path = "../../wasm-rts/src/terrain.rs"]
mod terrain;

const MAX_UNITS: usize = 1024;
const PAGE_STATE_EVERY: Duration = Duration::from_millis(100);
const UNWATCHED_PAGE_STATE_EVERY: Duration = Duration::from_secs(2);
const BROADCAST: u32 = u32::MAX;
const UNRELIABLE: u32 = 0x8000_0000;
const REPLAY_FILE: &str = "match.replay";
const COPIED: &str = "Invite link copied";
const COPIED_SECONDS: f32 = 3.0;

struct PackFiles {
    image: Vec<u8>,
    rules: String,
}

static PACK_FILES: OnceLock<PackFiles> = OnceLock::new();
static OUTGOING: Mutex<Vec<(u32, u32, Vec<u8>)>> = Mutex::new(Vec::new());
static INCOMING: Mutex<Vec<(u32, Vec<u8>)>> = Mutex::new(Vec::new());
static KNOWN_HOST: AtomicU32 = AtomicU32::new(0);
static INVITE_OFFERED: AtomicBool = AtomicBool::new(false);
static INVITE_AREA: Mutex<Option<Rect>> = Mutex::new(None);
static PEER_CHANGES: Mutex<Vec<PeerChange>> = Mutex::new(Vec::new());
static PAGE_ACTIONS: Mutex<Vec<PageAction>> = Mutex::new(Vec::new());

enum PageAction {
    Act(Action),
    Typed(String),
    InviteCopied,
}

struct PageTransport;

impl Transport for PageTransport {
    fn send_all(&mut self, bytes: &[u8]) {
        OUTGOING.lock().expect("outgoing queue").push((BROADCAST, 0, bytes.to_vec()));
    }

    fn send_to(&mut self, peer: u32, bytes: &[u8]) {
        OUTGOING.lock().expect("outgoing queue").push((peer, 0, bytes.to_vec()));
    }

    fn send_unreliable(&mut self, peer: u32, bytes: &[u8]) {
        OUTGOING.lock().expect("outgoing queue").push((peer, UNRELIABLE, bytes.to_vec()));
    }

    fn changes(&mut self) -> Vec<PeerChange> {
        std::mem::take(&mut *PEER_CHANGES.lock().expect("peer changes"))
    }

    fn drain(&mut self) -> Vec<(u32, Vec<u8>)> {
        std::mem::take(&mut *INCOMING.lock().expect("incoming queue"))
    }
}

fn sum_built_with(pack: Pack) -> &'static str {
    match pack {
        Pack::Moba => env!("MOBA_PACK_SUM"),
        Pack::Bota => env!("BOTA_PACK_SUM"),
    }
}

#[wasm_bindgen]
pub fn load_pack(game: &str, image: Vec<u8>, rules: String) -> Result<(), JsValue> {
    let pack = Pack::named(game).ok_or_else(|| JsValue::from_str(&format!("there is no game called {game}")))?;
    if pack_sum::of(&image, rules.as_bytes()) != sum_built_with(pack) {
        return Err(JsValue::from_str(&format!("the {} files do not belong to this version of the page", pack.title())));
    }
    PACK_FILES.set(PackFiles { image, rules }).map_err(|_| JsValue::from_str("this page has already loaded its game"))
}

fn load_world() -> Result<EngineWorld, String> {
    let files = PACK_FILES.get().ok_or("the page started before its game was loaded")?;
    load_native(&files.image, &files.rules, MAX_UNITS)
}

#[wasm_bindgen]
pub fn set_render_hidden(hidden: bool) {
    bevy::render::view::window::RENDER_HIDDEN.store(hidden, std::sync::atomic::Ordering::Relaxed);
}

#[wasm_bindgen]
pub fn net_take() -> Vec<u8> {
    let mut packed = Vec::new();
    for (peer, delivery, bytes) in std::mem::take(&mut *OUTGOING.lock().expect("outgoing queue")) {
        packed.extend_from_slice(&peer.to_le_bytes());
        packed.extend_from_slice(&(bytes.len() as u32 | delivery).to_le_bytes());
        packed.extend_from_slice(&bytes);
    }
    packed
}

#[wasm_bindgen]
pub fn net_put(peer: u32, bytes: &[u8]) {
    INCOMING.lock().expect("incoming queue").push((peer, bytes.to_vec()));
}

#[wasm_bindgen]
pub fn net_remember_host(peer: u32) {
    KNOWN_HOST.store(peer, Ordering::Relaxed);
}

#[wasm_bindgen]
pub fn net_host() -> u32 {
    KNOWN_HOST.load(Ordering::Relaxed)
}

fn publish_known_host(known: Res<KnownHost>) {
    if known.is_changed() {
        KNOWN_HOST.store(known.0.unwrap_or(0), Ordering::Relaxed);
    }
}

#[wasm_bindgen]
pub fn net_peer(peer: u32, open: bool) {
    INCOMING.lock().expect("incoming queue").retain(|(from, _)| *from != peer);
    PEER_CHANGES.lock().expect("peer changes").push(if open { PeerChange::Open(peer) } else { PeerChange::Closed(peer) });
}

#[wasm_bindgen]
pub fn lobby_action(kind: u8, arg: u8) -> Result<(), JsValue> {
    let bytes = if matches!(kind, 2 | 4 | 9) { vec![kind] } else { vec![kind, arg] };
    let action = Action::decode(&bytes).map_err(JsValue::from_str)?;
    PAGE_ACTIONS.lock().expect("page actions").push(PageAction::Act(action));
    Ok(())
}

#[wasm_bindgen]
pub fn lobby_typed(text: String) {
    PAGE_ACTIONS.lock().expect("page actions").push(PageAction::Typed(text));
}

#[wasm_bindgen]
pub fn offer_invite() {
    INVITE_OFFERED.store(true, Ordering::Relaxed);
}

#[wasm_bindgen]
pub fn invite_at(x: f32, y: f32) -> bool {
    INVITE_AREA.lock().expect("invite area").is_some_and(|area| area.contains(Vec2::new(x, y)))
}

#[wasm_bindgen]
pub fn invite_copied() {
    PAGE_ACTIONS.lock().expect("page actions").push(PageAction::InviteCopied);
}

fn publish_invite_area(invite: Res<InviteLink>) {
    if invite.is_changed() {
        *INVITE_AREA.lock().expect("invite area") = invite.area;
    }
}

fn apply_page_actions(mut lobby: ResMut<Lobby>, mut notices: ResMut<Notices>) {
    for asked in std::mem::take(&mut *PAGE_ACTIONS.lock().expect("page actions")) {
        let action = match asked {
            PageAction::Act(action) => action,
            PageAction::InviteCopied => {
                notices.lines.retain(|line| line.spans.first().is_none_or(|span| span.text != COPIED));
                notices.say(vec![Span { text: COPIED.to_owned(), colour: GOOD }], COPIED_SECONDS);
                continue;
            }
            PageAction::Typed(text) => {
                let refused = lobby.typed(LOCAL_PEER, &text).err().unwrap_or("");
                if let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) {
                    let _ = body.dataset().set("lobbyTypedError", refused);
                }
                continue;
            }
        };
        if let Action::Claim(seat) = action {
            if !lobby.is_server() {
                lobby.local_seat = Some(seat);
            }
        }
        let _ = lobby.act(LOCAL_PEER, action);
    }
}

fn seat_kinds(lobby: &Lobby) -> String {
    lobby
        .seats
        .iter()
        .map(|seat| match seat.kind {
            bevy_jayzee::shell::seam::SeatKind::Empty => '0',
            bevy_jayzee::shell::seam::SeatKind::Human => 'H',
            bevy_jayzee::shell::seam::SeatKind::Bot => 'B',
        })
        .collect()
}

fn page_state_due(time: Res<Time<Real>>, mut last: Local<Option<Duration>>) -> bool {
    let now = time.elapsed();
    let waited = last.map_or(Duration::MAX, |last| now.saturating_sub(last));
    if waited < PAGE_STATE_EVERY || (waited < UNWATCHED_PAGE_STATE_EVERY && !page_state::watched()) {
        return false;
    }
    *last = Some(now);
    true
}

fn apply_script(mut engine: ResMut<EngineHandle>, mut outbox: ResMut<Outbox>, seat: Res<LocalSeat>) {
    let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) else { return };
    let dataset = body.dataset();
    if dataset.get("attack").as_deref() == Some("1") && dataset.get("attacked").is_none() {
        let local = engine.0.team_of(seat.0);
        let mine: Vec<_> = engine.0.view(seat.0);
        let hero = mine.iter().max_by_key(|u| u.hp).map(|u| (u.id, u.x, u.y));
        let foes: Vec<_> = (0..bevy_jayzee::shell::seam::MAX_SEATS as u8).filter(|&p| engine.0.team_of(p) != local).flat_map(|p| engine.0.view(p)).collect();
        if let Some((unit, x, y)) = hero {
            if let Some(foe) = foes.iter().min_by_key(|f| (f.x - x).pow(2) + (f.y - y).pow(2)) {
                outbox.0.push(WireOrder { player: seat.0, cmd: ACT_ATTACK, unit, x: 0, y: 0, aux: foe.id as i32 });
                let _ = dataset.set("attackedUnit", &unit.to_string());
                let _ = dataset.set("attackTarget", &foe.id.to_string());
            }
        }
        let _ = dataset.set("attacked", "1");
    }
    if let Some(target) = dataset.get("walkTo").filter(|value| !value.is_empty()) {
        if dataset.get("walked").as_deref() != Some(target.as_str()) {
            let hero = status_value(&engine.0.status(seat.0), "hero").and_then(|h| h.parse::<u32>().ok());
            if let (Some(unit), Some((x, y))) = (hero, parse_point(&target)) {
                outbox.0.push(WireOrder { player: seat.0, cmd: controls::MOVE, unit, x, y, aux: 0 });
            }
            let _ = dataset.set("walked", &target);
        }
    }
    if let Some(item) = dataset.get("buyItem").filter(|value| !value.is_empty()) {
        if dataset.get("bought").as_deref() != Some(item.as_str()) {
            let status = engine.0.status(seat.0);
            let hero = status_value(&status, "hero").and_then(|h| h.parse::<u32>().ok());
            let index_text = item.split(':').next().unwrap_or("").to_owned();
            let in_reach = status_value(&status, "shop").is_some_and(|shop| shop.split(',').any(|entry| entry.split(':').next() == Some(index_text.as_str())));
            if let (Some(unit), Ok(index), true) = (hero, index_text.parse::<i32>(), in_reach) {
                outbox.0.push(WireOrder { player: seat.0, cmd: ACT_BUY, unit, x: 0, y: 0, aux: index });
                let _ = dataset.set("bought", &item);
            }
        }
    }
    if dataset.get("retire").as_deref() == Some("1") && dataset.get("retired").is_none() {
        let local = engine.0.team_of(seat.0);
        engine.0.retire_other_teams(local);
        let _ = dataset.set("retired", "1");
    }
}

fn apply_pause(mut paused: ResMut<SimPaused>) {
    let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) else { return };
    paused.0 = body.dataset().get("pause").as_deref() == Some("1");
}

fn answer_page_request(mut request: ResMut<PageRequest>, replay: Res<Replay>) {
    if *request == PageRequest::default() {
        return;
    }
    let asked = std::mem::take(&mut *request);
    if asked.save_replay {
        if let Err(error) = download(REPLAY_FILE, &replay.0) {
            warn!("the replay was not saved: {error:?}");
        }
    }
    if let Some(pack) = asked.other_game {
        if let Err(error) = open_game(pack) {
            warn!("the page did not open {}: {error:?}", pack.title());
        }
        return;
    }
    if asked.play_again || asked.new_game {
        if let Some(Err(error)) = web_sys::window().map(|window| window.location().reload()) {
            warn!("the page did not reload: {error:?}");
        }
    }
}

fn open_game(pack: Pack) -> Result<(), JsValue> {
    let location = web_sys::window().ok_or("no window")?.location();
    location.set_search(&query_with_game(&location.search()?, pack))
}

fn download(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let document = web_sys::window().and_then(|window| window.document()).ok_or("no document")?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let link: web_sys::HtmlAnchorElement = document.create_element("a")?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    web_sys::Url::revoke_object_url(&url)
}

fn status_value<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status.split(';').find_map(|part| part.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')))
}

fn parse_point(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn rect_json(name: &str, r: [f32; 4]) -> String {
    format!("\"{name}\":[{},{},{},{}]", r[0], r[1], r[2], r[3])
}

fn publish_status(
    buttons: Query<(), Or<(With<bevy_jayzee::shell::hud::FillButton>, With<bevy_jayzee::shell::hud::StartButton>, With<bevy_jayzee::shell::hud::RemoveBotButton>)>>,
    cameras: Query<(), With<Camera>>,
    texts: Query<&Text, With<HudText>>,
    labels: Query<&Text>,
    engine: Option<Res<EngineHandle>>,
    state: Option<Res<State<AppState>>>,
    selection: Option<Res<Selection>>,
    outcome: Option<Res<Outcome>>,
    network: (Option<Res<HashCheck>>, Option<Res<Lobby>>, Option<Res<LobbyNet>>),
    (seat, area): (Res<LocalSeat>, Res<BoardArea>),
) {
    let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) else { return };
    let dataset = body.dataset();
    let _ = dataset.set("uiButtons", &buttons.iter().count().to_string());
    let _ = dataset.set("cameras", &cameras.iter().count().to_string());
    let hud: Vec<String> = texts.iter().map(|t| t.0.clone()).collect();
    let _ = dataset.set("hudText", &hud.join("|"));
    let all: Vec<String> = labels.iter().map(|t| t.0.clone()).collect();
    let _ = dataset.set("labels", &all.join("|"));
    let rects = [rect_json("fill", FILL_RECT), rect_json("start", START_RECT), rect_json("map", area.rect)];
    let remove: Vec<String> = (0..MAX_SEATS).map(|s| rect_json(&format!("remove{s}"), remove_rect(s))).collect();
    let _ = dataset.set("rects", &format!("{{{},{},{},{}}}", rects[0], rects[1], rects[2], remove.join(",")));
    if let Some(sel) = selection {
        let _ = dataset.set("selected", &sel.0.len().to_string());
        let _ = dataset.set("selectedIds", &sel.0.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(","));
    }
    let outcome_word = match outcome.and_then(|o| o.0) { Some(true) => "win", Some(false) => "lose", None => "" };
    let _ = dataset.set("outcome", outcome_word);
    let _ = dataset.set("localSeat", &seat.0.to_string());
    if let Some(engine) = &engine {
        let _ = dataset.set("status", &engine.0.status(seat.0));
    }
    let (check, lobby, lobby_net) = network;
    if let Some(check) = check {
        let _ = dataset.set("hashChecked", &check.checked.to_string());
        let _ = dataset.set("hashMismatches", &check.mismatches.to_string());
        let _ = dataset.set("ordersRefused", &check.refused.to_string());
        let _ = dataset.set("netError", check.last_error.as_deref().unwrap_or(""));
    }
    if let Some(lobby) = lobby {
        let _ = dataset.set("lobbySeats", &seat_kinds(&lobby));
        let _ = dataset.set("lobbyStarted", if lobby.started { "1" } else { "0" });
        let _ = dataset.set("lobbyServer", if lobby.is_server() { "1" } else { "0" });
    }
    if let Some(lobby_net) = lobby_net {
        let _ = dataset.set("lobbyRefused", &lobby_net.refused.to_string());
        let _ = dataset.set("lobbyError", lobby_net.last_error.as_deref().unwrap_or(""));
    }
    if let Some(state) = state {
        let _ = dataset.set("appState", &format!("{:?}", state.get()));
    }
    if let Some(engine) = engine {
        let _ = dataset.set("tick", &engine.0.tick_number().to_string());
        {
            let b = map_bounds(engine.0.as_ref());
            let _ = dataset.set("bounds", &format!("{},{},{},{}", b[0], b[1], b[2], b[3]));
        }
        if dataset.get("flags").is_none() {
            let t = engine.0.terrain();
            let cells: String = t.flags.iter().map(|f| if f & jayzee_engine::grid::SOLID != 0 { '1' } else { '0' }).collect();
            let _ = dataset.set("flags", &format!("{};{};{}", t.w, t.h, cells));
        }
        let vis = visible_units(engine.0.as_ref());
        let local: Vec<String> = vis.iter().filter(|u| u.owner == seat.0).map(|u| { let o = engine.0.order_of(u.id); format!("{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}", u.id, u.x, u.y, u.hp, u8::from(!engine.0.is_mobile(u.id)), u.kind, o.map_or(255, |o| o.kind), o.map_or(0, |o| o.tx), o.map_or(0, |o| o.ty), o.map_or(0, |o| u8::from(o.routed)), o.map_or(0, |o| u8::from(o.attacking)), o.map_or(0, |o| u8::from(o.blocked))) }).collect();
        let _ = dataset.set("localUnits", &local.join(";"));
        let all: Vec<String> = vis.iter().map(|u| format!("{}:{}:{}:{}:{}:{}:{}", u.id, u.x, u.y, u.hp, u.owner, u8::from(engine.0.is_structure(u.id)), u8::from(engine.0.is_visible(seat.0, u.id)))).collect();
        let _ = dataset.set("allUnits", &all.join(";"));
    }
}

fn server_lobby() -> Result<Lobby, JsValue> {
    let mut lobby = Lobby::server();
    lobby.act(LOCAL_PEER, Action::Claim(LOCAL_PLAYER)).map_err(JsValue::from_str)?;
    lobby.local_seat = Some(LOCAL_PLAYER);
    lobby.mark_world_ready();
    Ok(lobby)
}

#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    run(server_lobby()?, Net(Box::new(Loopback::default())))
}

#[wasm_bindgen]
pub fn start_networked(role: &str) -> Result<(), JsValue> {
    let lobby = if role == "host" { server_lobby()? } else { Lobby::joiner() };
    run(lobby, Net(Box::new(PageTransport)))
}

fn second_engine() -> Option<Box<dyn Engine>> {
    Some(Box::new(MobaEngine::new(load_world().ok()?)))
}

fn run(lobby: Lobby, net: Net) -> Result<(), JsValue> {
    let world = load_world().map_err(|e| JsValue::from_str(&e))?;
    let source = scene::SceneSource::of(&world);
    let kits = page_state::requested().then(|| page_state::Kits::of(&world));
    #[cfg(feature = "planet")]
    let cells = (world.grid.w, world.grid.h);
    let engine = MobaEngine::new(world);
    let mut app = App::new();
    let tries = Tries::default();
    app.register_asset_source(AssetSourceId::Default, game_files(&tries));
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { meta_check: AssetMetaCheck::Never, ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "bevy-jayzee".to_string(),
                    canvas: Some("#bevy-canvas".to_string()),
                    fit_canvas_to_parent: true,
                    resolution: WindowResolution::new(1280, 720),
                    ..default()
                }),
                ..default()
            })
            .set(bevy::pbr::PbrPlugin { optional_effects: cfg!(not(feature = "gpu")), add_default_deferred_lighting_plugin: cfg!(not(feature = "gpu")), ..default() }),
    )
        .insert_resource(EngineHandle(Box::new(engine)))
        .insert_resource(EngineMaker(Box::new(second_engine)))
        .insert_resource(Incarnation(js_sys::Date::now() as u64))
        .insert_resource(KnownHost(Some(net_host()).filter(|&peer| peer != 0)))
        .insert_resource(InviteLink { offered: INVITE_OFFERED.load(Ordering::Relaxed), area: None })
        .insert_resource(source)
        .insert_resource(net)
        .insert_resource(lobby)
        .add_plugins((ShellPlugin, HudPlugin, MatchViewPlugin, AskAgainPlugin(tries), models::ModelPlugin, scene::ScenePlugin, frame_split::FrameSplitPlugin))
        .add_systems(Update, (apply_page_actions, (apply_pause, apply_script, publish_status).chain().run_if(page_state_due), publish_known_host, publish_invite_area, answer_page_request).chain());
    #[cfg(all(feature = "gpu", not(feature = "planet")))]
    app.add_plugins(shader_warm::ShaderWarmPlugin { keys: shader_warm::BARE_MAP_KEYS });
    #[cfg(feature = "planet")]
    {
        let environment = environment::EnvironmentPlugin::around(cells);
        app.add_plugins(shader_warm::ShaderWarmPlugin { keys: if environment.is_some() { shader_warm::PLANET_MAP_KEYS } else { shader_warm::BARE_MAP_KEYS } });
        if let Some(environment) = environment {
            app.add_plugins(environment);
        }
    }
    if let Some(kits) = kits {
        app.insert_resource(kits).add_plugins(page_state::PageStatePlugin);
    }
    app.run();
    Ok(())
}
