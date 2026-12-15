//! Android: rfd has no Android backend, so the file and message dialogs of the desktop are not
//! available here. Every request is answered at once as unavailable, which the app reports to
//! the person; the document picker comes later through the Android system picker.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::{Answer, Reply, Request, SaveHint};

/// Nothing stays on screen on Android: there is no panel to raise and no portal Save to cancel.
#[derive(Default)]
pub(crate) struct Shown {}

impl Shown {
    /// No portal Save runs here, so there is nothing to cancel.
    pub(crate) fn cancel_save(&mut self) {}
}

pub(crate) fn show<W: HasWindowHandle + HasDisplayHandle>(
    request: Request,
    _hint: SaveHint,
    _parent: Option<&W>,
    reply: Reply,
) -> Shown {
    let _ = request;
    reply.send(Answer::Unavailable("file and message dialogs are not available on Android yet".into()));
    Shown::default()
}
