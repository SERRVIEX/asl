use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::diagnostics::Severity;
use crate::image::compact_metadata::ASLXCompactMetadata;
use crate::image::library_metadata::LibraryMetadata;
use crate::image::runtime_catalog::ASLXRuntimeCatalog;
use crate::semantics::compilation::Compilation;
use crate::source::SourceFile;

thread_local! {
    static LOADED: OnceCell<Vec<Rc<SourceFile>>> = const { OnceCell::new() };
    static SHARED: OnceCell<Compilation> = const { OnceCell::new() };

    // Images need signatures and layouts, not bound bodies: the compiler's library when there is one already, else
    // the metadata catalog; either keeps its symbols for the thread's life
    static CATALOG: OnceCell<RuntimeCatalog> = const { OnceCell::new() };
}

#[derive(Clone)]
struct RuntimeCatalog {
    compilation: Compilation,
    metadata: Option<ASLXRuntimeCatalog>,
}

/// The standard library's sources: what every script is compiled with.
///
/// The C# builds them into its assembly as resources (`lib/<folder>/<file>.asl`). Here they are read
/// from the library's folder: `ASL_LIBRARY` when that is set, else the crate's own copy of
/// `csharp/Library` (`<crate>/library`, what `forge_library_sources` embeds). Its files are
/// taken in the order of their resource names, as the C# takes them.
///
/// Once per thread (the compilation is made of `Rc`s, which stay on the thread that made them).
pub struct StandardLibrary;

impl StandardLibrary {
    /// Every file of the library.
    pub fn files() -> Vec<Rc<SourceFile>> {
        LOADED.with(|loaded| loaded.get_or_init(StandardLibrary::load).clone())
    }

    /// The library compiled once for the whole process (thread): declared and bound, its syntax let go.
    /// Every script compiles its own files over it (`Compilation::with_library`), so the
    /// library's symbols and bodies are in memory once however many scripts there are.
    ///
    /// Scripts add generic instantiations to its symbols as they compile; in C# a script compiles under
    /// its lock, here the library is the thread's own.
    pub fn compiled() -> Compilation {
        SHARED.with(|shared| shared.get_or_init(StandardLibrary::compile).clone())
    }

    /// The library a compiled file is linked against, without binding the sources for it: the compiler's library
    /// when the thread has compiled it already, else the metadata catalog (`library/Runtime/standard-library.aslx`).
    pub fn runtime() -> Compilation {
        CATALOG.with(|catalog| catalog.get_or_init(StandardLibrary::load_runtime).compilation.clone())
    }

    /// [`StandardLibrary::runtime`] if it is loaded, else none (and it is not loaded for it).
    pub fn runtime_if_loaded() -> Option<Compilation> {
        CATALOG.with(|catalog| catalog.get().map(|c| c.compilation.clone()))
    }

    /// [`StandardLibrary::compiled`] if it is compiled, else none (and it is not compiled for it).
    pub fn compiler_if_loaded() -> Option<Compilation> {
        SHARED.with(|shared| shared.get().cloned())
    }

    /// How many definitions the runtime's metadata catalog has: none when there is none (not loaded, or the
    /// compiler's library is used instead).
    pub fn runtime_metadata_definition_count() -> Option<usize> {
        CATALOG.with(|catalog| catalog.get().and_then(|c| c.metadata.as_ref().map(|m| m.definition_count())))
    }

    /// How many of them are made into symbols so far.
    pub fn runtime_metadata_materialized_count() -> Option<usize> {
        CATALOG.with(|catalog| catalog.get().and_then(|c| c.metadata.as_ref().map(|m| m.materialized_definition_count())))
    }

    /// Whether the source compiler's bound library is made.
    pub fn is_compiler_loaded() -> bool {
        SHARED.with(|shared| shared.get().is_some())
    }

    /// Whether the library's source texts are read.
    pub fn are_sources_loaded() -> bool {
        LOADED.with(|loaded| loaded.get().is_some())
    }

    /// Whether a file is one of the library's own (the language's lint does not judge it: it implements the hooks).
    /// One of the catalog's counts only as the very file it made: a file of the same name is not the library's.
    pub fn owns(file: &Rc<SourceFile>) -> bool {
        LOADED.with(|loaded| loaded.get().is_some_and(|files| files.iter().any(|f| Rc::ptr_eq(f, file))))
            || CATALOG.with(|catalog| catalog.get().and_then(|c| c.metadata.as_ref()).is_some_and(|m| m.owns(file)))
    }

    /// The folder the runtime's library metadata is in (`<library>/Runtime`).
    pub fn runtime_folder() -> PathBuf {
        StandardLibrary::folder().join("Runtime")
    }

    fn load_runtime() -> RuntimeCatalog {
        // A thread that compiled source has these symbols already: they are used rather than a second set. One that
        // loaded a file first keeps the catalog's even when it compiles source later
        if let Some(compiled) = StandardLibrary::compiler_if_loaded() {
            return RuntimeCatalog { compilation: compiled, metadata: None };
        }

        let bytes = LibraryMetadata::read_catalog(&StandardLibrary::runtime_folder()).unwrap_or_else(|why| panic!("{}", why));
        let metadata = ASLXCompactMetadata::take_verified(bytes)
            .and_then(ASLXRuntimeCatalog::new)
            .unwrap_or_else(|why| panic!("the runtime's standard-library metadata does not load: {}", why.message()));
        RuntimeCatalog { compilation: metadata.compilation(), metadata: Some(metadata) }
    }

    fn compile() -> Compilation {
        // The library implements the hooks and the rest: the lint is for what is written over it
        let library = Compilation::new();
        library.set_lint(false);
        library.add_sources(&StandardLibrary::files());

        library.declare();
        library.bind_bodies();
        if library.diagnostics().has_errors() {
            let errors: Vec<String> = library
                .diagnostics()
                .items()
                .iter()
                .filter(|d| d.severity >= Severity::Error)
                .take(5)
                .map(|d| {
                    let notes: Vec<&str> = d.notes.iter().map(|n| n.message.as_str()).collect();
                    format!("{} {}", d.format(None), notes.join(", "))
                })
                .collect();
            panic!("the standard library does not compile: {}", errors.join("; "));
        }

        library.release_syntax();
        library
    }

    fn load() -> Vec<Rc<SourceFile>> {
        let root = StandardLibrary::folder();
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        StandardLibrary::walk(&root, &root, &mut found);
        found.sort_by(|a, b| a.0.cmp(&b.0));

        let mut files = Vec::new();
        for (name, path) in found {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|failure| panic!("the standard library's '{}' cannot be read: {}", path.display(), failure));
            let file_name = name.rsplit('/').next().unwrap_or(&name).to_string();
            files.push(Rc::new(SourceFile::new(file_name, text)));
        }

        files
    }

    /// Where the library's sources are: `ASL_LIBRARY`, else the crate's `library`.
    pub fn folder() -> PathBuf {
        match std::env::var_os("ASL_LIBRARY") {
            Some(folder) => PathBuf::from(folder),
            None => Path::new(env!("CARGO_MANIFEST_DIR")).join("library"),
        }
    }

    // Every `.asl` under a folder, named as its resource is (`lib/React/Hooks.asl`)
    fn walk(root: &Path, at: &Path, found: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(at) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                StandardLibrary::walk(root, &path, found);
            } else if path.extension().is_some_and(|e| e == "asl") {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                let name: Vec<String> = relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                found.push((format!("lib/{}", name.join("/")), path));
            }
        }
    }
}
