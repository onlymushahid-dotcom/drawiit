use std::{path::{Path,PathBuf}, sync::{Mutex, atomic::{AtomicUsize,AtomicU64,Ordering}}};
use craft::host::{FileError, Files, PendingPick, PickId, PickKind, PickRequest, Picked, WriteIntent};
use jni::{EnvUnowned, jni_sig, jni_str, objects::{JObject,JString}, sys::jint};
static ACTIVITY: AtomicUsize = AtomicUsize::new(0);
static RESULTS: Mutex<Vec<(u64,Option<String>,Option<String>)>> = Mutex::new(Vec::new());
pub const DATA: &str = "/data/data/dev.drawiit.app/files";
const OUT: &str = "/storage/emulated/0/Download/Drawiit";
fn string_of(env: &jni::Env, s: &jni::objects::JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    s.mutf8_chars(env).ok().map(|chars| chars.to_str().into_owned())
}
fn with_activity<T>(
    what: &str,
    f: impl FnOnce(&mut jni::Env, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let raw = ACTIVITY.load(Ordering::Acquire);
    if raw == 0 {
        log::warn!("{what}: the activity is not running");
        return None;
    }
    let vm = match jni::JavaVM::singleton() {
        Ok(vm) => vm,
        Err(e) => {
            log::warn!("{what}: no Java VM: {e}");
            return None;
        }
    };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<T> {
        // SAFETY: the pointer is the global reference `android-activity` holds for the activity,
        // valid while the app runs; it is only borrowed here (a `JObject` neither deletes nor
        // owns it).
        let activity = unsafe { jni::objects::JObject::from_raw(env, raw as jni::sys::jobject) };
        f(env, &activity)
    });
    match result {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("{what}: {e}");
            None
        }
    }
}

