//! Drawiit on Android: the VectorCraft editor in a native window.
//!
//! The shape follows `apps/vectorcraft-web/src/web.rs` (the browser shell), which already runs the
//! same `VectorcraftApp` through eframe. Here eframe runs on the Android activity instead, and the
//! desktop-only parts (system clipboard, printing, file dialogs, drag-and-drop, the control server)
//! are left out for now. Services are the defaults, so the app works inside itself.
//!
//! The Android build only compiles this file for `target_os = "android"`. Everything else in
//! the crate is compiled only for the platform the editor's shell needs.

#![cfg(target_os = "android")]

mod files;
mod keyboard;
mod touch;

use std::sync::Arc;
use craft::host::{Files, PickId, PickRequest};

use craft::host::AppInfo;
use craft::host::target::ShellInfo;
use craft::ui::InstallSpec;
use craft::ui::shell::embed;
use craft::window::system::SystemWindows;

use egui::Context;
use vectorcraft_engine::Session;
use vectorcraft_ui_egui::{Services, VectorcraftApp};

/// The editor, wrapped the same way the web shell wraps it.
struct AndroidShell {
    app: VectorcraftApp,
    bar: touch::Bar,
    files: Arc<files::AndroidFiles>,
    font_pick: Option<PickId>,
}

impl eframe::App for AndroidShell {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        set_stage("logic");
        self.app.tick(ctx);
        if std::mem::take(&mut self.bar.add_font) && self.font_pick.is_none() {
            self.font_pick = Some(self.files.pick(PickRequest::open_many("drawiit-font")));
        }
        if let Some(id) = self.font_pick {
            if let Some(picked) = self.files.take_answer(id) {
                self.font_pick = None;
                self.bar.note = if picked.paths().is_empty() { format!("No file: {picked:?}") } else { "File could not be read".into() };
                let dir = std::path::Path::new(files::DATA).join("fonts");
                let _ = std::fs::create_dir_all(&dir);
                for p in picked.paths() {
                    let Some(name) = p.file_name() else { continue };
                    let Ok(bytes) = std::fs::read(&p) else { continue };
                    let n = vectorcraft_text::FontDb::global().add_font(bytes.clone());
                    self.bar.note = format!("{}: {n} font added", name.to_string_lossy());
                    if n > 0 {
                        if let Err(e) = std::fs::write(dir.join(name), bytes) { log::warn!("font not kept: {e}"); }
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        craft::ui::shell::embed::logic(ctx, || self.app.close_decision());
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        set_stage("input");
        log_input(raw);
        keyboard::keyboard::take_into(raw);
        self.bar.input(raw);
        self.app.raw_input(ctx, raw);
        craft::ui::shell::embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        set_stage("ui");
        // Two-finger pinch must not turn the view while rotation is locked.
        let pinching = ui.input(|i| i.multi_touch().is_some());
        let angle = self.app.view().map(|v| v.rotation);
        self.app.ui(ui);
        if pinching && !self.bar.free_rotate {
            if let (Some(angle), Some(view)) = (angle, self.app.view_mut()) {
                view.rotation = angle;
            }
        }
        self.bar.show(ui.ctx());
        if let Some(font) = self.bar.pick.take() {
            if let Err(e) = self.app.run("text.setStyle", serde_json::json!({ "font": font })) {
                self.bar.note = format!("Font not applied: {e}");
            }
        }
        set_stage("ui done");
    }
}


/// Where the app writes its own log, readable from Termux: `cat /sdcard/Download/drawiit-crash.txt`.
/// The file needs the "All files access" permission, granted once in Settings.
const LOG_PATH: &str = "/storage/emulated/0/Download/drawiit-crash.txt";

fn write_log(text: &str) {
    let _ = std::fs::write(LOG_PATH, text);
}

/// Frames the UI thread has started, and the step it is in now. A heartbeat thread writes them
/// every 2 seconds: if the frame count stops while the heartbeat keeps going, the UI thread is stuck
/// in the step named.
static FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static STAGE: std::sync::Mutex<&'static str> = std::sync::Mutex::new("start");

fn set_stage(stage: &'static str) {
    if let Ok(mut s) = STAGE.lock() {
        *s = stage;
    }
}

fn start_heartbeat() {
    std::thread::spawn(|| {
        let start = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let stage = STAGE.lock().map(|s| *s).unwrap_or("?");
            let frames = FRAMES.load(std::sync::atomic::Ordering::Relaxed);
            log_append(&format!("BEAT t={}s frames={} stage={}\n", start.elapsed().as_secs(), frames, stage));
        }
    });
}

fn log_append(text: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(LOG_PATH) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Input events logged so far; capped so the file stays small.
static INPUT_LOGGED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn log_input(raw: &egui::RawInput) {
    use std::sync::atomic::Ordering;
    for ev in &raw.events {
        let interesting = matches!(
            ev,
            egui::Event::PointerButton { .. }
                | egui::Event::PointerMoved(_)
                | egui::Event::Touch { .. }
                | egui::Event::Key { .. }
                | egui::Event::MouseWheel { .. }
        );
        if interesting && INPUT_LOGGED.fetch_add(1, Ordering::Relaxed) < 300 {
            log_append(&format!("INPUT {ev:?}\n"));
        }
    }
}

fn install_panic_log() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        write_log(&format!("PANIC: {info}\n\nBACKTRACE:\n{bt}\n"));
    }));
}

