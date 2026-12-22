use bevy::app::{App, InternedAppLabel, SubApps};
use bevy::ecs::error::{BevyError, ErrorContext, ErrorHandler, FallbackErrorHandler};
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel, Schedules, Stepping};
use bevy::extract::{ExtractSchedule, MainWorld};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use std::collections::VecDeque;
use std::time::Duration;

const SLICE: Duration = Duration::from_millis(60);

#[cfg(any(not(target_arch = "wasm32"), feature = "registrations"))]
pub type Registration = fn(&mut bevy::reflect::TypeRegistry);

#[cfg(any(not(target_arch = "wasm32"), feature = "registrations"))]
pub fn derived_registrations() -> Vec<Registration> {
    bevy::reflect::__macro_exports::auto_register::inventory::iter::<bevy::reflect::__macro_exports::auto_register::AutomaticReflectRegistrations>
        .into_iter()
        .map(|registration| registration.0)
        .collect()
}

#[cfg(any(not(target_arch = "wasm32"), feature = "registrations"))]
pub fn register_some(app: &App, registrations: &mut std::slice::Iter<'_, Registration>, budget: Duration) -> bool {
    let started = Instant::now();
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let mut registry = registry.write();
    while let Some(registration) = registrations.next() {
        registration(&mut registry);
        if started.elapsed() >= budget {
            break;
        }
    }
    registrations.len() == 0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Collect,
    Initialize,
    Main,
    Extract,
    Render,
}

#[derive(Resource)]
pub struct Warmup {
    stage: Stage,
    pending: VecDeque<(Option<InternedAppLabel>, InternedScheduleLabel)>,
    initialized: usize,
    slice: Duration,
    stepped: Option<InternedScheduleLabel>,
    rendered: Vec<InternedAppLabel>,
    render_frames: usize,
}

pub fn begin(app: &mut App) {
    begin_with(app, SLICE, None);
}

pub fn begin_stepping(app: &mut App, stepped: InternedScheduleLabel) {
    begin_with(app, SLICE, Some(stepped));
}

pub fn begin_with(app: &mut App, slice: Duration, stepped: Option<InternedScheduleLabel>) {
    app.insert_resource(Warmup { stage: Stage::Collect, pending: VecDeque::new(), initialized: 0, slice, stepped, rendered: Vec::new(), render_frames: 0 });
}

pub fn current_stage(app: &App) -> Option<Stage> {
    app.world().get_resource::<Warmup>().map(|warmup| warmup.stage)
}

pub fn step(app: &mut App) -> bool {
    let started = Instant::now();
    let Some(stage) = current_stage(app) else { return true };
    match stage {
        Stage::Collect => {
            let pending = schedule_labels(app);
            let mut warmup = app.world_mut().resource_mut::<Warmup>();
            warmup.pending = pending;
            warmup.stage = Stage::Initialize;
            false
        }
        Stage::Initialize => {
            let slice = app.world().resource::<Warmup>().slice;
            loop {
                let Some((sub_app, label)) = app.world_mut().resource_mut::<Warmup>().pending.pop_front() else {
                    app.world_mut().resource_mut::<Warmup>().stage = Stage::Main;
                    return false;
                };
                initialize(app.sub_apps_mut(), sub_app, label);
                app.world_mut().resource_mut::<Warmup>().initialized += 1;
                if started.elapsed() >= slice {
                    return false;
                }
            }
        }
        Stage::Main => {
            app.main_mut().run_default_schedule();
            app.world_mut().resource_mut::<Warmup>().stage = Stage::Extract;
            false
        }
        Stage::Extract => {
            let SubApps { main, sub_apps } = app.sub_apps_mut();
            for sub_app in sub_apps.values_mut() {
                sub_app.extract(main.world_mut());
            }
            app.world_mut().resource_mut::<Warmup>().stage = Stage::Render;
            false
        }
        Stage::Render => {
            let mut warmup = app.world_mut().resource_mut::<Warmup>();
            warmup.render_frames += 1;
            let (slice, stepped, mut rendered) = (warmup.slice, warmup.stepped, std::mem::take(&mut warmup.rendered));
            let SubApps { main, sub_apps } = app.sub_apps_mut();
            let mut done = true;
            for (label, sub_app) in sub_apps.iter_mut() {
                if rendered.contains(label) {
                    continue;
                }
                if render_slice(sub_app, stepped, started, slice) {
                    rendered.push(*label);
                } else {
                    done = false;
                }
            }
            if !done {
                app.world_mut().resource_mut::<Warmup>().rendered = rendered;
                return false;
            }
            main.world_mut().clear_trackers();
            app.world_mut().remove_resource::<Warmup>();
            true
        }
    }
}

thread_local! {
    static OUTER_HANDLER: std::cell::Cell<ErrorHandler> = std::cell::Cell::new(FallbackErrorHandler::default().0);
}

fn skip_unready_conditions(error: BevyError, context: ErrorContext) {
    if matches!(context, ErrorContext::RunCondition { .. }) {
        return;
    }
    OUTER_HANDLER.get()(error, context);
}

