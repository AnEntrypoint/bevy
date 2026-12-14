use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;

use super::editor::Paint;
use super::seam::Engine;
use crate::games::moba::witness::MOBA;

const CELL_PX: f32 = 6.0;
const MAX_UNITS: usize = 256;
const TILE_KEYS: [(KeyCode, u8); 8] = [
    (KeyCode::Digit1, 0),
    (KeyCode::Digit2, 1),
    (KeyCode::Digit3, 2),
    (KeyCode::Digit4, 3),
    (KeyCode::Digit5, 4),
    (KeyCode::Digit6, 5),
    (KeyCode::Digit7, 6),
    (KeyCode::Digit8, 7),
];

#[derive(Resource, Default)]
pub struct Editor {
    open: bool,
    paint: Option<Paint>,
    brush: u8,
    image: Option<Handle<Image>>,
    sprite: Option<Entity>,
    camera: Option<Entity>,
}

#[derive(Component)]
struct EditorSprite;

#[derive(Component)]
struct EditorCamera;

fn tile_rgba(tile: u8) -> [u8; 4] {
    let t = tile as u32;
    [(t * 67) as u8, (t * 131 + 40) as u8, (t * 29 + 90) as u8, 255]
}

fn grid_image(paint: &Paint, w: usize, h: usize) -> Image {
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&tile_rgba(paint.tile_at(x, y).unwrap_or(0)));
        }
    }
    let mut image = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn open_map() -> Result<Paint, String> {
    let world = crate::engine::adapter::load_native(MOBA.image, MOBA.rules, MAX_UNITS)?;
    let terrain = world.terrain();
    Paint::new(terrain.w, terrain.h, terrain.tiles).map_err(str::to_owned)
}

pub fn editor_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut editor: ResMut<Editor>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if editor.open {
        close(&mut editor, &mut commands);
        return;
    }
    if editor.paint.is_none() {
        match open_map() {
            Ok(paint) => {
                editor.paint = Some(paint);
                editor.brush = 1;
            }
            Err(e) => {
                error!("editor: {e}");
                return;
            }
        }
    }
    let Some(paint) = editor.paint.as_ref() else { return };
    let image = images.add(grid_image(paint, paint.width(), paint.height()));
    let size = Vec2::new(paint.width() as f32, paint.height() as f32) * CELL_PX;
    let camera = commands.spawn((Camera2d, EditorCamera)).id();
    let sprite = commands
        .spawn((Sprite { image: image.clone(), custom_size: Some(size), ..default() }, EditorSprite))
        .id();
    editor.image = Some(image);
    editor.sprite = Some(sprite);
    editor.camera = Some(camera);
    editor.open = true;
}

fn close(editor: &mut Editor, commands: &mut Commands) {
    if let Some(e) = editor.sprite.take() {
        commands.entity(e).despawn();
    }
    if let Some(e) = editor.camera.take() {
        commands.entity(e).despawn();
    }
    editor.image = None;
    editor.open = false;
}

pub fn editor_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut editor: ResMut<Editor>,
    mut images: ResMut<Assets<Image>>,
) {
    if !editor.open {
        return;
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    for (key, tile) in TILE_KEYS {
        if keys.just_pressed(key) {
            editor.brush = tile;
        }
    }
    let mut dirty = false;
    if ctrl && keys.just_pressed(KeyCode::KeyZ) {
        dirty |= editor.paint.as_mut().is_some_and(|p| p.undo());
    }
    if ctrl && keys.just_pressed(KeyCode::KeyY) {
        dirty |= editor.paint.as_mut().is_some_and(|p| p.redo());
    }
    if mouse.pressed(MouseButton::Left) {
        let brush = editor.brush;
        let cell = match (windows.single(), editor.paint.as_ref()) {
            (Ok(window), Some(paint)) => window.cursor_position().map(|cursor| {
                let (w, h) = (paint.width() as f32, paint.height() as f32);
                let x = ((cursor.x - window.width() / 2.0) / CELL_PX + w / 2.0).floor() as i32;
                let y = ((window.height() / 2.0 - cursor.y) / CELL_PX + h / 2.0).floor() as i32;
                (x, y)
            }),
            _ => None,
        };
        if let (Some(cell), Some(paint)) = (cell, editor.paint.as_mut()) {
            dirty |= paint.stroke(&[cell], brush) > 0;
        }
    }
    if dirty {
        if let (Some(paint), Some(handle)) = (editor.paint.as_ref(), editor.image.as_ref()) {
            if let Some(mut image) = images.get_mut(handle) {
                *image = grid_image(paint, paint.width(), paint.height());
            }
        }
    }
}
