use std::cell::Cell;
use std::rc::Rc;

use super::asl_exception::ASLException;
use super::asl_options::ASLOptions;
use super::asl_script::ASLScript;
use super::asl_script_create::ASLScriptError;
use crate::image::ASLX;
use crate::bytecode::bytecode_instruction::BytecodeModule;
use crate::diagnostics::Diagnostic;
use crate::forge::forge_script::ForgeScript;
use crate::semantics::compilation::Compilation;
use crate::source::SourceFile;

/// Several scripts compiled as one: their entries and the modules they share parsed, checked and made
/// into bytecode once, then a script made for each entry.
///
/// ```ignore
/// let program = ASLProgram::compile(&entries, &shared, None)?;
/// let scripts = program.start()?;   // one per entry, in order
/// ```
///
/// Each script is its own on Forge: its own statics (a module's state is each script's), its own host
/// bindings, its own event loop and objects, as if it had been compiled alone; only the compiling is
/// done once. What the scripts share in the library's tables is let go when the last of them is disposed.
///
/// Held in an `Rc`: each script it makes keeps it, to say when it is dropped.
pub struct ASLProgram {
    entries: Vec<Rc<SourceFile>>,
    shared: Vec<String>,
    options: ASLOptions,
    live: Cell<i32>,
    started: Cell<bool>,
    compilation: Compilation,
    module: Rc<BytecodeModule>,
    warnings: Vec<Diagnostic>,
}

impl ASLProgram {
    /// What the scripts were compiled from.
    pub fn compilation(&self) -> &Compilation {
        &self.compilation
    }

    /// Their bytecode, every entry's and every shared module's.
    pub fn module(&self) -> &Rc<BytecodeModule> {
        &self.module
    }

    /// The entries' file names, in the order their scripts come.
    pub fn entries(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name().to_string()).collect()
    }

    /// What the compiler warned of (the language's lint among them): the program runs all the same.
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    fn new(compilation: Compilation, module: BytecodeModule, entries: Vec<Rc<SourceFile>>, shared: Vec<String>, options: ASLOptions, warnings: Vec<Diagnostic>) -> ASLProgram {
        ASLProgram {
            entries,
            shared,
            options,
            live: Cell::new(0),
            started: Cell::new(false),
            compilation,
            module: Rc::new(module),
            warnings,
        }
    }

    /// Compiles entries and the modules they share, once, over the standard library.
    ///
    /// `entries` the entry scripts (each one's top-level statements its script's start), their file
    /// names different; `shared` the modules every entry may import; `options` how to build and run
    /// them (its `file_name` and `sources` are not used), the defaults when null.
    ///
    /// # Panics
    /// There is no entry (the C# `ArgumentException`).
    pub fn compile(entries: &[Rc<SourceFile>], shared: &[Rc<SourceFile>], options: Option<ASLOptions>) -> Result<Rc<ASLProgram>, ASLScriptError> {
        if entries.is_empty() {
            panic!("a program needs an entry");
        }

        let options = options.unwrap_or_default();

        // Compiled to a file and loaded from it, as every script is
        let compiled = <dyn ASLScript>::compile_program_image(entries, shared, &options)?;
        let linked = ASLX::link(&compiled.bytes, options.host.as_deref())?;
        let shared = shared.iter().map(|s| s.name().to_string()).collect();
        Ok(Rc::new(ASLProgram::new(linked.compilation, linked.module, entries.to_vec(), shared, options, compiled.warnings)))
    }

    /// Makes a script for every entry, in order, its statics set; then lets go of what only compiling
    /// needed. Once.
    ///
    /// # Panics
    /// Its scripts were made already (the C# `InvalidOperationException`).
    pub fn start(self: &Rc<Self>) -> Result<Vec<Rc<dyn ASLScript>>, ASLException> {
        if self.started.get() {
            panic!("a program's scripts are made once");
        }

        self.started.set(true);

        let mut made: Vec<Rc<ForgeScript>> = Vec::new();
        for entry in &self.entries {
            let files: Vec<String> = std::iter::once(entry.name().to_string()).chain(self.shared.iter().cloned()).collect();
            match ForgeScript::new(self.compilation.clone(), self.module.clone(), files, &self.options, Some(self.clone())) {
                Ok(script) => {
                    made.push(script);
                    self.live.set(self.live.get() + 1);
                }
                Err(thrown) => {
                    for script in &made {
                        script.dispose();
                    }

                    return Err(thrown);
                }
            }
        }

        // Every script's statics are set: the bound trees can go, and the bytecode no script still reads
        self.compilation.release();
        if !self.options.keep_bytecode {
            for script in &made {
                script.lower_all();
            }

            for function in &self.module.functions {
                if !made.iter().any(|s| s.is_dynamic_entry(function)) {
                    function.borrow_mut().release_code();
                }
            }
        }

        Ok(made.into_iter().map(|s| s as Rc<dyn ASLScript>).collect())
    }

    /// A script of it is disposed. Whether it was the last: what they shared can go.
    pub(crate) fn dropped(&self) -> bool {
        self.live.set(self.live.get() - 1);
        self.live.get() == 0
    }
}
