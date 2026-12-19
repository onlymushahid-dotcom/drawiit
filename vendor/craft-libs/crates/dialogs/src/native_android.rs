//! Android: rfd has no Android backend, so the file dialogs are answered by the app's own picker.
//! A file request is queued here; the Android shell takes it with `take_android_requests`, shows its
//! picker, and answers it through `Pending::answer`. Message boxes are answered as unavailable.

use std::cell::RefCell;
use std::collections::VecDeque;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::{Answer, Reply, Request, SaveHint};

thread_local! {
    static QUEUE: RefCell<VecDeque<Pending>> = const { RefCell::new(VecDeque::new()) };
}

/// A file dialog waiting for the app's picker. Answer it once with [`Pending::answer`].
pub struct Pending {
    request: Request,
    reply: Reply,
}

impl Pending {
    /// What the dialog asks for: a file dialog with its kind, filters and start folder.
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// Ends the dialog with the answer. The editor then carries on as it does on desktop.
    pub fn answer(self, answer: Answer) {
        self.reply.send(answer);
    }
}

/// Takes the file dialogs waiting for the picker, oldest first. Call it from the UI thread.
pub fn take_android_requests() -> Vec<Pending> {
    QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}

/// Nothing stays on screen here: the app's picker draws the dialog.
#[derive(Default)]
pub(crate) struct Shown {}

impl Shown {
    /// The picker is not a portal Save, so there is nothing to cancel.
    pub(crate) fn cancel_save(&mut self) {}
}

pub(crate) fn show<W: HasWindowHandle + HasDisplayHandle>(
    request: Request,
    _hint: SaveHint,
    _parent: Option<&W>,
    reply: Reply,
) -> Shown {
    match request {
        Request::File(_) => QUEUE.with(|q| q.borrow_mut().push_back(Pending { request, reply })),
        Request::Message(_) => {
            reply.send(Answer::Unavailable("message boxes are not available on Android yet".into()));
        }
    }
    Shown::default()
}
