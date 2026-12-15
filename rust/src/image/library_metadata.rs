//! The standard library's runtime metadata, generated and checked (the check `Build/StandardLibraryMetadata.targets`
//! makes on every C# build).
//!
//! The catalog is the library compiled and written as an `.aslx` with no code: the signatures, layouts, defaults and
//! generated nested types (closures, iterators, async state machines) a compiled file's imports are found in. A
//! runtime that only loads compiled files reads it rather than parsing and binding the library's sources. Four files
//! under `library/Runtime`, made by `aslc --library-metadata` (`--check` to check them without compiling anything):
//!
//! * `standard-library.aslx`: the catalog.
//! * `standard-library.fingerprint`: the library's source fingerprint, what cache keys use, without reading its sources.
//! * `standard-library.manifest.json`: the inputs' and the catalog's hashes, the schema and format versions.
//! * `standard-library.sha256`: every input's hash and the catalog's (what a load checks the catalog against).
//!
//! The inputs are this crate's: the library, the builtins, the semantic and bytecode models, the ASLX schema and
//! loader, the generator. Changing any of them makes the catalog stale until it is generated again (the C# build fails
//! then; here the `runtime_catalog_is_current` test does, and `aslc --library-metadata --check`). The catalog itself is
//! the same bytes the C# generator writes for the same library, but for the header's source hash (the inputs'
//! fingerprint, and the inputs are each implementation's own) and so the content hash.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest, Sha256};

use super::builder::ASLXBuilder;
use super::codec::ASLXCodec;
use super::file::ASLXFormat;
use super::verifier::ASLXVerifier;
use super::{hex, ordinal};
use crate::bytecode::bytecode_instruction::BytecodeModule;
use crate::semantics::compilation::Compilation;
use crate::source::SourceFile;

/// One input: its path from the crate's folder (forward slashes) and its SHA-256 (lowercase hex).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFile {
    pub path: String,
    pub sha256: String,
}

/// A generated catalog: its bytes, the library's source fingerprint, how many definitions and types it has.
pub struct GeneratedCatalog {
    pub bytes: Vec<u8>,
    pub library_fingerprint: String,
    pub definitions: usize,
    pub types: usize,
}

/// The runtime metadata's generator and checks.
pub struct LibraryMetadata;

impl LibraryMetadata {
    /// The manifest's schema.
    pub const SCHEMA: i32 = 1;

    /// The catalog's file name.
    pub const CATALOG: &'static str = "standard-library.aslx";

    /// The fingerprint's file name.
    pub const FINGERPRINT: &'static str = "standard-library.fingerprint";

    /// The manifest's file name.
    pub const MANIFEST: &'static str = "standard-library.manifest.json";

    /// The hash inventory's file name.
    pub const INVENTORY: &'static str = "standard-library.sha256";

    /// Where the catalog is by default: `<root>/library/Runtime/standard-library.aslx`.
    pub fn default_output(root: &Path) -> PathBuf {
        root.join("library").join("Runtime").join(Self::CATALOG)
    }

    /// Every input under a crate folder, sorted by path.
    pub fn inputs(root: &Path) -> Result<Vec<InputFile>, String> {
        let mut paths: Vec<PathBuf> = Vec::new();
        for folder in ["src/semantics", "src/syntax", "src/lexing", "src/parsing", "src/bytecode", "src/image", "src/runtime"] {
            let at = root.join(folder);
            let entries = std::fs::read_dir(&at).map_err(|e| format!("{} cannot be read: {}", at.display(), e))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().is_some_and(|e| e == "rs") {
                    paths.push(path);
                }
            }
        }

        let mut library = Vec::new();
        walk(&root.join("library"), &mut library);
        paths.extend(library);
        for name in ["src/source.rs", "src/diagnostics.rs", "Cargo.toml", "src/scripting/standard_library.rs"] {
            paths.push(root.join(name));
        }

        let mut inputs = Vec::with_capacity(paths.len());
        for path in paths {
            let bytes = std::fs::read(&path).map_err(|e| format!("{} cannot be read: {}", path.display(), e))?;
            inputs.push(InputFile { path: relative(root, &path), sha256: content_sha256(&bytes) });
        }

