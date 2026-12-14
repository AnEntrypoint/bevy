use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

use super::controls::{self, Selection};
use super::hud::SelectionText;
use super::plugin::{AppState, Outbox};
use super::seam::{Engine, EngineHandle, MAX_SEATS, Terrain, UnitView};
use crate::engine::fixed::{from_int, ONE};
use crate::net::frames::WireOrder;

pub const MAP: [f32; 4] = [340.0, 16.0, 924.0, 688.0];
pub const LOCAL_PLAYER: u8 = 0;
const UNIT_SIZE: f32 = 8.0;
const SELECTED_SIZE: f32 = 12.0;
const PICK_RADIUS: f32 = 9.0;
const DRAG_THRESHOLD: f32 = 5.0;

#[derive(Component)]
pub struct UnitMarker;

#[derive(Component)]
pub struct MapTerrain;

#[derive(Component)]
pub struct DragRect;

#[derive(Component)]
pub struct OverBanner;

#[derive(Resource, Default, Clone, Copy)]
pub struct MapBounds(pub [f32; 4]);

#[derive(Resource, Default)]
pub struct Routes(pub BTreeMap<u32, Vec<(i32, i32)>>);

#[derive(Resource, Default)]
pub struct Press(pub Option<Vec2>);

#[derive(Resource, Default, Clone, Copy)]
pub struct Outcome(pub Option<bool>);

#[derive(Resource, Clone, Copy, Debug)]
pub struct LocalSeat(pub u8);

impl Default for LocalSeat {
    fn default() -> Self {
        LocalSeat(LOCAL_PLAYER)
    }
}

fn sync_local_seat(lobby: Res<super::lobby::Lobby>, mut seat: ResMut<LocalSeat>) {
    if let Some(local) = lobby.local_seat {
        seat.0 = local;
    }
}

pub struct MatchViewPlugin;

impl Plugin for MatchViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapBounds>()
            .init_resource::<Routes>()
            .init_resource::<Press>()
            .init_resource::<Outcome>()
            .init_resource::<LocalSeat>()
            .add_systems(Startup, super::ground::load_textures)
            .add_systems(OnEnter(AppState::Match), (draft_on_start, spawn_terrain).chain())
            .add_systems(Update, super::ground::bake_terrain.run_if(resource_exists::<super::ground::TerrainImage>).run_if(in_state(AppState::Match)))
            .add_systems(OnExit(AppState::Match), despawn_map)
            .add_systems(OnEnter(AppState::Over), spawn_banner)
            .add_systems(
                Update,
                (sync_local_seat, mouse_input, advance_routes, check_outcome, draw_units, draw_drag, refresh_selection_text)
                    .chain()
                    .run_if(in_state(AppState::Match)),
            );
    }
}

pub fn map_bounds(engine: &dyn Engine) -> [f32; 4] {
    let t = engine.terrain();
    if t.w > 0 && t.h > 0 {
        return [0.0, 0.0, t.w as f32, t.h as f32];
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

pub fn board(b: [f32; 4]) -> [f32; 4] {
    let aspect = (b[2] - b[0]).max(1.0) / (b[3] - b[1]).max(1.0);
    let (w, h) = if aspect * MAP[3] > MAP[2] { (MAP[2], MAP[2] / aspect) } else { (MAP[3] * aspect, MAP[3]) };
    [MAP[0] + (MAP[2] - w) / 2.0, MAP[1] + (MAP[3] - h) / 2.0, w, h]
}

pub fn screen_of(b: [f32; 4], x: f32, y: f32) -> (f32, f32) {
    let r = board(b);
    let sx = r[0] + (x - b[0]) / (b[2] - b[0]).max(1.0) * r[2];
    let sy = r[1] + (y - b[1]) / (b[3] - b[1]).max(1.0) * r[3];
    (sx.clamp(r[0] + UNIT_SIZE / 2.0, r[0] + r[2] - UNIT_SIZE / 2.0), sy.clamp(r[1] + UNIT_SIZE / 2.0, r[1] + r[3] - UNIT_SIZE / 2.0))
}

pub fn cell_of(b: [f32; 4], sx: f32, sy: f32) -> (i32, i32) {
    let r = board(b);
    let x = b[0] + (sx - r[0]) / r[2] * (b[2] - b[0]).max(1.0);
    let y = b[1] + (sy - r[1]) / r[3] * (b[3] - b[1]).max(1.0);
    (x.floor() as i32, y.floor() as i32)
}

pub fn inside_map(b: [f32; 4], p: Vec2) -> bool {
    let r = board(b);
    p.x >= r[0] && p.x <= r[0] + r[2] && p.y >= r[1] && p.y <= r[1] + r[3]
}

pub fn walkable_near(t: &Terrain, cx: i32, cy: i32) -> Option<(i32, i32)> {
    let open = |x: i32, y: i32| {
        x >= 0 && y >= 0 && (x as usize) < t.w && (y as usize) < t.h && t.flags.get(y as usize * t.w + x as usize).copied().unwrap_or(0) & crate::engine::grid::SOLID == 0
    };
    for r in 0..=6i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) == r && open(cx + dx, cy + dy) {
                    return Some((cx + dx, cy + dy));
                }
            }
        }
    }
    None
}

