use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::image::{Image, ImageSampler};
use bevy::input::keyboard::KeyboardFocusLost;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

use super::chat_view::{coloured, Notices, PLAIN_COLOUR};
use super::controls::{self, courier_key, letter_of, resolve_key, Aimed, Controls, Facts, Intent, KeyAction, Mods, NextClick, Route, Routes, Seen, Selection, DRAG_SLOP_CELLS, DRAG_SLOP_PX};
use super::fx_view::{OrderMarks, Projector};
use super::hud::SelectionText;
use super::panels::{PanelState, UiHover};
use super::pick3d::{SceneCamera, ScenePick};
use super::ping_wheel::{kind_of, Opener, PingWheel, Wheel, WHEEL_KEYS};
use super::plugin::{playing, AppState, GameOut, HashCheck, MatchTerrain, Outbox};
use super::seam::{Engine, EngineHandle, HudView, Order, OutEvent, Terrain, UnitView, ACT_ATTACK, MAX_SEATS, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};
use super::scene_math::{clamp_distance, CAMERA_DISTANCE};
use crate::games::moba::action::{self, RuleAction};
use crate::games::moba::chat::CAMERA_DISTANCE_EVENT;
use crate::games::moba::post_view::team_name;
use crate::net::frames::WireOrder;
use jayzee_engine::fixed::{from_int, ONE};

pub const MAP: [f32; 4] = [340.0, 16.0, 924.0, 688.0];
pub const LOCAL_PLAYER: u8 = 0;
pub const OBSERVER_SEAT: u8 = MAX_SEATS as u8;
const MINIMAP_SIZE: f32 = 224.0;
const MINIMAP_MARGIN: f32 = 8.0;
const UNIT_SIZE: f32 = 8.0;
const SELECTED_SIZE: f32 = 12.0;
const MINIMAP_SCALE: f32 = 0.5;
const PICK_RADIUS: f32 = 9.0;
const DRAG_THRESHOLD: f32 = 5.0;
const HUD_TICKS: u32 = 4;
const REFUSED_MODES_SECONDS: f32 = 12.0;
const WAYPOINT_REACH: usize = 48;
const BOARD_LAYER: i32 = 10;
const DRAG_LAYER: i32 = 40;
const BOARD_KEY: KeyCode = KeyCode::KeyO;
const BANNER_LAYER: i32 = 30;

#[derive(Component)]
pub struct UnitMarker;

#[derive(Component)]
pub struct MapTerrain;

#[derive(Component)]
pub struct DragRect;

#[derive(Component)]
struct ViewFrame;

#[derive(Component)]
pub struct OverBanner;

#[derive(Resource, Default, Clone, Copy)]
pub struct MapBounds(pub [f32; 4]);

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BoardArea {
    pub rect: [f32; 4],
    pub full: bool,
}

impl Default for BoardArea {
    fn default() -> Self {
        BoardArea { rect: minimap_rect(1280.0, 720.0), full: false }
    }
}

pub fn minimap_rect(width: f32, height: f32) -> [f32; 4] {
    [width - MINIMAP_SIZE - MINIMAP_MARGIN, height - MINIMAP_SIZE - MINIMAP_MARGIN, MINIMAP_SIZE, MINIMAP_SIZE]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PressPlace {
    Board,
    World(f32, f32),
}

#[derive(Resource, Default)]
pub struct Press {
    left: Option<(Vec2, PressPlace, Mods)>,
    right: Option<(Vec2, Mods)>,
}

#[derive(Resource, Default, Clone, Copy)]
pub struct Outcome(pub Option<bool>);

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalSeat(pub u8);

impl Default for LocalSeat {
    fn default() -> Self {
        LocalSeat(LOCAL_PLAYER)
    }
}

#[derive(Resource, Default)]
pub struct LatestHud(pub HudView);

#[derive(Resource, Default)]
pub struct SeenUnits {
    pub units: Vec<Seen>,
    pub kinds: BTreeMap<String, u8>,
    seated: [usize; 2],
    tick: Option<u32>,
}

#[derive(Resource, Default)]
pub struct Intents(pub Vec<Intent>);

#[derive(Resource, Default)]
struct Markers {
    root: Option<Entity>,
    entities: Vec<Entity>,
    drawn: Vec<Option<Marker>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Marker {
    left: f32,
    top: f32,
    size: f32,
    colour: Color,
}

#[derive(SystemParam)]
pub struct Sight<'w> {
    pub engine: Res<'w, EngineHandle>,
    pub seat: Res<'w, LocalSeat>,
    pub latest: Res<'w, LatestHud>,
    pub seen: Res<'w, SeenUnits>,
}

impl Sight<'_> {
    pub fn facts(&self) -> Facts<'_> {
        Facts { seat: self.seat.0, tick: self.engine.0.tick_number(), hud: &self.latest.0, seen: &self.seen.units }
    }
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShellSet {
    Watch,
    Input,
    Apply,
    Draw,
}

impl LocalSeat {
    pub fn observes(&self) -> bool {
        usize::from(self.0) >= MAX_SEATS
    }

    fn near_side(&self) -> u8 {
        if self.observes() { LOCAL_PLAYER } else { self.0 }
    }
}

fn sync_local_seat(lobby: Res<super::lobby::Lobby>, mut seat: ResMut<LocalSeat>) {
    seat.set_if_neq(LocalSeat(lobby.local_seat.unwrap_or(OBSERVER_SEAT)));
}

pub struct MatchViewPlugin;

impl Plugin for MatchViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapBounds>()
            .init_resource::<BoardArea>()
            .init_resource::<Routes>()
            .init_resource::<Press>()
            .init_resource::<PingWheel>()
            .init_resource::<Outcome>()
            .init_resource::<LocalSeat>()
            .init_resource::<LatestHud>()
            .init_resource::<SeenUnits>()
            .init_resource::<Intents>()
            .init_resource::<Markers>()
            .init_resource::<Controls>()
            .init_resource::<ScenePick>()
            .init_resource::<SceneCamera>()
            .add_plugins(super::fx_view::FxViewPlugin)
            .configure_sets(Update, (ShellSet::Watch, ShellSet::Input, ShellSet::Apply, ShellSet::Draw).chain())
            .init_resource::<super::ground::GroundPlan>()
            .add_systems(Startup, (super::ground::load_textures, super::ground::plan_early))
            .add_systems(OnEnter(AppState::Match), (sync_local_seat, draft_on_start, super::ground::plan_for_match, spawn_terrain, centre_on_start).chain().after(super::plugin::keep_match_terrain))
            .add_systems(Update, (super::ground::work_on_ground, super::ground::show_board.run_if(resource_exists::<super::ground::TerrainImage>)).chain())
            .add_systems(OnEnter(AppState::Over), (spawn_banner, end_input))
            .add_systems(Update, (sync_local_seat, place_board, watch_engine).chain().in_set(ShellSet::Watch).run_if(playing))
            .add_systems(Update, (mouse_input, keyboard_input, step_controls).chain().in_set(ShellSet::Input).run_if(in_state(AppState::Match)))
            .add_systems(Update, (apply_intents, advance_routes, zoom_on_command, check_outcome.run_if(in_state(AppState::Match))).chain().in_set(ShellSet::Apply).run_if(playing))
            .add_systems(Update, (draw_board, draw_view_frame, draw_units, draw_drag, refresh_selection_text).chain().in_set(ShellSet::Draw).run_if(playing));
    }
}

