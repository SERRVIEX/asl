//! A project file, `asl.json`, what a folder's programs are compiled with
//! besides their own files, the way their host compiles them. The nearest one in a program's folder or above it
//! counts; aslc reads it as more `-I` folders.
//!
//! ```json
//! {
//!     // the host's API (its module Game of extern declarations) and the modules other programs make
//!     "include": ["../scripts/API", "scripting/include/*.d.asl"]
//! }
//! ```
//!
//! Each `include` entry is relative to the file (or absolute): a folder (every .asl under it), one file, or a folder
//! with a file pattern last (`*.d.asl`). Comments (`//`, `/* */`) are allowed; other keys are not read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A read `asl.json`.
pub struct ASLProjectFile {
    /// The asl.json itself.
    pub path: PathBuf,
    /// Its folder: what the entries are relative to.
    pub folder: PathBuf,
    /// The `include` entries, as written.
    pub include: Vec<String>,
}

impl ASLProjectFile {
    /// The file's name.
    pub const FILE_NAME: &'static str = "asl.json";

    /// The nearest asl.json in `folder` or a folder above it: `Ok(None)` when there is none, `Err` when the nearest
    /// one is not a valid project file.
    pub fn find(folder: &Path) -> Result<Option<ASLProjectFile>, String> {
        let start = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        let mut dir = Some(start.as_path());
        while let Some(at) = dir {
            let path = at.join(Self::FILE_NAME);
            if path.is_file() {
                return Self::read(&path).map(Some);
            }

            dir = at.parent();
        }

        Ok(None)
    }

    /// Reads one project file.
    pub fn read(path: &Path) -> Result<ASLProjectFile, String> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let value: serde_json::Value = serde_json::from_str(&without_comments(&text)).map_err(|e| format!("{}: {}", path.display(), e))?;
        let Some(object) = value.as_object() else { return Err(format!("{}: not a JSON object", path.display())) };
        let mut include = Vec::new();
        if let Some(list) = object.get("include") {
            let Some(list) = list.as_array() else { return Err(format!("{}: \"include\" is not a list", path.display())) };
            for entry in list {
                match entry.as_str() {
                    Some(text) if !text.trim().is_empty() => include.push(text.to_string()),
                    _ => return Err(format!("{}: an \"include\" entry is not a path", path.display())),
                }
            }
        }

        let folder = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        Ok(ASLProjectFile { path, folder, include })
    }

    /// Every .asl file the entries name, each once, in the entries' order (sorted within an entry): its full path and
    /// its name inside its entry (the path below the entry's folder, with '/'; a file entry: its file name). A
    /// module's made declarations (`Name.d.asl` files declaring a module in `declared`) are left out. An entry that
    /// names nothing is skipped (`missing` lists them).
    pub fn files(&self, declared: &HashSet<String>) -> Vec<(PathBuf, String)> {
        let mut files = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for entry in &self.include {
            let (folder, pattern, single) = self.resolve(entry);
            let mut found: Vec<PathBuf> = Vec::new();
            match &single {
                Some(file) => found.push(file.clone()),
                None => {
                    walk(&folder, &pattern, &mut found);
                    found.sort_by(|a, b| a.to_string_lossy().as_bytes().cmp(b.to_string_lossy().as_bytes()));
                }
            }

            for file in found {
                let full = std::path::absolute(&file).unwrap_or(file);
                let text = full.to_string_lossy().into_owned();
                if !text.to_ascii_lowercase().ends_with(".asl") || !seen.insert(key(&text)) {
                    continue;
                }

                if text.to_ascii_lowercase().ends_with(".d.asl") {
                    if let Some(module) = std::fs::read_to_string(&full).ok().and_then(|t| module_name(&t)) {
                        if declared.contains(&module) {
                            continue;
                        }
                    }
                }

                let name = match &single {
                    Some(_) => full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    None => {
                        let relative = full.strip_prefix(&folder).unwrap_or(&full);
                        relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
                    }
                };
                files.push((full, name));
            }
        }

        files
    }

    /// The entries that name no file or folder (each as written).
    pub fn missing(&self) -> Vec<String> {
        self.include
            .iter()
            .filter(|entry| {
                let (folder, _, single) = self.resolve(entry);
                single.is_none() && !folder.is_dir()
            })
            .cloned()
            .collect()
    }

    // An entry: a file (single), or a folder and the pattern its files match
    fn resolve(&self, entry: &str) -> (PathBuf, String, Option<PathBuf>) {
        let joined = self.folder.join(entry);
        let full = normalize(&std::path::absolute(&joined).unwrap_or(joined));
        if full.is_file() {
            let folder = full.parent().map(Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
            return (folder, String::new(), Some(full));
        }

        let last = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if last.contains('*') || last.contains('?') {
            let folder = full.parent().map(Path::to_path_buf).unwrap_or_else(|| self.folder.clone());
            return (folder, last, None);
        }

        (full, "*.asl".to_string(), None)
    }
}

