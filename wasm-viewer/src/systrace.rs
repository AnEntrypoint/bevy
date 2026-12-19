use bevy::app::App;
use bevy::log::tracing::field::{Field, Visit};
use bevy::log::tracing::{span, Subscriber};
use bevy::log::tracing_subscriber::layer::Context;
use bevy::log::tracing_subscriber::registry::LookupSpan;
use bevy::log::tracing_subscriber::Layer;
use bevy::log::BoxedLayer;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub static ENABLED: AtomicBool = AtomicBool::new(false);

const SPIKE_MS: f64 = 16.7;
const PUBLISH_EVERY: u32 = 120;
const TOP: usize = 30;

struct SystemName(String);

struct NameVisitor(Option<String>);

impl Visit for NameVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "name" {
            self.0 = Some(value.to_string());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "name" && self.0.is_none() {
            self.0 = Some(format!("{value:?}").trim_matches('"').to_string());
        }
    }
}

#[derive(Default)]
struct Entry {
    total_ms: f64,
    max_ms: f64,
    frames: u32,
}

#[derive(Default)]
struct Spikes {
    frames: u32,
    spike_frames: u32,
    spike_ms: f64,
    since_publish: u32,
    by_name: HashMap<String, Entry>,
}

impl Spikes {
    fn add(&mut self, name: &str, ms: f64) {
        let entry = self.by_name.entry(name.to_string()).or_default();
        entry.total_ms += ms;
        entry.max_ms = entry.max_ms.max(ms);
        entry.frames += 1;
    }

    fn json(&self) -> String {
        let mut rows: Vec<(&String, &Entry)> = self.by_name.iter().collect();
        rows.sort_by(|a, b| b.1.total_ms.total_cmp(&a.1.total_ms));
        let top: Vec<String> = rows
            .iter()
            .take(TOP)
            .map(|(name, entry)| format!("{{\"name\":\"{}\",\"totalMs\":{:.2},\"maxMs\":{:.2},\"frames\":{}}}", name.replace('"', "'"), entry.total_ms, entry.max_ms, entry.frames))
            .collect();
        format!("{{\"frames\":{},\"spikeFrames\":{},\"spikeMs\":{:.1},\"top\":[{}]}}", self.frames, self.spike_frames, self.spike_ms, top.join(","))
    }
}

thread_local! {
    static OPEN: RefCell<Vec<(span::Id, f64)>> = const { RefCell::new(Vec::new()) };
    static FRAME: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
    static SPIKES: RefCell<Spikes> = RefCell::new(Spikes::default());
    static PERFORMANCE: Option<web_sys::Performance> = web_sys::window().and_then(|window| window.performance());
}

fn now_ms() -> f64 {
    PERFORMANCE.with(|performance| performance.as_ref().map_or(0.0, web_sys::Performance::now))
}

pub struct SystemTimer;

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for SystemTimer {
    fn on_new_span(&self, attrs: &span::Attributes<'_>, id: &span::Id, ctx: Context<'_, S>) {
        let kind = attrs.metadata().name();
        if kind != "system" && kind != "system_commands" {
            return;
        }
        let mut visitor = NameVisitor(None);
        attrs.record(&mut visitor);
        let (Some(name), Some(span)) = (visitor.0, ctx.span(id)) else { return };
        let label = if kind == "system" { name } else { format!("{name} (commands)") };
        span.extensions_mut().insert(SystemName(label));
    }

    fn on_enter(&self, id: &span::Id, ctx: Context<'_, S>) {
        if ctx.span(id).is_some_and(|span| span.extensions().get::<SystemName>().is_some()) {
            OPEN.with_borrow_mut(|open| open.push((id.clone(), now_ms())));
        }
    }

    fn on_exit(&self, id: &span::Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        let extensions = span.extensions();
        let Some(SystemName(name)) = extensions.get::<SystemName>() else { return };
        let started = OPEN.with_borrow_mut(|open| open.iter().rposition(|(open_id, _)| open_id == id).map(|at| open.remove(at).1));
        if let Some(started) = started {
            let ms = now_ms() - started;
            FRAME.with_borrow_mut(|frame| *frame.entry(name.clone()).or_insert(0.0) += ms);
        }
    }
}

pub fn layer(_app: &mut App) -> Option<BoxedLayer> {
    ENABLED.load(Ordering::Relaxed).then(|| Box::new(SystemTimer) as BoxedLayer)
}

pub fn log_filter() -> String {
    let systems = if ENABLED.load(Ordering::Relaxed) { ",bevy_ecs::system=info" } else { "" };
    format!("{},bevy_ecs=warn{}", bevy::log::DEFAULT_FILTER, systems)
}

pub fn frame_mark() {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let (interval, pump) = crate::planet_lod::yield_slice::last_frame();
    let systems = FRAME.with_borrow_mut(std::mem::take);
    SPIKES.with_borrow_mut(|spikes| {
        spikes.frames += 1;
        spikes.since_publish += 1;
        if interval > SPIKE_MS {
            spikes.spike_frames += 1;
            spikes.spike_ms += interval;
            let mut attributed = 0.0;
            for (name, ms) in &systems {
                spikes.add(name, *ms);
                attributed += ms;
            }
            spikes.add("[work pump between frames]", pump);
            spikes.add("[outside systems and pump]", (interval - attributed - pump).max(0.0));
        }
        if spikes.since_publish >= PUBLISH_EVERY {
            spikes.since_publish = 0;
            crate::publish_status_attribute("data-systrace", &spikes.json());
        }
    });
}
