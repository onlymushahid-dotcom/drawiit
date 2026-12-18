//! The touch edit bar (a phone or tablet): the Shift / Ctrl / Alt keys and the
//! undo, redo, delete, copy, paste and duplicate buttons, in a floating panel
//! over the canvas. The buttons run the same commands as the menus, so they
//! follow the same undo history. Ported in spirit from TraceDraw's
//! touch_panels.rs (the all-features patch).

use crate::app::VectorcraftApp;
use egui::{Button, Context, ScrollArea, Vec2};
use serde_json::json;

/// Sticky modifier keys set from the bar. The canvas reads them with [`TouchModifiers::current`]
/// until the keys are wired into the shortcut layer (see the TODO in [`show`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TouchModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl TouchModifiers {
    pub fn current(&self) -> Self {
        *self
    }
}

/// The commands the bar's buttons run, by id.
pub const UNDO: &str = "edit.undo";
pub const REDO: &str = "edit.redo";
pub const DELETE: &str = "edit.delete";
pub const COPY: &str = "edit.copy";
pub const PASTE: &str = "edit.paste";
pub const DUPLICATE: &str = "edit.duplicate";
/// Full mode: the existing Presentation Mode (screen_mode 3) hides the panels
/// and gives the canvas the screen; running it again brings them back.
pub const FULL: &str = "view.presentation";

/// Draw the bar. `open` is the panel's visibility, kept by the caller.
pub fn show(app: &mut VectorcraftApp, ctx: &Context, mods: &mut TouchModifiers, open: bool) {
    if !open {
        return;
    }
    egui::Area::new(egui::Id::new("touch_edit_bar"))
        .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(12.0, -12.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Scrolls with a finger drag on touch screens, so every button can be reached.
            ScrollArea::both().max_height(340.0).show(ui, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let size = Vec2::new(64.0, 52.0); // about 48dp and up, a finger's target
                ui.horizontal(|ui| {
                    ui.toggle_value(&mut mods.shift, "Shift");
                    ui.toggle_value(&mut mods.ctrl, "Ctrl");
                    ui.toggle_value(&mut mods.alt, "Alt");
                    if ui.add(Button::new("Del").min_size(size)).clicked() {
                        run(app, DELETE);
                    }
                    if ui.add(Button::new("Full").selected(app.ui.screen_mode == 3).min_size(size)).clicked() {
                        run(app, FULL);
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Undo").min_size(size)).clicked() {
                        run(app, UNDO);
                    }
                    if ui.add(Button::new("Redo").min_size(size)).clicked() {
                        run(app, REDO);
                    }
                    if ui.add(Button::new("Copy").min_size(size)).clicked() {
                        run(app, COPY);
                    }
                    if ui.add(Button::new("Paste").min_size(size)).clicked() {
                        run(app, PASTE);
                    }
                    if ui.add(Button::new("Dup").min_size(size)).clicked() {
                        run(app, DUPLICATE);
                    }
                });
            });
            });
        });
    // TODO: feed `mods.current()` into the shortcut layer so Shift/Ctrl/Alt
    // change the next canvas press (constrain, copy-drag, etc.).
}

fn run(app: &mut VectorcraftApp, id: &str) {
    // Same path as the menus: errors are shown by the app, not here.
    let _ = app.run(id, json!({}));
}