pub fn map_bounds(engine: &dyn Engine) -> [f32; 4] {
    bounds_of_size(engine.map_size())
}

fn bounds_of(t: &Terrain) -> [f32; 4] {
    bounds_of_size((t.w, t.h))
}

fn bounds_of_size((w, h): (usize, usize)) -> [f32; 4] {
    if w > 0 && h > 0 {
        return [0.0, 0.0, w as f32, h as f32];
    }
    [0.0, 0.0, 1.0, 1.0]
}

pub fn visible_units(engine: &dyn Engine) -> Vec<UnitView> {
    let mut seen = BTreeMap::new();
    for p in 0..MAX_SEATS as u8 {
        for u in engine.view(p) {
            seen.entry(u.id).or_insert(u);
        }
    }
    seen.into_values().collect()
}

pub fn board(area: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let aspect = (b[2] - b[0]).max(1.0) / (b[3] - b[1]).max(1.0);
    let (w, h) = if aspect * area[3] > area[2] { (area[2], area[2] / aspect) } else { (area[3] * aspect, area[3]) };
    [area[0] + (area[2] - w) / 2.0, area[1] + (area[3] - h) / 2.0, w, h]
}

pub fn screen_of(area: [f32; 4], b: [f32; 4], x: f32, y: f32) -> (f32, f32) {
    let r = board(area, b);
    let sx = r[0] + (x - b[0]) / (b[2] - b[0]).max(1.0) * r[2];
    let sy = r[1] + (y - b[1]) / (b[3] - b[1]).max(1.0) * r[3];
    (sx.clamp(r[0] + UNIT_SIZE / 2.0, r[0] + r[2] - UNIT_SIZE / 2.0), sy.clamp(r[1] + UNIT_SIZE / 2.0, r[1] + r[3] - UNIT_SIZE / 2.0))
}

pub fn point_of(area: [f32; 4], b: [f32; 4], sx: f32, sy: f32) -> (f32, f32) {
    let r = board(area, b);
    (b[0] + (sx - r[0]) / r[2] * (b[2] - b[0]).max(1.0), b[1] + (sy - r[1]) / r[3] * (b[3] - b[1]).max(1.0))
}

pub fn inside_map(area: [f32; 4], b: [f32; 4], p: Vec2) -> bool {
    let r = board(area, b);
    p.x >= r[0] && p.x <= r[0] + r[2] && p.y >= r[1] && p.y <= r[1] + r[3]
}

fn is_open(t: &Terrain, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && (x as usize) < t.w && (y as usize) < t.h && t.flags.get(y as usize * t.w + x as usize).copied().unwrap_or(0) & jayzee_engine::grid::SOLID == 0
}

pub fn walkable_near(t: &Terrain, cx: i32, cy: i32) -> Option<(i32, i32)> {
    for r in 0..=6i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) == r && is_open(t, cx + dx, cy + dy) {
                    return Some((cx + dx, cy + dy));
                }
            }
        }
    }
    None
}

pub fn around_structures(engine: &dyn Engine, terrain: &Terrain) -> Terrain {
    let mut flags = terrain.flags.clone();
    for unit in engine.scene_units().iter().filter(|unit| engine.is_structure(unit.id)) {
        let (cx, cy) = (unit.x.floor() as i32, unit.y.floor() as i32);
        for (x, y) in (cy - 1..=cy + 1).flat_map(|y| (cx - 1..=cx + 1).map(move |x| (x, y))) {
            if is_open(terrain, x, y) {
                flags[y as usize * terrain.w + x as usize] |= jayzee_engine::grid::BLOCKED;
            }
        }
    }
    Terrain { w: terrain.w, h: terrain.h, flags, ..Default::default() }
}

const UNSEEN: u32 = u32::MAX;

struct Flood {
    w: i32,
    previous: Vec<u32>,
    queue: VecDeque<(i32, i32)>,
}

impl Flood {
    fn from(t: &Terrain, start: (i32, i32)) -> Flood {
        let mut flood = Flood { w: t.w as i32, previous: vec![UNSEEN; t.w * t.h], queue: VecDeque::new() };
        let at = flood.index(start);
        flood.previous[at] = at as u32;
        flood.queue.push_back(start);
        flood
    }

    fn index(&self, cell: (i32, i32)) -> usize {
        (cell.1 * self.w + cell.0) as usize
    }

    fn spread(&mut self, t: &Terrain, from: (i32, i32)) {
        let origin = self.index(from) as u32;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (from.0 + dx, from.1 + dy);
            if !is_open(t, next.0, next.1) {
                continue;
            }
            let at = self.index(next);
            if self.previous[at] == UNSEEN {
                self.previous[at] = origin;
                self.queue.push_back(next);
            }
        }
    }
}

pub fn nearest_reachable(t: &Terrain, from: (i32, i32), target: (i32, i32)) -> Option<(i32, i32)> {
    if !is_open(t, from.0, from.1) {
        return None;
    }
    let mut flood = Flood::from(t, from);
    let mut best = from;
    let dist2 = |c: (i32, i32)| i64::from(c.0 - target.0).pow(2) + i64::from(c.1 - target.1).pow(2);
    while let Some(c) = flood.queue.pop_front() {
        if dist2(c) < dist2(best) {
            best = c;
        }
        flood.spread(t, c);
    }
    Some(best)
}

pub fn order_target(cell: (i32, i32)) -> (i32, i32) {
    (from_int(cell.0), from_int(cell.1))
}

pub fn cell_centre_fixed(cell: (i32, i32)) -> (i32, i32) {
    (from_int(cell.0) + ONE / 2, from_int(cell.1) + ONE / 2)
}

