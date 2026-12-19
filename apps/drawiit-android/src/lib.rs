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

mod picker;

use std::sync::Arc;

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
    picker: picker::Picker,
    file_panels: craft::dialogs::service::FilePanels,
}

impl eframe::App for AndroidShell {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        set_stage("logic");
        self.app.tick(ctx);
        craft::ui::shell::embed::logic(ctx, || self.app.close_decision());
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        set_stage("input");
        log_input(raw);
        self.app.raw_input(ctx, raw);
        craft::ui::shell::embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        set_stage("ui");
        self.app.ui(ui);
        craft::ui::shell::WindowDialogs::of(ui.ctx(), &craft::ui::runtime::env::WindowKey::main())
            .with(|dialogs| self.file_panels.pump_with(dialogs, Some(&*frame)));
        self.picker.show(ui.ctx());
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

/// The phone layout: the editor starts in full screen. Set false to return to the desktop layout.
const PHONE_LAYOUT: bool = false;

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

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Drawiit",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            // File services for Android: read, write and check paths with the file system. The file
            // dialogs (Open, Save, Import, Export) still answer unavailable until the in-app picker lands.
            // The file dialogs: the editor asks for Open, Save and Export through this service; the in-app
            // picker answers them, and the shell pumps the dialogs each frame (see `ui`).
            let wake_ctx = ctx.clone();
            let (files, mut file_panels) = craft::dialogs::service::FileService::new(
                craft::dialogs::Wake::new(move || wake_ctx.request_repaint()),
            );
            file_panels.set_replace_words(vectorcraft_ui_egui::i18n::replace_words());
            let files = Arc::new(files);
            let services = Services {
                read: Some(Box::new(|path: &str| std::fs::read(path).map_err(|e| e.to_string()))),
                read_head: Some(Box::new(|path: &str, max: usize| {
                    use std::io::Read;
                    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                    let mut buf = Vec::new();
                    file.take(max as u64).read_to_end(&mut buf).map_err(|e| e.to_string())?;
                    Ok(buf)
                })),
                write: Some(Box::new(|path: &str, bytes: &[u8]| {
                    std::fs::write(path, bytes).map_err(|e| e.to_string())
                })),
                exists: Some(Arc::new(|path: &str| std::path::Path::new(path).exists())),
                ..Default::default()
            };
            let mut editor = VectorcraftApp::new(Session::new(), services);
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
            // Phone layout: start in full screen, so the canvas fills the phone and the panels stay off
            // until the touch bar's Full screen button brings the chrome back. Set false to go back.
            if PHONE_LAYOUT {
                let _ = editor.run("view.presentation", serde_json::json!({}));
            }
            Ok(Box::new(AndroidShell { app: editor, picker: Default::default(), file_panels }))
        }),
    );

    if let Err(e) = result {
        log::error!("Drawiit could not open its window: {e}");
    }
}