pub fn nearest_reachable(t: &Terrain, from: (i32, i32), target: (i32, i32)) -> Option<(i32, i32)> {
    let open = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < t.w && (y as usize) < t.h && t.flags.get(y as usize * t.w + x as usize).copied().unwrap_or(0) & crate::engine::grid::SOLID == 0;
    if !open(from.0, from.1) {
        return None;
    }
    let mut seen: std::collections::BTreeSet<(i32, i32)> = std::collections::BTreeSet::new();
    let mut queue = VecDeque::new();
    seen.insert(from);
    queue.push_back(from);
    let mut best = from;
    let dist2 = |c: (i32, i32)| (c.0 - target.0).pow(2) + (c.1 - target.1).pow(2);
    while let Some(c) = queue.pop_front() {
        if dist2(c) < dist2(best) {
            best = c;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (c.0 + dx, c.1 + dy);
            if open(n.0, n.1) && seen.insert(n) {
                queue.push_back(n);
            }
        }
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
    let open = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < t.w && (y as usize) < t.h && t.flags.get(y as usize * t.w + x as usize).copied().unwrap_or(0) & crate::engine::grid::SOLID == 0;
    if !open(from.0, from.1) || !open(to.0, to.1) {
        return None;
    }
    let mut prev: BTreeMap<(i32, i32), (i32, i32)> = BTreeMap::new();
    let mut queue = VecDeque::new();
    prev.insert(from, from);
    queue.push_back(from);
    while let Some(c) = queue.pop_front() {
        if c == to {
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (c.0 + dx, c.1 + dy);
            if open(n.0, n.1) && !prev.contains_key(&n) {
                prev.insert(n, c);
                queue.push_back(n);
            }
        }
    }
    if !prev.contains_key(&to) {
        return None;
    }
    let mut path = Vec::new();
    let mut c = to;
    while c != from {
        path.push(c);
        c = prev[&c];
    }
    path.reverse();
    Some(path)
}

fn move_order(seat: u8, unit: u32, cell: (i32, i32)) -> WireOrder {
    let (x, y) = cell_centre_fixed(cell);
    WireOrder { player: seat, cmd: controls::MOVE, unit, x, y, aux: 0 }
}

fn player_color(seat: u8, player: u8) -> Color {
    if player == seat { Color::srgb(0.3, 0.95, 0.45) } else { Color::srgb(0.95, 0.35, 0.3) }
}

fn draft_on_start(mut engine: ResMut<EngineHandle>, lobby: Res<super::lobby::Lobby>) {
    let seats: Vec<u8> = lobby.seats.iter().enumerate().filter(|(_, s)| s.kind != super::seam::SeatKind::Empty).map(|(i, _)| i as u8).collect();
    let mode = super::draft::Mode::from_code(lobby.mode);
    match super::draft::auto_draft(mode, &seats, super::draft::DRAFT_SEED) {
        Some(picks) => {
            for (seat, hero) in picks {
                engine.0.seat_hero(seat, hero);
            }
        }
        None => engine.0.draft_heroes(&seats),
    }
}

fn spawn_terrain(mut commands: Commands, engine: Res<EngineHandle>, mut images: ResMut<Assets<Image>>, mut bounds: ResMut<MapBounds>) {
    bounds.0 = map_bounds(engine.0.as_ref());
    let terrain = engine.0.terrain();
    if terrain.w == 0 || terrain.h == 0 {
        return;
    }
    let handle = images.add(terrain_image(&terrain));
    commands.insert_resource(super::ground::TerrainImage { handle: handle.clone(), baked: false });
    let r = board(bounds.0);
    commands.spawn((
        MapTerrain,
        ImageNode::new(handle),
        Node { position_type: PositionType::Absolute, left: Val::Px(r[0]), top: Val::Px(r[1]), width: Val::Px(r[2]), height: Val::Px(r[3]), ..default() },
    ));
}

pub fn terrain_image(t: &Terrain) -> Image {
    let (w, h) = (t.w.max(1), t.h.max(1));
    let mut data = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let flag = t.flags.get(i).copied().unwrap_or(0);
        let height = t.heights.get(i).copied().unwrap_or(0);
        let shade = 70 + (u16::from(height) * 110 / 255) as u8;
        let rgb = if flag & crate::engine::grid::SOLID != 0 { [36, 38, 46] } else { [shade / 2, shade, shade / 3] };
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

fn owned_mobile_on_screen(engine: &dyn Engine, b: [f32; 4], seat: u8) -> Vec<(u32, Vec2)> {
    visible_units(engine)
        .into_iter()
        .filter(|u| u.owner == seat && engine.is_mobile(u.id))
        .map(|u| {
            let (sx, sy) = screen_of(b, u.x as f32, u.y as f32);
            (u.id, Vec2::new(sx, sy))
        })
        .collect()
}

fn mouse_input(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    engine: Res<EngineHandle>,
    bounds: Res<MapBounds>,
    seat: Res<LocalSeat>,
    mut selection: ResMut<Selection>,
    mut outbox: ResMut<Outbox>,
    mut routes: ResMut<Routes>,
    mut press: ResMut<Press>,
) {
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    if buttons.just_pressed(MouseButton::Left) {
        press.0 = inside_map(bounds.0, cursor).then_some(cursor);
    }
    if buttons.pressed(MouseButton::Left) || press.0.is_none() {
        return;
    }
    let Some(start) = press.0.take() else { return };
    let owned = owned_mobile_on_screen(engine.0.as_ref(), bounds.0, seat.0);
    if cursor.distance(start) >= DRAG_THRESHOLD {
        let (x0, x1) = (start.x.min(cursor.x), start.x.max(cursor.x));
        let (y0, y1) = (start.y.min(cursor.y), start.y.max(cursor.y));
        selection.0 = owned.iter().filter(|(_, p)| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1).map(|(id, _)| *id).collect();
        return;
    }
    let nearest = owned.iter().filter(|(_, p)| p.distance(cursor) <= PICK_RADIUS).min_by(|a, b| a.1.distance(cursor).total_cmp(&b.1.distance(cursor)));
    if let Some((id, _)) = nearest {
        selection.0 = BTreeSet::from([*id]);
        return;
    }
    if !inside_map(bounds.0, cursor) || selection.0.is_empty() {
        return;
    }
    let terrain = engine.0.terrain();
    let positions: BTreeMap<u32, (i32, i32)> = engine.0.view(seat.0).iter().map(|u| (u.id, (u.x, u.y))).collect();
    let (cx, cy) = cell_of(bounds.0, cursor.x, cursor.y);
    let Some(cell) = walkable_near(&terrain, cx, cy) else { return };
    let (x, y) = order_target(cell);
    let orders = controls::move_orders(&selection, |u| engine.0.owner_of(u), seat.0, x, y);
    for order in orders {
        match positions.get(&order.unit).and_then(|&start| open_path(&terrain, start, cell)) {
            Some(path) if path.len() > 1 => {
                routes.0.insert(order.unit, path.clone());
                outbox.0.push(move_order(seat.0, order.unit, path[0]));
            }
            Some(_) => {}
            None => outbox.0.push(WireOrder { player: order.player, cmd: order.kind, unit: order.unit, x: order.x, y: order.y, aux: order.aux }),
        }
    }
}

fn advance_routes(engine: Res<EngineHandle>, seat: Res<LocalSeat>, mut routes: ResMut<Routes>, mut outbox: ResMut<Outbox>) {
    let positions: BTreeMap<u32, (i32, i32)> = engine.0.view(seat.0).iter().map(|u| (u.id, (u.x, u.y))).collect();
    let mut finished = Vec::new();
    for (&unit, path) in routes.0.iter_mut() {
        let Some(&pos) = positions.get(&unit) else {
            finished.push(unit);
            continue;
        };
        while path.first().is_some_and(|&c| c == pos) {
            path.remove(0);
        }
        match path.first() {
            Some(&next) => outbox.0.push(move_order(seat.0, unit, next)),
            None => finished.push(unit),
        }
    }
    for unit in finished {
        routes.0.remove(&unit);
    }
}

fn draw_units(mut commands: Commands, engine: Res<EngineHandle>, bounds: Res<MapBounds>, seat: Res<LocalSeat>, selection: Res<Selection>, old: Query<Entity, With<UnitMarker>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let b = bounds.0;
    for u in visible_units(engine.0.as_ref()) {
        let (sx, sy) = screen_of(b, u.x as f32, u.y as f32);
        let picked = selection.0.contains(&u.id);
        let size = if picked { SELECTED_SIZE } else { UNIT_SIZE };
        let colour = if picked { Color::srgb(1.0, 1.0, 0.5) } else { player_color(seat.0, u.owner) };
        commands.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(sx - size / 2.0), top: Val::Px(sy - size / 2.0), width: Val::Px(size), height: Val::Px(size), ..default() }, BackgroundColor(colour), UnitMarker));
    }
}

