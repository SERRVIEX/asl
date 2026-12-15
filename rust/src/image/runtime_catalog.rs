//! The library's verified metadata, made into lasting runtime symbols only
//! as its types are needed.
//!
//! The C# catalog is shared by the process's threads under a lock; here, like the library compiled from source, it is
//! the thread's own (its symbols are `Rc`s).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};

use super::codec::{ASLXException, ASLXResult};
use super::compact_metadata::ASLXCompactMetadata;
use super::file::*;
use super::linker::ASLXLinker;
use crate::semantics::compilation::{Compilation, RuntimeTypeLookup};
use crate::semantics::symbol::{Symbol, TypeSymbol};
use crate::source::SourceFile;

/// Verified library metadata, its types made into symbols as they are first looked up.
#[derive(Clone)]
pub struct ASLXRuntimeCatalog(Rc<CatalogState>);

struct CatalogState {
    metadata: Rc<ASLXCompactMetadata>,
    linker: RefCell<ASLXLinker<'static>>,
    compilation: Compilation,
    types: HashMap<(String, String, i32), usize>,
    ready: RefCell<Vec<bool>>,
    ready_types: RefCell<Vec<bool>>,
    imports: usize,
    failure: RefCell<Option<ASLXException>>,
    materialized: Cell<usize>,
}

impl ASLXRuntimeCatalog {
    /// A catalog over verified metadata: its modules made, and the runtime's exception classes (a fault may make one
    /// with no `new` in the bytecode for it, so they are there before Forge builds its exception and cast tables).
    pub fn new(metadata: ASLXCompactMetadata) -> ASLXResult<ASLXRuntimeCatalog> {
        let metadata = Rc::new(metadata);
        let file = metadata.file().clone();
        if file.flags & ASLXFormat::FLAG_NO_STANDARD_LIBRARY == 0 || !file.functions.is_empty() {
            return Err(ASLXException::one("the runtime's standard-library catalog must contain only self-contained metadata"));
        }

        let imports = file.imports.len();
        let count = metadata.definition_count();
        let mut ready = vec![false; count];
        let mut modules: Vec<(usize, String)> = Vec::new();
        for j in 0..count {
            let (kind, name, ..) = metadata.definition_header(j);
            if kind == ASLXDefinition::MODULE_KIND {
                modules.push((imports + j, name.to_string()));
            }
        }

        let module_indices: Vec<usize> = modules.iter().map(|(index, _)| *index).collect();
        let linker = ASLXLinker::create_catalog(metadata.clone(), &module_indices)?;
        for index in &module_indices {
            ready[index - imports] = true;
        }

        let module_names: HashMap<usize, &str> = modules.iter().map(|(index, name)| (*index, name.as_str())).collect();
        let mut types: HashMap<(String, String, i32), usize> = HashMap::new();
        let mut exceptions = Vec::new();
        for j in 0..count {
            let (kind, name, container, own_arity, file_number) = metadata.definition_header(j);
            if kind != ASLXDefinition::TYPE_KIND || container < 0 {
                continue;
            }

            let Some(&module) = module_names.get(&(container as usize)) else { continue };
            let index = imports + j;
            types.entry((module.to_string(), name.to_string(), own_arity)).or_insert(index);

            // ModuleSymbol::find prefers a non-generic type, else the first declared
            let any = (module.to_string(), name.to_string(), -1);
            if own_arity == 0 || !types.contains_key(&any) {
                types.insert(any, index);
            }

            if module == "System" && file.file_name(file_number) == Some("Exception.asl") {
                exceptions.push(index);
            }
        }

        let compilation = linker.catalog_compilation().clone();
        let type_count = metadata.type_count();
        let state = Rc::new(CatalogState {
            metadata,
            linker: RefCell::new(linker),
            compilation: compilation.clone(),
            types,
            ready: RefCell::new(ready),
            ready_types: RefCell::new(vec![false; type_count]),
            imports,
            failure: RefCell::new(None),
            materialized: Cell::new(module_indices.len()),
        });
        // The lookup holds the catalog weakly: the catalog holds the compilation, not the other way round
        let weak: Weak<CatalogState> = Rc::downgrade(&state);
        let lookup: RuntimeTypeLookup = Rc::new(move |module: &str, name: &str, arity: i32| {
            weak.upgrade().and_then(|state| ASLXRuntimeCatalog(state).find(module, name, arity))
        });
        *compilation.runtime_type_lookup.borrow_mut() = Some(lookup);
        let catalog = ASLXRuntimeCatalog(state);
        catalog.materialize(&exceptions)?;
        Ok(catalog)
    }

    /// The library's compilation: its modules, and whichever of its types are made.
    pub fn compilation(&self) -> Compilation {
        self.0.compilation.clone()
    }

    /// How many definitions the catalog has.
    pub fn definition_count(&self) -> usize {
        self.0.metadata.definition_count()
    }

    /// How many of them are made into symbols so far.
    pub fn materialized_definition_count(&self) -> usize {
        self.0.materialized.get()
    }