fn with_unready_conditions_skipped<R>(sub_app: &mut bevy::app::SubApp, run: impl FnOnce(&mut bevy::app::SubApp) -> R) -> R {
    let previous = sub_app.world_mut().remove_resource::<FallbackErrorHandler>();
    OUTER_HANDLER.set(previous.unwrap_or_default().0);
    sub_app.world_mut().insert_resource(FallbackErrorHandler(skip_unready_conditions));
    let output = run(sub_app);
    sub_app.world_mut().remove_resource::<FallbackErrorHandler>();
    if let Some(previous) = previous {
        sub_app.world_mut().insert_resource(previous);
    }
    output
}

fn advance_one_step(world: &mut World) {
    world.resource_mut::<Stepping>().step_frame();
    let _ = world.run_system_cached(Stepping::begin_frame);
}

fn render_slice(sub_app: &mut bevy::app::SubApp, stepped: Option<InternedScheduleLabel>, started: Instant, slice: Duration) -> bool {
    let Some(label) = stepped.filter(|label| sub_app.world().get_resource::<Schedules>().is_some_and(|schedules| schedules.contains(*label))) else {
        sub_app.update();
        return true;
    };
    if !sub_app.world().contains_resource::<Stepping>() {
        let mut stepping = Stepping::new();
        stepping.add_schedule(label).enable();
        sub_app.world_mut().insert_resource(stepping);
        advance_one_step(sub_app.world_mut());
        with_unready_conditions_skipped(sub_app, |sub_app| sub_app.update());
    }
    with_unready_conditions_skipped(sub_app, |sub_app| {
        let world = sub_app.world_mut();
        loop {
            if world.resource::<Stepping>().cursor().is_none() {
                world.remove_resource::<Stepping>();
                return true;
            }
            advance_one_step(world);
            world.run_schedule(label);
            if started.elapsed() >= slice {
                return false;
            }
        }
    })
}

pub fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Collect => "warmupCollect",
        Stage::Initialize => "warmupInitialize",
        Stage::Main => "warmupMain",
        Stage::Extract => "warmupExtract",
        Stage::Render => "warmupRender",
    }
}

fn labels_in(world: &World) -> Vec<InternedScheduleLabel> {
    world.get_resource::<Schedules>().map(|schedules| schedules.iter().map(|(_, schedule)| schedule.label()).collect()).unwrap_or_default()
}

fn schedule_labels(app: &App) -> VecDeque<(Option<InternedAppLabel>, InternedScheduleLabel)> {
    let mut pending: VecDeque<_> = labels_in(app.world()).into_iter().map(|label| (None, label)).collect();
    for (app_label, sub_app) in &app.sub_apps().sub_apps {
        pending.extend(labels_in(sub_app.world()).into_iter().map(|label| (Some(*app_label), label)));
    }
    pending
}

fn initialize_in(world: &mut World, label: InternedScheduleLabel) {
    let _ = world.try_schedule_scope(label, |world, schedule| {
        let _ = schedule.initialize(world);
    });
}

