//! The C# `Tests/Library` tables, read from its files: the standard library and React, each table of named cases and
//! each row of `[InlineData]`, run on the Rust runtime, each counted for its C# test method. Their `[Fact]`s are in
//! `library_ui.rs`.

mod support;

use support::cases::*;
use support::cs::CsFile;
use support::*;

const LIBRARY: &str = "ASL.Tests.Library";

fn plain_cases(file: &CsFile, dict: &str) -> Vec<(String, Case)> {
    file.dict(dict)
        .iter()
        .map(|(name, items)| (name.clone(), Case::Plain { source: items[1].str().to_string(), expected: items[0].shown() }))
        .collect()
}

#[test]
fn array_method_tests() {
    let file = CsFile::load("Library/ArrayMethodTests.cs");
    run_table(&format!("{LIBRARY}.ArrayMethodTests.EachCaseGivesWhatTypeScriptGives"), plain_cases(&file, "Cases"), check);
}

#[test]
fn collection_tests() {
    let file = CsFile::load("Library/CollectionTests.cs");
    run_table(&format!("{LIBRARY}.CollectionTests.EachCaseGivesItsAnswer"), settled(&file, "Cases", "", &[]), check);
}

#[test]
fn collection_mistakes() {
    let file = CsFile::load("Library/CollectionTests.cs");
    run_table(&format!("{LIBRARY}.CollectionTests.EachMistakeIsACompileErrorSayingWhat"), errors(&file, "Errors", ""), check);
}

#[test]
fn library_tests() {
    let file = CsFile::load("Library/LibraryTests.cs");
    let prelude = file.konst("Prelude").to_string();
    run_table(&format!("{LIBRARY}.LibraryTests.EachCaseGivesItsAnswer"), settled(&file, "Cases", &prelude, &[]), check);
}

#[test]
fn props_tests() {
    let file = CsFile::load("Library/PropsTests.cs");
    run_table(&format!("{LIBRARY}.PropsTests.ComponentPropsGiveTheirAnswer"), plain_cases(&file, "Cases"), check);
}

#[test]
fn delegate_checks_survive_recycled_type_ids() {
    let file = CsFile::load("Library/PropsTests.cs");
    let case = plain_cases(&file, "Cases")
        .into_iter()
        .find(|(name, _)| name == "p07_a_handler_union_takes_the_member_it_fits")
        .expect("handler union case");
    run_table(&format!("{LIBRARY}.PropsTests.DelegateChecksSurviveRecycledTypeIds"), vec![case], |name, case| {
        // Dispose a module with many types so the next module has to reuse vacant slots.
        let warmup: String = (0..256)
            .map(|i| format!("class C{i} {{ public x = 2; }} const a{i} = new C{i}();\n"))
            .collect();
        let previous = forge(&warmup, options("warmup.asl", &[]))?;
        run_plain(&previous)?;
        previous.dispose();
        drop(previous);
        check(name, case)
    });
}

#[test]
fn props_mistakes() {
    let file = CsFile::load("Library/PropsTests.cs");
    let rows: Vec<(String, (String, String))> = file
        .rows("ObjectTypesAndSpreadsReportTheirMistakes")
        .into_iter()
        .enumerate()
        .map(|(i, row)| (format!("#{i}"), (format!("{}return 0;", row[0].str()), row[1].str().to_string())))
        .collect();
    run_table(&format!("{LIBRARY}.PropsTests.ObjectTypesAndSpreadsReportTheirMistakes"), rows, |_, (source, says)| {
        // `ASLScript.Forge(source + "return 0;")`: no options
        runtime_catalog_bootstrap();
        match <dyn asl::scripting::asl_script::ASLScript>::forge(source, None) {
            Ok(_) => Err(format!("compiled, expected an error saying {says:?}")),
            Err(e) if e.to_string().contains(says.as_str()) => Ok(()),
            Err(e) => Err(format!("expected an error saying {says:?}, got: {e}")),
        }
    });
}

#[test]
fn ui_tests() {
    let file = CsFile::load("Library/UITests.cs");
    let prelude = file.konst("Prelude").to_string();
    run_table(&format!("{LIBRARY}.UITests.EachCaseGivesItsAnswer"), settled(&file, "Cases", &prelude, &[]), check);
}

// ---- the C# `RuntimeLibraryTests`: compiled files linked against the library's metadata catalog --------------------
//
// Each Rust test runs on a thread of its own, and the library is the thread's: every test starts with neither the
// sources read, nor the compiler's library, nor the catalog loaded (what the C# checks in a fresh process).

use std::rc::Rc;