pub fn open_path(t: &Terrain, from: (i32, i32), to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
    if !is_open(t, from.0, from.1) || !is_open(t, to.0, to.1) {
        return None;
    }
    let mut flood = Flood::from(t, from);
    while let Some(c) = flood.queue.pop_front() {
        if c == to {
            break;
        }
        flood.spread(t, c);
    }
    if flood.previous[flood.index(to)] == UNSEEN {
        return None;
    }
    let mut path = Vec::new();
    let mut c = to;
    while c != from {
        path.push(c);
        let before = flood.previous[flood.index(c)] as i32;
        c = (before % flood.w, before / flood.w);
    }
    path.reverse();
    Some(path)
}

fn clear_line(t: &Terrain, a: (i32, i32), b: (i32, i32)) -> bool {
    let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2;
    (0..=steps).all(|i| {
        let along = |p: i32, q: i32| if steps == 0 { p } else { p + ((q - p) * i * 2 + steps * (q - p).signum()) / (steps * 2) };
        let (x, y) = (along(a.0, b.0), along(a.1, b.1));
        (-1..=1).all(|dy| (-1..=1).all(|dx| is_open(t, x + dx, y + dy)))
    })
}

pub fn waypoints(t: &Terrain, from: (i32, i32), path: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut kept = Vec::new();
    let mut anchor = from;
    let mut at = 0;
    while at < path.len() {
        let mut reach = at;
        while reach + 1 < path.len() && reach - at < WAYPOINT_REACH && clear_line(t, anchor, path[reach + 1]) {
            reach += 1;
        }
        anchor = path[reach];
        kept.push(anchor);
        at = reach + 1;
    }
    kept
}

pub fn walk_points(t: &Terrain, from: (i32, i32), x: f32, y: f32) -> Vec<(i32, i32)> {
    let wanted = (x.floor() as i32, y.floor() as i32);
    let exact = (controls::fixed(x), controls::fixed(y));
    let goal = walkable_near(t, wanted.0, wanted.1).filter(|&g| from == g || open_path(t, from, g).is_some()).or_else(|| nearest_reachable(t, from, wanted));
    let Some(goal) = goal else { return vec![exact] };
    let last = if goal == wanted { exact } else { cell_centre_fixed(goal) };
    let Some(path) = open_path(t, from, goal) else { return vec![last] };
    let mut points: Vec<(i32, i32)> = waypoints(t, from, &path).into_iter().map(cell_centre_fixed).collect();
    points.pop();
    points.push(last);
    points
}

fn wire(order: &Order) -> WireOrder {
    WireOrder { player: order.player, cmd: order.kind, unit: order.unit, x: order.x, y: order.y, aux: order.aux }
}

fn player_color(seat: u8, player: u8) -> Color {
    if player == seat { Color::srgb(0.3, 0.95, 0.45) } else { Color::srgb(0.95, 0.35, 0.3) }
}

fn draft_on_start(mut engine: ResMut<EngineHandle>, lobby: Res<super::lobby::Lobby>, mut check: ResMut<HashCheck>, mut notices: ResMut<Notices>) {
    if let Err(why) = lobby.open_engine(engine.0.as_mut()) {
        let text = format!("The game modes were refused: {why}");
        notices.say(coloured(&text, PLAIN_COLOUR), REFUSED_MODES_SECONDS);
        check.last_error = Some(text);
    }
}

fn spawn_terrain(mut commands: Commands, terrain: Res<MatchTerrain>, plan: Res<super::ground::GroundPlan>, area: Res<BoardArea>, mut images: ResMut<Assets<Image>>, mut bounds: ResMut<MapBounds>, mut markers: ResMut<Markers>) {
    bounds.0 = bounds_of(&terrain.0);
    if terrain.0.w == 0 || terrain.0.h == 0 {
        return;
    }
    let baked = plan.board.is_some();
    let handle = plan.board.clone().unwrap_or_else(|| images.add(terrain_image(&terrain.0)));
    commands.insert_resource(super::ground::TerrainImage { handle: handle.clone(), baked });
    let root = commands.spawn((MapTerrain, ImageNode::new(handle), board_node(board(area.rect, bounds.0)), GlobalZIndex(BOARD_LAYER))).id();
    *markers = Markers { root: Some(root), ..Default::default() };
}

fn board_node(r: [f32; 4]) -> Node {
    Node { position_type: PositionType::Absolute, left: Val::Px(r[0]), top: Val::Px(r[1]), width: Val::Px(r[2]), height: Val::Px(r[3]), ..default() }
}

pub fn terrain_image(t: &Terrain) -> Image {
    let (w, h) = (t.w.max(1), t.h.max(1));
    let mut data = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let flag = t.flags.get(i).copied().unwrap_or(0);
        let height = t.heights.get(i).copied().unwrap_or(0);
        let shade = 70 + (u16::from(height) * 110 / 255) as u8;
        let rgb = if flag & jayzee_engine::grid::SOLID != 0 { [36, 38, 46] } else { [shade / 2, shade, shade / 3] };
        data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let mut image = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn place_board(windows: Query<&Window, With<PrimaryWindow>>, keys: Res<ButtonInput<KeyCode>>, panels: Res<PanelState>, latest: Res<LatestHud>, mut area: ResMut<BoardArea>) {
    let hero = latest.0.hero.as_ref();
    let claimed = hero.is_some_and(|h| h.abilities.iter().any(|a| Some(a.key.to_ascii_lowercase()) == letter_of(BOARD_KEY)));
    let toggled = keys.just_pressed(BOARD_KEY) && !panels.typing() && !claimed;
    let full = area.full != toggled;
    let Ok(window) = windows.single() else { return };
    let rect = if full { MAP } else { minimap_rect(window.width(), window.height()) };
    area.set_if_neq(BoardArea { rect, full });
}

fn watch_engine(engine: Res<EngineHandle>, seat: Res<LocalSeat>, controls: Res<Controls>, mut panels: ResMut<PanelState>, mut latest: ResMut<LatestHud>, mut seen: ResMut<SeenUnits>) {
    let tick = engine.0.tick_number();
    if seen.tick == Some(tick) && !seat.is_changed() {
        return;
    }
    let first = seen.tick.is_none();
    let SeenUnits { units, kinds, seated, tick: last } = &mut *seen;
    *last = Some(tick);
    let team = engine.0.team_of(seat.near_side());
    units.clear();
    *seated = [0; 2];
    for unit in engine.0.scene_units() {
        let hostile = usize::from(unit.owner) >= MAX_SEATS || engine.0.team_of(unit.owner) != team;
        if usize::from(unit.owner) < MAX_SEATS {
            seated[usize::from(hostile)] += 1;
        }
        if hostile && !engine.0.is_visible(seat.0, unit.id) {
            continue;
        }
        let kind = match kinds.get(unit.model) {
            Some(&kind) => kind,
            None => {
                let kind = u8::try_from(kinds.len()).unwrap_or(u8::MAX);
                kinds.insert(unit.model.to_owned(), kind);
                kind
            }
        };
        units.push(Seen { id: unit.id, x: unit.x, y: unit.y, owner: unit.owner, hostile, deniable: engine.0.is_deniable(seat.0, unit.id), mobile: engine.0.is_mobile(unit.id), kind, hp: unit.hp, hp_max: unit.hp_max });
    }
    units.sort_by_key(|u| u.id);
    if first || tick % HUD_TICKS == 0 || controls.has_pending() || panels.dirty || seat.is_changed() {
        panels.dirty = false;
        latest.0 = engine.0.hud(seat.0);
    }
}

fn centre_on_start(engine: Res<EngineHandle>, seat: Res<LocalSeat>, mut camera: ResMut<SceneCamera>, mut intents: ResMut<Intents>) {
    intents.0.clear();
    if seat.observes() {
        let [left, top, right, bottom] = map_bounds(engine.0.as_ref());
        return aim_camera(&mut camera, (left + right) / 2.0, (top + bottom) / 2.0);
    }
    let units = engine.0.scene_units();
    let mine = |mobile: bool| units.iter().find(|u| u.owner == seat.0 && engine.0.is_mobile(u.id) == mobile);
    if let Some(at) = mine(true).or_else(|| mine(false)) {
        aim_camera(&mut camera, at.x, at.y);
    }
}

const CTRL_KEYS: [KeyCode; 4] = [KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight];
const SHIFT_KEYS: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
const ALT_KEYS: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::AltRight];

