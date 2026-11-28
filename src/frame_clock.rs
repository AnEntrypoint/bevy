use std::sync::atomic::{AtomicU64, Ordering};

pub const SECTIONS: usize = 17;
pub const NAMES: [&str; SECTIONS] = ["plan_leaves", "start_tasks", "finish_tasks", "retire_patches", "publish_stats", "start_water", "finish_water", "update_params", "stream_vegetation", "start_builds", "finish_builds", "rebase", "pre_fixed", "update", "post_update", "after_propagate", "after_visibility"];

static NANOS: [AtomicU64; SECTIONS] = [const { AtomicU64::new(0) }; SECTIONS];
static MARK: AtomicU64 = AtomicU64::new(0);

pub fn thread_cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|stat| stat.split_whitespace().next()?.parse().ok()).unwrap_or(0)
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
