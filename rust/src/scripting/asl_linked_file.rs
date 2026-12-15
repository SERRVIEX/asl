use std::cell::RefCell;

use crate::image::linker::ASLXLinked;
use crate::image::ASLX;

/// A compiled file read, verified and linked ([`link`](<dyn super::asl_script::ASLScript>::link)), not yet loaded:
/// what a host prepares ahead of running it. It loads once ([`load_linked`](<dyn super::asl_script::ASLScript>::load_linked));
/// one never loaded is disposed, which lets go of what linking put in the library's shared tables.
///
/// The C# links on a worker thread and loads where the script runs; the Rust library is its thread's own (`Rc`s), so a
/// linked file is loaded on the thread that linked it.
pub struct ASLLinkedFile {
    linked: RefCell<Option<ASLXLinked>>,
}

impl ASLLinkedFile {
    pub(crate) fn new(linked: ASLXLinked) -> ASLLinkedFile {
        ASLLinkedFile { linked: RefCell::new(Some(linked)) }
    }

    /// Whether it can still be loaded (not loaded, not disposed).
    pub fn ready(&self) -> bool {
        self.linked.borrow().is_some()
    }

    /// Lets go of it unless it was loaded.
    pub fn dispose(&self) {
        if let Some(linked) = self.linked.borrow_mut().take() {
            ASLX::forget(&linked.compilation);
        }
    }

    /// What it holds, once: the load takes it.
    ///
    /// # Panics
    /// It was loaded or disposed already (the C# `InvalidOperationException`).
    pub(crate) fn take(&self) -> ASLXLinked {
        self.linked.borrow_mut().take().unwrap_or_else(|| panic!("the linked file was loaded or disposed already"))
    }
}

impl Drop for ASLLinkedFile {
    fn drop(&mut self) {
        self.dispose();
    }
}