fn mods_of(keys: &ButtonInput<KeyCode>) -> Mods {
    Mods { ctrl: keys.any_pressed(CTRL_KEYS), shift: keys.any_pressed(SHIFT_KEYS), alt: keys.any_pressed(ALT_KEYS) }
}

fn mods_in_frame(keys: &ButtonInput<KeyCode>) -> Mods {
    let held = mods_of(keys);
    Mods { ctrl: held.ctrl || keys.any_just_released(CTRL_KEYS), shift: held.shift || keys.any_just_released(SHIFT_KEYS), alt: held.alt || keys.any_just_released(ALT_KEYS) }
}

fn fixed_wide(cells: f32) -> i64 {
    i64::from(controls::fixed(cells))
}

fn ping_at(at: Aimed, kind: u8) -> Intent {
    Intent::Rule(RuleAction::Ping { kind, x: fixed_wide(at.x), y: fixed_wide(at.y) })
}

#[derive(SystemParam)]
struct Pointer<'w, 's> {
    buttons: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    hover: Res<'w, UiHover>,
    pick: Res<'w, ScenePick>,
    projector: Projector<'w, 's>,
    bounds: Res<'w, MapBounds>,
    area: Res<'w, BoardArea>,
}

impl Pointer<'_, '_> {
    fn cursor(&self) -> Option<Vec2> {
        self.windows.single().ok()?.cursor_position()
    }

    fn on_board(&self, cursor: Vec2) -> bool {
        inside_map(self.area.rect, self.bounds.0, cursor)
    }

    fn aimed(&self) -> Option<Aimed> {
        let cursor = self.cursor()?;
        if self.on_board(cursor) {
            let (x, y) = point_of(self.area.rect, self.bounds.0, cursor.x, cursor.y);
            return Some(Aimed { x, y, unit: None });
        }
        scene_cursor(&self.pick)
    }

    fn on_screen(&self, unit: &Seen) -> bool {
        let Ok(window) = self.windows.single() else { return false };
        self.projector.pixel(unit.x, unit.y, 0.0).is_some_and(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= window.width() && p.y <= window.height())
    }
}

fn mouse_input(
    pointer: Pointer,
    sight: Sight,
    mut focus_lost: MessageReader<KeyboardFocusLost>,
    mut camera: ResMut<SceneCamera>,
    mut controls: ResMut<Controls>,
    mut selection: ResMut<Selection>,
    mut intents: ResMut<Intents>,
    mut press: ResMut<Press>,
    mut wheel: ResMut<PingWheel>,
) {
    if focus_lost.read().count() > 0 {
        wheel.set_if_neq(PingWheel(None));
    }
    let Some(cursor) = pointer.cursor() else { return };
    let now = mods_in_frame(&pointer.keys);
    let on_board = pointer.on_board(cursor);
    let facts = sight.facts();
    let out = &mut intents.0;
    if pointer.buttons.just_pressed(MouseButton::Left) {
        press.left = if on_board {
            Some((cursor, PressPlace::Board, now))
        } else if pointer.hover.0 {
            None
        } else {
            let at = scene_cursor(&pointer.pick);
            let pings = now.alt || now.ctrl;
            if let Some(at) = at.filter(|_| pings) {
                wheel.0 = Some(Wheel::new(cursor, Opener::Press { at, mods: now }));
            }
            at.filter(|_| !pings).map(|at| (cursor, PressPlace::World(at.x, at.y), now))
        };
    }
    if pointer.buttons.just_pressed(MouseButton::Right) {
        press.right = (on_board || !pointer.hover.0).then_some((cursor, now));
    }
    if pointer.buttons.just_released(MouseButton::Right) {
        if let (Some((start, mods)), Some(at)) = (press.right.take(), pointer.aimed()) {
            if start.distance(cursor) <= DRAG_SLOP_PX {
                controls.right_click(&facts, &selection, at, mods.shift, out);
            }
        }
    }
    let held = pointer.buttons.pressed(MouseButton::Left);
    if let Some(open) = wheel.0 {
        if let Opener::Press { at, mods } = open.opener {
            if !held {
                out.push(ping_at(at, open.kind_at(cursor).unwrap_or_else(|| kind_of(mods))));
            }
            wheel.set_if_neq(PingWheel(held.then(|| open.lit_by(cursor))));
        }
    }
    let Some((start, place, mods)) = press.left else { return };
    let aiming = controls.armed.is_some() || controls.next != NextClick::None;
    match place {
        PressPlace::Board => {
            let (x, y) = point_of(pointer.area.rect, pointer.bounds.0, cursor.x, cursor.y);
            let at = Aimed { x, y, unit: None };
            let steering = !pointer.area.full && !aiming && !mods.alt;
            if held {
                if steering && on_board {
                    aim_camera(&mut camera, x, y);
                }
                return;
            }
            press.left = None;
            if steering || (!on_board && !pointer.area.full) {
                return;
            }
            if mods.alt {
                out.push(ping_at(at, kind_of(mods)));
            } else if aiming {
                controls.left_click(&facts, &mut selection, at, mods.shift, |_| true, out);
            } else {
                board_click(&facts, &pointer, start, cursor, on_board.then_some((x, y)), &mut controls, &mut selection, out);
            }
        }
        PressPlace::World(x, y) => {
            if held {
                return;
            }
            press.left = None;
            let Some(at) = scene_cursor(&pointer.pick) else { return };
            let dragged = start.distance(cursor) > DRAG_SLOP_PX && (at.x - x).abs().max((at.y - y).abs()) > DRAG_SLOP_CELLS;
            if dragged && !aiming {
                Controls::box_select(&facts, &mut selection, (x, y), (at.x, at.y), mods.shift);
            } else {
                controls.left_click(&facts, &mut selection, at, mods.shift, |u| pointer.on_screen(u), out);
            }
        }
    }
}

