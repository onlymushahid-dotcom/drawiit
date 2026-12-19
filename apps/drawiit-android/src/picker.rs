//! The Android file picker: an in-app browser that answers the editor's Open, Save, Import, Export and
//! Folder dialogs. It starts in Download, moves through the phone's storage with folder buttons, lists
//! folders and files, and answers with the path the person picked. The file types of a Save or Export
//! show as buttons: the chosen type sets the file's extension.

use std::path::{Path, PathBuf};

use craft::dialogs::{take_android_requests, Answer, FileDialog, Filter, Kind, Pending, Request};
use egui::{Align2, Button, Color32, Context, ScrollArea, TextEdit, Ui, Vec2};

const STORAGE: &str = "/storage/emulated/0";
const BUTTON: Vec2 = Vec2::new(88.0, 44.0);
const PLACES: &[&str] = &["Download", "DCIM", "Pictures", "Documents", "Movies", "Music"];

/// The picker: the dialogs waiting for an answer, and the one on screen.
#[derive(Default)]
pub struct Picker {
    queue: Vec<Pending>,
    current: Option<Current>,
}

struct Current {
    pending: Pending,
    dialog: FileDialog,
    dir: PathBuf,
    name: String,
    filter: usize,
    error: Option<String>,
}

impl Picker {
    /// Shows the picker for the oldest waiting dialog, and answers it when the person is done.
    pub fn show(&mut self, ctx: &Context) {
        self.queue.extend(take_android_requests());
        if self.current.is_none() && !self.queue.is_empty() {
            let pending = self.queue.remove(0);
            let dialog = match pending.request() {
                Request::File(d) => Some(d.clone()),
                Request::Message(_) => None,
            };
            match dialog {
                Some(dialog) => {
                    let dir = start_dir(&dialog);
                    let name = dialog.file_name.clone().unwrap_or_else(|| "untitled".to_owned());
                    self.current = Some(Current { pending, dialog, dir, name, filter: 0, error: None });
                }
                None => pending.answer(Answer::Unavailable("message boxes are not available on Android yet".into())),
            }
        }
        let mut done: Option<Answer> = None;
        if let Some(c) = self.current.as_mut() {
            let title = c.dialog.title.clone().unwrap_or_else(|| "Choose a location".to_owned());
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .default_width(340.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    done = body(ui, c);
                });
        }
        if let Some(answer) = done {
            if let Some(c) = self.current.take() {
                c.pending.answer(answer);
            }
        }
    }
}

/// The inside of the picker: the place buttons, the folder, the name and types (Save), the entries, and
/// the buttons that end the dialog. Returns the answer when the person ends it.
fn body(ui: &mut Ui, c: &mut Current) -> Option<Answer> {
    let mut done = None;
    let save = matches!(c.dialog.kind, Kind::Save);

    ui.label(c.dir.display().to_string());
    ui.horizontal_wrapped(|ui| {
        if ui.add(Button::new("Up").min_size(BUTTON)).clicked() {
            let parent = c.dir.parent().map(Path::to_path_buf);
            if let Some(parent) = parent {
                if parent.starts_with(STORAGE) {
                    c.dir = parent;
                }
            }
        }
        for place in PLACES {
            if ui.add(Button::new(*place).min_size(BUTTON)).clicked() {
                c.dir = Path::new(STORAGE).join(place);
            }
        }
    });

    if save {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(TextEdit::singleline(&mut c.name).desired_width(200.0));
        });
        if !c.dialog.filters.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (i, f) in c.dialog.filters.iter().enumerate() {
                    let button = Button::new(f.name.as_str()).selected(c.filter == i).min_size(BUTTON);
                    if ui.add(button).clicked() {
                        c.filter = i;
                    }
                }
            });
        }
    }

    // Open lists only the files its filters allow; Folder lists folders only; Save lists everything.
    let exts: Vec<String> = match &c.dialog.kind {
        Kind::Open { .. } => c.dialog.filters.iter().flat_map(|f| f.extensions.iter().cloned()).collect(),
        _ => Vec::new(),
    };
    let folders_only = matches!(c.dialog.kind, Kind::Folder);

    match list(&c.dir) {
        Ok(entries) => {
            c.error = None;
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (path, is_dir) in &entries {
                    if !*is_dir && (folders_only || !fits(path, &exts)) {
                        continue;
                    }
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let label = if *is_dir { format!("{name}/") } else { name.clone() };
                    if ui.add(Button::new(label).min_size(Vec2::new(300.0, 40.0))).clicked() {
                        if *is_dir {
                            c.dir = path.clone();
                        } else if save {
                            c.name = name;
                        } else {
                            done = Some(Answer::Paths(vec![path.clone()]));
                        }
                    }
                }
            });
        }
        Err(e) => c.error = Some(e),
    }
    if let Some(err) = &c.error {
        ui.colored_label(Color32::LIGHT_RED, err.as_str());
    }

    ui.separator();
    ui.horizontal(|ui| {
        match &c.dialog.kind {
            Kind::Folder => {
                if ui.add(Button::new("Choose folder").min_size(BUTTON)).clicked() {
                    done = Some(Answer::Paths(vec![c.dir.clone()]));
                }
            }
            Kind::Save => {
                let can_save = !c.name.trim().is_empty();
                let button = Button::new("Save here").min_size(BUTTON);
                if ui.add_enabled(can_save, button).clicked() {
                    let file = file_with_extension(&c.name, c.dialog.filters.get(c.filter));
                    done = Some(Answer::Saved { path: c.dir.join(file), filter: Some(c.filter) });
                }
            }
            Kind::Open { .. } => {}
        }
        if ui.add(Button::new("Cancel").min_size(BUTTON)).clicked() {
            done = Some(Answer::Cancelled);
        }
    });
    done
}

/// The folder a dialog starts in: the one it asks for, else Download, else the storage root.
fn start_dir(dialog: &FileDialog) -> PathBuf {
    if let Some(dir) = dialog.directory.clone().filter(|d| d.is_dir()) {
        return dir;
    }
    let download = Path::new(STORAGE).join("Download");
    if download.is_dir() {
        download
    } else {
        PathBuf::from(STORAGE)
    }
}

/// The entries of a folder: folders first, then files by name. Hidden entries (starting with a dot) are
/// left out.
fn list(dir: &Path) -> Result<Vec<(PathBuf, bool)>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut out: Vec<(PathBuf, bool)> = read
        .filter_map(Result::ok)
        .map(|e| {
            let path = e.path();
            let is_dir = path.is_dir();
            (path, is_dir)
        })
        .filter(|(p, _)| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(out)
}

/// Whether a file's extension is one of the allowed ones. No extensions allow every file.
fn fits(path: &Path, exts: &[String]) -> bool {
    if exts.is_empty() {
        return true;
    }
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The file name with the chosen type's extension: the typed name's own extension is replaced when it
/// differs, and added when the name has none.
fn file_with_extension(name: &str, filter: Option<&Filter>) -> PathBuf {
    let name = name.trim();
    let Some(ext) = filter.and_then(|f| f.extensions.first()) else {
        return PathBuf::from(name);
    };
    let stem = match name.rsplit_once('.') {
        Some((stem, last)) if last.eq_ignore_ascii_case(ext) => stem,
        _ => name,
    };
    PathBuf::from(format!("{stem}.{ext}"))
}
