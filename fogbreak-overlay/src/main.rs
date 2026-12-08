//! Fogbreak Effect — WebGPU/WASM host overlay.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(target_arch = "wasm32")]
mod host_bridge;
#[cfg(target_arch = "wasm32")]
mod mount;
mod theme;
#[cfg(target_arch = "wasm32")]
pub mod web_host;

#[cfg(target_arch = "wasm32")]
pub use mount::mount_canvas;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("fogbreak-effect must be compiled and served for wasm32-unknown-unknown (via Trunk)");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    let Some(canvas) = host_bridge::detect_page_canvas() else {
        // Module loaded for explicit mount_canvas(canvas, opts); do not steal or fail.
        return;
    };
    let dark = theme::initial_dark_mode();
    let embedded = canvas
        .get_attribute("data-embedded-chrome")
        .is_some_and(|v| v == "true");
    let chrome = if embedded {
        fogbreak_craft_theme::EmbeddedChrome::embedded()
    } else {
        fogbreak_craft_theme::EmbeddedChrome::standalone()
    };
    let opts = fogbreak_craft_mount::MountOptions {
        engine_id: mount::ENGINE_ID.to_string(),
        embedded_chrome: embedded,
        dark,
        ..fogbreak_craft_mount::MountOptions::default()
    };
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(err) = web::start_primary_mount(canvas, opts, chrome).await {
            web::show_error(&err);
            host_bridge::emit_failed(&err);
        }
    });
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::mpsc;

    use effectcraft_engine::Session;
    use effectcraft_ui_egui::theme::ThemeKind;
    use effectcraft_ui_egui::{ControlRequest, EffectcraftApp, gpu_failure};
    use fogbreak_craft_mount::{MountOptions, PanelSlice};
    use fogbreak_craft_theme::EmbeddedChrome;
    use crate::web_host::{audio, browse, files, persist, storage};
    use serde_json::json;

    use crate::{host_bridge, mount, theme};

    type PendingAction = Box<dyn FnOnce(&mut EffectcraftApp)>;

    thread_local! {
        static ACTIONS: RefCell<Vec<PendingAction>> = const { RefCell::new(Vec::new()) };
        static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    }

    pub struct FogbreakEffectApp {
        pub app: EffectcraftApp,
        pub chrome: EmbeddedChrome,
        pub panel_slice: PanelSlice,
        bridge: host_bridge::SharedBridge,
        last_dark: bool,
        last_dirty: Option<(bool, Option<u64>, String)>,
        ready_emitted: bool,
    }

    struct RunnerApp(Rc<RefCell<FogbreakEffectApp>>);

    impl eframe::App for RunnerApp {
        fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
            if let Ok(mut w) = self.0.try_borrow_mut() {
                w.raw_input_hook(ctx, raw_input);
            }
        }

        fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if mount::is_active_primary_owner()
                && let Ok(mut w) = self.0.try_borrow_mut()
            {
                w.logic(ctx, frame);
            }
        }

        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            if let Ok(mut w) = self.0.try_borrow_mut() {
                let (slice, chrome) = mount::primary_slice_and_chrome()
                    .unwrap_or((w.panel_slice, w.chrome));
                w.render_slice(ui, frame, slice, chrome);
            }
        }
    }

    pub async fn start_primary_mount(
        canvas: web_sys::HtmlCanvasElement,
        mount_opts: MountOptions,
        chrome: EmbeddedChrome,
    ) -> Result<(eframe::WebRunner, Option<egui::Context>), String> {
        let dark = mount_opts.dark;
        theme::sync_document_theme(dark);
        let _ = persist::load("").await;
        audio::install_unlock();
        browse::restore();
        storage::refresh();

        let (ctrl_tx, ctrl_rx) = mpsc::channel();
        let bridge = host_bridge::new_shared(ctrl_tx, dark, Some(canvas.clone()));
        host_bridge::install(&bridge)?;

        // Enforce WgpuSetup::Existing only (never allocate a second WebGL context outside @fogbreak/gpu-budget).
        let existing = mount::ensure_existing_wgpu(&canvas).await?;
        let mut web_options = eframe::WebOptions::default();
        web_options.wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::Existing(existing);
        let runner = eframe::WebRunner::new();
        let bridge_for_app = Rc::clone(&bridge);
        let slice = mount_opts.panel_slice;
        let ctx_slot: Rc<RefCell<Option<egui::Context>>> = Rc::new(RefCell::new(None));
        let ctx_for_runner = Rc::clone(&ctx_slot);
        runner
            .start(
                canvas,
                web_options,
                Box::new(move |cc| {
                    *ctx_for_runner.borrow_mut() = Some(cc.egui_ctx.clone());
                    let shared = Rc::new(RefCell::new(build_app(
                        &cc.egui_ctx,
                        Rc::clone(&bridge_for_app),
                        ctrl_rx,
                        dark,
                        slice,
                        chrome,
                    )));
                    mount::register_primary(Rc::clone(&shared), bridge_for_app);
                    Ok(Box::new(RunnerApp(shared)))
                }),
            )
            .await
            .map_err(|e| format!("WebRunner start failed: {e:?}"))?;
        let ctx = ctx_slot.borrow().clone();
        Ok((runner, ctx))
    }

    fn build_app(
        ctx: &egui::Context,
        bridge: host_bridge::SharedBridge,
        ctrl_rx: mpsc::Receiver<ControlRequest>,
        dark: bool,
        slice: PanelSlice,
        chrome: EmbeddedChrome,
    ) -> FogbreakEffectApp {
        effectcraft_ui_egui::framework::install_headless(ctx);
        EffectcraftApp::install_ime_reset_hooks(ctx);
        CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
        crate::web_host::set_ctx(ctx);
        theme::apply_palette(ctx, dark);

        let gpu_failures = gpu_failure::GpuFailureBridge::new(ctx);
        let mut session = build_session();
        session.load_settings();
        let _ = session.execute("file.runStartupScripts", json!({}));
        if query_flag("demo") || session.project.items.is_empty() && query_flag("empty") == false && persist::restore(&mut session) == false {
            let _ = session.execute("file.openDemoProject", json!({}));
        }

        let mut app = EffectcraftApp::new(session).with_control(ctrl_rx);
        app.set_gpu_failure_bridge(gpu_failures);
        install_hooks(&mut app);
        app.frames.set_virtual_id(Arc::new(|path| files::STORE.file_identity(path)));

        let theme_kind = if dark { ThemeKind::Dark } else { ThemeKind::Light };
        let _ = app.set_pref("appearance.appearanceMode", json!(if dark { "dark" } else { "light" }));
        app.set_theme(ctx, theme_kind);

        host_bridge::attach_ctx(&bridge, ctx, &mut app);
        let mut out = FogbreakEffectApp {
            app,
            chrome,
            panel_slice: slice,
            bridge,
            last_dark: dark,
            last_dirty: None,
            ready_emitted: false,
        };
        mount::apply_slice_and_chrome(&mut out, slice, chrome);
        out
    }

    fn build_session() -> Session {
        let pool = Arc::new(effectcraft_media::MediaPool::new());
        persist::register_media(&pool);
        Session {
            services: Arc::new(files::WebServices),
            footage: pool.clone(),
            importer: Some(Arc::new(files::WebImporter { pool })),
            expr: Some(Arc::new(effectcraft_expr::Expressions)),
            expr_check: Some(effectcraft_expr::check_syntax),
            script: Some(effectcraft_host::script::runner),
            exporter: Some(Arc::new(effectcraft_host::FileExporter { sink: Some(files::export_sink()) })),
            config: Some(Arc::new(persist::config())),
            offload: None,
            browser: Some(Arc::new(browse::WebBrowser)),
            storage: Some(Arc::new(storage::WebStorage)),
            ..Default::default()
        }
    }

    fn install_hooks(app: &mut EffectcraftApp) {
        app.hooks.pick_files = Some(Box::new(|exts: &[&str]| {
            let accept = exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(",");
            if let Err(e) = files::pick(&accept, true, |paths| post(move |app| open_or_import(app, paths))) {
                log::warn!("file picker: {e:?}");
            }
            Vec::new()
        }));
        app.hooks.pick_open_project = Some(Box::new(|| {
            if let Err(e) = files::pick(".ecproj", false, |paths| post(move |app| open_or_import(app, paths))) {
                log::warn!("project picker: {e:?}");
            }
            None
        }));
        app.hooks.pick_save = Some(Box::new(|name: &str| {
            let target = if name.is_empty() { "Untitled Project.ecproj" } else { name };
            Some(files::path_for(target))
        }));
        app.hooks.audio_device = Some(Box::new(audio::open));
        app.hooks.audio_devices = Some(Box::new(|| vec!["Browser default output".into()]));
    }

    fn post(f: impl FnOnce(&mut EffectcraftApp) + 'static) {
        ACTIONS.with(|a| a.borrow_mut().push(Box::new(f)));
        CTX.with(|c| {
            if let Some(ctx) = c.borrow().as_ref() {
                ctx.request_repaint();
            }
        });
    }

    fn open_or_import(app: &mut EffectcraftApp, paths: Vec<String>) {
        let (projects, rest): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| p.to_ascii_lowercase().ends_with(".ecproj"));
        if let Some(p) = projects.last()
            && let Err(e) = app.session.execute("file.open", json!({ "path": p }))
        {
            app.ui.status = e.to_string();
        }
        if !rest.is_empty()
            && let Err(e) = app.session.execute("file.import", json!({ "paths": rest }))
        {
            app.ui.status = e.to_string();
        }
    }

    impl eframe::App for FogbreakEffectApp {
        fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
            let dropped_files = std::mem::take(&mut raw_input.dropped_files);
            let dropped: Vec<web_sys::File> = dropped_files.iter().filter_map(|f| f.web_file().cloned()).collect();
            if !dropped.is_empty() {
                files::read_files(dropped, |paths| post(move |app| open_or_import(app, paths)));
            }
            eframe::App::raw_input_hook(&mut self.app, ctx, raw_input);
        }

        fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
            crate::web_host::set_ctx(ctx);
            crate::web_host::drain_posts(&mut self.app);
            let actions = ACTIONS.with(|a| std::mem::take(&mut *a.borrow_mut()));
            for f in actions {
                f(&mut self.app);
            }
            let dark = host_bridge::prepare_frame(&self.bridge, &mut self.app, ctx);
            self.app.tick(ctx, frame);
            files::flush_downloads();
            host_bridge::finish_frame(&self.bridge, &mut self.app);
            if dark != self.last_dark {
                self.last_dark = dark;
                theme::sync_document_theme(dark);
                theme::apply_palette(ctx, dark);
                host_bridge::emit_theme(dark);
            }
            self.sync_dirty_event();
            self.app.finish_ime_logic(ctx);
            self.app.close_path(ctx);
        }

        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            eframe::App::ui(&mut self.app, ui, frame);
            if !self.ready_emitted {
                self.ready_emitted = true;
                hide_loading();
                let rpc_key = self.bridge.borrow().rpc_key.clone();
                let count = self.bridge.borrow().commands.len();
                host_bridge::emit_ready(&rpc_key, count);
            }
        }
    }

    impl FogbreakEffectApp {
        pub fn dark(&self) -> bool {
            self.last_dark
        }

        pub fn render_slice(
            &mut self,
            ui: &mut egui::Ui,
            frame: &mut eframe::Frame,
            slice: PanelSlice,
            chrome: EmbeddedChrome,
        ) {
            self.app.ui.show_menu_bar = !chrome.suppress_native_menus();
            if let Some(pk) = mount::panel_kind_for_slice(slice) {
                let bg = if self.last_dark {
                    theme::MONTEREY_SHALE
                } else {
                    theme::CARMEL_STONE
                };
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(bg))
                    .show(ui, |ui| {
                        let rect = ui.max_rect();
                        effectcraft_ui_egui::panels::show(&mut self.app, ui, pk, rect);
                    });
            } else {
                self.app.ui.maximized = None;
                eframe::App::ui(&mut self.app, ui, frame);
            }
            if !self.ready_emitted {
                self.ready_emitted = true;
                hide_loading();
                let rpc_key = self.bridge.borrow().rpc_key.clone();
                let count = self.bridge.borrow().commands.len();
                host_bridge::emit_ready(&rpc_key, count);
            }
        }

        fn sync_dirty_event(&mut self) {
            let dirty = self.app.session.is_dirty();
            let active_comp = self.app.session.state.active_comp.map(|id| id.0);
            let title = self.app.window_title().to_string();
            let state = (dirty, active_comp, title.clone());
            if self.last_dirty.as_ref() != Some(&state) {
                self.last_dirty = Some(state);
                host_bridge::emit_dirty(dirty, active_comp, Some(&title));
            }
        }
    }

    fn query_flag(key: &str) -> bool {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .and_then(|s| web_sys::UrlSearchParams::new_with_str(&s).ok())
            .is_some_and(|p| p.has(key))
    }

    fn hide_loading() {
        if let Some(doc) = web_sys::window().and_then(|w| w.document())
            && let Some(el) = doc.get_element_by_id("fogbreak_loading")
        {
            let _ = el.set_attribute("hidden", "true");
        }
    }

    pub fn show_error(msg: &str) {
        hide_loading();
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if let Some(txt) = doc.get_element_by_id("fogbreak_error_message") {
                txt.set_text_content(Some(msg));
            }
            if let Some(box_el) = doc.get_element_by_id("fogbreak_error") {
                let _ = box_el.remove_attribute("hidden");
            }
        }
    }
}
