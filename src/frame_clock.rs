use bevy::platform::time::Instant;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const SECTIONS: usize = 17;
pub const NAMES: [&str; SECTIONS] = ["plan_leaves", "start_tasks", "finish_tasks", "retire_patches", "publish_stats", "start_water", "finish_water", "update_params", "stream_vegetation", "start_builds", "finish_builds", "rebase", "pre_fixed", "update", "post_update", "after_propagate", "after_visibility"];

static NANOS: [AtomicU64; SECTIONS] = [const { AtomicU64::new(0) }; SECTIONS];
static MARK: AtomicU64 = AtomicU64::new(0);

#[cfg(not(target_arch = "wasm32"))]
pub fn thread_cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|stat| stat.split_whitespace().next()?.parse().ok()).unwrap_or(0)
}

#[cfg(target_arch = "wasm32")]
pub fn thread_cpu_ns() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

pub fn timed<T>(section: usize, body: impl FnOnce() -> T) -> T {
    let start = thread_cpu_ns();
    let out = body();
    NANOS[section].fetch_add(thread_cpu_ns().saturating_sub(start), Ordering::Relaxed);
    out
}

pub fn totals_ms() -> [f64; SECTIONS] {
    NANOS.each_ref().map(|nanos| nanos.load(Ordering::Relaxed) as f64 / 1e6)
}

pub fn restart() {
    MARK.store(thread_cpu_ns(), Ordering::Relaxed);
}

pub fn mark(section: usize) {
    let now = thread_cpu_ns();
    let previous = MARK.swap(now, Ordering::Relaxed);
    NANOS[section].fetch_add(now - previous, Ordering::Relaxed);
}

static BUDGET_MICROS: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static LAST_REPORT: Mutex<[f64; SECTIONS]> = Mutex::new([0.0; SECTIONS]);

pub fn set_budget_ms(ms: f64) {
    BUDGET_MICROS.store((ms * 1000.0).max(0.0) as u64, Ordering::Relaxed);
}

pub fn budget_start() -> Option<Instant> {
    (BUDGET_MICROS.load(Ordering::Relaxed) > 0).then(Instant::now)
}

pub fn within_budget(start: Option<Instant>) -> bool {
    match start {
        None => true,
        Some(start) => (start.elapsed().as_micros() as u64) < BUDGET_MICROS.load(Ordering::Relaxed),
    }
}

pub fn window_report(frames: u64) -> Option<String> {
    let count = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    if count % frames != 0 {
        return None;
    }
    let now = totals_ms();
    let mut last = LAST_REPORT.lock().ok()?;
    let parts: Vec<String> = (0..SECTIONS).map(|i| format!("\"{}\":{:.4}", NAMES[i], (now[i] - last[i]) / frames as f64)).collect();
    *last = now;
    Some(format!("{{{}}}", parts.join(",")))
}
