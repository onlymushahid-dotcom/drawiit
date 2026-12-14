//! Drawiit Android shell, modelled on TraceDraw's android.rs. Status: SKELETON.
//!
//! Done: packaging/android is renamed to dev.drawiit.app.
//! TODO, in order:
//!   1. Start the Drawiit editor (ui-egui) in the window android-activity gives us.
//!   2. Export the JNI natives the Java activity declares, under the new names
//!      (Java_dev_drawiit_app_DrawiitActivity_nativeDocumentResult, nativeImeCommit, ...).
//!      Until these exist the activity loads, but calling those methods fails.
//!   3. Port documents, clipboard, keyboard, print and share from TraceDraw.

#[cfg(target_os = "android")]
use android_activity::AndroidApp;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_tag("drawiit"));
    log::info!("Drawiit Android shell started (skeleton, editor not wired yet)");
    let _ = app;
}
