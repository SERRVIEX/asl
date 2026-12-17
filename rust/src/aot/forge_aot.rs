use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::path::PathBuf;
use std::rc::Rc;

use crate::aot::method::{Known, Method, Names};
use crate::forge::forge_compiled::ForgeCompiled;
use crate::forge::forge_script::ForgeScript;
use crate::scripting::asl_script::ASLScript;

/// Writes the functions of scripts out as host code, to build into a program ahead of time.
///
/// Every function Forge lowers of the scripts becomes one Rust function, with the same frame, heap and calls: compiled
/// code, interpreted code and the host call each other without converting anything. Arithmetic, branches, arrays, fields
/// and calls are written out, with the frame's words kept in Rust locals; anything else is run by the instruction's own
/// handler, the words it may read stored first and the ones used afterwards loaded again.
///
/// The generated module has one function to call, `register`, before any script is made. From then on every function
/// lowered with the same content runs compiled ([`ForgeCompiled`]), in whatever script it is.
///
/// A program has it done by every build with a build script (`asl` among its `build-dependencies` too):
///
/// ```ignore
/// ForgeAOT::build("scripts", &files, |aot| {
///     for file in &files {
///         aot.add(&*<dyn ASLScript>::forge(&std::fs::read_to_string(file).unwrap(), Some(options_of(file)))?);
///     }
///     Ok::<(), ASLScriptError>(())
/// });
/// ```
///
/// and in the program `include!(concat!(env!("OUT_DIR"), "/scripts.rs"));`, then `scripts::register();` at its start.
pub struct ForgeAOT {
    gathered: Rc<RefCell<Gathered>>,
}

/// What [`ForgeAOT::write`] wrote.
pub struct GeneratedCode {
    /// One Rust module, whole.
    pub text: String,

    /// How many functions it has.
    pub functions: usize,
}

#[derive(Default)]
struct Gathered {
    /// The functions gathered, by the hash of their lowering: their places in `methods`.
    seen: HashMap<u128, usize>,
    methods: Vec<Method>,
    names: Names,
}

impl Default for ForgeAOT {
    fn default() -> ForgeAOT {
        ForgeAOT::new()
    }
}

impl ForgeAOT {
    /// Starts gathering: every script made on this thread from here until this is dropped.
    ///
    /// A function is written as it is lowered, before Forge joins the handlers of neighbours: so it begins before the
    /// scripts are made. Nothing compiled may be registered yet in the program that gathers.
    pub fn new() -> ForgeAOT {
        let gathered: Rc<RefCell<Gathered>> = Rc::default();
        let into = gathered.clone();
        ForgeCompiled::gather(Some(Box::new(move |module, callee, count| unsafe {
            if count == 0 {
                return;
            }

            let gathered = &mut *into.borrow_mut();
            let next = gathered.methods.len();
            let at = *gathered.seen.entry(ForgeCompiled::hash(module, callee, count)).or_insert(next);
            if at == next {
                gathered.methods.push(Method::new(module, callee, count));
            }
            let method = &gathered.methods[at];
            let known = Known { name: (at + 1).to_string(), parameters: method.parameters(), quiet: method.is_quiet() };
            gathered.names.insert((*callee).number, known);
        })));
        ForgeAOT { gathered }
    }

