use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

use super::controls::{self, Selection};
use super::plugin::{AppState, Outbox};
use super::seam::{Engine, EngineHandle, MAX_SEATS, Terrain, UnitView};
use crate::engine::fixed::{from_int, ONE};
use crate::net::frames::WireOrder;

pub const MAP: [f32; 4] = [340.0, 16.0, 924.0, 688.0];
pub const LOCAL_PLAYER: u8 = 0;
const UNIT_SIZE: f32 = 8.0;

#[derive(Component)]
pub struct UnitMarker;

#[derive(Component)]
pub struct MapTerrain;

#[derive(Resource, Default, Clone, Copy)]
pub struct MapBounds(pub [f32; 4]);

pub struct MatchViewPlugin;

impl Plugin for MatchViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapBounds>()
            .add_systems(OnEnter(AppState::Match), (select_local_units, spawn_terrain))
            .add_systems(OnExit(AppState::Match), despawn_map)
            .add_systems(Update, (map_input, draw_units).chain().run_if(in_state(AppState::Match)));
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
    let mut seen = std::collections::BTreeMap::new();
    for p in 0..MAX_SEATS as u8 {
        for u in engine.view(p) {
            seen.entry(u.id).or_insert(u);
        }
    }
    seen.into_values().collect()
}

pub fn screen_of(b: [f32; 4], x: f32, y: f32) -> (f32, f32) {
    let sx = MAP[0] + (x - b[0]) / (b[2] - b[0]).max(1.0) * MAP[2];
    let sy = MAP[1] + (y - b[1]) / (b[3] - b[1]).max(1.0) * MAP[3];
    (sx.clamp(MAP[0] + UNIT_SIZE / 2.0, MAP[0] + MAP[2] - UNIT_SIZE / 2.0), sy.clamp(MAP[1] + UNIT_SIZE / 2.0, MAP[1] + MAP[3] - UNIT_SIZE / 2.0))
}

pub fn engine_of(b: [f32; 4], sx: f32, sy: f32) -> (i32, i32) {
    let x = b[0] + (sx - MAP[0]) / MAP[2] * (b[2] - b[0]).max(1.0);
    let y = b[1] + (sy - MAP[1]) / MAP[3] * (b[3] - b[1]).max(1.0);
    (from_int(x.floor() as i32) + ONE / 2, from_int(y.floor() as i32) + ONE / 2)
}

pub fn terrain_image(t: &Terrain) -> Image {
    let (w, h) = (t.w.max(1), t.h.max(1));
    let mut data = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let flag = t.flags.get(i).copied().unwrap_or(0);
        let height = t.heights.get(i).copied().unwrap_or(0);
        let shade = 70 + (u16::from(height) * 110 / 255) as u8;
        let rgb = if flag != 0 { [36, 38, 46] } else { [shade / 2, shade, shade / 3] };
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

fn select_local_units(mut selection: ResMut<Selection>, engine: Res<EngineHandle>) {
    let units: Vec<u32> = engine.0.units_of(LOCAL_PLAYER).into_iter().filter(|&u| !engine.0.is_structure(u)).collect();
    *selection = controls::select_owned(&units, |u| engine.0.owner_of(u), LOCAL_PLAYER);
}

fn spawn_terrain(mut commands: Commands, engine: Res<EngineHandle>, mut images: ResMut<Assets<Image>>, mut bounds: ResMut<MapBounds>) {
    bounds.0 = map_bounds(engine.0.as_ref());
    let terrain = engine.0.terrain();
    if terrain.w == 0 || terrain.h == 0 {
        return;
    }
    let handle = images.add(terrain_image(&terrain));
    commands.spawn((
        MapTerrain,
        ImageNode::new(handle),
        Node { position_type: PositionType::Absolute, left: Val::Px(MAP[0]), top: Val::Px(MAP[1]), width: Val::Px(MAP[2]), height: Val::Px(MAP[3]), ..default() },
    ));
}

fn player_color(player: u8) -> Color {
    if player == LOCAL_PLAYER { Color::srgb(0.3, 0.95, 0.45) } else { Color::srgb(0.95, 0.35, 0.3) }
}

fn draw_units(mut commands: Commands, engine: Res<EngineHandle>, bounds: Res<MapBounds>, old: Query<Entity, With<UnitMarker>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let b = bounds.0;
    for u in visible_units(engine.0.as_ref()) {
        let (sx, sy) = screen_of(b, u.x as f32, u.y as f32);
        commands.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(sx - UNIT_SIZE / 2.0), top: Val::Px(sy - UNIT_SIZE / 2.0), width: Val::Px(UNIT_SIZE), height: Val::Px(UNIT_SIZE), ..default() }, BackgroundColor(player_color(u.owner)), UnitMarker));
    }
}

fn despawn_map(mut commands: Commands, old: Query<Entity, Or<(With<UnitMarker>, With<MapTerrain>)>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

fn map_input(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    engine: Res<EngineHandle>,
    bounds: Res<MapBounds>,
    selection: Res<Selection>,
    mut outbox: ResMut<Outbox>,
) {
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    let inside = cursor.x >= MAP[0] && cursor.x <= MAP[0] + MAP[2] && cursor.y >= MAP[1] && cursor.y <= MAP[1] + MAP[3];
    if !inside {
        return;
    }
    let (x, y) = engine_of(bounds.0, cursor.x, cursor.y);
    let orders = controls::move_orders(&selection, |u| engine.0.owner_of(u), LOCAL_PLAYER, x, y);
    for order in orders {
        outbox.0.push(WireOrder { player: order.player, cmd: order.kind, unit: order.unit, x: order.x, y: order.y, aux: order.aux });
    }
}
