#[cfg(not(target_arch = "wasm32"))]
pub async fn yield_slice() {
    bevy::tasks::futures_lite::future::yield_now().await;
}

#[cfg(target_arch = "wasm32")]
pub async fn yield_slice() {
    browser::next_task().await;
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
    use std::cell::RefCell;
    use std::task::{Poll, Waker};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{MessageChannel, MessagePort};

    struct Channel {
        post: MessagePort,
        _receive: MessagePort,
        _listener: Closure<dyn FnMut(JsValue)>,
        posted: u64,
        delivered: u64,
        waiting: Vec<Waker>,
    }

    thread_local! {
        static CHANNEL: RefCell<Option<Channel>> = const { RefCell::new(None) };
    }

    impl Channel {
        fn open() -> Self {
            let channel = MessageChannel::new().expect("a message channel");
            let listener = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {
                let waiting = CHANNEL.with_borrow_mut(|slot| {
                    slot.as_mut().map_or_else(Vec::new, |channel| {
                        channel.delivered += 1;
                        std::mem::take(&mut channel.waiting)
                    })
                });
                waiting.into_iter().for_each(Waker::wake);
            });
            let receive = channel.port2();
            receive.set_onmessage(Some(listener.as_ref().unchecked_ref()));
            Self { post: channel.port1(), _receive: receive, _listener: listener, posted: 0, delivered: 0, waiting: Vec::new() }
        }
    }

    fn with_channel<T>(use_channel: impl FnOnce(&mut Channel) -> T) -> T {
        CHANNEL.with_borrow_mut(|slot| use_channel(slot.get_or_insert_with(Channel::open)))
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

    pub fn record_bake(name: &str, started_ms: f64, ended_ms: f64) {
        let Ok(list) = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("__startupBakes")) else { return };
        let Ok(list) = list.dyn_into::<js_sys::Array>() else { return };
        let record = js_sys::Object::new();
        for (key, value) in [("name", JsValue::from_str(name)), ("startMs", JsValue::from_f64(started_ms)), ("endMs", JsValue::from_f64(ended_ms))] {
            let _ = js_sys::Reflect::set(&record, &JsValue::from_str(key), &value);
        }
        list.push(&record);
    }

    pub async fn next_task() {
        let ticket = with_channel(|channel| {
            channel.posted += 1;
            channel.post.post_message(&JsValue::NULL).expect("a posted message");
            channel.posted
        });
        std::future::poll_fn(move |cx| {
            with_channel(|channel| {
                if channel.delivered >= ticket {
                    Poll::Ready(())
                } else {
                    channel.waiting.push(cx.waker().clone());
                    Poll::Pending
                }
            })
        })
        .await
    }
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