use asl::image::library_metadata::LibraryMetadata;
use asl::image::{ASLXCache, ASLX};
use asl::scripting::asl_script::ASLScript;
use asl::scripting::standard_library::StandardLibrary;
use asl::semantics::compilation::Compilation;
use asl::semantics::symbol::TypeSymbol;
use asl::source::SourceFile;

fn image(source: &str, file_name: &str) -> Vec<u8> {
    ASLX::compile(source, Some(&options(file_name, &[]))).unwrap_or_else(|e| panic!("does not compile: {}", e)).bytes
}

fn loaded(bytes: &[u8]) -> Rc<dyn ASLScript> {
    <dyn ASLScript>::load(bytes, None).unwrap_or_else(|e| panic!("does not load: {}", e))
}

fn called(script: &Rc<dyn ASLScript>, name: &str) -> String {
    script.call(name, &[]).map(|v| v.map(|v| show(&v)).unwrap_or_default()).unwrap_or_else(|e| panic!("{} threw: {}", name, e.message()))
}

fn ran(script: &Rc<dyn ASLScript>) -> String {
    run_plain(script).unwrap_or_else(|e| panic!("it threw: {}", e)).unwrap_or_default()
}

// Counted for the C# `RuntimeLibraryTests.ImageMetadataDoesNotInitializeTheSourceCompiler`, on a thread of its own (a fresh library)
#[test]
fn image_metadata_does_not_initialize_the_source_compiler() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.ImageMetadataDoesNotInitializeTheSourceCompiler", || {
        image_metadata_does_not_initialize_the_source_compiler_body();
        Ok(())
    });
}

fn image_metadata_does_not_initialize_the_source_compiler_body() {
    assert!(!StandardLibrary::are_sources_loaded() && !StandardLibrary::is_compiler_loaded());
    let library = StandardLibrary::runtime();
    assert!(!StandardLibrary::are_sources_loaded());
    assert!(!StandardLibrary::is_compiler_loaded());
    assert!(library.files().is_empty());
    assert!(library.is_from_image());
    assert!(library.bodies().is_empty());
    assert!(library.static_initializers().is_empty());

    let arrays = library.find_type("System.Arrays", -1).expect("System.Arrays");
    let file = arrays.file().expect("its file");
    assert!(file.text().is_empty());
    assert!(StandardLibrary::owns(&file));
    // A file made by hand does not gain the library's privileges by taking its name
    assert!(!StandardLibrary::owns(&Rc::new(SourceFile::new(file.name().to_string(), ""))));
}

// Counted for the C# `RuntimeLibraryTests.CacheFingerprintDoesNotLoadSourcesAndMatchesTheSourceContract`, on a thread of its own (a fresh library)
#[test]
fn cache_fingerprint_does_not_load_sources_and_matches_the_source_contract() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.CacheFingerprintDoesNotLoadSourcesAndMatchesTheSourceContract", || {
        cache_fingerprint_does_not_load_sources_and_matches_the_source_contract_body();
        Ok(())
    });
}

fn cache_fingerprint_does_not_load_sources_and_matches_the_source_contract_body() {
    let actual = ASLX::library_fingerprint();
    assert!(!StandardLibrary::are_sources_loaded());
    assert!(!StandardLibrary::is_compiler_loaded());
    let mut files = StandardLibrary::files();
    files.sort_by(|a, b| a.name().encode_utf16().cmp(b.name().encode_utf16()));
    let mut hash = sha2::Sha256::default();
    for file in &files {
        sha2::Digest::update(&mut hash, file.name().as_bytes());
        sha2::Digest::update(&mut hash, [0u8]);
        sha2::Digest::update(&mut hash, file.text().as_bytes());
        sha2::Digest::update(&mut hash, [0u8]);
    }

    assert_eq!(asl::image::hex(&sha2::Digest::finalize(hash)), actual);
}

// Counted for the C# `RuntimeLibraryTests.ACacheHitRunsAnOlderImageWithoutInitializingTheSourceCompiler`, on a thread of its own (a fresh library)
#[test]
fn a_cache_hit_runs_an_older_image_without_initializing_the_source_compiler() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.ACacheHitRunsAnOlderImageWithoutInitializingTheSourceCompiler", || {
        a_cache_hit_runs_an_older_image_without_initializing_the_source_compiler_body();
        Ok(())
    });
}

