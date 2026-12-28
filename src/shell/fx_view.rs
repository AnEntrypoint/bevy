use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::image::ImageSampler;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::sync_world::MainEntity;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::text::{EmSize, RemSize};
use bevy::ui::{ComputedStackIndex, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, UiSystems};
use bevy::ui_render::{stack_z_offsets, ExtractedGlyph, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, RenderUiSystems, UiCameraMap};

use super::chat_view::rgb;
use super::map_frame::{on_map, MapFrame};
use super::map_marks::extract_marks;
use super::match_view::{board, screen_of, BoardArea, LocalSeat, MapBounds, SeenUnits, ShellSet};
use super::pick3d::Ground;
use super::plugin::{playing, AppState, GameOut};
use super::seam::{Fx, OutEvent};
use super::ui_layer::swap_items;
use crate::games::moba::buff_fx;
use crate::games::moba::pings::{Note, PING_EVENT};

const MAX_DOTS: usize = 768;
const MAX_LIVE: usize = 160;
const DOT_PX: f32 = 6.0;
const DOT_TEXELS_PER_PIXEL: f32 = 4.0;
const FLOAT_PX: f32 = 16.0;
const RISE_PX: f32 = 48.0;
const BURST_SECONDS: f32 = 0.55;
const TRAIL_SECONDS: f32 = 0.3;
const TRAIL_DOTS: usize = 6;
const RING_DOTS: usize = 24;
const CHEST: f32 = 0.6;
const FX_LAYER: i32 = 12;
const FLOAT_LAYER: i32 = 13;
const PLAIN_PING_SECONDS: f32 = 4.0;
const SCALE_UNIT: f32 = 1000.0;
const CELL: f32 = 65536.0;
const GOLDEN_TURN: f32 = 2.399_963;

#[derive(Resource, Default)]
pub struct OrderMarks(pub Vec<(f32, f32, bool)>);

#[derive(SystemParam)]
pub struct Projector<'w, 's> {
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    ground: Option<Res<'w, Ground>>,
    frame: Option<Res<'w, MapFrame>>,
}

impl Projector<'_, '_> {
    pub fn pixel(&self, x: f32, y: f32, lift: f32) -> Option<Vec2> {
        let (camera, at) = self.cameras.iter().next()?;
        let floor = self.ground.as_ref()?.field.at(x, y);
        camera.world_to_viewport(&on_map(self.frame.as_deref(), at), Vec3::new(x, floor + lift, y)).ok()
    }

    fn screen(&self) -> Option<Vec2> {
        self.cameras.iter().next()?.0.logical_viewport_size()
    }

    pub fn view_box(&self, centre: Vec2) -> Option<(Vec2, Vec2)> {
        let (camera, at) = self.cameras.iter().next()?;
        let at = on_map(self.frame.as_deref(), at);
        let size = camera.logical_viewport_size()?;
        let ground = self.ground.as_ref()?;
        let floor = ground.field.at(centre.x, centre.y);
        let far = ground.size();
        let mut low = Vec2::INFINITY;
        let mut high = Vec2::NEG_INFINITY;
        for corner in [Vec2::ZERO, Vec2::new(size.x, 0.0), Vec2::new(0.0, size.y), size] {
            let ray = camera.viewport_to_world(&at, corner).ok()?;
            let down = -ray.direction.y;
            let hit = if down > 1e-3 { ray.origin + *ray.direction * ((ray.origin.y - floor) / down) } else { ray.origin + *ray.direction * far.length() };
            let point = Vec2::new(hit.x, hit.z).clamp(Vec2::ZERO, far);
            low = low.min(point);
            high = high.max(point);
        }
        Some((low, high))
    }
}

