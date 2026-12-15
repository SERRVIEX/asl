//! ASL's compiled files (`.aslx`).
//!
//! Compile a source set to a file, read one back (checked, verified, linked against the runtime and the host). The
//! runtime loads programs only this way: [`forge`](crate::scripting::asl_script::ASLScript) compiles to a file
//! first, in memory or through [`ASLXCache`]. The format is `Docs/ASLX.md` of the C# runtime; both write the same
//! bytes for the same source.

pub mod builder;
pub mod codec;
pub mod compact_metadata;
pub mod file;
pub mod host;
pub mod library_metadata;
pub mod linker;
pub(crate) mod origins;
pub mod runtime_catalog;
pub(crate) mod shapes;
pub mod verifier;

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest, Sha256};

pub use codec::{ASLXCodec, ASLXException, ASLXResult};
pub use file::*;
pub use host::ASLXHost;
pub use linker::ASLXLinked;
pub(crate) use verifier::ASLXVerifier;

use crate::bytecode::layout::Layout;
use crate::bytecode::op::Ops;
use crate::diagnostics::Diagnostic;
use crate::scripting::asl_exception::ASLCompileException;
use crate::scripting::asl_options::ASLOptions;
use crate::scripting::asl_script::ASLScript;
use crate::scripting::standard_library::StandardLibrary;
use crate::semantics::compilation::Compilation;
use crate::source::SourceFile;

