//! Running ASL in one call, source in, a script to call out.
//!
//! ```ignore
//! let script = <dyn ASLScript>::forge(source, None)?;
//! let result = script.run(&[])?;
//! let doubled = script.call_as::<i64>("Game.Rules.Double", &[Some(Rc::new(42i64))])?;
//! script.dispose();
//! ```
//!
//! Everything between — the standard library, parsing, binding, the bytecode, lowering it for Forge —
//! is done here. Forge is the engine scripts run on. What a program ships it may have compiled ahead of time
//! ([`ForgeAOT`](crate::aot::ForgeAOT)).
//!
//! The library is compiled once a thread ([`StandardLibrary::compiled`]): the C# `lock (library)` around
//! a compile over it is the thread being the library's only user.

use std::collections::HashSet;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use super::asl_exception::{ASLCompileException, ASLException};
use super::asl_linked_file::ASLLinkedFile;
use super::asl_options::ASLOptions;
use super::asl_script::ASLScript;
use super::standard_library::StandardLibrary;
use crate::bytecode::bytecode_generator::BytecodeGenerator;
use crate::bytecode::layout::Layout;
use crate::image::builder::{native_signature, ASLXBuilder};
use crate::image::{module_name_of, ordinal, ASLXCodec, ASLXCompiled, ASLXException, ASLX};
use crate::bytecode::bytecode_instruction::BytecodeModule;
use crate::diagnostics::{Diagnostic, Severity};
use crate::forge::forge_script::ForgeScript;
use crate::semantics::compilation::Compilation;
use crate::semantics::symbol::{MethodSymbol, Symbol};
use crate::syntax::node::Modifier;
use crate::source::SourceFile;

/// What [`forge`](<dyn ASLScript>::forge) fails with: the script does not compile, or what it runs as it
/// is made (its statics) threw. The C# throws either; a Rust caller matches on which.
#[derive(Debug)]
pub enum ASLScriptError {
    /// It does not compile.
    Compile(ASLCompileException),

    /// It compiled, and setting its statics threw.
    Script(ASLException),

    /// The compiled file does not load: damaged, not verified, needing what this runtime or host does not
    /// provide, or using what the host refuses.
    Image(ASLXException),
}

impl fmt::Display for ASLScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ASLScriptError::Compile(failed) => fmt::Display::fmt(failed, f),
            ASLScriptError::Script(thrown) => fmt::Display::fmt(thrown, f),
            ASLScriptError::Image(refused) => fmt::Display::fmt(refused, f),
        }
    }
}

impl std::error::Error for ASLScriptError {}

impl From<ASLCompileException> for ASLScriptError {
    fn from(failed: ASLCompileException) -> ASLScriptError {
        ASLScriptError::Compile(failed)
    }
}

impl From<ASLException> for ASLScriptError {
    fn from(thrown: ASLException) -> ASLScriptError {
        ASLScriptError::Script(thrown)
    }
}

impl From<ASLXException> for ASLScriptError {
    fn from(refused: ASLXException) -> ASLScriptError {
        ASLScriptError::Image(refused)
    }
}

impl dyn ASLScript {
    /// Compiles a script and makes it ready to run on Forge: `options` how to build it, the defaults
    /// when null.
    pub fn forge(source: &str, options: Option<ASLOptions>) -> Result<Rc<dyn ASLScript>, ASLScriptError> {
        let script: Rc<dyn ASLScript> = <dyn ASLScript>::forge_script(source, options)?;
        Ok(script)
    }

