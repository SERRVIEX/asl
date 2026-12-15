use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use super::asl_domains::ASLDomains;
use crate::image::{ASLXCache, ASLXHost};
use crate::runtime::foreign_registry::ForeignRegistry;
use crate::runtime::script_context::TextWriter;
use crate::source::SourceFile;

/// How a script is built.
///
/// The C# init-only properties are public fields here, with the defaults of [`ASLOptions::new`]
/// (`ASLOptions { file_name: "game.asl".into(), ..ASLOptions::new() }`).
#[derive(Clone)]
pub struct ASLOptions {
    /// Whether the standard library (System and the rest) is compiled with it. On by default.
    pub standard_library: bool,

    /// Whether each function's Forge lowering is kept as text, for `ForgeListing` and tools.
    /// Off by default: it is memory every script would hold for nothing.
    pub listings: bool,

    /// Whether the script keeps its bytecode once Forge has lowered it, for tools that print
    /// or compile it (a dump, Forge AOT). Off by default: a script lowers everything it reaches when it
    /// is made and lets the bytecode go, which is most of the memory a script would otherwise hold.
    pub keep_bytecode: bool,

    /// The most memory the script may hold, in bytes: 512 MB unless set; 0 for no limit of its
    /// own (the runtime's, [`ASLRuntime::memory_limit`](super::asl_runtime::ASLRuntime::memory_limit), still holds). Past it the script is
    /// stopped with an [`ASLLimitException`](super::asl_exception::ASLLimitException).
    pub memory_limit: i64,

    /// How long one call into the script may run: 10 seconds unless set; zero for no limit.
    /// Past it the script is stopped with an [`ASLLimitException`](super::asl_exception::ASLLimitException)
    /// — a loop that never ends stops the script, not the game.
    pub time_limit: Duration,

    /// The host's types the script may use: declared to the script and bound to it.
    pub foreign: Option<Rc<ForeignRegistry>>,

    /// What the script's file is called, in what the compiler reports.
    pub file_name: String,

    /// More of the script's files, compiled with it.
    pub sources: Vec<Rc<SourceFile>>,

    /// Where what the script prints goes; the console when not set.
    pub output: Option<TextWriter>,

    /// The domains this script's `fetch` may reach; [`ASLRuntime::approved_domains`](super::asl_runtime::ASLRuntime::approved_domains) when
    /// not set. A request anywhere else, or a redirect there, is refused and the fetch rejects.
    pub approved_domains: Option<Arc<ASLDomains>>,

    /// The host the script is compiled against and loaded by: its API files (compiled with the script), the
    /// natives it provides and the names it refuses ([`ASLXHost`]). `None`: no API files, any native taken as
    /// provided, nothing refused.
    pub host: Option<Rc<ASLXHost>>,

    /// Whether the compiled file leaves out what only tools read (names of blocks and parameters, lines).
    pub strip: bool,

    /// Where compiled files are kept between runs, by source set: a script compiled before is loaded from its
    /// file. `None`: compiled every time.
    pub cache: Option<Rc<ASLXCache>>,
}

impl ASLOptions {
    /// The defaults.
    pub fn new() -> ASLOptions {
        ASLOptions {
            standard_library: true,
            listings: false,
            keep_bytecode: false,
            memory_limit: 512 << 20,
            time_limit: Duration::from_secs(10),
            foreign: None,
            file_name: "script.asl".to_string(),
            sources: Vec::new(),
            output: None,
            approved_domains: None,
            host: None,
            strip: false,
            cache: None,
        }
    }
}

impl Default for ASLOptions {
    fn default() -> ASLOptions {
        ASLOptions::new()
    }
}