fn board_click(facts: &Facts, pointer: &Pointer, start: Vec2, cursor: Vec2, ground: Option<(f32, f32)>, controls: &mut Controls, selection: &mut Selection, out: &mut Vec<Intent>) {
    let owned: Vec<(u32, Vec2)> = facts
        .seen
        .iter()
        .filter(|u| u.owner == facts.seat && u.mobile)
        .map(|u| (u.id, Vec2::from(screen_of(pointer.area.rect, pointer.bounds.0, u.x.floor(), u.y.floor()))))
        .collect();
    if cursor.distance(start) >= DRAG_THRESHOLD {
        let (low, high) = (start.min(cursor), start.max(cursor));
        selection.0 = owned.iter().filter(|(_, p)| p.cmpge(low).all() && p.cmple(high).all()).map(|(id, _)| *id).collect();
        return;
    }
    let nearest = owned.iter().filter(|(_, p)| p.distance(cursor) <= PICK_RADIUS).min_by(|a, b| a.1.distance(cursor).total_cmp(&b.1.distance(cursor)));
    if let Some((id, _)) = nearest {
        selection.0 = BTreeSet::from([*id]);
        return;
    }
    let Some((x, y)) = ground else { return };
    controls.forget_pending();
    out.extend(Controls::mine(facts, selection).into_iter().map(|unit| Intent::Walk { unit, x, y }));
}

fn press_key(key: KeyCode, mods: Mods, facts: &Facts, cursor: Option<Aimed>, controls: &mut Controls, selection: &mut Selection, out: &mut Vec<Intent>) {
    if courier_key(key).is_some() && !mods.ctrl && controls.courier_press(key, facts, selection, out) {
        return;
    }
    let hero = Controls::selected_hero(facts, selection);
    let Some(action) = resolve_key(key, mods, hero) else {
        if letter_of(key).is_some_and(|letter| "qwer".contains(letter)) && hero.is_none() {
            out.push(Intent::Refuse("noHero"));
        }
        return;
    };
    if mods.alt {
        if let KeyAction::Item(slot) = action {
            out.push(Intent::Rule(RuleAction::Ping { kind: crate::games::moba::pings::ITEM, x: i64::from(slot), y: 0 }));
            return;
        }
    }
    controls.press(action, key, facts, selection, cursor, out);
}

fn keyboard_input(
    pointer: Pointer,
    sight: Sight,
    panels: Res<PanelState>,
    mut controls: ResMut<Controls>,
    mut selection: ResMut<Selection>,
    mut intents: ResMut<Intents>,
    mut wheel: ResMut<PingWheel>,
) {
    if panels.typing() {
        wheel.set_if_neq(PingWheel(None));
        return;
    }
    let mods = mods_of(&pointer.keys);
    let facts = sight.facts();
    let cursor = pointer.aimed().filter(|_| !pointer.hover.0);
    let pixel = pointer.cursor();
    let out = &mut intents.0;
    for &key in pointer.keys.get_just_pressed() {
        if key == KeyCode::Escape {
            controls.cancel();
            wheel.set_if_neq(PingWheel(None));
            continue;
        }
        if let Some(centre) = pixel.filter(|_| WHEEL_KEYS.contains(&key) && !mods.ctrl && !mods.alt) {
            if wheel.0.is_none() {
                wheel.0 = Some(Wheel::new(centre, Opener::Key(key)));
            }
            continue;
        }
        press_key(key, mods, &facts, cursor, &mut controls, &mut selection, out);
    }
    for &key in pointer.keys.get_just_released() {
        if let Some(open) = wheel.0.filter(|open| open.opener == Opener::Key(key)) {
            wheel.0 = None;
            if let Some(kind) = pixel.and_then(|pixel| open.kind_at(pixel)) {
                out.extend(cursor.map(|at| ping_at(at, kind)));
                continue;
            }
            press_key(key, mods, &facts, cursor, &mut controls, &mut selection, out);
        }
        controls.release(key, &facts, &selection, cursor, out);
    }
    if let (Some(open), Some(pixel)) = (wheel.0, pixel) {
        wheel.set_if_neq(PingWheel(Some(open.lit_by(pixel))));
    }
}

fn step_controls(sight: Sight, mut last: Local<Option<u32>>, mut controls: ResMut<Controls>, mut selection: ResMut<Selection>, mut intents: ResMut<Intents>) {
    let facts = sight.facts();
    if last.replace(facts.tick) == Some(facts.tick) {
        return;
    }
    let gone: Vec<u32> = selection.0.iter().copied().filter(|&id| facts.unit(id).is_none()).collect();
    for id in gone {
        selection.0.remove(&id);
    }
    if controls.has_pending() || facts.hero().is_some() {
        controls.step(&facts, &mut selection, &mut intents.0);
    }
}

fn end_input(mut controls: ResMut<Controls>, mut routes: ResMut<Routes>, mut wheel: ResMut<PingWheel>) {
    wheel.0 = None;
    controls.cancel();
    controls.forget_pending();
    routes.0.clear();
}

fn replaces_walk(kind: u8) -> bool {
    matches!(kind, ORDER_MOVE | ORDER_STOP | ORDER_ATTACK_MOVE | ORDER_HOLD | ACT_ATTACK)
}

