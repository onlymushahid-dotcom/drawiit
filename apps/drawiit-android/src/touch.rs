use egui::{Event, Key, Modifiers};
#[derive(Default)]
pub struct Bar { open: bool, mods: Modifiers, queue: Vec<Event>, pub add_font: bool, scroll: bool, last: Option<egui::Pos2>, rect: Option<egui::Rect>, find: bool, query: String, fonts: Vec<String>, pub pick: Option<String>, pub note: String, right: bool, pub free_rotate: bool }
impl Bar {
    pub fn input(&mut self, raw: &mut egui::RawInput) {
        if self.mods != Modifiers::NONE {
            for e in &mut raw.events { if let Event::PointerButton { modifiers, .. } = e { *modifiers = self.mods; } }
        }
        if self.right {
            let mut done = false;
            for e in &mut raw.events {
                if let Event::PointerButton { button, pressed, .. } = e {
                    *button = egui::PointerButton::Secondary;
                    done |= !*pressed;
                }
            }
            if done { self.right = false; }
        }
        self.scroll_input(raw);
        raw.events.append(&mut self.queue);
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.queue.push(Event::ModifiersChanged(modifiers));
        for pressed in [true, false] { self.queue.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }); }
        self.queue.push(Event::ModifiersChanged(self.mods));
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        egui::Area::new(egui::Id::new("drawiit_touch_bar")).order(egui::Order::Foreground).default_pos([70.0, 430.0]).movable(true).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.spacing_mut().interact_size = egui::vec2(44.0, 36.0);
                ui.set_max_width(250.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(if self.open { "Close" } else { "Menu" }).clicked() { self.open = !self.open; }
                    if ui.button("Full").clicked() { self.key(Key::Tab, Modifiers::NONE); }
                    if ui.selectable_label(self.right, "R-click").clicked() { self.right = !self.right; }
                    if ui.button("Keyboard").clicked() { crate::keyboard::keyboard::show_now(); }
                    if ui.button("Find font").clicked() {
                        self.find = !self.find;
                        self.query.clear();
                        self.fonts = vectorcraft_text::FontDb::global().families();
                    }
                    if !self.note.is_empty() && ui.button(&self.note).clicked() { self.note.clear(); }
                    if ui.selectable_label(self.scroll, "Scroll").clicked() { self.scroll = !self.scroll; self.last = None; }
                    if !self.open { return; }
                    let before = self.mods;
                    let m = &mut self.mods;
                    if ui.selectable_label(m.shift, "Shift").clicked() { m.shift = !m.shift; }
                    if ui.selectable_label(m.ctrl, "Ctrl").clicked() { m.ctrl = !m.ctrl; m.command = m.ctrl; }
                    if ui.selectable_label(m.alt, "Alt").clicked() { m.alt = !m.alt; }
                    if self.mods != before { self.queue.push(Event::ModifiersChanged(self.mods)); }
                    if ui.button("Undo").clicked() { self.key(Key::Z, cmd); }
                    if ui.button("Redo").clicked() { self.key(Key::Z, Modifiers { shift: true, ..cmd }); }
                    if ui.button("Copy").clicked() { self.queue.push(Event::Copy); }
                    if ui.button("Cut").clicked() { self.queue.push(Event::Cut); }
                    if ui.button("Paste").clicked() { self.queue.push(Event::Paste(String::new())); }
                    if ui.button("Del").clicked() { self.key(Key::Delete, Modifiers::NONE); }
                    if ui.button("Esc").clicked() { self.key(Key::Escape, Modifiers::NONE); }
                    if ui.button("Panels").clicked() { self.key(Key::Tab, Modifiers::NONE); }
                    if ui.button("Docks").clicked() { self.key(Key::Tab, Modifiers::SHIFT); }
                    if ui.button(if self.free_rotate { "Rotate: Free" } else { "Rotate: Locked" }).clicked() { self.free_rotate = !self.free_rotate; }
                    for (label, step) in [("UI −", -0.1_f32), ("UI +", 0.1)] {
                        if ui.button(label).clicked() {
                            let z = (ui.ctx().zoom_factor() + step).clamp(0.6, 1.4);
                            ui.ctx().set_zoom_factor(z);
                            let _ = std::fs::write(std::path::Path::new(crate::files::DATA).join("zoom"), z.to_string());
                        }
                    }
                    if ui.button("Font +").clicked() { self.add_font = true; self.note = "Opening files".into(); }
                });
            });
        });
        self.find_window(ctx);
        self.rect = ctx.memory(|m| m.area_rect(egui::Id::new("drawiit_touch_bar")));
        if !self.queue.is_empty() { ctx.request_repaint(); }
    }
}

impl Bar {
    fn find_window(&mut self, ctx: &egui::Context) {
        if !self.find { return; }
        let mut close = false;
        egui::Window::new("Find font").collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 70.0])
            .show(ctx, |ui| {
                ui.set_width(250.0);
                ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Type font name"));
                let query = self.query.to_lowercase();
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for name in self.fonts.iter().filter(|n| n.to_lowercase().contains(&query)).take(80) {
                        if ui.button(name).clicked() {
                            self.pick = Some(name.clone());
                        }
                    }
                });
                if ui.button("Close").clicked() { close = true; }
            });
        if close { self.find = false; }
    }
}

impl Bar {
    /// While Scroll is on, a finger drag outside this bar turns into wheel scrolling.
    fn scroll_input(&mut self, raw: &mut egui::RawInput) {
        if !self.scroll { return; }
        for event in std::mem::take(&mut raw.events) {
            match event {
                Event::Touch { .. } => {}
                Event::PointerButton { pos, pressed, .. } if pressed => {
                    if self.rect.is_some_and(|r| r.contains(pos)) {
                        raw.events.push(event);
                    } else {
                        self.last = Some(pos);
                        raw.events.push(Event::PointerMoved(pos));
                        raw.events.push(wheel(egui::Vec2::ZERO, egui::TouchPhase::Start));
                    }
                }
                Event::PointerButton { .. } if self.last.is_some() => {
                    self.last = None;
                    raw.events.push(wheel(egui::Vec2::ZERO, egui::TouchPhase::End));
                }
                Event::PointerMoved(pos) => {
                    raw.events.push(Event::PointerMoved(pos));
                    if let Some(last) = self.last.replace(pos) {
                        raw.events.push(wheel(pos - last, egui::TouchPhase::Move));
                    } else {
                        self.last = None;
                    }
                }
                Event::PointerGone if self.last.is_some() => {}
                other => raw.events.push(other),
            }
        }
    }
}

fn wheel(delta: egui::Vec2, phase: egui::TouchPhase) -> Event {
    Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Trackpad }
}