    /// [`forge`](<dyn ASLScript>::forge), the script as Forge's own (what `ASLExpression` reaches into).
    ///
    /// The one way a script is loaded is from a compiled file: the source is compiled to one first (in memory, or
    /// taken from the options' cache when this source set was compiled before), then loaded as
    /// [`load`](<dyn ASLScript>::load) loads any.
    pub(crate) fn forge_script(source: &str, options: Option<ASLOptions>) -> Result<Rc<ForgeScript>, ASLScriptError> {
        let options = options.unwrap_or_default();
        let mut hash = None;
        if let Some(cache) = &options.cache {
            let files: Vec<Rc<SourceFile>> =
                std::iter::once(Rc::new(SourceFile::new(options.file_name.clone(), source))).chain(options.sources.iter().cloned()).collect();
            let key = ASLX::source_hash(&module_name_of(&options.file_name), &files, &ASLX::api_files(&options), options.strip, options.standard_library);
            if let Some(cached) = cache.get(&key) {
                match <dyn ASLScript>::load_script(&cached, &options) {
                    Ok(script) => return Ok(script),
                    // Damaged, or made for another host: compiled again below
                    Err(ASLScriptError::Image(_)) => cache.remove(&key),
                    Err(other) => return Err(other),
                }
            }

            hash = Some(key);
        }

        let compiled = <dyn ASLScript>::compile_image(source, &options)?;
        if let (Some(cache), Some(key)) = (&options.cache, hash) {
            cache.put(&key, &compiled.bytes);
        }

        let script = <dyn ASLScript>::load_script(&compiled.bytes, &options)?;
        script.base().set_warnings(compiled.warnings);
        Ok(script)
    }

    /// Loads a compiled file: read, verified, linked against this runtime and the options' host, and its static
    /// initialisers run (the options' file name and sources are the file's own and are not read).
    pub fn load(image: &[u8], options: Option<ASLOptions>) -> Result<Rc<dyn ASLScript>, ASLScriptError> {
        let options = options.unwrap_or_default();
        let script: Rc<dyn ASLScript> = <dyn ASLScript>::load_script(image, &options)?;
        Ok(script)
    }

    /// Reads, verifies and links a compiled file against this runtime and `host`, without running anything of it: the
    /// part of [`load`](<dyn ASLScript>::load) a host may do ahead of time, then loading it with
    /// [`load_linked`](<dyn ASLScript>::load_linked). The linked file loads once, or is disposed when it is not loaded.
    pub fn link(image: &[u8], host: Option<&crate::image::host::ASLXHost>) -> Result<ASLLinkedFile, ASLXException> {
        Ok(ASLLinkedFile::new(ASLX::link(image, host)?, host))
    }

    /// Loads a file linked by [`link`](<dyn ASLScript>::link): its static initialisers run. A linked file loads once.
    /// Omit the host to use the linked permissions, or supply the same native signatures
    /// and refused names. A change requires linking again.
    ///
    /// # Panics
    /// It was loaded or disposed already (the C# `InvalidOperationException`).
    pub fn load_linked(linked: &ASLLinkedFile, options: Option<ASLOptions>) -> Result<Rc<dyn ASLScript>, ASLScriptError> {
        let options = options.unwrap_or_default();
        let script: Rc<dyn ASLScript> = <dyn ASLScript>::load_linked_script(linked.take(options.host.as_deref())?, &options)?;
        Ok(script)
    }

    pub(crate) fn load_script(image: &[u8], options: &ASLOptions) -> Result<Rc<ForgeScript>, ASLScriptError> {
        let linked = ASLX::link(image, options.host.as_deref())?;
        <dyn ASLScript>::load_linked_script(linked, options)
    }

