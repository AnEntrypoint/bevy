use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::IsDefaultUiCamera;
use bevy::ui_render::{UiMeta, UiRedraw, UiRedrawCounts};

use crate::offscreen::{add_target, capture, headless_app, pump, render_lock, texel};

const MOST_BYTES_OF_ONE_BOX: u64 = 4 * 128;

struct Parts {
    boxes: Vec<Entity>,
    words: Entity,
    clipping: Entity,
}

struct Shown {
    app: App,
    target: Handle<Image>,
    parts: Parts,
}

fn checker(app: &mut App) -> Handle<Image> {
    let texels = (0..64).flat_map(|at: u32| if (at / 8 + at) % 2 == 0 { [255, 80, 40, 255] } else { [40, 80, 255, 255] }).collect();
    let image = Image::new(Extent3d { width: 8, height: 8, depth_or_array_layers: 1 }, TextureDimension::D2, texels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    app.world_mut().resource_mut::<Assets<Image>>().add(image)
}

fn at(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node { position_type: PositionType::Absolute, left: Val::Px(left), top: Val::Px(top), width: Val::Px(width), height: Val::Px(height), ..default() }
}

fn panel() -> Shown {
    let mut app = headless_app();
    app.finish();
    app.cleanup();
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    let picture = checker(&mut app);
    let world = app.world_mut();
    world.spawn((Camera2d, IsDefaultUiCamera, Msaa::Off, RenderTarget::from(target.clone())));
    let boxes: Vec<Entity> = (0..6).map(|i| world.spawn((at(10.0 + 30.0 * i as f32, 10.0, 24.0, 24.0), BackgroundColor(Color::srgb(0.2 + 0.1 * i as f32, 0.6, 0.3)))).id()).collect();
    world.spawn((at(20.0, 60.0, 40.0, 40.0), ImageNode::new(picture)));
    world.spawn((Node { border: UiRect::all(Val::Px(3.0)), ..at(80.0, 60.0, 50.0, 40.0) }, BorderColor::all(Color::WHITE), BackgroundColor(Color::srgba(0.9, 0.2, 0.2, 0.5))));
    let words = world.spawn((at(150.0, 60.0, 160.0, 30.0), Text::new("895 gold"))).id();
    let clipping = world.spawn((Node { overflow: Overflow::clip(), ..at(20.0, 120.0, 60.0, 30.0) }, BackgroundColor(Color::BLACK))).id();
    world.spawn((at(40.0, 10.0, 60.0, 40.0), BackgroundColor(Color::WHITE), ChildOf(clipping)));
    let mut shown = Shown { app, target, parts: Parts { boxes, words, clipping } };
    capture(&mut shown.app, shown.target.clone(), "the panel at the start");
    shown
}

impl Shown {
    fn counts(&self) -> UiRedrawCounts {
        self.app.sub_app(RenderApp).world().resource::<UiRedraw>().counts
    }

    fn frames(&mut self, count: usize) -> UiRedrawCounts {
        let before = self.counts();
        for _ in 0..count {
            pump(&mut self.app);
        }
        let after = self.counts();
        UiRedrawCounts {
            frames: after.frames - before.frames,
            redraws: after.redraws - before.redraws,
            nodes_built: after.nodes_built - before.nodes_built,
            vertex_bytes: after.vertex_bytes - before.vertex_bytes,
            index_bytes: after.index_bytes - before.index_bytes,
        }
    }

    fn image(&mut self, label: &str) -> Image {
        capture(&mut self.app, self.target.clone(), label)
    }
}

#[test]
fn a_panel_that_shows_the_same_thing_builds_and_uploads_nothing() {
    let _guard = render_lock();
    let mut shown = panel();
    shown.frames(4);
    assert_eq!(shown.frames(20), UiRedrawCounts { frames: 20, ..default() });
    let coloured = shown.parts.boxes[2];
    shown.app.world_mut().entity_mut(coloured).insert(BackgroundColor(Color::srgb(1.0, 0.0, 0.0)));
    let counts = shown.frames(5);
    assert_eq!((counts.redraws, counts.nodes_built, counts.index_bytes), (1, 1, 0));
    assert!((1..=MOST_BYTES_OF_ONE_BOX).contains(&counts.vertex_bytes), "{counts:?}");
    let image = shown.image("one box is red");
    assert_eq!(texel(&image, 82, 22), [255, 0, 0, 255]);
}

#[test]
fn a_panel_changed_piece_by_piece_looks_like_one_built_at_once() {
    let _guard = render_lock();
    let mut shown = panel();
    let edits: [fn(&mut World, &Parts); 7] = [
        |world, shown| world.get_mut::<Node>(shown.boxes[0]).expect("a node").top = Val::Px(31.0),
        |world, shown| world.get_mut::<Text>(shown.words).expect("a text").0 = "12407 gold".to_owned(),
        |world, shown| {
            world.despawn(shown.boxes[1]);
        },
        |world, _| {
            world.spawn((at(200.0, 100.0, 60.0, 60.0), BackgroundColor(Color::srgba(0.1, 0.9, 0.9, 0.7)), GlobalZIndex(-1)));
        },
        |world, shown| world.get_mut::<Node>(shown.clipping).expect("a node").width = Val::Px(45.0),
        |world, shown| {
            world.entity_mut(shown.boxes[3]).insert(Visibility::Hidden);
        },
        |world, shown| {
            world.entity_mut(shown.boxes[4]).insert(GlobalZIndex(5));
        },
    ];
    let mut last = shown.image("before the edits");
    for (step, edit) in edits.into_iter().enumerate() {
        edit(shown.app.world_mut(), &shown.parts);
        let pieced = shown.image("changed in place");
        shown.app.sub_app_mut(RenderApp).world_mut().insert_resource(UiMeta::default());
        let whole = shown.image("built at once");
        assert!(pieced.data == whole.data, "edit {step} left another picture than a full build");
        assert!(step == 6 || pieced.data != last.data, "edit {step} shows");
        last = pieced;
    }
}