/// Strings in the order the C# runtime sorts them (`StringComparer.Ordinal`: by UTF-16 code unit).
pub(crate) fn ordinal(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// A compiled program: the file's bytes, what the compiler warned of (none when it came from a cache), and the hash
/// of the source set it was compiled from (the header's).
pub struct ASLXCompiled {
    pub bytes: Vec<u8>,
    pub warnings: Vec<Diagnostic>,
    pub source_hash: [u8; 32],
}

thread_local! {
    static FINGERPRINT: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
}

/// The compiled files' facade.
pub struct ASLX;

impl ASLX {
    /// The compiler version every file records (the same text in every implementation of ASL).
    pub fn compiler_version() -> &'static str {
        ASLXFormat::COMPILER_VERSION
    }

    /// What identifies this build of the runtime: a cache keeps a file per build, as a new build may compile
    /// differently (the crate's version and the running program's own file, its size and time).
    pub fn build() -> String {
        let mut hash = Sha256::new();
        hash.update(env!("CARGO_PKG_VERSION").as_bytes());
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(meta) = std::fs::metadata(&exe) {
                hash.update(meta.len().to_le_bytes());
                if let Ok(modified) = meta.modified() {
                    if let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH) {
                        hash.update(since.as_nanos().to_le_bytes());
                    }
                }
            }
        }

        hex(&hash.finalize())[..12].to_string()
    }

    /// The standard library's fingerprint: SHA-256 over its files, sorted by name (each name and text followed by a
    /// zero byte). A cache key needs the library's identity, not its texts: it is read from the fingerprint the
    /// library metadata's generator wrote (`library/Runtime/standard-library.fingerprint`), checked against its hash
    /// inventory, so a cache hit reads no source.
    pub fn library_fingerprint() -> String {
        FINGERPRINT.with(|fingerprint| {
            fingerprint
                .get_or_init(|| {
                    library_metadata::LibraryMetadata::read_fingerprint(&StandardLibrary::runtime_folder()).unwrap_or_else(|why| panic!("{}", why))
                })
                .clone()
        })
    }

    /// The hash of a source set (`Docs/ASLX.md`, "Source hash"): what a compiled file says it came from.
    pub fn source_hash(module_name: &str, files: &[Rc<SourceFile>], api_files: &[Rc<SourceFile>], strip: bool, standard_library: bool) -> [u8; 32] {
        let mut hash = Sha256::new();
        add(&mut hash, ASLXFormat::COMPILER_VERSION);
        add(&mut hash, &if standard_library { ASLX::library_fingerprint() } else { "none".to_string() });
        add(&mut hash, module_name);
        for file in files.iter().chain(api_files) {
            add(&mut hash, file.name());
            add(&mut hash, file.text());
        }

        add(&mut hash, if strip { "strip" } else { "full" });
        hash.finalize().into()
    }

    /// The host API files a compile with these options declares (the foreign types', and the host's sources).
    pub(crate) fn api_files(options: &ASLOptions) -> Vec<Rc<SourceFile>> {
        let mut api = Vec::new();
        if let Some(foreign) = &options.foreign {
            api.push(Rc::new(SourceFile::new("host.g.asl", foreign.declare())));
        }

        if let Some(host) = &options.host {
            api.extend(host.sources.iter().cloned());
        }

        api
    }

    /// Compiles a script (and the options' sources) to a file.
    pub fn compile(source: &str, options: Option<&ASLOptions>) -> Result<ASLXCompiled, ASLCompileException> {
        let defaults = ASLOptions::new();
        <dyn ASLScript>::compile_image(source, options.unwrap_or(&defaults))
    }

    /// Compiles several entry scripts and the modules they share to one file (what `ASLProgram` loads).
    pub fn compile_program(entries: &[Rc<SourceFile>], shared: &[Rc<SourceFile>], options: Option<&ASLOptions>) -> Result<ASLXCompiled, ASLCompileException> {
        let defaults = ASLOptions::new();
        <dyn ASLScript>::compile_program_image(entries, shared, options.unwrap_or(&defaults))
    }

    /// Reads a file's tables and verifies them, without linking: what a tool inspects.
    pub fn read_verified(bytes: &[u8]) -> ASLXResult<ASLXFile> {
        let file = ASLXCodec::read(bytes, true)?;
        let problems = ASLXVerifier::verify(&file);
        if !problems.is_empty() {
            return Err(ASLXException::new(problems));
        }

        Ok(file)
    }

    /// Checks a file all the way: read, verified and linked against this runtime and a host, nothing run. The
    /// problems, none when it would load.
    pub fn check(bytes: &[u8], host: Option<&ASLXHost>) -> Vec<String> {
        match ASLX::link(bytes, host) {
            Ok(linked) => {
                ASLX::forget(&linked.compilation);
                Vec::new()
            }
            Err(e) => e.problems,
        }
    }

    /// Reads, verifies and links a file. A file that breaks the runtime's own expectations as it is linked (only a
    /// file made by hand gets there) is refused like any other.
    pub fn link(bytes: &[u8], host: Option<&ASLXHost>) -> ASLXResult<ASLXLinked> {
        let file = ASLX::read_verified(bytes)?;
        guarded(|| linker::ASLXLinker::link(Rc::new(file), host))
    }

    /// The source hash a file records.
    pub fn source_hash_of(bytes: &[u8]) -> ASLXResult<[u8; 32]> {
        if bytes.len() < ASLXFormat::HEADER_SIZE || bytes[..8] != ASLXFormat::MAGIC {
            return Err(ASLXException::one("not an ASLX file"));
        }

        let mut hash = [0u8; 32];
        hash.copy_from_slice(&bytes[16..48]);
        Ok(hash)
    }

    /// A file's tables and code as text (what `aslc --dump` prints).
    pub fn dump(bytes: &[u8]) -> ASLXResult<String> {
        let file = ASLXCodec::read(bytes, true)?;
        let mut text = String::new();
        for problem in ASLXVerifier::verify(&file) {
            let _ = writeln!(text, "does not verify: {}", problem);
        }

        let _ = writeln!(text, "aslx {}, {}, module {}, flags {}", file.version, file.compiler_version, file.module_name, file.flags);
        let _ = writeln!(text, "source hash {}", hex(&file.source_hash));
        let _ = writeln!(text, "files: {}; API: {}", file.files.join(", "), file.api_files.join(", "));
        let b = &file.budget;
        let _ = writeln!(
            text,
            "budget: {} functions, {} instructions, {} registers, {} slots, {} statics, {} string bytes",
            b.functions, b.instructions, b.most_registers, b.most_slots, b.static_words, b.string_bytes
        );
        let _ = writeln!(text, "{} imports, {} definitions, {} types", file.imports.len(), file.definitions.len(), file.types.len());
        for native in &file.natives {
            let _ = writeln!(text, "native {}", native.signature);
        }

        for export in &file.exports {
            let _ = writeln!(text, "export {} {}", if export.kind == ASLXExport::SCRIPT_BODY { "body" } else { "public" }, export.name);
        }

        for (i, import) in file.imports.iter().enumerate() {
            let _ = writeln!(
                text,
                "  #{} import {} {}{}{}{}",
                i,
                import.kind,
                if import.parent >= 0 { format!("#{} ", import.parent) } else { String::new() },
                import.module_path,
                if import.module_path.is_empty() { "" } else { "." },
                if import.signature.is_empty() { &import.name } else { &import.signature }
            );
        }

        for (j, d) in file.definitions.iter().enumerate() {
            let _ = writeln!(
                text,
                "  #{} def {} {}{}",
                file.imports.len() + j,
                d.kind,
                d.name,
                if d.container >= 0 { format!(" in #{}", d.container) } else { String::new() }
            );
        }

        for function in &file.functions {
            let _ = writeln!(text, "func {} ({} parameters, {} registers)", function.name, function.parameter_types.len(), function.register_count);
            for (b, block) in function.blocks.iter().enumerate() {
                let _ = writeln!(text, " bb{}:", b);
                for ip in block {
                    let operands: Vec<String> = ip
                        .operands
                        .iter()
                        .map(|o| match o.kind {
                            ASLXOperand::REGISTER => format!("%{}", o.index),
                            ASLXOperand::PARAMETER => format!("arg{}", o.index),
                            ASLXOperand::BLOCK => format!("bb{}", o.index),
                            ASLXOperand::SYMBOL => format!("#{}", o.index),
                            ASLXOperand::SLOT => format!("[{}:{}{}]", o.index, o.width, if o.is_float { "f" } else { "" }),
                            ASLXOperand::INTEGER => o.constant.to_string(),
                            _ => round_trip(f64::from_bits(o.constant as u64)),
                        })
                        .collect();
                    let result = if ip.flags & ASLXInstruction::HAS_RESULT == 0 {
                        String::new()
                    } else {
                        format!("{}{} = ", if ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0 { "$" } else { "%" }, ip.result)
                    };
                    let symbol = if ip.symbol >= 0 { format!(" #{}", ip.symbol) } else { String::new() };
                    let name = crate::bytecode::op::Op::from_u8(ip.op).map(Ops::name_of).unwrap_or("?");
                    let _ = writeln!(text, "  {}{}{} {}", result, name, symbol, operands.join(", "));
                }
            }
        }

        Ok(text)
    }

    /// Lets go of what a linked compilation put in the library's shared tables (a file checked and not run).
    pub(crate) fn forget(compilation: &Compilation) {
        let Some(library) = compilation.library() else { return };
        let owned = compilation.own_types();
        if owned.is_empty() {
            return;
        }

        library.types().forget(&owned);
        library.instantiations().forget(&owned);
        Layout::forget(&owned);
    }
}