extern "system" fn result<'local>(mut env: EnvUnowned<'local>, _this: JObject<'local>, request: jint, uris: JString<'local>, names: JString<'local>, _mimes: JString<'local>) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let v = (request as u64, string_of(env,&uris), string_of(env,&names));
        if let Ok(mut r) = RESULTS.lock() { r.push(v); }
        Ok(())
    }).resolve::<jni::errors::LogErrorAndDefault>();
}
pub fn init(activity: usize) {
    ACTIVITY.store(activity, Ordering::Release);
    with_activity("register picker", |env, activity| {
        let class = env.get_object_class(activity)?;
        // SAFETY: `result` matches this instance-method signature.
        let m = [unsafe { jni::NativeMethod::from_raw_parts(jni_str!("nativeDocumentResult"),
            jni_str!("(ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"), result as *mut std::ffi::c_void) }];
        unsafe { env.register_native_methods(&class, &m) }
    });
}
fn open_picker(id: u64, many: bool) -> bool {
    with_activity("open picker", |env, a| {
        env.call_method(a, jni_str!("openDocument"), jni_sig!("(IZ)V"), &[(id as jint).into(), many.into()])?;
        Ok(())
    }).is_some()
}
fn copy_uri(uri: &str, to: &Path) -> bool {
    with_activity("read document", |env, a| {
        let u = env.new_string(uri)?; let p = env.new_string(to.to_string_lossy())?;
        env.call_method(a, jni_str!("importUri"), jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"), &[(&u).into(), (&p).into()])?.z()
    }).unwrap_or(false)
}
fn free_path(name: &str) -> PathBuf {
    let name = name.replace(['/', '\\'], "_");
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    let mut p = Path::new(OUT).join(&name); let mut n = 1;
    while p.exists() { p = Path::new(OUT).join(format!("{stem}-{n}.{ext}")); n += 1; }
    p
}
#[derive(Default)]
pub struct AndroidFiles { next: AtomicU64, pending: Mutex<Vec<(u64,PickRequest)>>, done: Mutex<Vec<(u64,Picked)>> }
impl AndroidFiles {
    fn id(&self) -> u64 { 9000 + self.next.fetch_add(1, Ordering::Relaxed) }
    fn finish(&self, id: u64, p: Picked) { if let Ok(mut d) = self.done.lock() { d.push((id,p)); } }
    fn collect(&self) {
        let got = RESULTS.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default();
        for (id, uris, names) in got {
            if let Ok(mut p) = self.pending.lock() { p.retain(|x| x.0 != id); }
            let (Some(uris), Some(names)) = (uris, names) else { self.finish(id, Picked::Cancelled); continue };
            let mut out = Vec::new();
            for (i, (u, n)) in uris.lines().zip(names.lines()).enumerate() {
                let dir = Path::new(DATA).join(format!("imports/{id}-{i}"));
                let file = dir.join(n.replace('/', "_"));
                if std::fs::create_dir_all(&dir).is_ok() && copy_uri(u, &file) { out.push(file); }
            }
            self.finish(id, if out.is_empty() { Picked::Failed("could not read the file".into()) } else { Picked::Paths(out) });
        }
    }
    fn target(&self, r: &PickRequest) -> PathBuf {
        let _ = std::fs::create_dir_all(OUT);
        let mut name = r.file_name.clone().unwrap_or_else(|| "Untitled".into());
        if let (false, Some(e)) = (name.contains('.'), &r.suggested_extension) { name = format!("{name}.{e}"); }
        free_path(&name)
    }
}
impl Files for AndroidFiles {
    fn pick(&self, r: PickRequest) -> PickId {
        let id = self.id();
        match r.kind {
            PickKind::Open | PickKind::OpenMany => {
                let many = r.kind == PickKind::OpenMany;
                if let Ok(mut p) = self.pending.lock() { p.push((id, r)); }
                if !open_picker(id, many) { self.finish(id, Picked::Failed("picker did not open".into())); }
            }
            PickKind::Save => { let path = self.target(&r); self.finish(id, Picked::Saved { path, file_type: None }); }
            PickKind::Folder => self.finish(id, Picked::Unavailable("folder picking is not supported yet".into())),
        }
        PickId(id)
    }
    fn take_answer(&self, id: PickId) -> Option<Picked> {
        self.collect();
        let mut d = self.done.lock().ok()?;
        let at = d.iter().position(|x| x.0 == id.0)?;
        Some(d.remove(at).1)
    }
    fn forget(&self, id: PickId) {
        if let Ok(mut p) = self.pending.lock() { p.retain(|x| x.0 != id.0); }
        if let Ok(mut d) = self.done.lock() { d.retain(|x| x.0 != id.0); }
    }
    fn pending_pick(&self) -> Option<PendingPick> {
        self.collect();
        self.pending.lock().ok()?.first().map(|x| PendingPick { request: x.1.clone(), sheet: false })
    }
    fn read(&self, p: &Path) -> Result<Vec<u8>, FileError> { Ok(std::fs::read(p)?) }
    fn write(&self, p: &Path, b: &[u8], _: WriteIntent) -> Result<bool, FileError> { std::fs::write(p, b)?; Ok(false) }
    fn exists(&self, p: &Path) -> bool { p.exists() }
    fn last_folder(&self, _: &str) -> Option<PathBuf> { None }
    fn save(&self, r: PickRequest, bytes: Vec<u8>) -> PickId {
        let (id, path) = (self.id(), self.target(&r));
        self.finish(id, match std::fs::write(&path, bytes) { Ok(()) => Picked::Saved { path, file_type: None }, Err(e) => Picked::Failed(e.to_string()) });
        PickId(id)
    }
    fn can_pick(&self) -> bool { true }
    fn browser_saves(&self) -> bool { false }
}

/// Save As and Export write here: the file named `name` (its folder dropped) goes into
/// Download/Drawiit, under another name when one is already there.
pub fn save_download(name: &str, bytes: &[u8]) -> Result<(), String> {
    let file = Path::new(name).file_name().and_then(|n| n.to_str()).filter(|n| !n.is_empty()).unwrap_or("Untitled");
    std::fs::create_dir_all(OUT).map_err(|e| format!("{OUT}: {e}"))?;
    let path = free_path(file);
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    log::info!("saved {}", path.display());
    Ok(())
}
