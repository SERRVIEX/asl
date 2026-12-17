//! The C# `Tests/Unit/ProjectFileTests.cs`: the project file, asl.json. The nearest one up the folders, its include
//! entries (a folder, a file, a folder and a pattern), made declarations left out where the module's source is in the
//! program.

mod support;

use std::collections::HashSet;
use std::fmt::Debug;
use std::path::PathBuf;

use asl::scripting::asl_project_file::{module_name, ASLProjectFile};
use support::*;

// A folder of the test's own, gone after it
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("asl-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Folder(root)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn find(&self, relative: &str) -> Result<ASLProjectFile, String> {
        ASLProjectFile::find(&self.0.join(relative))?.ok_or_else(|| "no project file found".to_string())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn same<T: PartialEq<U> + Debug, U: Debug>(got: T, expected: U) -> Result<(), String> {
    if got == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {got:?}"))
    }
}

fn names(project: &ASLProjectFile, declared: &[&str]) -> Vec<String> {
    let declared: HashSet<String> = declared.iter().map(|name| name.to_string()).collect();
    project.files(&declared).into_iter().map(|(_, name)| name).collect()
}

fn project_fact(method: &str, body: fn() -> Result<(), String>) {
    fact(&format!("ASL.Tests.Unit.ProjectFileTests.{method}"), body);
}

#[test]
fn the_nearest_project_file_brings_in_folders_files_and_patterns() {
    project_fact("TheNearestProjectFileBringsInFoldersFilesAndPatterns", || {
        let root = Folder::new("include");
        root.write("api/Core.asl", "module Game { }");
        root.write("api/Players.asl", "module Game { }");
        root.write("mods/include/Scores.d.asl", "// made\nmodule Scores { }");
        root.write("mods/include/Other.d.asl", "module Other { }");
        root.write("mods/include/scores.asl", "module Scores { }");
        root.write("mods/asl.json", "{\n  // the host\n  \"include\": [\"../api\", \"include/*.d.asl\" /* made */]\n}");
        std::fs::create_dir_all(root.0.join("mods/plugins/deep")).unwrap();

        let project = root.find("mods/plugins/deep")?;
        same(&project.include, &vec!["../api", "include/*.d.asl"])?;
        same(names(&project, &[]), ["Core.asl", "Players.asl", "Other.d.asl", "Scores.d.asl"])?;
        same(names(&project, &["Scores"]), ["Core.asl", "Players.asl", "Other.d.asl"])?;
        same(project.missing().len(), 0)
    });
}

#[test]
fn a_bad_project_file_is_an_error_and_none_is_none() {
    project_fact("ABadProjectFileIsAnErrorAndNoneIsNone", || {
        let root = Folder::new("bad");
        let found = ASLProjectFile::find(&root.0)?;
        same(found.is_some_and(|project| project.path.starts_with(&root.0)), false)?;
        root.write("asl.json", r#"{ "include": "api" }"#);
        same(ASLProjectFile::find(&root.0).is_err(), true)?;
        root.write("asl.json", r#"{ "include": ["nowhere"] }"#);
        same(root.find("")?.missing(), ["nowhere"])
    });
}

#[test]
fn the_module_a_source_declares() {
    project_fact("TheModuleASourceDeclares", || {
        same(module_name("// a\n/* b\n c */\nmodule Game.Shop {").as_deref(), Some("Game.Shop"))?;
        same(module_name("const x = 1;"), None::<String>)
    });
}

#[test]
fn a_program_compiles_with_what_its_project_file_brings_in() {
    project_fact("AProgramCompilesWithWhatItsProjectFileBringsIn", || {
        let root = Folder::new("program");
        root.write("api/Core.asl", "module Game\n{\n    public function twice(n: int): int { return n * 2; }\n}");
        root.write("mods/asl.json", r#"{ "include": ["../api"] }"#);
        let files = root.find("mods")?.files(&HashSet::new());
        let sources: Vec<(String, String)> = files.into_iter().map(|(path, name)| (name, std::fs::read_to_string(path).unwrap())).collect();
        let sources: Vec<(&str, &str)> = sources.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        expect(Some("42"), answer("import { twice } from Game;\nreturn twice(21);", options("program.asl", &sources)))
    });
}
