use bevy::input::touch::Touches;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::text::{EmSize, RemSize};
use bevy::ui::{CalculatedClip, ComputedStackIndex, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, ContentSize, FixedNode, FocusPolicy, IgnoreScroll, IsDefaultUiCamera, LayoutConfig, UiScale, UiStack, UiSystems};
use bevy::window::PrimaryWindow;

pub struct UiIdlePlugin;

impl Plugin for UiIdlePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(PreUpdate, UiSystems::Focus.after(InputSystems).run_if(pointer_or_nodes_moved)).configure_sets(
            PostUpdate,
            (UiSystems::Prepare.run_if(targets_changed), UiSystems::Layout.run_if(layout_changed), UiSystems::Stack.run_if(order_changed)),
        );
    }
}

fn any_removed<T: Component>(mut gone: RemovedComponents<T>) -> bool {
    gone.read().count() > 0
}

type Layered = Or<(
    Changed<Node>,
    Changed<EmSize>,
    Changed<ContentSize>,
    Changed<ComputedUiRenderTargetInfo>,
    Changed<UiTransform>,
    Changed<Children>,
    Changed<ChildOf>,
    Changed<ScrollPosition>,
    Changed<Outline>,
    Changed<LayoutConfig>,
    Changed<IgnoreScroll>,
    Changed<FixedNode>,
)>;

type LayoutParts<'w, 's> = (
    RemovedComponents<'w, 's, Node>,
    RemovedComponents<'w, 's, Children>,
    RemovedComponents<'w, 's, ChildOf>,
    RemovedComponents<'w, 's, ScrollPosition>,
    RemovedComponents<'w, 's, Outline>,
    RemovedComponents<'w, 's, LayoutConfig>,
    RemovedComponents<'w, 's, IgnoreScroll>,
    RemovedComponents<'w, 's, FixedNode>,
);

fn layout_changed(rem: Res<RemSize>, changed: Query<(), (With<Node>, Layered)>, (nodes, children, parents, scrolls, outlines, configs, fixed_scrolls, fixed): LayoutParts) -> bool {
    let gone = any_removed(nodes) | any_removed(children) | any_removed(parents) | any_removed(scrolls) | any_removed(outlines) | any_removed(configs) | any_removed(fixed_scrolls) | any_removed(fixed);
    gone || rem.is_changed() || !changed.is_empty()
}

type Ordered = Or<(Added<Node>, Added<ComputedStackIndex>, Changed<ZIndex>, Changed<GlobalZIndex>, Changed<Children>, Changed<ChildOf>)>;

fn order_changed(
    changed: Query<(), (With<Node>, Ordered)>,
    nodes: RemovedComponents<Node>,
    children: RemovedComponents<Children>,
    parents: RemovedComponents<ChildOf>,
    layers: RemovedComponents<ZIndex>,
    global_layers: RemovedComponents<GlobalZIndex>,
) -> bool {
    let gone = any_removed(nodes) | any_removed(children) | any_removed(parents) | any_removed(layers) | any_removed(global_layers);
    gone || !changed.is_empty()
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    camera: Entity,
    order: isize,
    chosen: bool,
    scale: Option<f32>,
    size: Option<UVec2>,
}

fn targets_changed(
    mut last: Local<Vec<Target>>,
    scale: Res<UiScale>,
    cameras: Query<(Entity, &Camera, Has<IsDefaultUiCamera>)>,
    aimed: Query<(), Changed<bevy::camera::RenderTarget>>,
    windows: Query<(), Changed<PrimaryWindow>>,
    roots: Query<(), (With<Node>, Or<(Added<Node>, Changed<ChildOf>, Changed<UiTargetCamera>)>)>,
    parents: RemovedComponents<ChildOf>,
    choices: RemovedComponents<UiTargetCamera>,
) -> bool {
    let now = cameras.iter().map(|(camera, view, chosen)| Target { camera, order: view.order, chosen, scale: view.target_scaling_factor(), size: view.physical_viewport_size() });
    let moved = !now.clone().eq(last.iter().copied());
    if moved {
        *last = now.collect();
    }
    let gone = any_removed(parents) | any_removed(choices);
    moved || gone || scale.is_changed() || !aimed.is_empty() || !windows.is_empty() || !roots.is_empty()
}