#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("drawiit"),
    );
    log::info!("Drawiit starting");
    install_panic_log();
    start_heartbeat();
    write_log("Drawiit started. If you see this but no PANIC below, the app was closed by Android, not by a Rust panic.\n");

    files::init(app.activity_as_ptr() as usize);
    keyboard::init(app.activity_as_ptr() as usize);
    for f in std::fs::read_dir(std::path::Path::new(files::DATA).join("fonts")).into_iter().flatten().flatten() {
        if let Ok(b) = std::fs::read(f.path()) { vectorcraft_text::FontDb::global().add_font(b); }
    }
    let files = Arc::new(files::AndroidFiles::default());

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Drawiit",
        options,
        Box::new(move |cc| {
            keyboard::set_context(&cc.egui_ctx);
            cc.egui_ctx.add_plugin(keyboard::keyboard::Follow);
            keyboard::keyboard::register_natives();
            if let Some(z) = std::fs::read_to_string(std::path::Path::new(files::DATA).join("zoom")).ok().and_then(|s| s.parse::<f32>().ok()) { cc.egui_ctx.set_zoom_factor(z); }
            let ctx = &cc.egui_ctx;
            let mut editor = VectorcraftApp::new(Session::new(), Services {
                read: Some(Box::new(|p| std::fs::read(p).map_err(|e| e.to_string()))),
                write: Some(Box::new(|p, b| std::fs::write(p, b).map_err(|e| e.to_string()))),
                download: Some(Box::new(|name: &str, bytes: &[u8]| files::save_download(name, bytes))),
                ..Default::default()
            });
            // The install the desktop and browser apps do. Without it the shell (panels, workspaces,
            // Touch mode) has no state, which is what made the app freeze on the first switch.
            let fonts = vectorcraft_ui_egui::configure_ui_fonts(ctx, editor.ui_language(), None);
            let spec = InstallSpec::new(ShellInfo::current(), Arc::new(SystemWindows));
            embed::install(ctx, spec, &fonts).map_err(|e| e.to_string())?;
            egui_extras::install_image_loaders(ctx);
            let host = craft::host::Host::builder(AppInfo {
                id: "vectorcraft",
                name: "VectorCraft",
                version: env!("CARGO_PKG_VERSION"),
            })
            .i18n(vectorcraft_ui_egui::i18n::shared())
            .files(files.clone())
            .build();
            host.clone().install(ctx);
            editor.host = Arc::new(host);
            editor.adopt_context(ctx);
            Ok(Box::new(AndroidShell { app: editor, bar: Default::default(), files, font_pick: None }))
        }),
    );

    if let Err(e) = result {
        log::error!("Drawiit could not open its window: {e}");
    }
}
