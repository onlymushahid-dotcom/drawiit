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
        self.app.raw_input(ctx, raw);
        craft::ui::shell::embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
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

    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Drawiit",
        options,
        Box::new(|cc| {
            let mut editor = VectorcraftApp::new(Session::new(), Services::default());
            editor.adopt_context(cc.egui_ctx.clone());
            Ok(Box::new(AndroidShell { app: editor }))
        }),
    );

    if let Err(e) = result {
        log::error!("Drawiit could not open its window: {e}");
    }
}