/// The module a source declares (`module Name` before anything else, comments aside); `None` for a script.
pub fn module_name(text: &str) -> Option<String> {
    let mut block = false;
    for raw in text.split('\n') {
        let mut line = raw.trim();
        if block {
            let Some(end) = line.find("*/") else { continue };
            block = false;
            line = line[end + 2..].trim();
        }

        if line.starts_with("/*") {
            match line[2..].find("*/") {
                Some(end) => line = line[end + 4..].trim(),
                None => {
                    block = true;
                    continue;
                }
            }
        }

        if line.is_empty() || line.starts_with("//") {
            continue;
        }

        let rest = line.strip_prefix("module ")?;
        let name = rest.trim();
        let stop = name.find([' ', '{', ';', '\t', '\r']).unwrap_or(name.len());
        return Some(name[..stop].to_string());
    }

    None
}

// The JSON with its comments blanked (strings kept as they are)
fn without_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\\' && i + 1 < bytes.len() {
                out.push_str(&text[i..i + 2]);
                i += 2;
                continue;
            }

            if c == b'"' {
                in_string = false;
            }
        } else if c == b'"' {
            in_string = true;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }

            continue;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }

            i += 2;
            continue;
        }

        let len = text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&text[i..i + len]);
        i += len;
    }

    out
}

// Every file under a folder whose name matches the pattern (`*` any run, `?` one letter)
fn walk(folder: &Path, pattern: &str, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, pattern, files);
        } else if path.file_name().is_some_and(|n| matches(pattern.as_bytes(), n.to_string_lossy().as_bytes())) {
            files.push(path);
        }
    }
}

fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => matches(&pattern[1..], name) || (!name.is_empty() && matches(pattern, &name[1..])),
        (Some(b'?'), Some(_)) => matches(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) if p.eq_ignore_ascii_case(n) => matches(&pattern[1..], &name[1..]),
        _ => false,
    }
}

// `a/b/../c` as `a/c` (std::path::absolute keeps `..`)
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }

    out
}

// A path's identity for "each once" (case-blind on Windows)
fn key(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asl-project-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_nearest_project_file_brings_in_folders_files_and_patterns() {
        let root = temp("include");
        std::fs::create_dir_all(root.join("api")).unwrap();
        std::fs::create_dir_all(root.join("mods/include")).unwrap();
        std::fs::create_dir_all(root.join("mods/plugins/deep")).unwrap();
        std::fs::write(root.join("api/Core.asl"), "module Game { }").unwrap();
        std::fs::write(root.join("api/Players.asl"), "module Game { }").unwrap();
        std::fs::write(root.join("mods/include/Scores.d.asl"), "// made\nmodule Scores { }").unwrap();
        std::fs::write(root.join("mods/include/Other.d.asl"), "module Other { }").unwrap();
        std::fs::write(root.join("mods/include/scores.asl"), "module Scores { }").unwrap();
        std::fs::write(root.join("mods/asl.json"), "{\n  // the host\n  \"include\": [\"../api\", \"include/*.d.asl\" /* made */]\n}").unwrap();

        let project = ASLProjectFile::find(&root.join("mods/plugins/deep")).unwrap().unwrap();
        assert_eq!(project.include, vec!["../api", "include/*.d.asl"]);
        let names: Vec<String> = project.files(&HashSet::new()).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, vec!["Core.asl", "Players.asl", "Other.d.asl", "Scores.d.asl"]);

        let declared: HashSet<String> = ["Scores".to_string()].into_iter().collect();
        let names: Vec<String> = project.files(&declared).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, vec!["Core.asl", "Players.asl", "Other.d.asl"]);
        assert!(project.missing().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_bad_project_file_is_an_error_and_none_is_none() {
        let root = temp("bad");
        assert!(ASLProjectFile::find(&root).is_ok());
        std::fs::write(root.join("asl.json"), "{ \"include\": \"api\" }").unwrap();
        assert!(ASLProjectFile::find(&root).is_err());
        std::fs::write(root.join("asl.json"), "{ \"include\": [\"nowhere\"] }").unwrap();
        assert_eq!(ASLProjectFile::find(&root).unwrap().unwrap().missing(), vec!["nowhere"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_module_a_source_declares() {
        assert_eq!(module_name("// a\n/* b\n c */\nmodule Game.Shop {"), Some("Game.Shop".to_string()));
        assert_eq!(module_name("const x = 1;"), None);
    }
}