fn a_cache_hit_runs_an_older_image_without_initializing_the_source_compiler_body() {
    // An image made before this process (the C# tests' fixtures/README.md): it runs as it is, nothing compiled
    let image = std::fs::read(support::cs::tests_dir().join("fixtures").join("empty.aslx")).expect("the fixture");
    let folder = std::env::temp_dir().join(format!("asl-runtime-cache-{}", std::process::id()));
    let cache = Rc::new(ASLXCache::new(&folder));
    let key = ASLX::source_hash("empty", &[Rc::new(SourceFile::new("empty.asl", "return 0;"))], &[], false, true);
    // Keyed again for this build: the fixture's own source hash changes when the library gains unrelated features
    cache.put(&key, &image);
    let mut options = options("empty.asl", &[]);
    options.cache = Some(cache.clone());
    let script = forge("return 0;", options).expect("it loads from the cache");
    assert_eq!(ran(&script), "0");
    script.dispose();
    assert_eq!(cache.hits(), 1);
    assert_eq!(cache.misses(), 0);
    assert!(!StandardLibrary::are_sources_loaded());
    assert!(!StandardLibrary::is_compiler_loaded());
    let _ = std::fs::remove_dir_all(&folder);
}

// Counted for the C# `RuntimeLibraryTests.CompilingSourceDoesNotReplaceRuntimeSymbolIdentities`, on a thread of its own (a fresh library)
#[test]
fn compiling_source_does_not_replace_runtime_symbol_identities() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.CompilingSourceDoesNotReplaceRuntimeSymbolIdentities", || {
        compiling_source_does_not_replace_runtime_symbol_identities_body();
        Ok(())
    });
}

fn compiling_source_does_not_replace_runtime_symbol_identities_body() {
    let runtime = StandardLibrary::runtime();
    let arrays = runtime.find_type("System.Arrays", -1).unwrap();
    let source_arrays = StandardLibrary::compiled().find_type("System.Arrays", -1).unwrap();
    assert!(source_arrays != arrays);
    assert!(StandardLibrary::runtime().find_type("System.Arrays", -1) == Some(arrays.clone()));
    let signatures = |t: &TypeSymbol| -> Vec<String> {
        t.members_ref().iter().filter_map(|m| m.as_method()).filter(|m| m.instantiated_from().is_none()).map(|m| m.signature()).collect()
    };
    assert_eq!(signatures(&source_arrays), signatures(&arrays));
}

// Counted for the C# `RuntimeLibraryTests.ASourceFirstProcessReusesItsExistingLibrary`, on a thread of its own (a fresh library)
#[test]
fn a_source_first_process_reuses_its_existing_library() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.ASourceFirstProcessReusesItsExistingLibrary", || {
        a_source_first_process_reuses_its_existing_library_body();
        Ok(())
    });
}

fn a_source_first_process_reuses_its_existing_library_body() {
    assert!(StandardLibrary::runtime_if_loaded().is_none());
    let compiler = StandardLibrary::compiled();
    assert!(StandardLibrary::runtime() == compiler);
    assert!(StandardLibrary::runtime_metadata_definition_count().is_none());
}

// Counted for the C# `RuntimeLibraryTests.LiveImagesKeepTheirGenericsWhenOtherScriptsCompileAndDispose`, on a thread of its own (a fresh library)
#[test]
fn live_images_keep_their_generics_when_other_scripts_compile_and_dispose() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.LiveImagesKeepTheirGenericsWhenOtherScriptsCompileAndDispose", || {
        live_images_keep_their_generics_when_other_scripts_compile_and_dispose_body();
        Ok(())
    });
}

fn live_images_keep_their_generics_when_other_scripts_compile_and_dispose_body() {
    let source = r#"
import { List, Map } from System.Collections;
class Item { public n: int; public Item(n: int) { self.n = n; } }
const items = new List<Item>();
items.add(new Item(3)); items.add(new Item(7));
const counts = new Map<string, int>();
counts.set("x", items.count());
public function total(): int
{
    let sum = 0;
    foreach (const item in items) { sum += item.n; }
    const add = (n: int) => n + counts.get("x");
    return add(sum);
}
return total();
"#;
    let image = image(source, "runtime-generics.asl");
    let survivor = loaded(&image);
    assert_eq!(ran(&survivor), "12");
    for _ in 0..3 {
        let peer = loaded(&image);
        assert_eq!(ran(&peer), "12");
        peer.dispose();
        let compiled = forge(source, options("another-runtime-generics.asl", &[])).unwrap();
        assert_eq!(ran(&compiled), "12");
        compiled.dispose();
        assert_eq!(called(&survivor, "total"), "12");
    }

    survivor.dispose();
}

// Counted for the C# `RuntimeLibraryTests.LaterImagesPreserveLiveGenericInterfacesNativeCallsAndNestedDynamicObjects`, on a thread of its own (a fresh library)
#[test]
fn later_images_preserve_live_generic_interfaces_native_calls_and_nested_dynamic_objects() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.LaterImagesPreserveLiveGenericInterfacesNativeCallsAndNestedDynamicObjects", || {
        later_images_preserve_live_generic_interfaces_native_calls_and_nested_dynamic_objects_body();
        Ok(())
    });
}