fn draw_drag(mut commands: Commands, buttons: Res<ButtonInput<MouseButton>>, windows: Query<&Window, With<PrimaryWindow>>, press: Res<Press>, old: Query<Entity, With<DragRect>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if !buttons.pressed(MouseButton::Left) {
        return;
    }
    let (Some(start), Ok(window)) = (press.0, windows.single()) else { return };
    let Some(cursor) = window.cursor_position() else { return };
    if cursor.distance(start) < DRAG_THRESHOLD {
        return;
    }
    let (x0, y0) = (start.x.min(cursor.x), start.y.min(cursor.y));
    let (w, h) = ((start.x - cursor.x).abs(), (start.y - cursor.y).abs());
    commands.spawn((DragRect, Node { position_type: PositionType::Absolute, left: Val::Px(x0), top: Val::Px(y0), width: Val::Px(w), height: Val::Px(h), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(Color::srgb(1.0, 1.0, 0.5)), BackgroundColor(Color::srgba(1.0, 1.0, 0.5, 0.08))));
}

fn refresh_selection_text(engine: Res<EngineHandle>, seat: Res<LocalSeat>, selection: Res<Selection>, mut text: Query<&mut Text, With<SelectionText>>) {
    let mine: BTreeMap<u32, UnitView> = engine.0.view(seat.0).into_iter().map(|u| (u.id, u)).collect();
    let mut line = format!("Selected: {}", selection.0.len());
    for id in selection.0.iter().take(10) {
        if let Some(u) = mine.get(id) {
            let max = engine.0.hp_max(*id).max(1);
            let pct = (i64::from(u.hp) * 100 / i64::from(max)).clamp(0, 100);
            line.push_str(&format!("\n#{id} hp {pct}%  kind {}", u.kind));
        }
    }
    for mut t in &mut text {
        **t = line.clone();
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

fn check_outcome(engine: Res<EngineHandle>, seat: Res<LocalSeat>, mut outcome: ResMut<Outcome>, mut next: ResMut<NextState<AppState>>) {
    let local_team = engine.0.team_of(seat.0);
    let mine: usize = (0..MAX_SEATS as u8).filter(|&p| engine.0.team_of(p) == local_team).map(|p| engine.0.units_of(p).len()).sum();
    let theirs: usize = (0..MAX_SEATS as u8).filter(|&p| engine.0.team_of(p) != local_team).map(|p| engine.0.units_of(p).len()).sum();
    if let Some(won) = outcome_for(mine, theirs) {
        outcome.0 = Some(won);
        next.set(AppState::Over);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_match_ends_when_one_side_has_no_units_left() {
        assert_eq!(outcome_for(3, 2), None);
        assert_eq!(outcome_for(0, 2), Some(false));
        assert_eq!(outcome_for(3, 0), Some(true));
        assert_eq!(outcome_for(0, 0), Some(false));
    }
}

fn spawn_banner(mut commands: Commands, outcome: Res<Outcome>) {
    let (word, colour) = match outcome.0 {
        Some(true) => ("VICTORY", Color::srgb(0.4, 1.0, 0.5)),
        _ => ("DEFEAT", Color::srgb(1.0, 0.4, 0.35)),
    };
    commands.spawn((
        OverBanner,
        Node { position_type: PositionType::Absolute, left: Val::Px(MAP[0]), top: Val::Px(MAP[1] + 280.0), width: Val::Px(MAP[2]), height: Val::Px(120.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
    )).with_children(|b| {
        b.spawn((Text::new(word), TextFont { font_size: FontSize::Px(72.0), ..default() }, TextColor(colour)));
    });
}

fn despawn_map(mut commands: Commands, old: Query<Entity, Or<(With<UnitMarker>, With<MapTerrain>, With<DragRect>)>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}