    /// A library type by module, name and arity (-1 for any), made with all it needs the first time.
    ///
    /// A batch that failed to be made fails every later lookup the same way (a panic, which a load turns into the
    /// file not loading): its symbols may be half filled and are never handed out.
    pub fn find(&self, module: &str, name: &str, arity: i32) -> Option<TypeSymbol> {
        let state = &self.0;
        if let Some(failure) = state.failure.borrow().as_ref() {
            panic!("the standard-library catalog could not be made: {}", failure.message());
        }

        let index = state
            .types
            .get(&(module.to_string(), name.to_string(), arity))
            .or_else(|| state.types.get(&(module.to_string(), name.to_string(), -1)))
            .copied()?;
        if !state.ready.borrow()[index - state.imports] {
            if let Err(failure) = self.materialize(&[index]) {
                panic!("the standard-library catalog could not be made: {}", failure.message());
            }
        }

        match state.linker.borrow().catalog_symbol(index) {
            Some(Symbol::Type(r#type)) => Some(r#type),
            _ => None,
        }
    }

    /// Whether a file is one this catalog's symbols name (the very one: another of the same name is not).
    pub fn owns(&self, file: &Rc<SourceFile>) -> bool {
        self.0.linker.borrow().owns_catalog_file(file)
    }

    // Closes every dependency of a batch (signatures, layouts, members, nested types) before any of it is handed out,
    // so a type is always whole: its members in their declared order, its overloads numbered, its slots laid out
    fn materialize(&self, roots: &[usize]) -> ASLXResult<()> {
        let state = &self.0;
        let mut symbols: HashSet<usize> = HashSet::new();
        let mut types: HashSet<usize> = HashSet::new();
        let mut pending_symbols: VecDeque<usize> = VecDeque::new();
        let mut pending_types: VecDeque<usize> = VecDeque::new();
        {
            let ready = state.ready.borrow();
            let ready_types = state.ready_types.borrow();
            let imports = state.imports as i64;
            let symbol = |index: i32, symbols: &mut HashSet<usize>, pending: &mut VecDeque<usize>| {
                let index = index as i64;
                if index >= imports && !ready[(index - imports) as usize] && symbols.insert(index as usize) {
                    pending.push_back(index as usize);
                }
            };
            let r#type = |index: i32, types: &mut HashSet<usize>, pending: &mut VecDeque<usize>| {
                if index >= 0 && !ready_types[index as usize] && types.insert(index as usize) {
                    pending.push_back(index as usize);
                }
            };

            for &root in roots {
                symbol(root as i32, &mut symbols, &mut pending_symbols);
            }

            while !pending_symbols.is_empty() || !pending_types.is_empty() {
                while let Some(index) = pending_symbols.pop_front() {
                    let d = state.metadata.definition(index - state.imports);
                    let (s, ps) = (&mut symbols, &mut pending_symbols);
                    symbol(d.container, s, ps);
                    symbol(d.instantiated_from, s, ps);
                    for &value in d.type_parameters.iter().chain(&d.members).chain(&d.parameters) {
                        symbol(value, s, ps);
                    }

                    let (t, pt) = (&mut types, &mut pending_types);
                    for &value in d.type_arguments.iter().chain(&d.interfaces).chain(&d.interface_constraints) {
                        r#type(value, t, pt);
                    }

                    for value in [d.constructed_self, d.base_type, d.backing_type, d.base_constraint, d.r#type, d.group_props, d.return_type] {
                        r#type(value, t, pt);
                    }
                }

                while let Some(index) = pending_types.pop_front() {
                    let t = state.metadata.r#type(index);
                    symbol(t.symbol, &mut symbols, &mut pending_symbols);
                    r#type(t.element, &mut types, &mut pending_types);
                    r#type(t.second, &mut types, &mut pending_types);
                    for &value in &t.types {
                        r#type(value, &mut types, &mut pending_types);
                    }
                }
            }
        }

        if symbols.is_empty() {
            return Ok(());
        }

        // In the order the file has them, as the whole linker makes them. The decoded records are only for the
        // moment: what stays is the packed catalog and the symbols this thread actually needs
        let mut ordered: Vec<usize> = symbols.into_iter().collect();
        ordered.sort_unstable();
        let mut type_order: Vec<usize> = types.into_iter().collect();
        type_order.sort_unstable();
        let made = state.linker.borrow_mut().materialize_catalog(&ordered, &type_order);
        if let Err(failure) = made {
            // The linker may have filled part of the batch: never tried again, so no later lookup sees a type half made
            *state.failure.borrow_mut() = Some(failure.clone());
            return Err(failure);
        }

        let mut ready = state.ready.borrow_mut();
        for &index in &ordered {
            ready[index - state.imports] = true;
        }

        let mut ready_types = state.ready_types.borrow_mut();
        for &index in &type_order {
            ready_types[index] = true;
        }

        state.materialized.set(state.materialized.get() + ordered.len());
        Ok(())
    }
}