type Pointed = Or<(
    Changed<ComputedNode>,
    Changed<UiGlobalTransform>,
    Changed<InheritedVisibility>,
    Changed<CalculatedClip>,
    Changed<ComputedUiTargetCamera>,
    Changed<FocusPolicy>,
    Changed<Interaction>,
)>;

fn pointer_or_nodes_moved(
    mut last: Local<Vec<(Entity, Option<Vec2>, f32)>>,
    windows: Query<(Entity, &Window)>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    stack: Res<UiStack>,
    nodes: Query<(), (With<Node>, Pointed)>,
    clips: RemovedComponents<CalculatedClip>,
) -> bool {
    let now = windows.iter().map(|(entity, window)| (entity, window.physical_cursor_position(), window.scale_factor()));
    let moved = !now.clone().eq(last.iter().copied());
    if moved {
        *last = now.collect();
    }
    let pressed = mouse.just_pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left);
    let touched = touches.iter().next().is_some() || touches.any_just_pressed() || touches.any_just_released() || touches.any_just_canceled();
    any_removed(clips) || moved || pressed || touched || stack.is_changed() || !nodes.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::ui_test::{settle, ui_app_with};
    use bevy::input::mouse::MouseButtonInput;
    use bevy::input::ButtonState;

    #[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
    struct Runs {
        focus: u32,
        targets: u32,
        layout: u32,
        order: u32,
    }

    #[derive(Resource)]
    struct Shown {
        root: Entity,
        row: Entity,
        scrolled: Entity,
        words: Entity,
        button: Entity,
        other: Entity,
    }

    fn spawn_panel(mut commands: Commands) {
        let root = commands.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(20.0), top: Val::Px(30.0), padding: UiRect::all(Val::Px(8.0)), flex_direction: FlexDirection::Column, ..default() }, GlobalZIndex(2))).id();
        let row = commands.spawn((Node { column_gap: Val::Px(6.0), ..default() }, ChildOf(root))).id();
        let words = commands.spawn((Text::new("895 gold"), ChildOf(row))).id();
        let button = commands.spawn((Node { width: Val::Px(90.0), height: Val::Px(30.0), ..default() }, Interaction::default(), ChildOf(row))).id();
        let scrolled = commands.spawn((Node { height: Val::Px(40.0), overflow: Overflow::scroll_y(), flex_direction: FlexDirection::Column, ..default() }, ScrollPosition::default(), ChildOf(root))).id();
        for line in ["one", "two", "three", "four", "five"] {
            commands.spawn((Text::new(line), ChildOf(scrolled)));
        }
        let other = commands.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(60.0), top: Val::Px(20.0), width: Val::Px(200.0), height: Val::Px(50.0), ..default() }, Interaction::default(), GlobalZIndex(1))).id();
        commands.insert_resource(Shown { root, row, scrolled, words, button, other });
    }

    fn panel_app(idle: bool) -> App {
        let mut app = ui_app_with(|app| {
            if idle {
                app.add_plugins(UiIdlePlugin);
            }
        });
        app.init_resource::<Runs>()
            .add_systems(Startup, spawn_panel)
            .add_systems(PreUpdate, (|mut runs: ResMut<Runs>| runs.focus += 1).in_set(UiSystems::Focus))
            .add_systems(
                PostUpdate,
                (
                    (|mut runs: ResMut<Runs>| runs.targets += 1).in_set(UiSystems::Prepare),
                    (|mut runs: ResMut<Runs>| runs.layout += 1).in_set(UiSystems::Layout),
                    (|mut runs: ResMut<Runs>| runs.order += 1).in_set(UiSystems::Stack),
                ),
            );
        settle(&mut app);
        app
    }

    fn runs_of(app: &mut App, frames: usize) -> Runs {
        let before = *app.world().resource::<Runs>();
        for _ in 0..frames {
            app.update();
        }
        let after = *app.world().resource::<Runs>();
        Runs { focus: after.focus - before.focus, targets: after.targets - before.targets, layout: after.layout - before.layout, order: after.order - before.order }
    }

    #[test]
    fn a_panel_that_shows_the_same_thing_is_not_laid_out_ordered_or_searched_again() {
        let mut app = panel_app(true);
        assert_eq!(runs_of(&mut app, 30), Runs::default());
        assert_eq!(runs_of(&mut panel_app(false), 30), Runs { focus: 30, targets: 30, layout: 30, order: 30 });
    }

    #[test]
    fn a_new_text_is_laid_out_once_and_a_new_colour_not_at_all() {
        let mut app = panel_app(true);
        let words = app.world().resource::<Shown>().words;
        app.world_mut().entity_mut(words).insert(TextColor(Color::BLACK));
        assert_eq!(runs_of(&mut app, 10).layout, 0);
        app.world_mut().entity_mut(words).insert(Text::new("1240 gold"));
        let runs = runs_of(&mut app, 10);
        assert_eq!((runs.layout, runs.order, runs.targets), (1, 0, 0));
    }

    type Edit = fn(&mut World, &Shown);

    fn point_at(world: &mut World, at: Option<Vec2>) {
        let mut windows = world.query::<&mut Window>();
        for mut window in windows.iter_mut(world) {
            window.set_cursor_position(at);
        }
    }

    fn press(world: &mut World, state: ButtonState) {
        let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let window = windows.single(world).expect("one window");
        world.write_message(MouseButtonInput { button: MouseButton::Left, state, window });
    }

    const EDITS: [Edit; 19] = [
        |world, shown| world.get_mut::<Node>(shown.root).expect("a node").left = Val::Px(41.0),
        |world, shown| world.get_mut::<Text>(shown.words).expect("a text").0 = "12 gold and a longer line".to_owned(),
        |world, shown| world.get_mut::<TextFont>(shown.words).expect("a font").font_size = FontSize::Px(31.0),
        |world, _| point_at(world, Some(Vec2::new(90.0, 50.0))),
        |world, _| press(world, ButtonState::Pressed),
        |world, _| press(world, ButtonState::Released),
        |world, shown| {
            world.entity_mut(shown.other).insert(GlobalZIndex(3));
        },
        |world, shown| world.get_mut::<UiTransform>(shown.root).expect("a transform").translation = Val2::px(-12.0, 9.0),
        |world, shown| world.get_mut::<ScrollPosition>(shown.scrolled).expect("a position").y = 24.0,
        |world, shown| {
            world.entity_mut(shown.button).insert(ChildOf(shown.root));
        },
        |world, shown| {
            world.entity_mut(shown.button).insert(Outline::new(Val::Px(3.0), Val::Px(2.0), Color::WHITE));
        },
        |world, shown| {
            world.entity_mut(shown.button).remove::<Outline>();
        },
        |world, shown| {
            world.entity_mut(shown.other).insert(Visibility::Hidden);
        },
        |world, _| point_at(world, None),
        |world, _| world.resource_mut::<UiScale>().0 = 1.5,
        |world, _| {
            let mut windows = world.query::<&mut Window>();
            for mut window in windows.iter_mut(world) {
                window.resolution.set(900.0, 500.0);
            }
        },
        |world, shown| {
            world.entity_mut(shown.other).remove::<GlobalZIndex>();
        },
        |world, shown| {
            world.entity_mut(shown.scrolled).remove::<ChildOf>();
        },
        |world, shown| {
            world.despawn(shown.row);
        },
    ];

    fn seen(app: &mut App) -> Vec<String> {
        let mut nodes = app.world_mut().query::<(Entity, &ComputedNode, &UiGlobalTransform, &ComputedStackIndex, &InheritedVisibility, Option<&Interaction>)>();
        let mut lines: Vec<(Entity, String)> = nodes
            .iter(app.world())
            .map(|(entity, node, at, order, visible, interaction)| (entity, format!("{:?} {:?} {:?} {} {} {:?}", node.size(), node.scroll_position, at.translation, order.0, visible.get(), interaction)))
            .collect();
        lines.sort_by_key(|line| line.0);
        lines.into_iter().map(|line| line.1).collect()
    }

    #[test]
    fn every_kind_of_change_gives_the_layout_order_and_hover_of_an_app_that_never_rests() {
        let (mut resting, mut busy) = (panel_app(true), panel_app(false));
        assert_eq!(seen(&mut resting), seen(&mut busy));
        for (at, edit) in EDITS.iter().enumerate() {
            for app in [&mut resting, &mut busy] {
                app.world_mut().resource_scope(|world, shown: Mut<Shown>| edit(world, &shown));
            }
            for frame in 0..4 {
                resting.update();
                busy.update();
                assert_eq!(seen(&mut resting), seen(&mut busy), "edit {at}, frame {frame}");
            }
        }
        assert!(resting.world().resource::<Runs>().layout < busy.world().resource::<Runs>().layout / 2);
    }
}
