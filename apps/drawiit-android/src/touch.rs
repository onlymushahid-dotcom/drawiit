use egui::{Event, Key, Modifiers};
#[derive(Default)]
pub struct Bar { open: bool, mods: Modifiers, queue: Vec<Event>, pub add_font: bool, pub free_rotate: bool }
impl Bar {
    pub fn input(&mut self, raw: &mut egui::RawInput) {
        if self.mods != Modifiers::NONE {
            for e in &mut raw.events { if let Event::PointerButton { modifiers, .. } = e { *modifiers = self.mods; } }
        }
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
                    if ui.button(if self.open { "✕" } else { "☰" }).clicked() { self.open = !self.open; }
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
                    if ui.button("Font +").clicked() { self.add_font = true; }
                });
            });
        });
        if !self.queue.is_empty() { ctx.request_repaint(); }
    }
}