/// Runs what may panic on a file made by hand, a panic refused as the file not loading (the C# runtime turns any
/// exception that is not its own into the same refusal).
pub(crate) fn guarded<T>(work: impl FnOnce() -> ASLXResult<T>) -> ASLXResult<T> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    std::panic::set_hook(hook);
    match outcome {
        Ok(result) => result,
        Err(panic) => {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "the runtime panicked".to_string());
            Err(ASLXException::one(format!("the file does not load: panic: {}", why)))
        }
    }
}

fn add(hash: &mut Sha256, text: &str) {
    hash.update(text.as_bytes());
    hash.update([0u8]);
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(text, "{:02x}", b);
    }

    text
}

/// A double as .NET's round-trip format writes it (shortest digits; an exponent from 1e15 and under 1e-4).
pub fn round_trip(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }

    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }

    let magnitude = value.abs();
    if magnitude == 0.0 || (1e-4..1e15).contains(&magnitude) {
        return format!("{}", value);
    }

    let scientific = format!("{:e}", value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    format!("{}E{}{:02}", mantissa, if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

/// Compiled files on disk, one for each source set and runtime build: a program loaded again from the same source
/// skips compiling. The oldest go once there are more than [`ASLXCache::MOST_ENTRIES`]. A damaged entry is compiled
/// again.
pub struct ASLXCache {
    /// The folder (made on first write).
    pub folder: PathBuf,
    hits: std::cell::Cell<i32>,
    misses: std::cell::Cell<i32>,
    build: String,
}

impl ASLXCache {
    /// Files kept at most.
    pub const MOST_ENTRIES: usize = 256;

    /// A cache in a folder.
    pub fn new(folder: impl Into<PathBuf>) -> ASLXCache {
        ASLXCache { folder: folder.into(), hits: Default::default(), misses: Default::default(), build: ASLX::build() }
    }

    /// Hits since it was made.
    pub fn hits(&self) -> i32 {
        self.hits.get()
    }

    /// Misses since it was made.
    pub fn misses(&self) -> i32 {
        self.misses.get()
    }

    /// Where a key's file is kept: the key in hex and this runtime's build (a new build compiles again).
    pub fn path_of(&self, key: &[u8]) -> PathBuf {
        self.folder.join(format!("{}-{}.aslx", hex(key), self.build))
    }

    /// The file kept for this key by this build, or `None`.
    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        match std::fs::read(self.path_of(key)) {
            Ok(bytes) if bytes.len() >= ASLXFormat::HEADER_SIZE => {
                self.hits.set(self.hits.get() + 1);
                Some(bytes)
            }
            _ => {
                self.misses.set(self.misses.get() + 1);
                None
            }
        }
    }

    /// Keeps a file (quietly nothing when the folder cannot be written).
    pub fn put(&self, key: &[u8], bytes: &[u8]) {
        let _ = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&self.folder)?;
            let path = self.path_of(key);
            let mut temporary = path.clone().into_os_string();
            temporary.push(".tmp");
            std::fs::write(&temporary, bytes)?;
            std::fs::rename(&temporary, &path)?;
            let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&self.folder)?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "aslx"))
                .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
                .collect();
            if files.len() > Self::MOST_ENTRIES {
                files.sort_by_key(|f| f.0);
                let extra = files.len() - Self::MOST_ENTRIES;
                for (_, old) in files.into_iter().take(extra) {
                    let _ = std::fs::remove_file(old);
                }
            }

            Ok(())
        })();
    }

    /// Forgets a source set's file (a file that failed to load).
    pub fn remove(&self, key: &[u8]) {
        let _ = std::fs::remove_file(self.path_of(key));
    }
}

/// A script's module name: its file's, without the extension.
pub(crate) fn module_name_of(file_name: &str) -> String {
    Path::new(file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}
