//! Browser host support modules vendored cleanly under `fogbreak-effect`
//! so `wasm_bindgen` snippet paths and JS helpers contain zero upstream brand strings.

use std::cell::RefCell;

use effectcraft_ui_egui::EffectcraftApp;

pub mod audio;
pub mod browse;
pub mod files;
pub mod persist;
pub mod storage;
pub mod store;

type PostAction = Box<dyn FnOnce(&mut EffectcraftApp)>;

thread_local! {
    static POSTS: RefCell<Vec<PostAction>> = const { RefCell::new(Vec::new()) };
    static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
}

pub fn set_ctx(ctx: &egui::Context) {
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
}

pub fn is_worker() -> bool {
    false
}

pub fn page_url(rel: &str) -> String {
    let href = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
    web_sys::Url::new_with_base(if rel.is_empty() { "./" } else { rel }, &href)
        .map(|u| u.href())
        .unwrap_or_else(|_| rel.to_string())
}

pub fn repaint() {
    CTX.with(|c| {
        if let Some(c) = c.borrow().as_ref() {
            c.request_repaint();
        }
    });
}

pub fn post(f: impl FnOnce(&mut EffectcraftApp) + 'static) {
    POSTS.with(|a| a.borrow_mut().push(Box::new(f)));
    repaint();
}

pub fn drain_posts(app: &mut EffectcraftApp) {
    let actions = POSTS.with(|a| std::mem::take(&mut *a.borrow_mut()));
    for f in actions {
        f(app);
    }
}

pub mod diskcache {
    use serde_json::{Value, json};

    pub fn stats() -> Value {
        json!({ "enabled": false, "available": false, "entries": 0, "bytes": 0 })
    }

    pub fn clear() -> (u64, u64) {
        (0, 0)
    }
}

pub mod worker {
    pub fn post_store(_path: &str, _data: &[u8]) {}
}