    fn load_linked_script(linked: crate::image::linker::ASLXLinked, options: &ASLOptions) -> Result<Rc<ForgeScript>, ASLScriptError> {
        let compilation = linked.compilation.clone();
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ForgeScript::new(linked.compilation, Rc::new(linked.module), linked.files, options, None)
        }));
        match made {
            Ok(Ok(script)) => Ok(script),
            Ok(Err(thrown)) => {
                ASLX::forget(&compilation);
                Err(ASLScriptError::Script(thrown))
            }
            Err(panic) => {
                // A file that verified and still cannot be lowered (only a file made by hand gets here): refused like any other
                ASLX::forget(&compilation);
                let why = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "the runtime panicked".to_string());
                Err(ASLScriptError::Image(ASLXException::one(format!("the file does not load: panic: {}", why))))
            }
        }
    }

    /// Compiles a script to a compiled file, and lets go of everything the compile left in the library's tables.
    pub(crate) fn compile_image(source: &str, options: &ASLOptions) -> Result<ASLXCompiled, ASLCompileException> {
        let api = ASLX::api_files(options);
        let files: Vec<Rc<SourceFile>> =
            std::iter::once(Rc::new(SourceFile::new(options.file_name.clone(), source))).chain(options.sources.iter().cloned()).collect();
        let hash = ASLX::source_hash(&module_name_of(&options.file_name), &files, &api, options.strip, options.standard_library);
        let compiled = <dyn ASLScript>::compile(source, Some(options))?;
        Ok(<dyn ASLScript>::imaged(compiled, &api, hash, options.strip))
    }

    /// Compiles a program of several entries to one compiled file.
    pub(crate) fn compile_program_image(entries: &[Rc<SourceFile>], shared: &[Rc<SourceFile>], options: &ASLOptions) -> Result<ASLXCompiled, ASLCompileException> {
        let api = ASLX::api_files(options);
        let all: Vec<Rc<SourceFile>> = entries.iter().chain(shared).cloned().collect();
        let hash = ASLX::source_hash("program", &all, &api, options.strip, options.standard_library);
        let (compilation, module) = <dyn ASLScript>::compile_all(entries, shared, options)?;
        let files = all.iter().map(|f| f.name().to_string()).collect();
        Ok(<dyn ASLScript>::imaged((compilation, module, files), &api, hash, options.strip))
    }

    // The compiled file of a compile, which is then let go of: what runs is what the file holds
    fn imaged(compiled: (Compilation, BytecodeModule, Vec<String>), api: &[Rc<SourceFile>], hash: [u8; 32], strip: bool) -> ASLXCompiled {
        let (compilation, module, files) = compiled;
        let warnings: Vec<Diagnostic> = compilation.diagnostics().items().iter().filter(|d| d.severity == Severity::Warning).cloned().collect();
        let api_names: Vec<String> = api.iter().map(|a| a.name().to_string()).collect();
        let mut file = ASLXBuilder::new(&compilation, &module, &files, &api_names, strip).build(hash);
        let bytes = ASLXCodec::write(&mut file);
        drop(module);
        <dyn ASLScript>::abandon(&compilation);
        ASLXCompiled { bytes, warnings, source_hash: hash }
    }

    /// The natives a host's declaration files make: each extern they declare, by qualified name and signature (what
    /// [`ASLXHost::describe`] lists).
    pub(crate) fn natives_of(sources: &[Rc<SourceFile>]) -> Result<Vec<(String, String)>, ASLCompileException> {
        let own: HashSet<String> = sources.iter().map(|s| s.name().to_string()).collect();
        let compilation = Compilation::with_library(StandardLibrary::compiled());
        let made = (|| {
            compilation.add_sources(sources);
            compilation.declare();
            compilation.bind_bodies();
            if compilation.diagnostics().has_errors() {
                return Err(ASLCompileException::new(<dyn ASLScript>::errors_of(&compilation)));
            }

            let mut natives: Vec<(String, String)> = Vec::new();
            let mut seen: HashSet<Symbol> = HashSet::new();
            fn walk(symbol: Symbol, own: &HashSet<String>, seen: &mut HashSet<Symbol>, natives: &mut Vec<(String, String)>) {
                if !seen.insert(symbol.clone()) {
                    return;
                }

                if let Symbol::Method(method) = &symbol {
                    if (method.modifiers() & Modifier::Extern) != Modifier::None && method.file().is_some_and(|f| own.contains(f.name())) {
                        natives.push((method.qualified_name(), native_signature(method)));
                    }
                }

                if let Symbol::Type(r#type) = &symbol {
                    let members: Vec<Symbol> = r#type.members_ref().clone();
                    for member in members {
                        walk(member, own, seen, natives);
                    }
                }
            }

            let modules: Vec<_> = compilation.modules().values().cloned().collect();
            for module in modules {
                for r#type in module.types() {
                    walk(Symbol::Type(r#type), &own, &mut seen, &mut natives);
                }
            }

            let mut distinct: Vec<(String, String)> = Vec::new();
            for native in natives {
                if !distinct.contains(&native) {
                    distinct.push(native);
                }
            }

            distinct.sort_by(|a, b| ordinal(&a.1, &b.1));
            Ok(distinct)
        })();
        <dyn ASLScript>::abandon(&compilation);
        made
    }

    /// Compiles a script with the standard library (and the host's declarations) into bytecode: the
    /// compilation, its bytecode, and the script's own file names.
    pub fn compile(source: &str, options: Option<&ASLOptions>) -> Result<(Compilation, BytecodeModule, Vec<String>), ASLCompileException> {
        let defaults;
        let options = match options {
            Some(options) => options,
            None => {
                defaults = ASLOptions::new();
                &defaults
            }
        };

        if !options.standard_library {
            return <dyn ASLScript>::compile_over(Compilation::new(), source, options);
        }

        // Over the library compiled once for the thread: only the script's own files are compiled
        // here. Generating its bytecode adds instantiations to the library's symbols
        let library = StandardLibrary::compiled();
        <dyn ASLScript>::compile_over(Compilation::with_library(library), source, options)
    }

    /// Compiles several entry scripts and the modules they share into one bytecode module, over the
    /// standard library (what [`ASLProgram::compile`](super::asl_program::ASLProgram::compile) does).
    pub(crate) fn compile_all(
        entries: &[Rc<SourceFile>],
        shared: &[Rc<SourceFile>],
        options: &ASLOptions,
    ) -> Result<(Compilation, BytecodeModule), ASLCompileException> {
        let compilation = if options.standard_library { Compilation::with_library(StandardLibrary::compiled()) } else { Compilation::new() };
        let made = (|| {
            let all: Vec<Rc<SourceFile>> = ASLX::api_files(options).into_iter().chain(entries.iter().cloned()).chain(shared.iter().cloned()).collect();
            compilation.add_sources(&all);
            compilation.declare();
            compilation.bind_bodies();
            if compilation.diagnostics().has_errors() {
                return Err(ASLCompileException::new(<dyn ASLScript>::errors_of(&compilation)));
            }

            // What any entry can reach: every entry's code and every shared module's, and the library functions they use
            let own: HashSet<String> = entries.iter().chain(shared).map(|file| file.name().to_string()).collect();
            let mut module = BytecodeModule::new("program");
            BytecodeGenerator::new(compilation.clone(), &mut module).generate_reachable(&|m: &MethodSymbol| {
                m.file().is_some_and(|file| own.contains(file.name()))
            });
            Ok(module)
        })();

        match made {
            Ok(module) => Ok((compilation, module)),
            Err(failed) => {
                <dyn ASLScript>::abandon(&compilation);
                Err(failed)
            }
        }
    }

    // A compile given up: what it put in the library's shared tables let go of, so the next one does not find it
    fn abandon(compilation: &Compilation) {
        compilation.release();
        if let Some(library) = compilation.library() {
            let owned = compilation.own_types();
            if !owned.is_empty() {
                library.types().forget(&owned);
                library.instantiations().forget(&owned);
                Layout::forget(&owned);
            }
        }

        compilation.cut_cycles();
    }

    fn compile_over(compilation: Compilation, source: &str, options: &ASLOptions) -> Result<(Compilation, BytecodeModule, Vec<String>), ASLCompileException> {
        for api in ASLX::api_files(options) {
            compilation.add_source(api);
        }

        let mut files = vec![options.file_name.clone()];
        compilation.add_source(Rc::new(SourceFile::new(options.file_name.clone(), source)));
        for more in &options.sources {
            files.push(more.name().to_string());
        }

        compilation.add_sources(&options.sources);

        compilation.declare();
        compilation.bind_bodies();
        if compilation.diagnostics().has_errors() {
            return Err(ASLCompileException::new(<dyn ASLScript>::errors_of(&compilation)));
        }

        // Only what the script can reach: its own code, and the library functions that code uses
        let stem = Path::new(&options.file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut module = BytecodeModule::new(stem);
        let own: HashSet<String> = files.iter().cloned().collect();
        BytecodeGenerator::new(compilation.clone(), &mut module).generate_reachable(&|m: &MethodSymbol| {
            m.file().is_some_and(|file| own.contains(file.name()))
        });
        Ok((compilation, module, files))
    }

    // `Diagnostics.Items.Where(d => d.Severity >= Severity.Error)`
    fn errors_of(compilation: &Compilation) -> Vec<Diagnostic> {
        compilation.diagnostics().items().iter().filter(|d| d.severity >= Severity::Error).cloned().collect()
    }
}
