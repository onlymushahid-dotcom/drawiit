//! Drawiit on Android: the VectorCraft editor in a native window.
//!
//! The shape follows `apps/vectorcraft-web/src/web.rs` (the browser shell), which already runs the
//! same `VectorcraftApp` through eframe. Here eframe runs on the Android activity instead. The
//! platform layer (the activity over JNI, the keyboard, the end of the activity, the screen's safe
//! area) is ported from TraceDraw's Android app and lives in [`platform`]. The desktop-only parts
//! (system clipboard, printing, file dialogs, drag-and-drop, the control server) are left out for
//! now. Services are the defaults, so the app works inside itself.
//!
//! The Android build only compiles this file for `target_os = "android"`.

#![cfg(target_os = "android")]

mod platform;

use egui::Context;
use vectorcraft_engine::Session;
use vectorcraft_ui_egui::{Services, VectorcraftApp};

/// The editor, wrapped the same way the web shell wraps it.
struct AndroidShell {
    app: VectorcraftApp,
}

impl eframe::App for AndroidShell {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.app.tick(ctx);
        craft::ui::shell::embed::logic(ctx, || self.app.close_decision());
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        log_input(raw);
        log_hit(ctx, raw);
        // What the on-screen keyboard typed, and the room the system bars take.
        platform::keyboard::take_into(raw);
        if let Some(insets) = platform::safe_area(ctx.pixels_per_point()) {
            raw.safe_area_insets = Some(insets);
        }
        self.app.raw_input(ctx, raw);
        craft::ui::shell::embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
    }
}

/// Where the app writes its own log, readable from Termux: `cat /sdcard/Download/drawiit-crash.txt`.
/// The file needs the "All files access" permission, granted once in Settings.
const LOG_PATH: &str = "/storage/emulated/0/Download/drawiit-crash.txt";

fn write_log(text: &str) {
    let _ = std::fs::write(LOG_PATH, text);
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

/// For each press: the layer the press lands on, the scale and the usable screen.
fn log_hit(ctx: &egui::Context, raw: &egui::RawInput) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    for ev in &raw.events {
        let pos = match ev {
            egui::Event::PointerButton { pos, pressed: true, .. } => *pos,
            egui::Event::Touch { pos, phase: egui::TouchPhase::Start, .. } => *pos,
            _ => continue,
        };
        if N.fetch_add(1, Ordering::Relaxed) < 40 {
            log_append(&format!(
                "HIT pos={pos:?} layer={:?} ppp={} screen={:?} wants_ptr={} using_ptr={}\n",
                ctx.layer_id_at(pos),
                ctx.pixels_per_point(),
                ctx.content_rect(),
                ctx.egui_wants_pointer_input(),
                ctx.egui_is_using_pointer()
            ));
        }
    }
}

fn install_panic_log() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let text = format!("PANIC: {info}\n\nBACKTRACE:\n{bt}\n");
        log::error!("{text}");
        write_log(&text);
    }));
}

/// The wgpu set-up of the window, as TraceDraw's Android app has it: OpenGL ES only. A window
/// surface made for Vulkan holds the Android window, and OpenGL ES can then no longer draw into
/// it, so never two APIs.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = eframe::wgpu::Backends::GL;
    WgpuConfiguration {
        surface: SurfaceConfig::LOW_LATENCY,
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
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
    write_log("Drawiit started. If you see this but no PANIC below, the app was closed by Android, not by a Rust panic.\n");
    platform::init(&app);

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };

    let result = eframe::run_native(
        "Drawiit",
        options,
        Box::new(|cc| {
            platform::set_context(&cc.egui_ctx);
            // The on-screen keyboard follows what each frame asks for.
            cc.egui_ctx.add_plugin(platform::keyboard::Follow);
            let mut editor = VectorcraftApp::new(Session::new(), Services::default());
            editor.adopt_context(&cc.egui_ctx);
            Ok(Box::new(AndroidShell { app: editor }))
        }),
    );

    if let Err(e) = result {
        log::error!("Drawiit could not open its window: {e}");
    }
}