    /// What a program's build script calls: every function of the scripts `make` makes, written to
    /// `OUT_DIR/<module>.rs` for the program to `include!`, again whenever one of `files` changes (a folder: anything in it).
    ///
    /// `make` makes the scripts as the program will (the same source, options and host types) and gives each to
    /// [`add`](ForgeAOT::add). An error from it stops the build with what it says.
    ///
    /// A build is for one platform and processor, and has the compiled code of that one alone. The variable
    /// `ASL_SHIPPED_CODE=bytecode` (in the environment or the `[env]` of `.cargo/config.toml`) ships bytecode instead on
    /// every platform, and `ASL_SHIPPED_CODE_WINDOWS`, `_LINUX`, `_MACOS`, `_ANDROID` and `_IOS` say `compiled` or
    /// `bytecode` for a platform of its own.
    pub fn build<E: Display>(module: &str, files: &[PathBuf], make: impl FnOnce(&ForgeAOT) -> Result<(), E> + Send) {
        println!("cargo:rerun-if-changed=build.rs");
        for file in files {
            println!("cargo:rerun-if-changed={}", file.display());
        }

        // The compiler goes as deep as a program nests: a thread with room
        let compiled = Self::ships_compiled();
        let gathering = || {
            let aot = ForgeAOT::new();
            if compiled {
                make(&aot).unwrap_or_else(|why| panic!("{module}: {why}"));
            }
            aot.write(module)
        };
        let code = std::thread::scope(|scope| {
            let thread = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(scope, gathering).expect("a thread");
            thread.join().unwrap_or_else(|why| std::panic::resume_unwind(why))
        });
        let to = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR: called from a build script")).join(format!("{module}.rs"));
        std::fs::write(&to, code.text).unwrap_or_else(|why| panic!("{}: {why}", to.display()));
    }

    // Whether the platform being built for ships its scripts compiled
    fn ships_compiled() -> bool {
        let platform = format!("ASL_SHIPPED_CODE_{}", std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default().to_uppercase());
        let said = [platform.as_str(), "ASL_SHIPPED_CODE"].into_iter().find_map(|name| {
            println!("cargo:rerun-if-env-changed={name}");
            std::env::var(name).ok().map(|value| (name, value))
        });
        match said {
            None => true,
            Some((name, value)) => match value.to_lowercase().as_str() {
                "compiled" => true,
                "bytecode" => false,
                _ => panic!("{name} is \"{value}\": compiled or bytecode"),
            },
        }
    }

    /// Every function of a script, the ones it has not needed yet too.
    pub fn add(&self, script: &dyn ASLScript) {
        if let Some(forge) = script.as_any().downcast_ref::<ForgeScript>() {
            forge.lowered().lower_all(true);
        }
    }

    /// What was gathered, as one Rust module of this name; functions that are the same are written once. It begins again
    /// with nothing.
    pub fn write(&self, module: &str) -> GeneratedCode {
        let gathered = self.gathered.take();
        let count = gathered.methods.len();
        let mut functions: Vec<(usize, u128)> = gathered.seen.into_iter().map(|(hash, at)| (at, hash)).collect();
        functions.sort_unstable();
        let mut registered = String::new();
        for (at, hash) in functions {
            let name = at + 1;
            let parameters = ", i64".repeat(gathered.methods[at].parameters());
            let _ = writeln!(
                registered,
                "    (0x{:X}, 0x{:X}, ForgeBody {{ entry: f{name}, direct: unsafe {{ std::mem::transmute(d{name} as \
                 unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64{parameters}) -> i64) }} }}),",
                (hash >> 64) as u64,
                hash as u64
            );
        }
        let mut methods = String::new();
        for (at, method) in gathered.methods.into_iter().enumerate() {
            method.write(&mut methods, &(at + 1).to_string(), &gathered.names);
        }
        let text = format!(
            "// ASL functions compiled ahead of time (asl::aot::ForgeAOT); not edited by hand\n\
             #[allow(warnings, clippy::all)]\npub mod {module} {{\n\
             use asl::forge::forge_compiled::{{ForgeBody, ForgeCallee, ForgeCompiled, ForgeContext, ForgeInstruction}};\n\n\
             /// Adds these functions to the ones the program has compiled: called once, before any script is made.\n\
             pub fn register() {{\n    ForgeCompiled::register(&FUNCTIONS);\n}}\n\n\
             static FUNCTIONS: [(u64, u64, ForgeBody); {count}] = [\n{registered}];\n\n{methods}}}\n"
        );
        GeneratedCode { text, functions: count }
    }
}

impl Drop for ForgeAOT {
    fn drop(&mut self) {
        ForgeCompiled::gather(None);
    }
}