fn later_images_preserve_live_generic_interfaces_native_calls_and_nested_dynamic_objects_body() {
    // The runtime chosen before anything compiles: an image-first catalog, which compiling the inputs does not swap
    let library = StandardLibrary::runtime();
    let first = image(
        r#"
import { List, IReadOnlyList } from System.Collections;
const items = new List<int>();
items.add(4); items.add(7);
const read: IReadOnlyList<int> = items;
public function total(): int { return read.get(0) + read.get(1); }
return total();
"#,
        "runtime-interface.asl",
    );
    let second = image(
        r#"
import { Animated } from React.Native;
const value: any = new Animated.Value(2.0);
value.setValue(9.0);
public function total(): double { return value.getValue() + Math.sqrt(9.0); }
return total();
"#,
        "runtime-nested-dynamic.asl",
    );
    assert!(library.is_from_image());

    let survivor = loaded(&first);
    assert_eq!(ran(&survivor), "11");
    let list = survivor.compilation().find_type("System.Collections.List", 1).unwrap();
    let list_file = list.file().unwrap();
    {
        let expanding = loaded(&second);
        assert_eq!(ran(&expanding), "12");
        assert!(expanding.compilation().library() == Some(library.clone()));
        assert_eq!(called(&expanding, "total"), "12");
        assert_eq!(called(&survivor, "total"), "11");
        expanding.dispose();
    }

    assert!(survivor.compilation().library() == Some(library.clone()));
    assert!(survivor.context().find_type("System.Collections.List") == Some(list.clone()));
    assert!(Rc::ptr_eq(&list_file, &list.file().unwrap()));
    assert!(StandardLibrary::owns(&list_file));
    assert!(!StandardLibrary::owns(&Rc::new(SourceFile::new(list_file.name().to_string(), ""))));
    assert_eq!(called(&survivor, "total"), "11");
    survivor.dispose();
}

// The C# links images (`ASLScript.Link`) on one thread while another prepares scripts; the Rust library is a thread's
// own, so linking and loading are interleaved on one
// Counted for the C# `RuntimeLibraryTests.LinkingAdditionalImagesCanOverlapScriptPreparation`, on a thread of its own (a fresh library)
#[test]
fn linking_additional_images_can_interleave_with_script_preparation() {
    fact("ASL.Tests.Unit.RuntimeLibraryTests.LinkingAdditionalImagesCanOverlapScriptPreparation", || {
        linking_additional_images_can_interleave_with_script_preparation_body();
        Ok(())
    });
}

fn linking_additional_images_can_interleave_with_script_preparation_body() {
    let library = StandardLibrary::runtime();
    let sources = [
        "import { List } from System.Collections; const a = new List<int>(); a.add(4); return a.get(0);",
        "import { Animated } from React.Native; return new Animated.Value(4.0).getValue();",
        "import { Map } from System.Collections; const m = new Map<string, int>(); m.set(\"v\", 4); return m.get(\"v\");",
    ];
    let images: Vec<Vec<u8>> = sources.iter().enumerate().map(|(i, s)| image(s, &format!("runtime-concurrent-{}.asl", i))).collect();
    for round in 0..4 {
        for image in &images {
            let linked = <dyn ASLScript>::link(image, None).unwrap_or_else(|e| panic!("does not link: {}", e));
            assert!(linked.ready());
            linked.dispose();
        }

        let script = loaded(&images[round % images.len()]);
        let answer: f64 = ran(&script).parse().unwrap();
        assert_eq!(answer, 4.0);
        assert!(script.compilation().library() == Some(library.clone()));
        assert!(script.context().find_type("System.Math").is_some());
        script.dispose();
    }
}

// What the C# build checks every time: the catalog and its files are current with every input they are made from
// (aslc --library-metadata makes them again)
#[test]
fn runtime_catalog_is_current() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Err(why) = LibraryMetadata::check(root, &LibraryMetadata::default_output(root)) {
        panic!("{}", why);
    }
}

#[test]
fn a_compiled_library_and_the_catalog_compile_alike() {
    // Not in the C#: what a script compiled over the source library links to in a catalog-first thread
    let _: Compilation = StandardLibrary::runtime();
    let script = forge("import { List } from System.Collections; const a = new List<int>(); a.add(2); return a.count() + Math.max(1, 3);", options("alike.asl", &[])).unwrap();
    assert_eq!(ran(&script), "4");
    script.dispose();
}