        inputs.sort_by(|a, b| ordinal(&a.path, &b.path));
        Ok(inputs)
    }

    /// The inputs' fingerprint: what the catalog's header records as its source hash.
    pub fn fingerprint(inputs: &[InputFile]) -> String {
        let mut hash = Sha256::new();
        hash.update(format!("asl-library-metadata-v{}\0", Self::SCHEMA).as_bytes());
        for input in inputs {
            hash.update(input.path.as_bytes());
            hash.update([0u8]);
            hash.update(input.sha256.as_bytes());
            hash.update([0u8]);
        }

        hex(&hash.finalize())
    }

    /// The catalog of the library in a folder (its `.asl` files, in the order the library loads them), its header
    /// recording `source_hash`.
    pub fn catalog(library_folder: &Path, source_hash: [u8; 32]) -> Result<GeneratedCatalog, String> {
        // Ordered and named exactly as StandardLibrary loads them: generated type names are part of the import
        // contract of existing files
        let mut paths = Vec::new();
        walk(library_folder, &mut paths);
        let mut named: Vec<(String, PathBuf)> = paths.into_iter().map(|p| (relative(library_folder, &p), p)).collect();
        named.sort_by(|a, b| ordinal(&a.0, &b.0));
        let mut files = Vec::with_capacity(named.len());
        for (_, path) in &named {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{} cannot be read: {}", path.display(), e))?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            files.push(Rc::new(SourceFile::new(name, text)));
        }

        let library = Compilation::new();
        library.set_lint(false);
        library.add_sources(&files);
        let declared = library.declare();
        let bound = library.bind_bodies();
        if !declared || !bound || library.diagnostics().has_errors() {
            let errors: Vec<String> = library.diagnostics().items().iter().map(|d| d.format(None)).collect();
            return Err(errors.join("\n"));
        }

        library.release_syntax();

        // Every library type is rooted by its file; following its members brings in the closure, iterator and async
        // types too, which the declarations alone do not name
        let names: Vec<String> = files.iter().map(|f| f.name().to_string()).collect();
        let module = BytecodeModule::new("standard-library-metadata".to_string());
        let mut image = ASLXBuilder::new(&library, &module, &names, &[], false).build(source_hash);
        if image.flags & ASLXFormat::FLAG_NO_STANDARD_LIBRARY == 0 || !image.functions.is_empty() {
            return Err("a runtime catalog must bootstrap from builtins and contain no bytecode".to_string());
        }

        let bytes = ASLXCodec::write(&mut image);
        let read = ASLXCodec::read(&bytes, true).map_err(|e| e.message())?;
        let problems = ASLXVerifier::verify(&read);
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }

        let mut sorted: Vec<&Rc<SourceFile>> = files.iter().collect();
        sorted.sort_by(|a, b| ordinal(a.name(), b.name()));
        let mut hash = Sha256::new();
        for file in sorted {
            hash.update(file.name().as_bytes());
            hash.update([0u8]);
            hash.update(file.text().as_bytes());
            hash.update([0u8]);
        }

        Ok(GeneratedCatalog { bytes, library_fingerprint: hex(&hash.finalize()), definitions: read.definitions.len(), types: read.types.len() })
    }

    /// Generates the four files for a crate folder (the catalog at `output`, the others beside it); a file already
    /// the same is not written again. What it wrote, as a line.
    pub fn generate(root: &Path, output: &Path) -> Result<String, String> {
        let inputs = Self::inputs(root)?;
        let fingerprint = Self::fingerprint(&inputs);
        let made = Self::catalog(&root.join("library"), unhex(&fingerprint))?;
        let artifact = sha256(&made.bytes);
        let folder = output.parent().ok_or("the output has no folder")?;
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        write_if_changed(output, &made.bytes)?;
        write_if_changed(&sibling(output, "manifest.json"), Self::manifest(&fingerprint, &artifact, &made.library_fingerprint, &inputs).as_bytes())?;
        write_if_changed(&sibling(output, "fingerprint"), format!("{}\n", made.library_fingerprint).as_bytes())?;
        write_if_changed(&sibling(output, "sha256"), Self::inventory(root, output, &inputs, &artifact, &made.library_fingerprint).as_bytes())?;
        Ok(format!("wrote {}: {} bytes, {} definitions, {} types, sha256 {}", output.display(), made.bytes.len(), made.definitions, made.types, artifact))
    }

    /// Checks the four files against the inputs, hashing only (nothing is parsed or bound). What it found, as a line;
    /// why it is stale or damaged as the error.
    pub fn check(root: &Path, output: &Path) -> Result<String, String> {
        const REPAIR: &str = "regenerate it with aslc --library-metadata";
        let inputs = Self::inputs(root)?;
        let fingerprint = Self::fingerprint(&inputs);
        let manifest_path = sibling(output, "manifest.json");
        let (Ok(bytes), Ok(manifest)) = (std::fs::read(output), std::fs::read_to_string(&manifest_path)) else {
            return Err(format!("the runtime library catalog is missing; {}", REPAIR));
        };

        let manifest: serde_json::Value = serde_json::from_str(&manifest).map_err(|_| format!("the runtime library catalog manifest is not JSON; {}", REPAIR))?;
        let text = |name: &str| manifest.get(name).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let listed: Vec<InputFile> = manifest
            .get("inputs")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .map(|i| InputFile {
                        path: i.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        sha256: i.get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if manifest.get("schema").and_then(|v| v.as_i64()) != Some(Self::SCHEMA as i64) || text("inputSha256") != fingerprint || listed != inputs {
            let changed: Vec<&str> = inputs
                .iter()
                .filter(|i| !listed.contains(i))
                .map(|i| i.path.as_str())
                .chain(listed.iter().filter(|l| !inputs.contains(l)).map(|l| l.path.as_str()))
                .take(5)
                .collect();
            return Err(format!("the runtime library catalog is stale ({}); {}", changed.join(", "), REPAIR));
        }

        let artifact = text("artifactSha256");
        if artifact != sha256(&bytes) {
            return Err(format!("the runtime library catalog does not match its manifest; {}", REPAIR));
        }

        let library = text("librarySha256");
        if std::fs::read_to_string(sibling(output, "fingerprint")).ok().map(|t| lf(&t)) != Some(format!("{}\n", library)) {
            return Err(format!("the runtime library source fingerprint does not match its manifest; {}", REPAIR));
        }

        if std::fs::read_to_string(sibling(output, "sha256")).ok().map(|t| lf(&t)) != Some(Self::inventory(root, output, &inputs, &artifact, &library)) {
            return Err(format!("the runtime library catalog hash inventory does not match its manifest; {}", REPAIR));
        }

        Ok(format!("runtime library catalog is current: {}", artifact))
    }

    /// Reads the catalog from a runtime folder, checking it against the hash inventory beside it (what the C# build
    /// checks of the catalog it embeds).
    pub fn read_catalog(runtime_folder: &Path) -> Result<Vec<u8>, String> {
        let path = runtime_folder.join(Self::CATALOG);
        let bytes = std::fs::read(&path).map_err(|_| {
            format!("the runtime's standard-library metadata is missing ({}); regenerate it with aslc --library-metadata", path.display())
        })?;
        Self::check_listed(runtime_folder, Self::CATALOG, &bytes)?;
        Ok(bytes)
    }

    /// Reads the library's source fingerprint from a runtime folder, checked against the hash inventory beside it.
    pub fn read_fingerprint(runtime_folder: &Path) -> Result<String, String> {
        let path = runtime_folder.join(Self::FINGERPRINT);
        let bytes = std::fs::read(&path).map_err(|_| {
            format!("the runtime's standard-library fingerprint is missing ({}); regenerate the library metadata", path.display())
        })?;
        Self::check_listed(runtime_folder, Self::FINGERPRINT, &bytes)?;
        let fingerprint = String::from_utf8_lossy(&bytes).trim().to_string();
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
            return Err("the runtime's standard-library fingerprint is invalid".to_string());
        }

        Ok(fingerprint)
    }

    // Whether a file's bytes are what the inventory lists for it
    fn check_listed(runtime_folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
        let inventory = std::fs::read_to_string(runtime_folder.join(Self::INVENTORY))
            .map_err(|_| "the runtime's standard-library hash inventory is missing; regenerate the library metadata".to_string())?;
        let suffix = format!("Runtime/{}", name);
        for line in inventory.lines() {
            if line.len() < 67 || line.as_bytes()[64] != b' ' || line.as_bytes()[65] != b' ' {
                return Err("the runtime's standard-library hash inventory is invalid; regenerate the library metadata".to_string());
            }

            if line[66..].ends_with(&suffix) {
                return if line[..64].eq_ignore_ascii_case(&content_sha256(bytes)) {
                    Ok(())
                } else {
                    Err(format!("the runtime's standard-library {} is modified or stale; regenerate the library metadata", name))
                };
            }
        }

        Err(format!("the runtime's standard-library hash inventory does not list {}; regenerate the library metadata", name))
    }

    // The manifest, as the C# generator writes it (indented JSON, camelCase, a newline at the end)
    fn manifest(fingerprint: &str, artifact: &str, library: &str, inputs: &[InputFile]) -> String {
        let quote = |text: &str| serde_json::to_string(text).unwrap_or_default();
        let mut json = String::new();
        let _ = writeln!(json, "{{");
        let _ = writeln!(json, "  \"schema\": {},", Self::SCHEMA);
        let _ = writeln!(json, "  \"inputSha256\": {},", quote(fingerprint));
        let _ = writeln!(json, "  \"artifactSha256\": {},", quote(artifact));
        let _ = writeln!(json, "  \"librarySha256\": {},", quote(library));
        let _ = writeln!(json, "  \"aslxVersion\": {},", ASLXFormat::VERSION);
        let _ = writeln!(json, "  \"compilerVersion\": {},", quote(ASLXFormat::COMPILER_VERSION));
        let _ = writeln!(json, "  \"inputs\": [");
        for (i, input) in inputs.iter().enumerate() {
            let _ = writeln!(json, "    {{");
            let _ = writeln!(json, "      \"path\": {},", quote(&input.path));
            let _ = writeln!(json, "      \"sha256\": {}", quote(&input.sha256));
            let _ = writeln!(json, "    }}{}", if i + 1 < inputs.len() { "," } else { "" });
        }

        let _ = writeln!(json, "  ]");
        let _ = writeln!(json, "}}");
        json
    }

    // Every input, the catalog and the fingerprint file, each `HASH  path`, sorted by path
    fn inventory(root: &Path, output: &Path, inputs: &[InputFile], artifact: &str, library: &str) -> String {
        let mut all: Vec<InputFile> = inputs.to_vec();
        all.push(InputFile { path: relative(root, output), sha256: artifact.to_string() });
        all.push(InputFile { path: relative(root, &sibling(output, "fingerprint")), sha256: sha256(format!("{}\n", library).as_bytes()) });
        all.sort_by(|a, b| ordinal(&a.path, &b.path));
        let mut text = String::new();
        for input in all {
            let _ = writeln!(text, "{}  {}", input.sha256.to_uppercase(), input.path);
        }

        text
    }
}

// Every `.asl` under a folder
fn walk(at: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else if path.extension().is_some_and(|e| e == "asl") {
            found.push(path);
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

// A file beside the catalog, named as it is with another extension (C#'s Path.ChangeExtension)
fn sibling(output: &Path, extension: &str) -> PathBuf {
    output.with_extension(extension)
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

// A file's hash as an input: a text's with its line ends as LF, so a checkout that writes CRLF (git's autocrlf on
// Windows) hashes as one that writes LF; anything with a zero byte (the catalog) as it is
fn content_sha256(bytes: &[u8]) -> String {
    if bytes.contains(&0) {
        return sha256(bytes);
    }

    let mut text = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            text.push(b);
        }
    }

    sha256(&text)
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn unhex(text: &str) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap_or(0);
    }

    bytes
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }

    std::fs::write(path, bytes).map_err(|e| format!("{} cannot be written: {}", path.display(), e))
}
