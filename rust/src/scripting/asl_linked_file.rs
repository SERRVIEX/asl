use std::cell::RefCell;
use std::collections::HashSet;

use crate::image::linker::ASLXLinked;
use crate::image::{ASLXException, ASLXHost, ASLX};

/// A compiled file read, verified and linked ([`link`](<dyn super::asl_script::ASLScript>::link)), not yet loaded:
/// what a host prepares ahead of running it. It loads once ([`load_linked`](<dyn super::asl_script::ASLScript>::load_linked));
/// one never loaded is disposed, which lets go of what linking put in the library's shared tables.
///
/// The C# links on a worker thread and loads where the script runs; the Rust library is its thread's own (`Rc`s), so a
/// linked file is loaded on the thread that linked it.
pub struct ASLLinkedFile {
    linked: RefCell<Option<ASLXLinked>>,
    natives: Option<Vec<(String, String)>>,
    refused: Vec<String>,
}

impl ASLLinkedFile {
    pub(crate) fn new(linked: ASLXLinked, host: Option<&ASLXHost>) -> ASLLinkedFile {
        // Keep the permissions that were checked, without retaining the API sources.
        ASLLinkedFile {
            linked: RefCell::new(Some(linked)),
            natives: host.and_then(|h| h.natives.clone()),
            refused: host.map(|h| h.refused.iter().map(|r| r.0.clone()).collect()).unwrap_or_default(),
        }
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
    pub(crate) fn take(&self, host: Option<&ASLXHost>) -> Result<ASLXLinked, ASLXException> {
        let linked = self.linked.borrow_mut().take().unwrap_or_else(|| panic!("the linked file was loaded or disposed already"));
        if host.is_some_and(|h| !self.matches(h)) {
            ASLX::forget(&linked.compilation);
            return Err(ASLXException::one("host permissions changed after linking, link the file again for this host"));
        }
        Ok(linked)
    }

    // Order and diagnostic wording are immaterial. Some([]) grants no host natives,
    // whereas None imposes no native allowlist.
    fn matches(&self, host: &ASLXHost) -> bool {
        match (&self.natives, &host.natives) {
            (Some(a), Some(b)) => {
                if a != b && a.iter().collect::<HashSet<_>>() != b.iter().collect::<HashSet<_>>() {
                    return false;
                }
            }
            (None, None) => {}
            _ => return false,
        }
        self.refused.iter().collect::<HashSet<_>>() == host.refused.iter().map(|r| &r.0).collect::<HashSet<_>>()
    }
}

impl Drop for ASLLinkedFile {
    fn drop(&mut self) {
        self.dispose();
    }
}
