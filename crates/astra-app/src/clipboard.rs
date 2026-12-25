//! The operating-system clipboard, so copy and paste work with other applications.

use astra_platform::ClipboardPort;

pub(crate) struct SystemClipboard(Option<std::cell::RefCell<arboard::Clipboard>>);

impl SystemClipboard {
    /// A clipboard that does nothing when the platform offers none (e.g. a headless session).
    pub(crate) fn new() -> Self {
        Self(arboard::Clipboard::new().ok().map(std::cell::RefCell::new))
    }
}

impl ClipboardPort for SystemClipboard {
    fn read_text(&self) -> Option<String> {
        self.0.as_ref()?.borrow_mut().get_text().ok()
    }

    fn write_text(&mut self, text: &str) {
        if let Some(clipboard) = &self.0 {
            let _ = clipboard.borrow_mut().set_text(text);
        }
    }
}
