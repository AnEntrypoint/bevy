#[cfg(not(target_arch = "wasm32"))]
pub async fn yield_slice() {
    bevy::tasks::futures_lite::future::yield_now().await;
}

#[cfg(target_arch = "wasm32")]
pub async fn yield_slice() {
    if !browser::immediate() {
        browser::next_task().await;
    }
}

#[cfg(target_arch = "wasm32")]
pub fn set_immediate(immediate: bool) {
    browser::set_immediate(immediate);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn background<F: std::future::Future>(work: F) -> F {
    work
}

#[cfg(target_arch = "wasm32")]
pub fn background<F: std::future::Future>(work: F) -> browser::Background<F> {
    browser::Background(Box::pin(work))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_first_view(_active: bool) {}

#[cfg(target_arch = "wasm32")]
pub fn set_first_view(active: bool) {
    browser::set_first_view(active);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_first_view_floor(_floor_ms: f64) {}

#[cfg(target_arch = "wasm32")]
pub fn set_first_view_floor(floor_ms: f64) {
    browser::set_first_view_floor(floor_ms);
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn timed_bake<T>(_name: &'static str, work: impl std::future::Future<Output = T>) -> T {
    work.await
}

#[cfg(target_arch = "wasm32")]
pub async fn timed_bake<T>(name: &'static str, work: impl std::future::Future<Output = T>) -> T {
    let started = js_sys::Date::now();
    let value = work.await;
    browser::record_bake(name, started, js_sys::Date::now());
    value
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::task::{Poll, Waker};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{MessageChannel, MessagePort};

    const FRAME_MS: f64 = 1000.0 / 60.0;
    const MIN_FRAME_MS: f64 = 1000.0 / 240.0;
    const FRAME_MARGIN_MS: f64 = 2.0;
    const STALE_FRAME_MS: f64 = 100.0;
    const LONG_FRAME_MS: f64 = 50.0;
    const IDLE_GAP_MS: i32 = 4;
    const STRETCH_MS: f64 = 60.0;
    const REST_MS: f64 = 10.0;
    const QUIET_MS: f64 = 6.0;
    const FRAME_HISTORY: usize = 120;
    const BACKGROUND_EVERY_WINDOWS: u32 = 4;
    const PRESENT_TOLERANCE_MS: f64 = 1.0;
    const FIRST_VIEW_FLOOR_MS: f64 = 12.0;

    #[derive(Default)]
    struct Slot {
        granted: Cell<bool>,
        waker: RefCell<Option<Waker>>,
        order: Cell<u64>,
    }

    pub struct Background<F>(pub std::pin::Pin<Box<F>>);

    impl<F: std::future::Future> std::future::Future for Background<F> {
        type Output = F::Output;

        fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<F::Output> {
            let outer = BACKGROUND.replace(true);
            let polled = self.0.as_mut().poll(cx);
            BACKGROUND.set(outer);
            polled
        }
    }

    pub fn set_first_view(active: bool) {
        FIRST_VIEW.set(active);
    }

    pub fn set_first_view_floor(floor_ms: f64) {
        FIRST_VIEW_FLOOR.set(floor_ms);
    }

    pub fn immediate() -> bool {
        IMMEDIATE.get()
    }

    pub fn set_immediate(immediate: bool) {
        IMMEDIATE.set(immediate);
    }

    struct Pump {
        post: MessagePort,
        _receive: MessagePort,
        _listener: Closure<dyn FnMut(JsValue)>,
        _probe: Closure<dyn FnMut(JsValue)>,
        reopen: Closure<dyn FnMut()>,
        deferred: bool,
        activity_end: f64,
        stretch_start: f64,
        resolved: js_sys::Promise,
        parked: VecDeque<Rc<Slot>>,
        background: VecDeque<Rc<Slot>>,
        natural_intervals: VecDeque<f32>,
        present_interval: f64,
        gate_skipped: bool,
        parked_total: u64,
        windows_without_background: u32,
        legacy_posted: u64,
        legacy_delivered: u64,
        legacy_waiting: Vec<Waker>,
        window_posted: bool,
        window_open: bool,
        window_start: f64,
        deadline: f64,
        driver: Option<Waker>,
        driver_spawned: bool,
        frame_start: f64,
        work_since_frame: f64,
        slices_since_frame: u32,
        windows_since_frame: u32,
        frames: VecDeque<(f32, u16, f32)>,
        total_windows: u64,
        total_slices: u64,
        max_parked: usize,
    }

    thread_local! {
        static PUMP: RefCell<Option<Pump>> = const { RefCell::new(None) };
        static LEGACY: Cell<bool> = const { Cell::new(false) };
        static FLOOR_MS: Cell<f64> = const { Cell::new(4.0) };
        static LAST_FRAME: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
        static BACKGROUND: Cell<bool> = const { Cell::new(false) };
        static FIRST_VIEW: Cell<bool> = const { Cell::new(true) };
        static FIRST_VIEW_FLOOR: Cell<f64> = const { Cell::new(FIRST_VIEW_FLOOR_MS) };
        static FIXED_REST: Cell<bool> = const { Cell::new(false) };
        static IMMEDIATE: Cell<bool> = const { Cell::new(false) };
        static PUMP_FRAMES: RefCell<Option<js_sys::Array>> = const { RefCell::new(None) };
        static PERFORMANCE: Option<web_sys::Performance> = web_sys::window().and_then(|window| window.performance());
    }

    fn now_ms() -> f64 {
        thread_local! {
            static ORIGIN: bevy::platform::time::Instant = bevy::platform::time::Instant::now();
        }
        ORIGIN.with(|origin| origin.elapsed().as_secs_f64() * 1000.0)
    }

    pub fn configure(legacy: bool, floor_ms: f64, fixed_rest: bool) {
        LEGACY.set(legacy);
        FIXED_REST.set(fixed_rest);
        FLOOR_MS.set(floor_ms.max(0.25));
    }

    impl Pump {
        fn open() -> Self {
            let channel = MessageChannel::new().expect("a message channel");
            let listener = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| on_message());
            let probe = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| on_legacy_batch_end());
            let receive = channel.port2();
            receive.set_onmessage(Some(listener.as_ref().unchecked_ref()));
            Self {
                post: channel.port1(),
                _receive: receive,
                _listener: listener,
                _probe: probe,
                reopen: Closure::<dyn FnMut()>::new(open_window),
                deferred: false,
                activity_end: f64::NEG_INFINITY,
                stretch_start: f64::NEG_INFINITY,
                resolved: js_sys::Promise::resolve(&JsValue::NULL),
                parked: VecDeque::new(),
                background: VecDeque::new(),
                natural_intervals: VecDeque::with_capacity(FRAME_HISTORY),
                present_interval: FRAME_MS,
                gate_skipped: false,
                parked_total: 0,
                windows_without_background: 0,
                legacy_posted: 0,
                legacy_delivered: 0,
                legacy_waiting: Vec::new(),
                window_posted: false,
                window_open: false,
                window_start: 0.0,
                deadline: 0.0,
                driver: None,
                driver_spawned: false,
                frame_start: f64::NEG_INFINITY,
                work_since_frame: 0.0,
                slices_since_frame: 0,
                windows_since_frame: 0,
                frames: VecDeque::with_capacity(FRAME_HISTORY),
                total_windows: 0,
                total_slices: 0,
                max_parked: 0,
            }
        }

        fn begin_activity(&mut self, now: f64) {
            if now - self.activity_end > QUIET_MS {
                self.stretch_start = now;
            }
        }

        fn rest_left(&self, now: f64) -> f64 {
            if now - self.stretch_start >= STRETCH_MS { REST_MS - (now - self.activity_end) } else { 0.0 }
        }

        fn next_slot(&mut self) -> Option<Rc<Slot>> {
            let background_due = self.windows_without_background >= BACKGROUND_EVERY_WINDOWS;
            let take_background = match (self.parked.front(), self.background.front()) {
                (None, None) => return None,
                (None, Some(_)) => true,
                (Some(_), None) => false,
                (Some(urgent), Some(waiting)) => if FIRST_VIEW.get() { background_due } else { waiting.order.get() < urgent.order.get() },
            };
            if take_background {
                self.windows_without_background = 0;
                self.background.pop_front()
            } else {
                self.parked.pop_front()
            }
        }

        fn post_window(&mut self) {
            if !self.window_posted {
                self.window_posted = true;
                self.post.post_message(&JsValue::NULL).expect("a posted message");
            }
        }
    }

    fn with_pump<T>(use_pump: impl FnOnce(&mut Pump) -> T) -> T {
        PUMP.with_borrow_mut(|slot| use_pump(slot.get_or_insert_with(Pump::open)))
    }

    fn on_message() {
        if LEGACY.get() {
            let waiting = with_pump(|pump| {
                pump.legacy_delivered += 1;
                pump.window_start = now_ms();
                std::mem::take(&mut pump.legacy_waiting)
            });
            waiting.into_iter().for_each(Waker::wake);
            with_pump(|pump| {
                let _ = pump.resolved.then(&pump._probe);
            });
            return;
        }
        let deferred = with_pump(|pump| {
            let now = now_ms();
            let rest = pump.rest_left(now);
            let delay = if rest > 0.0 {
                rest.ceil() as i32
            } else if !pump.deferred && now - pump.frame_start > LONG_FRAME_MS {
                IDLE_GAP_MS
            } else {
                return false;
            };
            pump.deferred = true;
            let window = web_sys::window().expect("window");
            window.set_timeout_with_callback_and_timeout_and_arguments_0(pump.reopen.as_ref().unchecked_ref(), delay).is_ok()
        });
        if !deferred {
            open_window();
        }
    }

    fn open_window() {
        let wake = with_pump(|pump| {
            pump.window_posted = false;
            pump.deferred = false;
            let now = now_ms();
            pump.begin_activity(now);
            pump.window_open = true;
            pump.window_start = now;
            let vsync = pump.frames.iter().map(|(_, _, interval)| f64::from(*interval)).fold(FRAME_MS, f64::min).max(MIN_FRAME_MS);
            let floor = if FIRST_VIEW.get() { FLOOR_MS.get().max(FIRST_VIEW_FLOOR.get()) } else { FLOOR_MS.get() };
            pump.deadline = (pump.frame_start + vsync - FRAME_MARGIN_MS).max(now + floor);
            pump.windows_without_background = pump.windows_without_background.saturating_add(1);
            pump.windows_since_frame += 1;
            pump.total_windows += 1;
            if !pump.driver_spawned {
                pump.driver_spawned = true;
                js_sys::futures::spawn_local(drive());
                return Vec::new();
            }
            pump.driver.take().into_iter().collect()
        });
        wake.into_iter().for_each(Waker::wake);
    }

    fn on_legacy_batch_end() {
        with_pump(|pump| {
            pump.work_since_frame += now_ms() - pump.window_start;
            pump.windows_since_frame += 1;
            pump.total_windows += 1;
        });
    }

    async fn drive() {
        std::future::poll_fn(|cx| {
            let next = with_pump(|pump| {
                let now = now_ms();
                if pump.window_open && now < pump.deadline {
                    if let Some(slot) = pump.next_slot() {
                        slot.granted.set(true);
                        pump.slices_since_frame += 1;
                        pump.total_slices += 1;
                        return slot.waker.borrow_mut().take();
                    }
                }
                if pump.window_open {
                    pump.window_open = false;
                    pump.work_since_frame += now - pump.window_start;
                    pump.activity_end = now;
                    if !(pump.parked.is_empty() && pump.background.is_empty()) && now - pump.frame_start > STALE_FRAME_MS {
                        pump.post_window();
                    }
                }
                pump.driver = Some(cx.waker().clone());
                None
            });
            if let Some(waker) = next {
                waker.wake();
                cx.waker().wake_by_ref();
            }
            Poll::<()>::Pending
        })
        .await
    }

    pub fn frame_gate_open() -> bool {
        with_pump(|pump| {
            let now = now_ms();
            let vsync = pump.frames.iter().map(|(_, _, interval)| f64::from(*interval)).fold(FRAME_MS, f64::min).max(MIN_FRAME_MS);
            let within_cadence = FIXED_REST.get() || now - pump.frame_start + vsync <= pump.present_interval + PRESENT_TOLERANCE_MS;
            if pump.rest_left(now) > 0.0 && within_cadence {
                pump.gate_skipped = true;
                return false;
            }
            pump.begin_activity(now);
            true
        })
    }

    pub fn frame_finished() {
        with_pump(|pump| pump.activity_end = now_ms());
    }

    pub fn frame_begin() {
        with_pump(|pump| {
            let now = now_ms();
            if pump.frame_start.is_finite() {
                LAST_FRAME.set((now - pump.frame_start, pump.work_since_frame));
                if pump.frames.len() == FRAME_HISTORY {
                    pump.frames.pop_front();
                }
                pump.frames.push_back((pump.work_since_frame as f32, pump.slices_since_frame.min(u32::from(u16::MAX)) as u16, (now - pump.frame_start) as f32));
                publish_pump_frame(pump.work_since_frame);
                if !pump.gate_skipped {
                    if pump.natural_intervals.len() == FRAME_HISTORY {
                        pump.natural_intervals.pop_front();
                    }
                    pump.natural_intervals.push_back((now - pump.frame_start) as f32);
                    let mut sorted: Vec<f32> = pump.natural_intervals.iter().copied().collect();
                    let middle = sorted.len() / 2;
                    sorted.select_nth_unstable_by(middle, f32::total_cmp);
                    pump.present_interval = f64::from(sorted[middle]);
                }
            }
            pump.gate_skipped = false;
            pump.frame_start = now;
            pump.work_since_frame = 0.0;
            pump.slices_since_frame = 0;
            pump.windows_since_frame = 0;
            if !LEGACY.get() && !(pump.parked.is_empty() && pump.background.is_empty()) {
                pump.post_window();
            }
        });
    }

    const PUMP_FRAMES_KEPT: u32 = 65536;

    fn publish_pump_frame(work_ms: f64) {
        let Some(at) = PERFORMANCE.with(|performance| performance.as_ref().map(web_sys::Performance::now)) else { return };
        PUMP_FRAMES.with_borrow_mut(|frames| {
            let frames = frames.get_or_insert_with(|| {
                let created = js_sys::Array::new();
                if let Some(window) = web_sys::window() {
                    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__pumpFrames"), &created);
                }
                created
            });
            if frames.length() >= PUMP_FRAMES_KEPT * 2 {
                let kept = frames.slice(PUMP_FRAMES_KEPT, frames.length());
                if let Some(window) = web_sys::window() {
                    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__pumpFrames"), &kept);
                }
                *frames = kept;
            }
            frames.push(&JsValue::from_f64(at));
            frames.push(&JsValue::from_f64(work_ms));
        });
    }

    pub fn last_frame() -> (f64, f64) {
        LAST_FRAME.get()
    }

    pub async fn next_task() {
        if LEGACY.get() {
            return legacy_next_task().await;
        }
        let slot = Rc::new(Slot::default());
        let mut parked = false;
        std::future::poll_fn(move |cx| {
            if slot.granted.get() {
                return Poll::Ready(());
            }
            slot.waker.replace(Some(cx.waker().clone()));
            if !parked {
                parked = true;
                let background = BACKGROUND.get();
                with_pump(|pump| {
                    pump.parked_total += 1;
                    slot.order.set(pump.parked_total);
                    if background {
                        pump.background.push_back(slot.clone());
                    } else {
                        pump.parked.push_back(slot.clone());
                    }
                    pump.max_parked = pump.max_parked.max(pump.parked.len() + pump.background.len());
                    if !pump.window_open && now_ms() - pump.frame_start > STALE_FRAME_MS {
                        pump.post_window();
                    }
                });
            }
            Poll::Pending
        })
        .await
    }

    async fn legacy_next_task() {
        let ticket = with_pump(|pump| {
            pump.legacy_posted += 1;
            pump.total_slices += 1;
            pump.slices_since_frame += 1;
            pump.post.post_message(&JsValue::NULL).expect("a posted message");
            pump.legacy_posted
        });
        std::future::poll_fn(move |cx| {
            with_pump(|pump| {
                if pump.legacy_delivered >= ticket {
                    Poll::Ready(())
                } else {
                    pump.legacy_waiting.push(cx.waker().clone());
                    Poll::Pending
                }
            })
        })
        .await
    }

    fn percentile(sorted: &[f32], fraction: f64) -> f32 {
        if sorted.is_empty() {
            return 0.0;
        }
        sorted[((sorted.len() - 1) as f64 * fraction).round() as usize]
    }

    pub fn pump_report() -> String {
        with_pump(|pump| {
            let mut work: Vec<f32> = pump.frames.iter().map(|(ms, _, _)| *ms).collect();
            work.sort_by(f32::total_cmp);
            let slices: u32 = pump.frames.iter().map(|(_, count, _)| u32::from(*count)).sum();
            let mean = if work.is_empty() { 0.0 } else { work.iter().sum::<f32>() / work.len() as f32 };
            let report = format!(
                "{{\"mode\":\"{}\",\"floorMs\":{},\"targetMs\":{:.2},\"frames\":{},\"workMsPerFrame\":{{\"mean\":{:.3},\"median\":{:.3},\"p95\":{:.3},\"max\":{:.3}}},\"slicesPerFrame\":{:.2},\"parked\":{},\"maxParked\":{},\"windows\":{},\"slices\":{}}}",
                if LEGACY.get() { "message" } else { "frame" },
                FLOOR_MS.get(),
                pump.frames.iter().map(|(_, _, interval)| f64::from(*interval)).fold(FRAME_MS, f64::min).max(MIN_FRAME_MS) - FRAME_MARGIN_MS,
                work.len(),
                mean,
                percentile(&work, 0.5),
                percentile(&work, 0.95),
                work.last().copied().unwrap_or(0.0),
                f64::from(slices) / pump.frames.len().max(1) as f64,
                pump.parked.len() + pump.background.len(),
                pump.max_parked,
                pump.total_windows,
                pump.total_slices,
            );
            pump.max_parked = pump.parked.len() + pump.background.len();
            report
        })
    }

    thread_local! {
        static BUILD_TIMELINE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub fn record_build(label: &str, phase: &str) {
        BUILD_TIMELINE.with_borrow_mut(|timeline| {
            if timeline.len() < 200 {
                timeline.push(format!("{{\"b\":\"{}\",\"p\":\"{}\",\"t\":{:.0}}}", label, phase, js_sys::Date::now()));
            }
        });
    }

    pub fn build_timeline() -> String {
        BUILD_TIMELINE.with_borrow(|timeline| timeline.join(","))
    }

    pub fn build_timeline_len() -> usize {
        BUILD_TIMELINE.with_borrow(Vec::len)
    }

    pub fn record_bake(name: &str, started_ms: f64, ended_ms: f64) {
        let Ok(list) = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("__startupBakes")) else { return };
        let Ok(list) = list.dyn_into::<js_sys::Array>() else { return };
        let record = js_sys::Object::new();
        for (key, value) in [("name", JsValue::from_str(name)), ("startMs", JsValue::from_f64(started_ms)), ("endMs", JsValue::from_f64(ended_ms))] {
            let _ = js_sys::Reflect::set(&record, &JsValue::from_str(key), &value);
        }
        list.push(&record);
    }
}

pub async fn sliced<T>(work: impl std::future::Future<Output = T>) -> T {
    yield_slice().await;
    work.await
}

#[cfg(target_arch = "wasm32")]
pub fn last_frame() -> (f64, f64) {
    browser::last_frame()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn last_frame() -> (f64, f64) {
    (0.0, 0.0)
}

#[cfg(target_arch = "wasm32")]
pub fn configure_pump(legacy: bool, floor_ms: f64, fixed_rest: bool) {
    browser::configure(legacy, floor_ms, fixed_rest);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn configure_pump(_legacy: bool, _floor_ms: f64, _fixed_rest: bool) {}

#[cfg(target_arch = "wasm32")]
pub fn frame_gate_open() -> bool {
    browser::frame_gate_open()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn frame_gate_open() -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
pub fn frame_finished() {
    browser::frame_finished();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn frame_finished() {}

#[cfg(target_arch = "wasm32")]
pub fn pump_frame_begin() {
    browser::frame_begin();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pump_frame_begin() {}

#[cfg(target_arch = "wasm32")]
pub fn pump_report() -> String {
    browser::pump_report()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pump_report() -> String {
    String::new()
}

#[derive(Clone, Copy)]
pub struct BuildMark(pub &'static str);

impl bevy::app::Plugin for BuildMark {
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, _app: &mut bevy::app::App) {
        record_build(self.0, "build");
    }

    fn finish(&self, _app: &mut bevy::app::App) {
        record_build(self.0, "finish");
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn record_build(label: &str, phase: &str) {
    let _ = (label, phase);
}

#[cfg(target_arch = "wasm32")]
pub fn record_build(label: &str, phase: &str) {
    browser::record_build(label, phase);
}

#[cfg(target_arch = "wasm32")]
pub fn build_timeline() -> String {
    browser::build_timeline()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_timeline() -> String {
    String::new()
}

#[cfg(target_arch = "wasm32")]
pub fn build_timeline_len() -> usize {
    browser::build_timeline_len()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_timeline_len() -> usize {
    0
}

#[cfg(test)]
mod build_mark_tests {
    use super::BuildMark;

    #[test]
    fn build_marks_can_repeat_in_one_app() {
        let mut app = bevy::app::App::new();
        app.add_plugins((BuildMark("a"), BuildMark("b"), BuildMark("c")));
        app.finish();
        app.cleanup();
    }
}