fn unit_ordered(action: &RuleAction) -> Option<u32> {
    match *action {
        RuleAction::QueueOrder { unit, .. } | RuleAction::Patrol { unit, .. } | RuleAction::Follow { unit, .. } => u32::try_from(unit).ok(),
        _ => None,
    }
}

fn apply_intents(
    sight: Sight,
    terrain: Res<MatchTerrain>,
    mut intents: ResMut<Intents>,
    mut routes: ResMut<Routes>,
    mut outbox: ResMut<Outbox>,
    mut notices: ResMut<Notices>,
    mut marks: ResMut<OrderMarks>,
    mut camera: ResMut<SceneCamera>,
    mut panels: ResMut<PanelState>,
    mut controls: ResMut<Controls>,
) {
    if intents.0.is_empty() {
        return;
    }
    panels.dirty = true;
    let facts = sight.facts();
    let hero = facts.hero().map(|h| h.unit);
    for intent in std::mem::take(&mut intents.0) {
        match intent {
            Intent::Walk { unit, x, y } => {
                let Some(at) = facts.unit(unit) else { continue };
                let ground = around_structures(sight.engine.0.as_ref(), &terrain.0);
                let here = (at.x.floor() as i32, at.y.floor() as i32);
                let points = walk_points(&ground, walkable_near(&ground, here.0, here.1).unwrap_or(here), x, y);
                routes.0.insert(unit, Route { points, ..Default::default() });
            }
            Intent::EndWalk { unit } => {
                routes.0.remove(&unit);
            }
            Intent::Give(order) => {
                if replaces_walk(order.kind) {
                    routes.0.remove(&order.unit);
                }
                outbox.0.push(wire(&order));
            }
            Intent::Rule(action) => {
                let Some(hero) = hero else {
                    notices.refuse("noHero");
                    continue;
                };
                panels.remember(sight.seat.0, &action);
                controls.remember(&action);
                let order = action::encode(sight.seat.0, hero, &action);
                match unit_ordered(&action) {
                    Some(unit) if matches!(action, RuleAction::QueueOrder { .. }) && routes.0.contains_key(&unit) => {
                        if let Some(route) = routes.0.get_mut(&unit) {
                            route.then.push(order);
                        }
                    }
                    Some(unit) => {
                        if !matches!(action, RuleAction::QueueOrder { .. }) {
                            routes.0.remove(&unit);
                        }
                        outbox.0.push(wire(&order));
                    }
                    None => outbox.0.push(wire(&order)),
                }
            }
            Intent::Refuse(reason) => notices.refuse(reason),
            Intent::Centre { x, y } => aim_camera(&mut camera, x, y),
            Intent::Mark { x, y, attack } => marks.0.push((x, y, attack)),
        }
    }
}

fn advance_routes(sight: Sight, mut last: Local<Option<u32>>, mut routes: ResMut<Routes>, mut outbox: ResMut<Outbox>) {
    let facts = sight.facts();
    let stepped = last.replace(facts.tick) != Some(facts.tick);
    if routes.0.is_empty() || !(stepped || routes.is_changed()) {
        return;
    }
    routes.bypass_change_detection().0.retain(|&unit, route| {
        let Some(at) = facts.unit(unit) else { return false };
        if stepped || route.sent.is_none() {
            if let Some((x, y)) = route.next_step((at.x.floor() as i32, at.y.floor() as i32)) {
                outbox.0.push(wire(&Order::new(facts.seat, unit, ORDER_MOVE, x, y)));
            }
        }
        if route.points.is_empty() {
            outbox.0.extend(route.then.drain(..).map(|order| wire(&order)));
            return false;
        }
        true
    });
}

fn zoom_on_command(mut events: MessageReader<GameOut>, seat: Res<LocalSeat>, mut camera: ResMut<SceneCamera>) {
    for GameOut(event) in events.read() {
        let OutEvent::Event { name, player: Some(player), x, .. } = event else { continue };
        if name == CAMERA_DISTANCE_EVENT && *player == seat.0 && *x > 0 {
            camera.distance = clamp_distance(CAMERA_DISTANCE * ONE as f32 / *x as f32);
        }
    }
}

fn draw_view_frame(mut commands: Commands, projector: Projector, camera: Res<SceneCamera>, area: Res<BoardArea>, bounds: Res<MapBounds>, markers: Res<Markers>, mut frames: Query<&mut Node, With<ViewFrame>>) {
    let Some(root) = markers.root else { return };
    let r = board(area.rect, bounds.0);
    let wanted = match projector.view_box(camera.centre) {
        Some((low, high)) => {
            let scale = Vec2::new(r[2] / (bounds.0[2] - bounds.0[0]).max(1.0), r[3] / (bounds.0[3] - bounds.0[1]).max(1.0));
            let (low, high) = ((low * scale).round(), (high * scale).round());
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(low.x),
                top: Val::Px(low.y),
                width: Val::Px(high.x - low.x),
                height: Val::Px(high.y - low.y),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            }
        }
        None => Node { display: Display::None, ..default() },
    };
    match frames.single_mut() {
        Ok(mut node) => {
            node.set_if_neq(wanted);
        }
        Err(_) => {
            commands.spawn((ViewFrame, wanted, BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.8)), ZIndex(1), ChildOf(root)));
        }
    }
}

fn draw_board(area: Res<BoardArea>, bounds: Res<MapBounds>, mut boards: Query<&mut Node, With<MapTerrain>>) {
    if !area.is_changed() && !bounds.is_changed() {
        return;
    }
    for mut node in &mut boards {
        *node = board_node(board(area.rect, bounds.0));
    }
}

fn draw_units(
    mut commands: Commands,
    seen: Res<SeenUnits>,
    bounds: Res<MapBounds>,
    area: Res<BoardArea>,
    seat: Res<LocalSeat>,
    selection: Res<Selection>,
    mut markers: ResMut<Markers>,
    mut nodes: Query<(&mut Node, &mut BackgroundColor), (With<UnitMarker>, Without<MapTerrain>)>,
) {
    if !(seen.is_changed() || selection.is_changed() || area.is_changed()) {
        return;
    }
    let Some(root) = markers.root else { return };
    let r = board(area.rect, bounds.0);
    let scale = if area.full { 1.0 } else { MINIMAP_SCALE };
    let wanted = seen.units.len().max(markers.drawn.len());
    for i in 0..wanted {
        let marker = seen.units.get(i).map(|u| {
            let (sx, sy) = screen_of(area.rect, bounds.0, u.x.floor(), u.y.floor());
            let picked = selection.0.contains(&u.id);
            let size = scale * if picked { SELECTED_SIZE } else { UNIT_SIZE };
            let colour = if picked { Color::srgb(1.0, 1.0, 0.5) } else { player_color(seat.0, u.owner) };
            Marker { left: sx - r[0] - size / 2.0, top: sy - r[1] - size / 2.0, size, colour }
        });
        if i >= markers.entities.len() {
            let Some(marker) = marker else { break };
            let entity = commands.spawn((UnitMarker, marker_node(Some(marker)), BackgroundColor(marker.colour), ChildOf(root))).id();
            markers.entities.push(entity);
            markers.drawn.push(Some(marker));
            continue;
        }
        if markers.drawn[i] == marker {
            continue;
        }
        let Ok((mut node, mut colour)) = nodes.get_mut(markers.entities[i]) else { continue };
        *node = marker_node(marker);
        if let Some(marker) = marker {
            colour.0 = marker.colour;
        }
        markers.drawn[i] = marker;
    }
}

