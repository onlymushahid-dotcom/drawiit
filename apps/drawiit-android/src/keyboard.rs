#![allow(unused_imports, dead_code)]
use jni::refs::Reference as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
static ACTIVITY: AtomicUsize = AtomicUsize::new(0);
static EGUI: OnceLock<egui::Context> = OnceLock::new();

pub fn set_context(ctx: &egui::Context) {
    let _ = EGUI.set(ctx.clone());
}

fn request_repaint() {
    if let Some(ctx) = EGUI.get() {
        ctx.request_repaint();
    }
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

fn string_of(env: &jni::Env, s: &jni::objects::JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    s.mutf8_chars(env).ok().map(|chars| chars.to_str().into_owned())
}

pub fn init(activity: usize) {
    ACTIVITY.store(activity, Ordering::Release);
}

pub mod keyboard {
    use super::*;
    use jni::objects::{JObject, JString};
    use jni::sys::jint;
    use jni::{jni_sig, jni_str, EnvUnowned, JValue};
    use std::sync::Mutex;

    /// What the keyboard did, in the order it did it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Typed {
        /// Text being composed (an empty one ends the composition).
        Compose(String),
        /// Text committed: typed at the caret.
        Commit(String),
        /// Characters deleted before and after the caret.
        Delete { before: usize, after: usize },
    }

    /// A key pressed and let go.
    fn key_events(key: egui::Key) -> [egui::Event; 2] {
        let ev = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        [ev(true), ev(false)]
    }

    /// The frame events of what the keyboard did: compositions and commits as an input method's
    /// events, line ends committed as Enter, deletions as Backspace and Delete presses.
    pub fn events_of(typed: &Typed) -> Vec<egui::Event> {
        use egui::{Event, ImeEvent, Key};
        match typed {
            Typed::Compose(text) => vec![Event::Ime(ImeEvent::Preedit {
                text: text.clone(),
                active_range_chars: None,
            })],
            Typed::Commit(text) => {
                let mut out = Vec::new();
                let text = text.replace("\r\n", "\n").replace('\r', "\n");
                for (i, part) in text.split('\n').enumerate() {
                    if i > 0 {
                        out.extend(key_events(Key::Enter));
                    }
                    // The first part ends the composition even when empty.
                    if i == 0 || !part.is_empty() {
                        out.push(Event::Ime(ImeEvent::Commit(part.to_string())));
                    }
                }
                out
            }
            Typed::Delete { before, after } => {
                let mut out = Vec::new();
                for _ in 0..*before {
                    out.extend(key_events(Key::Backspace));
                }
                for _ in 0..*after {
                    out.extend(key_events(Key::Delete));
                }
                out
            }
        }
    }

    /// Events waiting for the next frame.
    static QUEUE: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());

    /// Add what the keyboard did since the last frame to its input.
    pub fn take_into(raw: &mut egui::RawInput) {
        let events = match QUEUE.lock() {
            Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
            _ => return,
        };
        raw.events.extend(events);
    }

    /// Queue what the keyboard did and wake the frame loop.
    fn typed(t: Typed) {
        if let Ok(mut q) = QUEUE.lock() {
            q.extend(events_of(&t));
        }
        request_repaint();
    }

    /// How many frames in a row must take no typed text before the keyboard hides.
    const HIDE_AFTER_FRAMES: u8 = 3;

    /// What the keyboard should do after a frame.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Ask {
        /// Show it and connect it to the editor afresh.
        Show,
        /// Show it again, still connected (tapped into a text again after hiding it).
        ShowAgain,
        Hide,
    }

    /// Follows the frames: shows the keyboard as soon as a frame takes typed text, again when a tap
    /// lands while it does, and hides it once [`HIDE_AFTER_FRAMES`] frames in a row took none.
    #[derive(Debug, Default)]
    struct Follower {
        shown: bool,
        unwanted: u8,
    }

    impl Follower {
        fn step(&mut self, want: bool, tapped: bool) -> Option<Ask> {
            if want {
                self.unwanted = 0;
                if !self.shown {
                    self.shown = true;
                    return Some(Ask::Show);
                }
                return tapped.then_some(Ask::ShowAgain);
            }
            if !self.shown {
                return None;
            }
            self.unwanted = self.unwanted.saturating_add(1);
            if self.unwanted < HIDE_AFTER_FRAMES {
                return None;
            }
            self.shown = false;
            self.unwanted = 0;
            Some(Ask::Hide)
        }

        /// Whether frames that take no text are being counted towards a hide.
        fn hiding(&self) -> bool {
            self.shown && self.unwanted > 0
        }

        /// The last ask could not reach the activity: the next frame asks again.
        fn failed(&mut self, ask: Ask) {
            match ask {
                Ask::Show => self.shown = false,
                Ask::Hide => self.shown = true,
                Ask::ShowAgain => {}
            }
        }
    }

    /// What the keyboard was asked last.
    static FOLLOWER: Mutex<Option<Follower>> = Mutex::new(None);

    /// Shows and hides the keyboard after each frame.
    pub struct Follow;

    impl egui::plugin::Plugin for Follow {
        fn debug_name(&self) -> &'static str {
            "soft keyboard"
        }

        fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
            let want = output.platform_output.ime.is_some();
            let tapped = tapped_recently(ctx, want);
            if follow(want, tapped) {
                // The frames that let the keyboard hide.
                ctx.request_repaint();
            }
        }
    }

    /// Whether a press landed in the last few frames and a field now takes text: once, so the
    /// keyboard comes back when the system had hidden it. The press that opens a menu or a field
    /// is not the frame that asks for the keyboard.
    fn tapped_recently(ctx: &egui::Context, want: bool) -> bool {
        use std::sync::atomic::{AtomicU8, Ordering};
        static LEFT: AtomicU8 = AtomicU8::new(0);
        if ctx.input(|i| i.pointer.any_pressed()) {
            LEFT.store(12, Ordering::Relaxed);
        }
        let left = LEFT.load(Ordering::Relaxed);
        if left == 0 {
            return false;
        }
        if want {
            LEFT.store(0, Ordering::Relaxed);
            return true;
        }
        LEFT.store(left - 1, Ordering::Relaxed);
        false
    }

    /// Show the keyboard whatever the frames asked (the Keyboard button of the touch bar).
    pub fn show_now() {
        let _ = with_activity("show the keyboard", |env, activity| {
            env.call_method(
                activity,
                jni_str!("showTextInput"),
                jni_sig!("(ZZ)V"),
                &[JValue::Bool(1), JValue::Bool(0)],
            )?
            .v()
        });
    }

    /// Whether a hide is waiting for more frames.
    fn follow(want: bool, tapped: bool) -> bool {
        let Ok(mut guard) = FOLLOWER.lock() else {
            return false;
        };
        let follower = guard.get_or_insert_with(Follower::default);
        let Some(ask) = follower.step(want, tapped) else {
            return follower.hiding();
        };
        let (show, again) = match ask {
            Ask::Show => (true, false),
            Ask::ShowAgain => (true, true),
            Ask::Hide => (false, false),
        };
        log::info!(
            "the on-screen keyboard: {}",
            match ask {
                Ask::Show => "show",
                Ask::ShowAgain => "show again",
                Ask::Hide => "hide",
            }
        );
        let done = with_activity("show the keyboard", |env, activity| {
            env.call_method(
                activity,
                jni_str!("showTextInput"),
                jni_sig!("(ZZ)V"),
                &[
                    JValue::Bool(show as jni::sys::jboolean),
                    JValue::Bool(again as jni::sys::jboolean),
                ],
            )?
            .v()
        });
        if done.is_none() {
            // Asked again after the next frame.
            follower.failed(ask);
            return true;
        }
        false
    }

    /// `DrawiitActivity.nativeImeCompose`: the text being composed.
    extern "system" fn native_ime_compose<'local>(
        mut env: EnvUnowned<'local>,
        _this: JObject<'local>,
        text: JString<'local>,
    ) {
        env.with_env(|env| -> jni::errors::Result<()> {
            typed(Typed::Compose(string_of(env, &text).unwrap_or_default()));
            Ok(())
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    }

    /// `DrawiitActivity.nativeImeCommit`: text committed.
    extern "system" fn native_ime_commit<'local>(
        mut env: EnvUnowned<'local>,
        _this: JObject<'local>,
        text: JString<'local>,
    ) {
        env.with_env(|env| -> jni::errors::Result<()> {
            typed(Typed::Commit(string_of(env, &text).unwrap_or_default()));
            Ok(())
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    }

    /// `DrawiitActivity.nativeImeDelete`: characters deleted before and after the caret.
    extern "system" fn native_ime_delete<'local>(
        _env: EnvUnowned<'local>,
        _this: JObject<'local>,
        before: jint,
        after: jint,
    ) {
        typed(Typed::Delete {
            before: before.clamp(0, 1000) as usize,
            after: after.clamp(0, 1000) as usize,
        });
    }

    /// Bind the keyboard's native methods.
    pub fn register_natives() {
        let done = with_activity("register keyboard natives", |env, activity| {
            let class = env.get_object_class(activity)?;
            let methods = [
                // SAFETY: each function has the instance-method shape of its signature: an
                // unowned env, `this`, then a string or two ints, returning nothing.
                unsafe {
                    jni::NativeMethod::from_raw_parts(
                        jni_str!("nativeImeCompose"),
                        jni_str!("(Ljava/lang/String;)V"),
                        native_ime_compose as *mut std::ffi::c_void,
                    )
                },
                unsafe {
                    jni::NativeMethod::from_raw_parts(
                        jni_str!("nativeImeCommit"),
                        jni_str!("(Ljava/lang/String;)V"),
                        native_ime_commit as *mut std::ffi::c_void,
                    )
                },
                unsafe {
                    jni::NativeMethod::from_raw_parts(
                        jni_str!("nativeImeDelete"),
                        jni_str!("(II)V"),
                        native_ime_delete as *mut std::ffi::c_void,
                    )
                },
            ];
            // SAFETY: as above; the class is the activity's own.
            unsafe { env.register_native_methods(&class, &methods) }
        });
        if done.is_none() {
            log::error!("the on-screen keyboard types Latin keys only: native methods not registered");
        }
    }
}