fn initialize(sub_apps: &mut SubApps, sub_app: Option<InternedAppLabel>, label: InternedScheduleLabel) {
    let SubApps { main, sub_apps } = sub_apps;
    let Some(app_label) = sub_app else {
        initialize_in(main.world_mut(), label);
        return;
    };
    let Some(sub_app) = sub_apps.get_mut(&app_label) else { return };
    if label != ExtractSchedule.intern() {
        initialize_in(sub_app.world_mut(), label);
        return;
    }
    let world = sub_app.world_mut();
    world.insert_resource(MainWorld::default());
    std::mem::swap(&mut **world.resource_mut::<MainWorld>(), main.world_mut());
    initialize_in(world, label);
    std::mem::swap(&mut **world.resource_mut::<MainWorld>(), main.world_mut());
    world.remove_resource::<MainWorld>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::app::AppLabel;
    use bevy::extract::{Extract, ExtractPlugin};
    use bevy::ecs::schedule::SystemSet;

    #[derive(AppLabel, Debug, Hash, PartialEq, Eq, Clone, Copy, Default)]
    struct TestRenderApp;

    #[derive(ScheduleLabel, Debug, Hash, PartialEq, Eq, Clone, Default)]
    struct TestRender;

    #[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
    enum TestSets {
        Extract,
        Despawn,
    }

    #[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
    struct Runs {
        startup: u32,
        update: u32,
    }

    #[derive(Resource)]
    struct Prepared;

    #[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
    struct RenderRuns {
        extracted_update: u32,
        extracts: u32,
        renders: u32,
        steps: u32,
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Runs>()
            .add_systems(Startup, |mut runs: ResMut<Runs>| runs.startup += 1)
            .add_systems(Update, |mut runs: ResMut<Runs>| runs.update += 1)
            .add_plugins(ExtractPlugin::<TestRenderApp>::new(|_, _| {}, || {
                let mut schedule = Schedule::new(TestRender);
                schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
                schedule
            }, TestRender.intern(), TestSets::Extract.intern(), TestSets::Despawn.intern()));
        let sub_app = app.get_sub_app_mut(TestRenderApp).unwrap();
        sub_app.update_schedule = Some(TestRender.intern());
        sub_app
            .init_resource::<RenderRuns>()
            .add_systems(ExtractSchedule, |runs: Extract<Res<Runs>>, mut render: ResMut<RenderRuns>| {
                render.extracted_update = runs.update;
                render.extracts += 1;
            })
            .add_systems(
                TestRender,
                (
                    |mut render: ResMut<RenderRuns>, mut commands: Commands| {
                        render.renders += 1;
                        commands.insert_resource(Prepared);
                    },
                    (|mut render: ResMut<RenderRuns>| render.steps += 1).run_if(|_: Res<Prepared>| true),
                    |mut render: ResMut<RenderRuns>| render.steps += 1,
                )
                    .chain(),
            );
        app.finish();
        app.cleanup();
        app
    }

    fn counts(app: &App) -> (Runs, RenderRuns) {
        (*app.world().resource::<Runs>(), *app.get_sub_app(TestRenderApp).unwrap().world().resource::<RenderRuns>())
    }

    #[test]
    fn the_warmup_frames_equal_one_update() {
        let mut plain = test_app();
        plain.update();
        let mut warmed = test_app();
        begin(&mut warmed);
        let mut stages = Vec::new();
        loop {
            stages.push(warmed.world().resource::<Warmup>().stage);
            if step(&mut warmed) {
                break;
            }
            assert!(stages.len() < 64, "the warmup did not end");
        }
        assert_eq!(stages.first(), Some(&Stage::Collect));
        assert_eq!(&stages[stages.len() - 3..], &[Stage::Main, Stage::Extract, Stage::Render]);
        assert!(warmed.world().get_resource::<Warmup>().is_none());
        assert_eq!(counts(&warmed), counts(&plain));
        assert_eq!(counts(&warmed), (Runs { startup: 1, update: 1 }, RenderRuns { extracted_update: 1, extracts: 1, renders: 1, steps: 2 }));
        plain.update();
        warmed.update();
        assert_eq!(counts(&warmed), counts(&plain));
        assert_eq!(counts(&warmed).0, Runs { startup: 1, update: 2 });
    }

    #[test]
    fn sliced_registration_registers_what_the_derived_registration_does() {
        let mut whole = bevy::reflect::TypeRegistry::empty();
        whole.register_derived_types();
        let mut app = App::new();
        app.insert_resource(AppTypeRegistry::default());
        let registrations = derived_registrations();
        assert!(!registrations.is_empty());
        let mut iter = registrations.iter();
        let mut slices = 0;
        while !register_some(&app, &mut iter, Duration::ZERO) {
            slices += 1;
        }
        assert!(slices > 1);
        let sliced = app.world().resource::<AppTypeRegistry>().read();
        let mut whole_ids: Vec<_> = whole.iter().map(|registration| registration.type_id()).collect();
        let mut sliced_ids: Vec<_> = sliced.iter().map(|registration| registration.type_id()).filter(|id| whole.contains(*id)).collect();
        whole_ids.sort();
        sliced_ids.sort();
        assert_eq!(sliced_ids, whole_ids);
    }

    fn stepping_is_compiled_in() -> bool {
        let mut world = World::new();
        let mut stepping = Stepping::new();
        stepping.enable();
        world.insert_resource(stepping);
        let _ = world.run_system_cached(Stepping::begin_frame);
        world.resource::<Stepping>().is_enabled()
    }

    #[test]
    fn a_stepped_render_spreads_over_frames_and_still_equals_one_update() {
        let mut plain = test_app();
        plain.update();
        let mut warmed = test_app();
        begin_with(&mut warmed, Duration::ZERO, Some(TestRender.intern()));
        let mut frames = 0;
        while !step(&mut warmed) {
            frames += 1;
            assert!(frames < 256, "the warmup did not end");
        }
        assert!(warmed.get_sub_app(TestRenderApp).unwrap().world().get_resource::<Stepping>().is_none());
        assert_eq!(counts(&warmed), counts(&plain));
        plain.update();
        warmed.update();
        assert_eq!(counts(&warmed), counts(&plain));
        assert_eq!(counts(&warmed).1.steps, 4);
        let initialized = labels_in(warmed.world()).len() + labels_in(warmed.get_sub_app(TestRenderApp).unwrap().world()).len();
        let render_frames = frames - 3 - initialized;
        if stepping_is_compiled_in() {
            assert!(render_frames > 1, "{render_frames} render frames");
        } else {
            assert_eq!(render_frames, 1);
        }
    }

    #[test]
    fn the_initialize_stage_builds_every_schedule_before_the_first_run() {
        let mut app = test_app();
        begin(&mut app);
        while app.world().resource::<Warmup>().stage != Stage::Main {
            step(&mut app);
        }
        let main_labels = labels_in(app.world()).len();
        let render_labels = labels_in(app.get_sub_app(TestRenderApp).unwrap().world()).len();
        assert_eq!(app.world().resource::<Warmup>().initialized, main_labels + render_labels);
        assert!(app.get_sub_app(TestRenderApp).unwrap().world().get_resource::<MainWorld>().is_none());
        assert_eq!(app.world().resource::<Runs>().startup, 0);
    }
}