fn marker_node(marker: Option<Marker>) -> Node {
    match marker {
        Some(m) => Node { position_type: PositionType::Absolute, left: Val::Px(m.left), top: Val::Px(m.top), width: Val::Px(m.size), height: Val::Px(m.size), ..default() },
        None => Node { display: Display::None, ..default() },
    }
}

fn draw_drag(mut commands: Commands, pointer: Pointer, press: Res<Press>, mut rects: Query<&mut Node, With<DragRect>>) {
    let dragging = match press.left {
        Some((start, PressPlace::Board, _)) if pointer.area.full => Some((start, DRAG_THRESHOLD)),
        Some((start, PressPlace::World(..), _)) => Some((start, DRAG_SLOP_PX)),
        _ => None,
    };
    let corners = dragging.and_then(|(start, slop)| pointer.cursor().filter(|c| c.distance(start) >= slop).map(|c| (start.min(c), start.max(c))));
    let wanted = match corners {
        Some((low, high)) => Node {
            position_type: PositionType::Absolute,
            left: Val::Px(low.x),
            top: Val::Px(low.y),
            width: Val::Px(high.x - low.x),
            height: Val::Px(high.y - low.y),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        None => Node { display: Display::None, ..default() },
    };
    match rects.single_mut() {
        Ok(mut node) => {
            node.set_if_neq(wanted);
        }
        Err(_) if corners.is_some() => {
            commands.spawn((DragRect, wanted, GlobalZIndex(DRAG_LAYER), BorderColor::all(Color::srgb(1.0, 1.0, 0.5)), BackgroundColor(Color::srgba(1.0, 1.0, 0.5, 0.08))));
        }
        Err(_) => {}
    }
}

fn refresh_selection_text(engine: Res<EngineHandle>, seen: Res<SeenUnits>, seat: Res<LocalSeat>, selection: Res<Selection>, mut text: Query<&mut Text, With<SelectionText>>) {
    if !(seen.is_changed() || selection.is_changed()) {
        return;
    }
    let mine: BTreeMap<u32, UnitView> = if selection.0.is_empty() { BTreeMap::new() } else { engine.0.view(seat.0).into_iter().map(|u| (u.id, u)).collect() };
    let mut line = format!("Selected: {}", selection.0.len());
    for id in selection.0.iter().take(10) {
        if let Some(u) = mine.get(id) {
            let max = engine.0.hp_max(*id).max(1);
            let pct = (i64::from(u.hp) * 100 / i64::from(max)).clamp(0, 100);
            line.push_str(&format!("\n#{id} hp {pct}%  kind {}", u.kind));
        }
    }
    for mut t in &mut text {
        if t.0 != line {
            t.0.clone_from(&line);
        }
    }
}

pub fn outcome_for(mine_alive: usize, theirs_alive: usize) -> Option<bool> {
    if mine_alive == 0 {
        Some(false)
    } else if theirs_alive == 0 {
        Some(true)
    } else {
        None
    }
}

fn check_outcome(engine: Res<EngineHandle>, seat: Res<LocalSeat>, seen: Res<SeenUnits>, latest: Res<LatestHud>, mut outcome: ResMut<Outcome>, mut next: ResMut<NextState<AppState>>) {
    if !(seen.is_changed() || latest.is_changed()) {
        return;
    }
    let local_team = engine.0.team_of(seat.0);
    let declared = latest.0.winner.map(|side| side == local_team);
    if let Some(won) = declared.or_else(|| outcome_for(seen.seated[0], seen.seated[1])) {
        outcome.0 = (!seat.observes()).then_some(won);
        next.set(AppState::Over);
    }
}

fn banner_words(won: Option<bool>, winner: Option<u8>) -> (String, Color) {
    match won {
        Some(true) => ("VICTORY".to_owned(), Color::srgb(0.4, 1.0, 0.5)),
        Some(false) => ("DEFEAT".to_owned(), Color::srgb(1.0, 0.4, 0.35)),
        None => (winner.map_or_else(|| "MATCH OVER".to_owned(), |side| format!("{} WINS", team_name(side.into()).to_uppercase())), PLAIN_COLOUR),
    }
}

fn spawn_banner(mut commands: Commands, outcome: Res<Outcome>, latest: Res<LatestHud>) {
    let (word, colour) = banner_words(outcome.0, latest.0.winner);
    commands
        .spawn((
            OverBanner,
            GlobalZIndex(BANNER_LAYER),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(MAP[0]),
                top: Val::Px(MAP[1]),
                width: Val::Px(MAP[2]),
                height: Val::Px(72.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        ))
        .with_children(|b| {
            b.spawn((Text::new(word), TextFont { font_size: FontSize::Px(52.0), ..default() }, TextColor(colour)));
        });
}

fn scene_cursor(pick: &ScenePick) -> Option<Aimed> {
    pick.ground.map(|(x, y)| Aimed { x, y, unit: pick.unit })
}

fn aim_camera(camera: &mut SceneCamera, x: f32, y: f32) {
    camera.centre = Vec2::new(x, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_let_go_in_the_frame_of_a_press_still_counts_for_it() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::AltLeft);
        keys.clear();
        assert!(mods_in_frame(&keys).alt);
        keys.release(KeyCode::AltLeft);
        assert!(mods_in_frame(&keys).alt && !mods_of(&keys).alt);
        keys.clear();
        assert!(!mods_in_frame(&keys).alt);
    }

    fn walled(w: usize, h: usize, solid: &[(usize, usize)]) -> Terrain {
        let mut flags = vec![0u8; w * h];
        for &(x, y) in solid {
            flags[y * w + x] = jayzee_engine::grid::SOLID;
        }
        Terrain { w, h, flags, ..Default::default() }
    }

    struct Opening {
        calls: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        refusal: Option<&'static str>,
    }

    impl Opening {
        fn note(&self, line: String) {
            self.calls.lock().expect("the call list").push(line);
        }
    }

    impl Engine for Opening {
        fn open_match(&mut self, codes: &[&str], calls: i64, debts: &[(u8, i64)]) -> Result<(), &'static str> {
            self.note(format!("open {codes:?} {calls} {debts:?}"));
            self.refusal.map_or(Ok(()), Err)
        }
        fn seat_hero(&mut self, seat: u8, hero: &str) -> bool {
            self.note(format!("seat {seat} {hero}"));
            true
        }
        fn tick(&mut self, _: &[Order]) -> Result<(), String> { Ok(()) }
        fn tick_number(&self) -> u32 { 0 }
        fn hash(&self) -> u64 { 0 }
        fn owner_of(&self, _: u32) -> Option<u8> { None }
        fn view(&self, _: u8) -> Vec<UnitView> { Vec::new() }
        fn units_of(&self, _: u8) -> Vec<u32> { Vec::new() }
        fn bot_orders(&mut self, _: &mut jayzee_engine::bots::Bots, _: u32) -> Vec<Order> { Vec::new() }
    }

    fn opened(refusal: Option<&'static str>) -> (Vec<String>, World) {
        let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut lobby = super::super::lobby::Lobby::server();
        lobby.codes = vec!["em"];
        lobby.calls = 3;
        lobby.debts[2] = 150;
        lobby.assigned[2] = 1;
        let mut world = World::new();
        world.insert_resource(EngineHandle(Box::new(Opening { calls: calls.clone(), refusal })));
        world.insert_resource(lobby);
        world.init_resource::<HashCheck>();
        world.init_resource::<Notices>();
        let mut schedule = Schedule::default();
        schedule.add_systems(draft_on_start);
        schedule.run(&mut world);
        let made = calls.lock().expect("the call list").clone();
        (made, world)
    }

    #[test]
    fn the_modes_and_debts_reach_the_engine_before_any_hero_and_a_refusal_is_shown() {
        let hero = jayzee_engine::draft_data::HEROES[0];
        let expected = vec!["open [\"em\"] 3 [(2, 150)]".to_owned(), format!("seat 2 {hero}")];
        let (calls, world) = opened(None);
        assert_eq!(calls, expected);
        assert!(world.resource::<HashCheck>().last_error.is_none());
        let (calls, world) = opened(Some("invalid"));
        assert_eq!(calls, expected);
        assert!(world.resource::<HashCheck>().last_error.as_ref().is_some_and(|text| text.ends_with("invalid")));
        assert_eq!(world.resource::<Notices>().lines.len(), 1);
    }

    #[test]
    fn a_viewer_without_a_seat_observes_and_never_sees_through_seat_zero() {
        let mut world = World::new();
        world.insert_resource(super::super::lobby::Lobby::joiner());
        world.init_resource::<LocalSeat>();
        world.insert_resource(EngineHandle(Box::new(Opening { calls: Default::default(), refusal: None })));
        world.init_resource::<SceneCamera>();
        world.init_resource::<Intents>();
        let mut schedule = Schedule::default();
        schedule.add_systems((sync_local_seat, centre_on_start).chain());
        schedule.run(&mut world);
        assert_eq!(*world.resource::<LocalSeat>(), LocalSeat(OBSERVER_SEAT));
        assert_eq!(world.resource::<SceneCamera>().centre, Vec2::new(0.5, 0.5), "the camera starts in the middle of the map");
        world.resource_mut::<super::super::lobby::Lobby>().local_seat = Some(3);
        schedule.run(&mut world);
        assert_eq!(*world.resource::<LocalSeat>(), LocalSeat(3));
        assert_eq!(banner_words(None, Some(1)).0, "THE SCOURGE WINS");
        assert_eq!(banner_words(Some(false), Some(1)).0, "DEFEAT");
    }

    #[test]
    fn the_match_ends_when_one_side_has_no_units_left() {
        assert_eq!(outcome_for(3, 2), None);
        assert_eq!(outcome_for(0, 2), Some(false));
        assert_eq!(outcome_for(3, 0), Some(true));
        assert_eq!(outcome_for(0, 0), Some(false));
    }

    #[test]
    fn a_point_on_the_board_reads_back_the_cell_it_was_drawn_at() {
        let bounds = [0.0, 0.0, 128.0, 96.0];
        for area in [MAP, minimap_rect(1280.0, 720.0)] {
            let (sx, sy) = screen_of(area, bounds, 40.0, 50.0);
            let (x, y) = point_of(area, bounds, sx, sy);
            assert!((x - 40.0).abs() < 0.01 && (y - 50.0).abs() < 0.01, "{x} {y}");
            assert!(inside_map(area, bounds, Vec2::new(sx, sy)));
        }
        assert!(!inside_map(minimap_rect(1280.0, 720.0), bounds, Vec2::new(100.0, 100.0)));
    }

    #[test]
    fn a_walk_goes_straight_over_open_ground_and_bends_round_a_wall() {
        let open = walled(20, 20, &[]);
        assert_eq!(walk_points(&open, (2, 10), 15.25, 10.5), vec![(controls::fixed(15.25), controls::fixed(10.5))]);
        let wall: Vec<(usize, usize)> = (0..17).map(|y| (10, y)).collect();
        let blocked = walled(20, 20, &wall);
        let points = walk_points(&blocked, (2, 5), 16.5, 5.5);
        assert!(points.len() > 1);
        assert!(points.iter().all(|p| is_open(&blocked, p.0 >> 16, p.1 >> 16)));
        assert!(points.iter().any(|p| (p.1 >> 16) >= 17), "the way round is below the wall: {points:?}");
        assert_eq!(points.last(), Some(&(controls::fixed(16.5), controls::fixed(5.5))));
    }

    #[test]
    fn a_walk_into_a_sealed_place_ends_at_the_nearest_reachable_cell() {
        let ring: Vec<(usize, usize)> = (8..=12).flat_map(|i| [(i, 8), (i, 12), (8, i), (12, i)]).collect();
        let sealed = walled(20, 20, &ring);
        let points = walk_points(&sealed, (2, 10), 10.5, 10.5);
        let last = points.last().map(|p| (p.0 >> 16, p.1 >> 16)).expect("a last point");
        assert_eq!(last, (7, 10));
    }
}