fn overlaps(screen: Option<Vec2>, low: Vec2, high: Vec2) -> bool {
    screen.is_none_or(|screen| high.cmpge(Vec2::ZERO).all() && low.cmple(screen).all())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Ring { from: f32, to: f32 },
    Burst { count: usize, speed: f32, lift: f32 },
    Shot { speed: f32, trail: bool, arc: bool },
    Rising { text: &'static str },
    Nova { from: f32, to: f32, spokes: usize, spin: f32 },
    Spiral { turns: f32, height: f32, motes: usize },
    Beam { segments: usize, jitter: f32 },
    Column { radius: f32, height: f32 },
    Zone { radius: f32, spokes: usize, spin: f32, motes: usize },
    Aura { radius: f32, rise: f32, motes: usize },
    Cone { length: f32, degrees: f32, count: usize },
    Orbit { count: usize, radius: f32, height: f32, speed: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind {
    shape: Shape,
    seconds: f32,
    colour: &'static str,
    arrive: &'static [&'static str],
}

const fn kind(shape: Shape, seconds: f32, colour: &'static str) -> Kind {
    Kind { shape, seconds, colour, arrive: &[] }
}

const SCHOOLS: [(&str, [f32; 3]); 18] = [
    ("fire", [1.0, 0.45, 0.1]),
    ("frost", [0.5, 0.85, 1.0]),
    ("lightning", [0.75, 0.85, 1.0]),
    ("nature", [0.4, 0.9, 0.35]),
    ("shadow", [0.45, 0.2, 0.65]),
    ("holy", [1.0, 0.95, 0.6]),
    ("arcane", [0.7, 0.45, 1.0]),
    ("poison", [0.6, 0.85, 0.2]),
    ("blood", [0.75, 0.1, 0.15]),
    ("earth", [0.65, 0.5, 0.3]),
    ("wind", [0.8, 0.95, 0.9]),
    ("physical", [0.9, 0.9, 0.9]),
    ("spell", [0.55, 0.4, 1.0]),
    ("missile", [1.0, 0.95, 0.7]),
    ("kill", [1.0, 0.45, 0.35]),
    ("level", [1.0, 0.9, 0.4]),
    ("respawn", [0.6, 1.0, 0.8]),
    ("flash", [1.0, 0.85, 0.8]),
];
const GOLD: u32 = 0xf2c53d;
const DAMAGE: u32 = 0xff5a4a;

fn colour_of(name: &str) -> Option<Color> {
    match name {
        "gold" => return Some(rgb(GOLD)),
        "damage" => return Some(rgb(DAMAGE)),
        _ => {}
    }
    if let Some(hex) = name.strip_prefix('#').filter(|hex| hex.len() == 6) {
        return u32::from_str_radix(hex, 16).ok().map(rgb);
    }
    SCHOOLS.iter().find(|row| row.0 == name).map(|row| Color::srgb(row.1[0], row.1[1], row.1[2]))
}

fn kind_of(name: &str) -> Option<Kind> {
    if let Some(school) = name.strip_prefix("fx_hit_") {
        let colour = SCHOOLS.iter().find(|row| row.0 == school)?.0;
        return Some(kind(Shape::Burst { count: 14, speed: 2.5, lift: 0.6 }, BURST_SECONDS, colour));
    }
    if let Some(school) = name.strip_prefix("fx_bolt_") {
        let colour = SCHOOLS.iter().find(|row| row.0 == school)?.0;
        return Some(kind(Shape::Shot { speed: 16.0, trail: true, arc: false }, 0.0, colour));
    }
    Some(match name {
        "cast_ring" => kind(Shape::Ring { from: 0.3, to: 1.4 }, 0.55, "spell"),
        "area_ring" => kind(Shape::Ring { from: 0.3, to: 3.0 }, 0.55, "spell"),
        "cast_burst" => kind(Shape::Burst { count: 14, speed: 2.5, lift: 0.6 }, BURST_SECONDS, "spell"),
        "spell_orb" => Kind { shape: Shape::Shot { speed: 14.0, trail: false, arc: false }, seconds: 0.0, colour: "spell", arrive: &["impact_ring", "impact_burst"] },
        "impact_ring" => kind(Shape::Ring { from: 0.2, to: 1.3 }, 0.55, "spell"),
        "impact_burst" => kind(Shape::Burst { count: 12, speed: 2.5, lift: 0.6 }, BURST_SECONDS, "spell"),
        "attack_arrow" => kind(Shape::Shot { speed: 14.0, trail: false, arc: true }, 0.0, "missile"),
        "melee_hit" => kind(Shape::Burst { count: 6, speed: 1.5, lift: 0.3 }, BURST_SECONDS, "missile"),
        "hit_flash" => kind(Shape::Burst { count: 5, speed: 1.8, lift: 0.6 }, 0.18, "flash"),
        "damage_text" => kind(Shape::Rising { text: "" }, 1.1, "damage"),
        "gold_text" => kind(Shape::Rising { text: "" }, 1.1, "gold"),
        "level_up" => kind(Shape::Rising { text: "LEVEL UP" }, 1.1, "gold"),
        "level_ring" => kind(Shape::Ring { from: 0.4, to: 2.4 }, 1.0, "level"),
        "level_burst" => kind(Shape::Burst { count: 20, speed: 3.0, lift: 0.2 }, BURST_SECONDS, "level"),
        "respawn_ring" => kind(Shape::Ring { from: 0.3, to: 2.2 }, 0.9, "respawn"),
        "respawn_burst" => kind(Shape::Burst { count: 16, speed: 2.5, lift: 0.2 }, BURST_SECONDS, "respawn"),
        "kill_burst" => kind(Shape::Burst { count: 18, speed: 3.5, lift: 0.8 }, BURST_SECONDS, "kill"),
        "fx_cast_ring" => kind(Shape::Ring { from: 0.3, to: 1.4 }, 0.5, "arcane"),
        "fx_cast_nova" => kind(Shape::Nova { from: 0.3, to: 2.0, spokes: 12, spin: 0.0 }, 0.6, "arcane"),
        "fx_cast_spiral" => kind(Shape::Spiral { turns: 2.0, height: 1.6, motes: 16 }, 0.7, "arcane"),
        "fx_spiral" => kind(Shape::Spiral { turns: 3.0, height: 2.0, motes: 20 }, 3.0, "arcane"),
        "fx_beam" => kind(Shape::Beam { segments: 8, jitter: 0.15 }, 0.35, "arcane"),
        "fx_column" => kind(Shape::Column { radius: 1.2, height: 5.0 }, 0.8, "arcane"),
        "fx_nova" => kind(Shape::Nova { from: 0.4, to: 4.0, spokes: 16, spin: 1.0 }, 0.7, "arcane"),
        "fx_zone" => kind(Shape::Zone { radius: 3.0, spokes: 8, spin: 0.5, motes: 12 }, 3.0, "arcane"),
        "fx_aura" => kind(Shape::Aura { radius: 1.2, rise: 1.5, motes: 12 }, 3.0, "arcane"),
        "fx_cone" => kind(Shape::Cone { length: 5.0, degrees: 50.0, count: 18 }, 0.5, "arcane"),
        "fx_orbit" => kind(Shape::Orbit { count: 4, radius: 1.4, height: 1.0, speed: 3.0 }, 3.0, "arcane"),
        "fx_flash" => kind(Shape::Burst { count: 10, speed: 2.0, lift: 0.8 }, 0.25, "arcane"),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dot {
    x: f32,
    y: f32,
    lift: f32,
    size: f32,
    alpha: f32,
}

#[derive(Clone, Debug)]
struct Live {
    kind: Kind,
    colour: Color,
    scale: f32,
    seconds: f32,
    age: f32,
    source: Option<u32>,
    target: Option<u32>,
    from: Vec2,
    to: Vec2,
    label: Option<Entity>,
}

struct PingMark {
    at: Vec2,
    from: Option<Vec2>,
    colour: Color,
    left: f32,
}

#[derive(Resource, Default)]
struct Effects {
    live: Vec<Live>,
    pings: Vec<PingMark>,
}

#[derive(Resource, Default)]
struct DotSheet {
    image: Handle<Image>,
    texels: f32,
    scale: f32,
    pixels: Vec<Pixel>,
}

#[derive(Component)]
struct DotLayer;

#[derive(Component)]
struct FloatLayer;

#[derive(Component)]
struct FloatText;

#[derive(Component, Clone, Copy, Default, PartialEq)]
struct FloatPlace(Vec2);

pub struct FxViewPlugin;

impl Plugin for FxViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OrderMarks>()
            .init_resource::<Effects>()
            .init_resource::<DotSheet>()
            .add_systems(Startup, spread_layers)
            .add_systems(OnEnter(AppState::Lobby), clear_effects)
            .add_systems(Update, (take_events, draw_effects).chain().in_set(ShellSet::Draw).run_if(playing))
            .add_systems(PostUpdate, move_floats.after(UiSystems::Layout).before(UiSystems::PostLayout));
        if app.world().contains_resource::<Assets<Image>>() {
            app.add_systems(PostUpdate, cut_dot_image);
        }
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, (extract_dots, extract_marks).in_set(RenderUiSystems::ExtractBackgrounds).after(RenderUiSystems::ExtractChanges).run_if(resource_exists::<ExtractedUiNodes>));
        }
    }
}

fn spread_layers(mut commands: Commands) {
    commands.spawn((DotLayer, Node { position_type: PositionType::Absolute, ..default() }, GlobalZIndex(FX_LAYER)));
    commands.spawn((FloatLayer, Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, GlobalZIndex(FLOAT_LAYER)));
}

fn clear_effects(mut commands: Commands, mut effects: ResMut<Effects>, mut sheet: ResMut<DotSheet>) {
    for label in effects.live.drain(..).filter_map(|effect| effect.label) {
        commands.entity(label).despawn();
    }
    effects.pings.clear();
    sheet.pixels.clear();
}

fn dot_coverage(from_middle: Vec2, radius: f32) -> f32 {
    let past_the_edge = (from_middle.length_squared() - radius * radius) / (2.0 * from_middle.length()).max(f32::EPSILON);
    (0.5 - past_the_edge).clamp(0.0, 1.0)
}

fn dot_image(scale: f32) -> Image {
    let across = DOT_PX * scale;
    let side = (across * DOT_TEXELS_PER_PIXEL).ceil().max(1.0) as u32;
    let place = |texel: u32| ((texel as f32 + 0.5) / side as f32 - 0.5) * across;
    let texels = (0..side)
        .flat_map(|y| (0..side).map(move |x| Vec2::new(place(x), place(y))))
        .flat_map(|at| [255, 255, 255, (dot_coverage(at, across / 2.0) * 255.0).round() as u8])
        .collect();
    let mut image = Image::new(Extent3d { width: side, height: side, depth_or_array_layers: 1 }, TextureDimension::D2, texels, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::linear();
    image
}

fn cut_dot_image(layer: Query<&ComputedUiRenderTargetInfo, With<DotLayer>>, mut sheet: ResMut<DotSheet>, mut images: ResMut<Assets<Image>>) {
    let Ok(target) = layer.single() else { return };
    if sheet.scale == target.scale_factor() {
        return;
    }
    let image = dot_image(target.scale_factor());
    sheet.scale = target.scale_factor();
    sheet.texels = image.width() as f32;
    sheet.image = images.add(image);
}

struct DotRun {
    colour: LinearRgba,
    size: f32,
    glyphs: Vec<ExtractedGlyph>,
}

fn dot_runs(pixels: &[Pixel], scale: f32, texels: f32) -> Vec<DotRun> {
    let mut runs: Vec<DotRun> = Vec::new();
    for pixel in pixels {
        let paint = pixel.colour.to_linear();
        let colour = paint.with_alpha(1.0);
        let same = runs.iter().rposition(|run| run.colour != colour).map_or(0, |other| other + 1);
        let at = runs[same..].iter().position(|run| run.size == pixel.size).map_or(runs.len(), |found| same + found);
        if at == runs.len() {
            runs.push(DotRun { colour, size: pixel.size, glyphs: Vec::new() });
        }
        let zoom = pixel.size * scale / texels;
        runs[at].glyphs.push(ExtractedGlyph { color: paint, translation: pixel.at * scale / zoom, rect: Rect::from_corners(Vec2::ZERO, Vec2::splat(texels)) });
    }
    runs
}

type DotLayerParts = (Entity, &'static ComputedStackIndex, &'static ComputedUiRenderTargetInfo, &'static ComputedUiTargetCamera, &'static InheritedVisibility);

fn extract_dots(mut commands: Commands, mut nodes: ResMut<ExtractedUiNodes>, sheet: Extract<Res<DotSheet>>, layer: Extract<Query<DotLayerParts, With<DotLayer>>>, cameras: Extract<UiCameraMap>) {
    let Ok((layer, stack, target, camera, visible)) = layer.single() else { return };
    let layer = MainEntity::from(layer);
    if !sheet.is_changed() && !nodes.changed.contains(&layer) {
        return;
    }
    let shown = sheet.texels != 0.0 && visible.get();
    let mut cameras = cameras.get_mapper();
    let runs = if shown { dot_runs(&sheet.pixels, target.scale_factor(), sheet.texels) } else { Vec::new() };
    let items = runs.into_iter().map(|run| {
        let zoom = run.size * target.scale_factor() / sheet.texels;
        ExtractedUiNode {
            z_order: stack.0 as f32 + stack_z_offsets::BACKGROUND_COLOR,
            image: sheet.image.id(),
            clip: None,
            item: ExtractedUiItem::Glyphs { glyphs: run.glyphs },
            transform: Affine2::from_scale(Vec2::splat(zoom)),
        }
    });
    swap_items(&mut commands, &mut nodes, layer, cameras.map(camera), items);
}

type FloatParts = (&'static UiTransform, &'static ComputedNode, &'static ComputedUiRenderTargetInfo, &'static ChildOf, &'static mut UiGlobalTransform);

fn move_floats(mut floats: Query<FloatParts, (With<FloatText>, Changed<FloatPlace>)>, layers: Query<(&ComputedNode, &UiGlobalTransform), Without<FloatText>>) {
    for (own, node, target, layer, mut placed) in &mut floats {
        let Ok((layer_node, layer_middle)) = layers.get(layer.parent()) else { continue };
        let mut local = own.compute_affine(target.scale_factor(), node.size(), target.physical_size().as_vec2(), EmSize(FLOAT_PX), RemSize::default());
        local.translation += 0.5 * (node.size() - layer_node.size());
        placed.set_if_neq(UiGlobalTransform::from(Affine2::from(layer_middle) * local));
    }
}

fn unit_at(seen: &SeenUnits, id: Option<u32>) -> Option<Vec2> {
    let id = id?;
    seen.units.binary_search_by_key(&id, |u| u.id).ok().map(|at| Vec2::new(seen.units[at].x, seen.units[at].y))
}

fn cells(x: i64, y: i64) -> Vec2 {
    Vec2::new(x as f32 / CELL, y as f32 / CELL)
}

fn live_from(fx: &Fx, find: impl Fn(Option<u32>) -> Option<Vec2>) -> Option<Live> {
    let mut kind = kind_of(&fx.kind)?;
    let source = fx.source.and_then(|id| u32::try_from(id).ok());
    let target = fx.target.and_then(|id| u32::try_from(id).ok());
    let point = (fx.x != 0 || fx.y != 0).then(|| cells(fx.x, fx.y));
    let (caster, struck) = (find(source), find(target));
    let to = struck.or(point).or(caster)?;
    let from = caster.or(point).unwrap_or(to);
    if let (Shape::Aura { motes, .. }, Some(look)) = (&mut kind.shape, buff_fx::look(&fx.text)) {
        *motes = usize::try_from(look.motes).unwrap_or(*motes);
    }
    let seconds = match kind.shape {
        Shape::Shot { speed, .. } => (if fx.seconds > 0.0 { fx.seconds as f32 } else { from.distance(to) / speed }).max(0.05),
        _ if fx.seconds > 0.0 => fx.seconds as f32,
        _ => kind.seconds,
    };
    let scale = if fx.radius > 0 { fx.radius as f32 / SCALE_UNIT } else { 1.0 };
    let colour = colour_of(&fx.colour).or_else(|| colour_of(kind.colour)).unwrap_or(Color::WHITE);
    Some(Live { kind, colour, scale, seconds, age: 0.0, source, target, from, to, label: None })
}

impl Live {
    fn follow(&mut self, find: impl Fn(Option<u32>) -> Option<Vec2>) {
        if let Some(at) = find(self.target) {
            self.to = at;
        }
        if matches!(self.kind.shape, Shape::Shot { .. }) {
            return;
        }
        if let Some(at) = find(self.source) {
            if self.target.is_none() && self.from == self.to {
                self.to = at;
            }
            self.from = at;
        }
    }

    fn dots(&self, out: &mut Vec<Dot>) {
        let t = (self.age / self.seconds).clamp(0.0, 1.0);
        let fade = 1.0 - t;
        let size = DOT_PX * self.scale.clamp(0.7, 1.6);
        let mut put = |at: Vec2, lift: f32, size: f32, alpha: f32| out.push(Dot { x: at.x, y: at.y, lift, size, alpha });
        let around = |centre: Vec2, angle: f32, radius: f32| centre + Vec2::from_angle(angle) * radius;
        match self.kind.shape {
            Shape::Ring { from, to } => {
                let radius = (from + (to - from) * t) * self.scale;
                for i in 0..RING_DOTS {
                    put(around(self.to, TAU * i as f32 / RING_DOTS as f32, radius), 0.05, size, fade);
                }
            }
            Shape::Burst { count, speed, lift } => {
                for i in 0..count {
                    let reach = speed * self.age * self.scale * (0.6 + 0.4 * (i % 3) as f32 / 2.0);
                    let climb = lift + (i % 4) as f32 * 0.25 * self.age * speed - 2.0 * self.age * self.age;
                    put(around(self.to, GOLDEN_TURN * i as f32, reach), climb.max(0.0), size, fade);
                }
            }
            Shape::Shot { trail, arc, .. } => {
                let hop = |t: f32| CHEST + if arc { (t * (1.0 - t)) * 4.0 * 0.5 } else { 0.0 };
                put(self.from.lerp(self.to, t), hop(t), size * 1.6, 1.0);
                let tail = if trail { TRAIL_DOTS } else { 0 };
                for i in 1..=tail {
                    let back = t - TRAIL_SECONDS * i as f32 / TRAIL_DOTS as f32 / self.seconds;
                    if back > 0.0 {
                        put(self.from.lerp(self.to, back), hop(back), size, 1.0 - i as f32 / (TRAIL_DOTS + 1) as f32);
                    }
                }
            }
            Shape::Rising { .. } => {}
            Shape::Nova { from, to, spokes, spin } => {
                let radius = (from + (to - from) * t) * self.scale;
                for i in 0..spokes {
                    let angle = TAU * i as f32 / spokes as f32 + spin * self.age;
                    put(around(self.to, angle, radius), 0.1, size, fade);
                    put(around(self.to, angle, radius * 0.6), 0.1, size * 0.7, fade * 0.7);
                }
            }
            Shape::Spiral { turns, height, motes } => {
                for i in 0..motes {
                    let along = i as f32 / motes as f32;
                    let climb = (along + t) % 1.0;
                    put(around(self.to, TAU * turns * climb, 0.8 * self.scale), height * climb, size, fade.max(0.25) * (1.0 - climb * 0.5));
                }
            }
            Shape::Beam { segments, jitter } => {
                let side = (self.to - self.from).normalize_or_zero().perp();
                let steps = segments * 3;
                for i in 0..=steps {
                    let along = i as f32 / steps as f32;
                    let sway = (i as f32 * 2.1 + self.age * 60.0).sin() * jitter * (along * (1.0 - along) * 4.0);
                    put(self.from.lerp(self.to, along) + side * sway, CHEST, size, fade);
                }
            }
            Shape::Column { radius, height } => {
                let grown = radius * self.scale * (t / 0.2).min(1.0);
                for i in 0..RING_DOTS {
                    let level = (i % 4) as f32 / 4.0;
                    put(around(self.to, GOLDEN_TURN * i as f32, grown), height * level, size, fade);
                }
            }
            Shape::Zone { radius, spokes, spin, motes } => {
                let radius = radius * self.scale;
                let alpha = (fade * 4.0).min(1.0) * 0.8;
                for i in 0..RING_DOTS {
                    put(around(self.to, TAU * i as f32 / RING_DOTS as f32, radius), 0.05, size, alpha);
                }
                for i in 0..spokes {
                    put(around(self.to, TAU * i as f32 / spokes as f32 + spin * self.age, radius * 0.6), 0.05, size, alpha * 0.7);
                }
                for i in 0..motes {
                    let climb = (self.age * 0.5 + i as f32 / motes as f32) % 1.0;
                    put(around(self.to, GOLDEN_TURN * i as f32, radius * ((i as f32 + 0.5) / motes as f32).sqrt()), climb, size * 0.7, alpha * (1.0 - climb));
                }
            }
            Shape::Aura { radius, rise, motes } => {
                let alpha = (fade * 4.0).min(1.0) * (0.75 + 0.25 * (self.age * TAU).sin());
                for i in 0..motes {
                    let climb = (self.age * 0.5 + i as f32 / motes as f32) % 1.0;
                    put(around(self.to, GOLDEN_TURN * i as f32, radius * self.scale), rise * climb, size * 0.8, alpha * (1.0 - climb * 0.6));
                }
            }
            Shape::Cone { length, degrees, count } => {
                let facing = (self.to - self.from).to_angle();
                let spread = degrees.to_radians();
                for i in 0..count {
                    let angle = facing + spread * (i as f32 / (count - 1).max(1) as f32 - 0.5);
                    let reach = length * self.scale * t * (0.7 + 0.3 * (i % 3) as f32 / 2.0);
                    put(around(self.from, angle, reach), 0.3, size, fade);
                }
            }
            Shape::Orbit { count, radius, height, speed } => {
                for i in 0..count {
                    put(around(self.from, TAU * i as f32 / count as f32 + speed * self.age, radius * self.scale), height, size * 1.3, (fade * 4.0).min(1.0));
                }
            }
        }
    }
}

fn take_events(
    mut commands: Commands,
    time: Res<Time>,
    seat: Res<LocalSeat>,
    seen: Res<SeenUnits>,
    floats: Query<Entity, With<FloatLayer>>,
    mut events: MessageReader<GameOut>,
    mut marks: ResMut<OrderMarks>,
    mut effects: ResMut<Effects>,
) {
    let find = |id: Option<u32>| unit_at(&seen, id);
    let seconds = time.delta_secs();
    let Effects { live, pings } = &mut *effects;
    for ping in pings.iter_mut() {
        ping.left -= seconds;
    }
    pings.retain(|ping| ping.left > 0.0);
    let mut arrived: Vec<Live> = Vec::new();
    live.retain_mut(|effect| {
        effect.age += seconds;
        effect.follow(find);
        if effect.age < effect.seconds {
            return true;
        }
        if let Some(label) = effect.label {
            commands.entity(label).despawn();
        }
        let hit = match effect.kind.shape {
            Shape::Shot { trail: true, .. } => Some(format!("fx_hit_{}", effect.kind.colour)),
            _ => None,
        };
        for name in effect.kind.arrive.iter().copied().chain(hit.as_deref()) {
            if let Some(kind) = kind_of(name) {
                arrived.push(Live { kind, seconds: kind.seconds, age: 0.0, source: None, from: effect.to, label: None, ..effect.clone() });
            }
        }
        false
    });
    live.append(&mut arrived);
    for (x, y, attack) in marks.0.drain(..) {
        let at = Vec2::new(x, y);
        let colour = if attack { rgb(0xff4d4d) } else { rgb(0x66ff66) };
        live.push(Live { kind: kind(Shape::Ring { from: 0.7, to: 0.1 }, 0.5, "spell"), colour, scale: 1.0, seconds: 0.5, age: 0.0, source: None, target: None, from: at, to: at, label: None });
    }
    for GameOut(event) in events.read() {
        match event {
            OutEvent::Effect(fx) if live.len() < MAX_LIVE => {
                let Some(mut effect) = live_from(fx, find) else { continue };
                if let (Shape::Rising { text }, Ok(layer)) = (effect.kind.shape, floats.single()) {
                    let shown = if fx.text.is_empty() { text } else { fx.text.as_str() };
                    let label = commands.spawn((
                        (FloatText, FloatPlace::default()),
                        Text::new(shown),
                        TextFont { font_size: FontSize::Px(FLOAT_PX), ..default() },
                        TextColor(effect.colour),
                        TextLayout::no_wrap(),
                        Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), ..default() },
                        Visibility::Hidden,
                        ChildOf(layer),
                    ));
                    effect.label = Some(label.id());
                }
                live.push(effect);
            }
            OutEvent::Event { name, player, x, y, text } if name == PING_EVENT && player.is_none_or(|to| to == seat.0) => {
                let note = Note::decode(text);
                let colour = note.as_ref().map_or(text.as_str(), |note| note.colour.as_str());
                pings.push(PingMark {
                    at: cells(*x, *y),
                    from: note.as_ref().and_then(|note| note.from).map(|(x, y)| cells(x, y)),
                    colour: colour_of(colour).unwrap_or(Color::WHITE),
                    left: note.as_ref().map_or(PLAIN_PING_SECONDS, |note| note.seconds as f32),
                });
            }
            _ => {}
        }
    }
}

fn ping_dots(ping: &PingMark, out: &mut Vec<Dot>) {
    let beat = 1.0 - ping.left.fract();
    for i in 0..RING_DOTS {
        let at = ping.at + Vec2::from_angle(TAU * i as f32 / RING_DOTS as f32) * (0.3 + 1.5 * beat);
        out.push(Dot { x: at.x, y: at.y, lift: 0.1, size: DOT_PX, alpha: 1.0 - beat * 0.6 });
    }
    if let Some(from) = ping.from {
        let steps = (from.distance(ping.at) as usize).clamp(1, 40);
        for i in 0..steps {
            let at = from.lerp(ping.at, i as f32 / steps as f32);
            out.push(Dot { x: at.x, y: at.y, lift: 0.1, size: DOT_PX * 0.7, alpha: 0.7 });
        }
    }
}

#[derive(Clone, Copy)]
struct Pixel {
    at: Vec2,
    size: f32,
    colour: Color,
}

fn draw_effects(
    projector: Projector,
    area: Res<BoardArea>,
    bounds: Res<MapBounds>,
    effects: Res<Effects>,
    mut sheet: ResMut<DotSheet>,
    mut labels: Query<(&mut UiTransform, &mut FloatPlace, &mut Visibility, &ComputedNode), With<FloatText>>,
) {
    if effects.pings.is_empty() && effects.live.is_empty() && sheet.pixels.is_empty() {
        return;
    }
    let board_rect = board(area.rect, bounds.0);
    let covered = |p: Vec2| p.x >= board_rect[0] && p.y >= board_rect[1] && p.x <= board_rect[0] + board_rect[2] && p.y <= board_rect[1] + board_rect[3];
    let screen = projector.screen();
    let pixels = &mut sheet.pixels;
    pixels.clear();
    let mut scratch: Vec<Dot> = Vec::new();
    let flush = |scratch: &mut Vec<Dot>, colour: Color, pixels: &mut Vec<Pixel>| {
        for dot in scratch.drain(..) {
            if pixels.len() >= MAX_DOTS {
                continue;
            }
            if let Some(at) = projector.pixel(dot.x, dot.y, dot.lift).filter(|&p| !covered(p) && overlaps(screen, p - dot.size, p + dot.size)) {
                pixels.push(Pixel { at, size: dot.size, colour: colour.with_alpha(dot.alpha.clamp(0.0, 1.0)) });
            }
        }
    };
    for ping in &effects.pings {
        let r = screen_of(area.rect, bounds.0, ping.at.x, ping.at.y);
        let beat = 1.0 - ping.left.fract();
        for i in 0..8 {
            let at = Vec2::from(r) + Vec2::from_angle(TAU * i as f32 / 8.0) * (3.0 + 9.0 * beat);
            pixels.push(Pixel { at, size: 3.0, colour: ping.colour });
        }
    }
    if !area.full {
        for ping in &effects.pings {
            ping_dots(ping, &mut scratch);
            flush(&mut scratch, ping.colour, &mut *pixels);
        }
        for effect in &effects.live {
            effect.dots(&mut scratch);
            flush(&mut scratch, effect.colour, &mut *pixels);
        }
    }
    for effect in &effects.live {
        let Some((mut transform, mut held, mut visibility, node)) = effect.label.and_then(|label| labels.get_mut(label).ok()) else { continue };
        let above = if area.full { None } else { projector.pixel(effect.to.x, effect.to.y, CHEST * 2.0).filter(|&p| !covered(p)) };
        let place = above.map(|at| Vec2::new(at.x - FLOAT_PX, at.y - RISE_PX * effect.age / effect.seconds)).filter(|&place| overlaps(screen, place, place + node.size() * node.inverse_scale_factor()));
        visibility.set_if_neq(if place.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(place) = place {
            transform.bypass_change_detection().translation = Val2::px(place.x, place.y);
            held.set_if_neq(FloatPlace(place));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::shell::map_frame::tests::{hills, page};
    use crate::shell::ui_idle::UiIdlePlugin;
    use crate::shell::ui_test::{set_scale, settle, ui_app_with};

    #[derive(Resource, Default)]
    struct Layouts(u32);

    fn float_app(scale: f32) -> (App, Entity) {
        let mut app = ui_app_with(|app| {
            app.add_plugins(UiIdlePlugin);
        });
        set_scale(&mut app, scale);
        app.init_resource::<Layouts>()
            .add_systems(Startup, spread_layers)
            .add_systems(PostUpdate, (|mut layouts: ResMut<Layouts>| layouts.0 += 1).in_set(UiSystems::Layout))
            .add_systems(PostUpdate, move_floats.after(UiSystems::Layout).before(UiSystems::PostLayout));
        app.update();
        let world = app.world_mut();
        let layer = world.query_filtered::<Entity, With<FloatLayer>>().single(world).expect("the layer of the floats");
        let label = world.spawn((FloatText, FloatPlace::default(), Text::new("+63"), TextFont { font_size: FontSize::Px(FLOAT_PX), ..default() }, TextLayout::no_wrap(), Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), ..default() }, ChildOf(layer))).id();
        settle(&mut app);
        (app, label)
    }

    #[test]
    fn a_rising_number_moves_without_a_layout_to_where_a_layout_would_put_it() {
        for scale in [1.0, 1.5] {
            let ((mut moved, moved_label), (mut laid, laid_label)) = (float_app(scale), float_app(scale));
            let before = moved.world().resource::<Layouts>().0;
            for step in 0..20 {
                let place = Vec2::new(400.3 + step as f32 * 7.1, 300.8 - step as f32 * 2.3);
                let translation = Val2::px(place.x, place.y);
                let world = moved.world_mut();
                world.get_mut::<UiTransform>(moved_label).expect("a transform").bypass_change_detection().translation = translation;
                world.get_mut::<FloatPlace>(moved_label).expect("a place").set_if_neq(FloatPlace(place));
                laid.world_mut().get_mut::<UiTransform>(laid_label).expect("a transform").translation = translation;
                moved.update();
                laid.update();
                assert_eq!(moved.world().get::<UiGlobalTransform>(moved_label), laid.world().get::<UiGlobalTransform>(laid_label), "step {step} at scale {scale}");
            }
            assert_eq!(moved.world().resource::<Layouts>().0, before);
        }
    }

    fn places(id: Option<u32>) -> Option<Vec2> {
        match id? {
            1 => Some(Vec2::new(10.0, 10.0)),
            2 => Some(Vec2::new(26.0, 10.0)),
            _ => None,
        }
    }

    fn effect(kind: &str) -> Fx {
        Fx { kind: kind.to_owned(), ..Fx::default() }
    }

    #[test]
    fn a_bolt_flies_from_its_caster_and_reaches_a_target_that_moves() {
        let mut bolt = live_from(&Fx { source: Some(1), target: Some(2), ..effect("fx_bolt_fire") }, places).expect("a known kind");
        assert_eq!((bolt.from, bolt.to), (Vec2::new(10.0, 10.0), Vec2::new(26.0, 10.0)));
        assert!((bolt.seconds - 1.0).abs() < 1e-4, "sixteen cells at sixteen cells a second");
        bolt.follow(|id| (id == Some(2)).then(|| Vec2::new(26.0, 14.0)));
        bolt.age = bolt.seconds;
        let mut dots = Vec::new();
        bolt.dots(&mut dots);
        assert_eq!((dots[0].x, dots[0].y), (26.0, 14.0));
    }

    #[test]
    fn an_arrow_takes_the_flight_time_the_game_gives_it() {
        let arrow = live_from(&Fx { source: Some(1), target: Some(2), seconds: 0.5, ..effect("attack_arrow") }, places).expect("a known kind");
        assert_eq!(arrow.seconds, 0.5);
    }

    #[test]
    fn the_radius_scales_the_ring_and_an_unset_radius_is_normal_size() {
        let reach = |radius: i64| {
            let mut ring = live_from(&Fx { x: 65536 * 5, y: 65536 * 5, radius, ..effect("area_ring") }, places).expect("a known kind");
            ring.age = ring.seconds;
            let mut dots = Vec::new();
            ring.dots(&mut dots);
            dots[0].x - 5.0
        };
        assert!((reach(0) - 3.0).abs() < 1e-3);
        assert!((reach(1000) - 3.0).abs() < 1e-3);
        assert!((reach(2000) - 6.0).abs() < 1e-3);
    }

    #[test]
    fn a_buff_aura_takes_its_time_and_motes_from_the_buff() {
        let aura = live_from(&Fx { target: Some(2), text: "invulnerable".to_owned(), seconds: 5.0, colour: "holy".to_owned(), ..effect("fx_aura") }, places).expect("a known kind");
        assert_eq!(aura.seconds, 5.0);
        assert!(matches!(aura.kind.shape, Shape::Aura { motes: 10, .. }));
        assert_eq!(aura.colour, colour_of("holy").expect("a school"));
    }

    #[test]
    fn an_effect_out_of_view_draws_no_dot_and_no_number() {
        let centre = Vec2::splat(32.0);
        for (at, seen) in [(centre, true), (Vec2::new(2.0, 32.0), false)] {
            let mut world = page(hills(), centre, None);
            let pixel = world.run_system_once(move |projector: Projector| projector.pixel(at.x, at.y, 0.0)).expect("the projector runs").expect("the point is in front of the camera");
            assert_eq!(pixel.x >= 0.0, seen, "{at} falls on {pixel}");
            let label = world.spawn((FloatText, FloatPlace::default(), UiTransform::default(), Visibility::Hidden, ComputedNode::default())).id();
            let place = |kind: &str| live_from(&Fx { x: (at.x * CELL) as i64, y: (at.y * CELL) as i64, ..effect(kind) }, places).expect("a known kind");
            let number = Live { label: Some(label), ..place("damage_text") };
            world.insert_resource(Effects { live: vec![place("fx_aura"), number], pings: Vec::new() });
            world.insert_resource(MapBounds([0.0, 0.0, 64.0, 64.0]));
            world.init_resource::<BoardArea>();
            world.init_resource::<DotSheet>();
            world.run_system_once(draw_effects).expect("the effects are drawn");
            assert_eq!(world.resource::<DotSheet>().pixels.len(), if seen { 12 } else { 0 });
            assert_eq!(world.get::<Visibility>(label).copied(), Some(if seen { Visibility::Inherited } else { Visibility::Hidden }));
        }
    }

    #[test]
    fn an_unknown_effect_or_one_without_a_place_draws_nothing() {
        assert!(live_from(&effect("no_such_kind"), places).is_none());
        assert!(live_from(&Fx { target: Some(77), ..effect("cast_ring") }, places).is_none());
    }

    #[test]
    fn a_dot_is_round_soft_at_its_rim_and_as_wide_as_its_node_was() {
        for scale in [1.0, 1.5, 2.0] {
            let image = dot_image(scale);
            let side = image.width() as usize;
            let texels = image.data.as_ref().expect("the image is painted here");
            let alpha = |x: usize, y: usize| texels[(y * side + x) * 4 + 3];
            assert_eq!(alpha(side / 2, side / 2), 255);
            assert_eq!(alpha(0, 0), 0);
            assert!((150..=170).contains(&alpha(0, side / 2)), "the rim at scale {scale} is {}", alpha(0, side / 2));
            let covered: f32 = (0..side * side).map(|at| f32::from(texels[at * 4 + 3]) / 255.0).sum::<f32>() * (DOT_PX / side as f32).powi(2);
            assert!((covered - std::f32::consts::PI * 9.0).abs() < 1.5, "a dot covers {covered} square pixels at scale {scale}");
        }
    }

    #[test]
    fn the_runs_of_a_sheet_put_every_dot_where_and_as_large_as_asked_in_an_order_that_looks_the_same() {
        let (red, blue) = (Color::srgb(1.0, 0.0, 0.0), Color::srgb(0.0, 0.0, 1.0));
        let pixel = |x: f32, size: f32, colour: Color, alpha: f32| Pixel { at: Vec2::new(x, 40.0), size, colour: colour.with_alpha(alpha) };
        let pixels = [pixel(10.0, 6.0, red, 1.0), pixel(20.0, 3.0, red, 0.5), pixel(30.0, 6.0, red, 0.25), pixel(40.0, 6.0, blue, 1.0), pixel(50.0, 6.0, red, 1.0)];
        let (scale, texels) = (1.5, 36.0);
        let drawn: Vec<Vec<(f32, f32, f32)>> = dot_runs(&pixels, scale, texels)
            .iter()
            .map(|run| {
                let zoom = run.size * scale / texels;
                run.glyphs
                    .iter()
                    .map(|glyph| {
                        assert!((glyph.translation.y * zoom - 60.0).abs() < 1e-3);
                        ((glyph.translation.x * zoom / scale).round(), (glyph.rect.width() * zoom / scale).round(), glyph.color.alpha)
                    })
                    .collect()
            })
            .collect();
        assert_eq!(drawn, [vec![(10.0, 6.0, 1.0), (30.0, 6.0, 0.25)], vec![(20.0, 3.0, 0.5)], vec![(40.0, 6.0, 1.0)], vec![(50.0, 6.0, 1.0)]], "dots of one colour may change places, dots of two colours may not");
    }
}
