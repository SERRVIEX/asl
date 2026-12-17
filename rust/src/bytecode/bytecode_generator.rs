//! The generator is one C# partial class over ten files. The struct (every field of every part) is
//! here; each other `bytecode_generator_*.rs` adds an `impl BytecodeGenerator` block with that file's
//! methods.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use super::bytecode_builder::{BytecodeBuilder, Substitution};
use super::bytecode_generator_dynamic::ByName;
use super::bytecode_generator_finally::FinallyFrame;
use super::bytecode_generator_generics::PendingInstantiation;
use super::bytecode_instruction::{BlockRef, BytecodeInstruction, BytecodeModule, BytecodeOperand, FunctionRef};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::inline::Inline;
use super::op::Op;
use super::optimise::Optimise;
use super::place::Place;
use crate::semantics::bound_tree::{
    AsyncInfo, BoundBlock, BoundCatch, BoundConditionalReceiver, BoundExpression, BoundFor, BoundIf,
    BoundLocalDeclaration, BoundReturn, BoundStatement, BoundSwitch, BoundThrow, BoundTry, BoundWhile, IteratorInfo,
};
use crate::semantics::builtins::Builtins;
use crate::semantics::net_map::{NetMap, NetSet};
use crate::semantics::compilation::Compilation;
use crate::semantics::r#type::{ASLType, TypeKind, TypeSystem};
use crate::semantics::symbol::{
    AggregateKind, FieldSymbol, LocalSymbol, MethodSymbol, ParameterSymbol, Symbol, TypeParameterSymbol, TypeSymbol,
};
use crate::syntax::node::ParameterMode;

/// Bound tree to bytecode, one method at a time.
///
/// This is where the language stops being the language. Everything it has that the bytecode does not
/// is expanded here rather than left for whatever executes it: a compound assignment becomes a load,
/// an operation and a store; a `foreach` becomes a loop over an iterator; a string comparison
/// becomes its own instruction; a short-circuit becomes control flow.
///
/// So the interpreter sees ONE language, and it is the small one — a hundred opcodes with no
/// properties, no iterators and no overloads left in them. Every construct the language grows costs
/// work here and nothing at all below.
pub struct BytecodeGenerator<'a> {
    // ---- BytecodeGenerator.cs ----
    pub(crate) compilation: Compilation,
    pub(crate) module: &'a mut BytecodeModule,
    pub(crate) builder: BytecodeBuilder,
    pub(crate) types: TypeSystem,
    pub(crate) locals: HashMap<LocalSymbol, BytecodeOperand>,

    // A ref local's variable (`ref p = ref items[i];`): where it is, its array and index or its object evaluated once
    pub(crate) ref_places: HashMap<LocalSymbol, Place>,
    pub(crate) receivers: HashMap<BoundConditionalReceiver, BytecodeOperand>,
    pub(crate) parameter_slots: HashMap<ParameterSymbol, BytecodeOperand>,

    /// A local or parameter that lives in a field rather than a frame.
    ///
    /// A closure's capture, or anything at all inside an iterator: both are values that have to
    /// outlive the frame that declared them.
    pub(crate) captured_fields: HashMap<Symbol, FieldSymbol>,

    // An extern made into a function value (`Math.floor` as a Func): a function of its own that calls it, by the extern
    pub(crate) extern_values: HashMap<MethodSymbol, MethodSymbol>,
    pub(crate) extern_value_bodies: HashMap<MethodSymbol, BoundBlock>,

    pub(crate) break_targets: Vec<BlockRef>,
    pub(crate) continue_targets: Vec<BlockRef>,

    pub(crate) captured_self: Option<FieldSymbol>,

    // While GenerateReachable runs: the functions made since the last batch, optimised together on every core
    // (each pass works on its one function alone) before anything reads them
    pub(crate) optimise_later: Option<Vec<FunctionRef>>,

    // ---- BytecodeGeneratorArguments.cs ----
    // Whether a method changes nothing but its own locals and what it makes; None while that is being found out
    pub(crate) changes_nothing: HashMap<MethodSymbol, Option<bool>>,

    // ---- BytecodeGeneratorAsync.cs ----
    pub(crate) async_: Option<AsyncInfo>,

    // ---- BytecodeGeneratorDynamic.cs ----
    pub(crate) dynamic_indices: bool,
    pub(crate) dynamic_names: NetSet<String>,
    pub(crate) dynamic_lookups: HashSet<(TypeSymbol, String)>,
    // What DynamicMethods has looked at so far, so each pass of the reachability walk handles only what is new: the
    // types seen (and their order), the names looked up on all of them, the functions whose instructions were read for
    // types, and whether the index names were added
    pub(crate) dynamic_types: Vec<TypeSymbol>,
    pub(crate) dynamic_type_set: HashSet<TypeSymbol>,
    pub(crate) dynamic_names_done: Vec<String>,
    pub(crate) dynamic_names_done_set: HashSet<String>,
    pub(crate) dynamic_functions_read: usize,
    // Whether reflection's invoke is used: every public method may then be called by a name only known when it runs
    pub(crate) invoked_by_name: bool,
    pub(crate) statics_by_name: bool,
    pub(crate) classes_by_name: bool,
    pub(crate) dynamic_indices_done: bool,
    pub(crate) dynamic_entries: HashMap<(MethodSymbol, ASLType), MethodSymbol>,
    pub(crate) dynamic_delegates: HashMap<ASLType, MethodSymbol>,
    pub(crate) dynamic_groups: HashMap<MethodSymbol, Vec<(MethodSymbol, ASLType)>>,
    // The names of the members a lookup on a type can reach: its own (and its definition's), its bases' and every
    // interface's in reach, kept for each type
    pub(crate) member_names: HashMap<TypeSymbol, Rc<NetSet<String>>>,

    // ---- BytecodeGeneratorFinally.cs ----
    // The finally blocks around the code being generated, outermost first
    pub(crate) finallies: Vec<FinallyFrame>,
    // The exception each catch around the code being generated is handling, innermost last: what `throw;` rethrows
    pub(crate) caught: Vec<BytecodeOperand>,

    // ---- BytecodeGeneratorGenerics.cs ----
    pub(crate) pending: Vec<PendingInstantiation>,
    pub(crate) dispatch_types: NetSet<ASLType>,
    pub(crate) generic_dispatches: NetMap<MethodSymbol, Vec<Vec<ASLType>>>,

    // The instantiations whose bodies this generator has queued: one made by an earlier script over the
    // same library still needs its bytecode here, the first time this one uses it
    pub(crate) queued_here: HashSet<MethodSymbol>,

    // The instantiated types this generator asked for, in the order it first did: the library's shared table also
    // holds other live scripts' and earlier compiles', which are not this program's
    pub(crate) instantiated_here: RefCell<Vec<TypeSymbol>>,
    pub(crate) instantiated_here_set: RefCell<HashSet<TypeSymbol>>,

    // Shared with the builder's substitution, which reads it on every type it is asked about
    pub(crate) substitution: Rc<RefCell<HashMap<TypeParameterSymbol, ASLType>>>,

    // ---- BytecodeGeneratorInline.cs ----
    // The methods being pasted, innermost last: one met again is called, so a method that reaches itself ends
    pub(crate) inlining: HashSet<MethodSymbol>,

    // `self` of the instance methods being pasted, innermost on top
    pub(crate) inlined_self: Vec<BytecodeOperand>,

    // ---- BytecodeGeneratorIterators.cs ----
    pub(crate) iterator: Option<IteratorInfo>,
    pub(crate) iterator_done: Option<BlockRef>,
    pub(crate) resume_blocks: Vec<BlockRef>,
}

// The reachability walk's state: what GenerateReachable's local functions share
struct Reach {
    by_shape: HashMap<(String, i32), Vec<MethodSymbol>>,
    queued: HashSet<MethodSymbol>,
    queue: VecDeque<MethodSymbol>,
    touched: HashSet<TypeSymbol>,
    made: HashSet<TypeSymbol>,
    dispatched: Vec<(String, i32)>,
    dispatched_set: HashSet<(String, i32)>,
}

impl Reach {
    fn definition(r#type: &TypeSymbol) -> TypeSymbol {
        r#type.instantiated_from().unwrap_or_else(|| r#type.clone())
    }
}

impl<'a> BytecodeGenerator<'a> {
    /// Creates a generator over everything compiled, putting the functions in `module`.
    pub fn new(compilation: Compilation, module: &'a mut BytecodeModule) -> BytecodeGenerator<'a> {
        let types = compilation.types();
        let substitution: Rc<RefCell<HashMap<TypeParameterSymbol, ASLType>>> = Rc::new(RefCell::new(HashMap::new()));
        let mut builder = BytecodeBuilder::new();

        // Every load, store and struct copy the builder emits asks what a `T` really is.
        let concrete: Substitution = {
            let types = types.clone();
            let substitution = substitution.clone();
            Rc::new(move |r#type: &ASLType| {
                let bindings = substitution.borrow();
                if bindings.is_empty() {
                    r#type.clone()
                } else {
                    types.substitute_method(r#type, &bindings)
                }
            })
        };
        builder.use_substitution(Some(concrete));

        BytecodeGenerator {
            compilation,
            module,
            builder,
            types,
            locals: HashMap::new(),
            ref_places: HashMap::new(),
            receivers: HashMap::new(),
            parameter_slots: HashMap::new(),
            captured_fields: HashMap::new(),
            extern_values: HashMap::new(),
            extern_value_bodies: HashMap::new(),
            break_targets: Vec::new(),
            continue_targets: Vec::new(),
            captured_self: None,
            optimise_later: None,
            changes_nothing: HashMap::new(),
            async_: None,
            dynamic_indices: false,
            dynamic_names: NetSet::new(),
            dynamic_lookups: HashSet::new(),
            dynamic_types: Vec::new(),
            dynamic_type_set: HashSet::new(),
            dynamic_names_done: Vec::new(),
            dynamic_names_done_set: HashSet::new(),
            dynamic_functions_read: 0,
            invoked_by_name: false,
            statics_by_name: false,
            classes_by_name: false,
            dynamic_indices_done: false,
            dynamic_entries: HashMap::new(),
            dynamic_delegates: HashMap::new(),
            dynamic_groups: HashMap::new(),
            member_names: HashMap::new(),
            finallies: Vec::new(),
            caught: Vec::new(),
            pending: Vec::new(),
            dispatch_types: NetSet::new(),
            generic_dispatches: NetMap::new(),
            queued_here: HashSet::new(),
            instantiated_here: RefCell::new(Vec::new()),
            instantiated_here_set: RefCell::new(HashSet::new()),
            inlining: HashSet::new(),
            inlined_self: Vec::new(),
            substitution,
            iterator: None,
            iterator_done: None,
            resume_blocks: Vec::new(),
        }
    }

    /// Generates every body the compilation bound, and every instantiation they asked for.
    ///
    /// The instantiations come after, and drain as a worklist, because the generic being instantiated
    /// may not have been generated yet when the call to it was — and generating one instantiation may
    /// ask for another.
    pub fn generate_all(&mut self) {
        self.generate_reachable(&|_| true);
    }

    /// Generates what a script can reach, and nothing else; `is_root` says whether a method is one
    /// the script starts from: its own files' methods.
    ///
    /// A script uses a handful of the standard library's thirteen hundred functions, and bytecode for all
    /// of them was most of what compiling cost, in time and in memory. So generation starts from the
    /// script's own methods and follows what each generated function calls, makes a delegate of or
    /// constructs, until nothing new is reached.
    ///
    /// A method an object may run in place of the one named — an override, an interface's
    /// implementation, the ToString, Equals and GetHashCode the runtime calls — is reached only for a class
    /// whose objects are made (or one it extends): a `new`, a struct value, or an exception, which
    /// the runtime itself makes. A class's static initialiser is reached when its statics, methods or
    /// objects are. Generic instantiations are queued as bodies name them, and generated in the same loop.
    pub fn generate_reachable(&mut self, is_root: &dyn Fn(&MethodSymbol) -> bool) {
        let bodies: Vec<(MethodSymbol, BoundBlock)> =
            self.compilation.bodies().iter().map(|(m, b)| (m.clone(), b.clone())).collect();
        let body_of: HashMap<MethodSymbol, BoundBlock> = bodies.iter().cloned().collect();
        self.optimise_later = Some(Vec::new());

        // The methods an object might run for a name, by the class that declares them
        let mut reach = Reach {
            by_shape: HashMap::new(),
            queued: HashSet::new(),
            queue: VecDeque::new(),
            touched: HashSet::new(),
            made: HashSet::new(),
            dispatched: Vec::new(),
            dispatched_set: HashSet::new(),
        };

        for (method, _) in &bodies {
            let shape = (method.name().to_string(), method.parameters_ref().len() as i32);
            reach.by_shape.entry(shape).or_default().push(method.clone());
        }

        for shape in [("toString", 0), ("getHashCode", 0), ("equals", 1), ("compareTo", 1)] {
            let shape = (shape.0.to_string(), shape.1);
            if reach.dispatched_set.insert(shape.clone()) {
                reach.dispatched.push(shape);
            }
        }

        for (method, _) in &bodies {
            if is_root(method) {
                self.want(&mut reach, &body_of, method);
            }
        }

        // The runtime makes exceptions itself: a failed cast, a null, an index out of range
        let modules: Vec<_> = self.compilation.modules().values().cloned().collect();
        for declared in modules {
            for r#type in declared.types() {
                let mut at = Some(r#type.clone());
                while let Some(link) = at {
                    if link.qualified_name() == "System.Exception" {
                        self.made(&mut reach, &body_of, &r#type);
                        break;
                    }

                    at = link.base_symbol();
                }
            }
        }

        let mut scanned = 0;
        let mut delegates_scanned = 0;
        let mut dynamic_functions = false;
        loop {
            while let Some(method) = reach.queue.pop_front() {
                let body = match body_of.get(&method) {
                    Some(body) => body.clone(),
                    None => self.extern_value_bodies[&method].clone(),
                };
                self.generate_body(&method, &body);
            }

            self.optimise_pending();

            // What the new functions name: called, made into delegates, constructed, read
            while scanned < self.module.functions.len() {
                let function = self.module.functions[scanned].clone();
                scanned += 1;
                let blocks = function.borrow().blocks.clone();
                for block in blocks {
                    let instructions: Vec<BytecodeInstruction> = block.borrow().instructions.clone();
                    for ip in &instructions {
                        if matches!(ip.op, Op::DynamicCall | Op::DynamicInvoke) {
                            dynamic_functions = true;
                        }

                        let site_name = ip.site_target.as_ref().and_then(|t| t.downcast_ref::<String>()).cloned();
                        if let Some(name) = &site_name {
                            match ip.op {
                                Op::DynamicCall => {
                                    self.dynamic_names.insert(name.clone());
                                }
                                Op::DynamicGet => {
                                    self.dynamic_names.insert(format!("$get${}", name));
                                }
                                Op::DynamicSet => {
                                    self.dynamic_names.insert(format!("$set${}", name));
                                }
                                _ => {}
                            }
                        }

                        if matches!(ip.op, Op::DynamicIndexGet | Op::DynamicIndexSet) {
                            self.dynamic_indices = true;
                        }

                        match &ip.symbol {
                            Some(Symbol::Method(named)) => {
                                self.want(&mut reach, &body_of, named);
                                let caller = function.borrow().symbol().cloned();
                                let reached = Self::reached_by_name(named, caller.as_ref());
                                if reached.has(ByName::METHODS) {
                                    self.invokable_by_name();
                                }

                                if reached.has(ByName::STATICS) && !self.statics_by_name {
                                    self.statics_by_name = true;
                                    for method in self.statics_by_name() {
                                        self.want(&mut reach, &body_of, &method);
                                    }
                                }

                                if reached.has(ByName::CLASSES) && !self.classes_by_name {
                                    self.classes_by_name = true;
                                    for creator in self.creators_by_name() {
                                        self.want(&mut reach, &body_of, &creator);
                                    }
                                }

                                // Inside a try a call is an invoke, dispatched all the same
                                if matches!(ip.op, Op::CallVirt | Op::CallIface) || ip.dispatches {
                                    let declared = named.instantiated_from().unwrap_or_else(|| named.clone());
                                    self.dispatch(&mut reach, &body_of, &declared);
                                    self.generic_dispatch(&declared, &named.type_arguments());
                                }
                            }
                            Some(Symbol::Type(r#type)) if ip.op == Op::New => self.made(&mut reach, &body_of, r#type),
                            Some(Symbol::Type(r#type)) => self.touch(&mut reach, &body_of, r#type),
                            Some(Symbol::Field(field)) => {
                                if let Some(Symbol::Type(owner)) = field.container() {
                                    self.touch(&mut reach, &body_of, &owner);
                                }
                            }
                            _ => {}
                        }

                        // A struct's values are made where its locals start, with no `new`
                        if ip.r#type.kind == BytecodeTypeKind::Struct {
                            if let Some(value) = &ip.r#type.aggregate {
                                self.made(&mut reach, &body_of, value);
                            }
                        }

                        for operand in &ip.operands {
                            if let Some(Symbol::Method(referenced)) = operand.symbol() {
                                self.want(&mut reach, &body_of, &referenced);
                            }
                        }
                    }
                }
            }

            for entry in self.dynamic_methods() {
                self.want(&mut reach, &body_of, &entry);
            }

            // The delegates made of methods, once anything is called dynamically (every function then, each once)
            while dynamic_functions && delegates_scanned < self.module.functions.len() {
                let function = self.module.functions[delegates_scanned].clone();
                delegates_scanned += 1;
                let blocks = function.borrow().blocks.clone();
                for block in blocks {
                    let targets: Vec<MethodSymbol> = block
                        .borrow()
                        .instructions
                        .iter()
                        .filter(|i| i.op == Op::DelegateNew)
                        .filter_map(|i| match &i.symbol {
                            Some(Symbol::Method(target)) => Some(target.clone()),
                            _ => None,
                        })
                        .collect();

                    for target in targets {
                        if self.module.dynamic_functions.contains_key(&target) {
                            continue;
                        }

                        let owner: ASLType = match target.container() {
                            Some(Symbol::Type(r#type)) if r#type.name() != Builtins::ROOT_NAME => {
                                self.types.self_type(&r#type).into()
                            }
                            _ => self.types.any(),
                        };

                        let entries: Vec<MethodSymbol> = match self.dynamic_groups.get(&target).cloned() {
                            Some(group) => group.iter().map(|(m, o)| self.dynamic_entry(m, o)).collect(),
                            None => vec![self.dynamic_entry(&target, &owner)],
                        };

                        self.module.dynamic_functions.insert(target.clone(), entries.clone());
                        for entry in &entries {
                            self.want(&mut reach, &body_of, entry);
                        }
                    }
                }
            }

            if !reach.queue.is_empty() {
                continue;
            }

            if self.pending.is_empty() {
                break;
            }

            self.generate_instantiations();
        }

        self.optimise_pending();
        self.optimise_later = None;

        // Small callees copied into their callers, once every function is final
        Inline::run(self.module);
        super::return_facts::run(self.module);
        super::script_locals::run(self.module);
    }

    fn want(&mut self, reach: &mut Reach, bodies: &HashMap<MethodSymbol, BoundBlock>, method: &MethodSymbol) {
        let definition = method.instantiated_from().unwrap_or_else(|| method.clone());
        if (bodies.contains_key(&definition) || self.extern_value_bodies.contains_key(&definition))
            && reach.queued.insert(definition.clone())
        {
            reach.queue.push_back(definition.clone());
        }

        if let Some(Symbol::Type(owner)) = definition.container() {
            self.touch(reach, bodies, &owner);
        }

        // An extern answering a class's objects (TOML.parse's TomlTable, an XmlElement[]) may make them, with no `new`
        // for this scan to find: what they run when dispatched on (toString) is wanted as for one made here
        for answered in definition.made_by_extern() {
            self.made(reach, bodies, &answered);
        }
    }

    fn touch(&mut self, reach: &mut Reach, bodies: &HashMap<MethodSymbol, BoundBlock>, r#type: &TypeSymbol) {
        let definition = Reach::definition(r#type);
        if !reach.touched.insert(definition.clone()) {
            return;
        }

        if let Some(initializer) = self.compilation.static_initializer_for(&definition) {
            self.want(reach, bodies, &initializer);
        }

        // The event loop's drain and tick are called by the host, never by script: a script that
        // queues anything gets them
        if definition.qualified_name() == "System.EventLoop" {
            let methods: Vec<MethodSymbol> =
                definition.members_ref().iter().filter_map(|m| m.as_method().cloned()).collect();
            for method in methods {
                self.want(reach, bodies, &method);
            }
        }
    }

    // What an object of a class this made may run, for every name dispatched on so far
    fn runs(reach: &Reach, method: &MethodSymbol) -> bool {
        matches!(method.container(), Some(Symbol::Type(owner)) if reach.made.contains(&Reach::definition(&owner)))
    }

    fn made(&mut self, reach: &mut Reach, bodies: &HashMap<MethodSymbol, BoundBlock>, r#type: &TypeSymbol) {
        let mut at = Some(Reach::definition(r#type));
        while let Some(link) = at {
            if !reach.made.insert(link.clone()) {
                return;
            }

            self.touch(reach, bodies, &link);
            let shapes = reach.dispatched.clone();
            for shape in shapes {
                let candidates: Vec<MethodSymbol> = match reach.by_shape.get(&shape) {
                    Some(same) => same
                        .iter()
                        .filter(|c| matches!(c.container(), Some(Symbol::Type(owner)) if Reach::definition(&owner) == link))
                        .cloned()
                        .collect(),
                    None => continue,
                };

                for candidate in candidates {
                    self.want(reach, bodies, &candidate);
                }
            }

            at = link.base_symbol().map(|next| Reach::definition(&next));
        }
    }

    fn dispatch(&mut self, reach: &mut Reach, bodies: &HashMap<MethodSymbol, BoundBlock>, method: &MethodSymbol) {
        let shape = (method.name().to_string(), method.parameters_ref().len() as i32);
        if !reach.dispatched_set.insert(shape.clone()) {
            return;
        }

        reach.dispatched.push(shape.clone());
        let candidates: Vec<MethodSymbol> = match reach.by_shape.get(&shape) {
            Some(same) => same.iter().filter(|c| Self::runs(reach, c)).cloned().collect(),
            None => return,
        };

        for candidate in candidates {
            self.want(reach, bodies, &candidate);
        }
    }

    /// Generates one body, however many functions it turns out to be.
    ///
    /// An iterator is not one function but four, so it has its own path.
    pub fn generate_body(&mut self, method: &MethodSymbol, body: &BoundBlock) {
        let definition = method.instantiated_from().unwrap_or_else(|| method.clone());
        if let Some(info) = self.compilation.iterator_for(&definition) {
            self.generate_iterator_method(method, body, &info);
            return;
        }

        if let Some(running) = self.compilation.async_for(&definition) {
            self.generate_async_method(method, body, &running);
            return;
        }

        self.generate_method(method, body);
    }

    /// Generates one method; the function.
    pub fn generate_method(&mut self, method: &MethodSymbol, body: &BoundBlock) -> FunctionRef {
        self.locals.clear();
        self.ref_places.clear();
        self.parameter_slots.clear();
        self.captured_fields.clear();
        self.captured_self = None;
        self.break_targets.clear();
        self.continue_targets.clear();
        self.finallies.clear();
        self.caught.clear();
        self.async_ = None;

        // A generated invoke generates with its captures mapped to fields of the receiver, which is
        // what makes a captured local readable after the frame that held it has gone.
        let definition = method.instantiated_from().unwrap_or_else(|| method.clone());
        let closure = self.compilation.closure_for(&definition);
        if let Some(closure) = &closure {
            for capture in closure.captures() {
                self.captured_fields.insert(capture.captured.clone(), capture.field.clone());
            }

            self.captured_self = closure.self_field();
        }

        let function = self.module.add_function(Some(method.clone()), method.qualified_name());
        self.builder.begin(&function);
        function.borrow_mut().return_type = self.type_of(Some(&method.return_type()));

        // The receiver is parameter 0 rather than an implicit `self`, so nothing below this point
        // needs a special case for instance methods.
        let owner = method.container().and_then(|c| c.as_type().cloned());
        let has_receiver = owner.is_some() && !method.is_static();
        if let (true, Some(owner)) = (has_receiver, &owner) {
            // A struct's method receives the struct's ADDRESS, so `self.n = v` writes the caller's
            // struct — which is what a method on a value type means.
            let self_type: ASLType = self.types.self_type(owner).into();
            let receiver = self.type_of(Some(&self_type));
            let mut function = function.borrow_mut();
            function.parameter_types.push(receiver);
            function.parameter_names.push("self".to_string());
        }

        for parameter in method.parameters() {
            let parameter_type = self.type_of(Some(&parameter.r#type()));
            let mut function = function.borrow_mut();
            function.parameter_types.push(parameter_type);
            function.parameter_names.push(parameter.name().to_string());
        }

        let entry = function.borrow_mut().add_block("bb0");
        self.builder.set_block(Some(entry));
        self.declare_parameters(method, has_receiver);

        // A closure's parameter is one variable with two symbols — the parameter it arrives as and
        // the local the body names. Both point at the slot the parameter was given.
        if let Some(closure) = &closure {
            let parameter_locals = closure.parameter_locals();
            let parameters = method.parameters();
            let shared = parameter_locals.len().min(parameters.len());
            for i in 0..shared {
                if let Some(slot) = self.parameter_slots.get(&parameters[i]).cloned() {
                    self.locals.insert(parameter_locals[i].clone(), slot);
                }
            }
        }

        self.generate_block(Some(body));
        self.finish(&function);

        // Every local read that can be one becomes a slot operand, every small constant moves into
        // the instruction that uses it, and a comparison and its branch become one. Each deletes the
        // instruction that used to produce the value.
        match &mut self.optimise_later {
            Some(later) => later.push(function.clone()),
            None => {
                Optimise::run(&mut function.borrow_mut());
            }
        }

        function
    }

    fn optimise_pending(&mut self) {
        let Some(pending) = self.optimise_later.as_mut() else {
            return;
        };

        // One at a time: a function is shared through `Rc`, so the C#'s parallel batch runs in order here
        for function in pending.drain(..) {
            Optimise::run(&mut function.borrow_mut());
        }
    }

    /// Gives each parameter the slot the body writes through.
    ///
    /// A parameter gets a slot because it can be assigned — except a `ref` or `out` one,
    /// which IS the caller's slot: the argument passed an address, and the parameter names that
    /// address. Giving it a slot of its own and copying into it makes every write land in the callee's
    /// copy, which is the one thing the keyword exists to stop.
    fn declare_parameters(&mut self, method: &MethodSymbol, has_receiver: bool) {
        let mut index = if has_receiver { 1 } else { 0 };

        for parameter in method.parameters() {
            if parameter.mode() != ParameterMode::Value {
                self.parameter_slots.insert(parameter.clone(), BytecodeOperand::parameter(index));
                index += 1;
                continue;
            }

            let parameter_type = parameter.r#type();
            let slot_type = self.type_of(Some(&parameter_type));
            let slot = self.builder.emit_alloca(slot_type);

            // A by-value parameter is the callee's own. For a struct that means COPYING the caller's
            // bytes into this frame's slots — the argument arrived as an address, and without the copy
            // every write in the callee would land in the caller's variable.
            self.builder.store_to(&Place::of_slot(slot.clone()), BytecodeOperand::parameter(index), Some(&parameter_type));
            index += 1;
            self.parameter_slots.insert(parameter.clone(), slot);
        }
    }

    /// A local or parameter that lives in a field of the receiver rather than in this frame: the
    /// value, or its address when the caller is about to write through it, or nothing when the symbol
    /// was not captured.
    pub(crate) fn hoisted_field(&mut self, symbol: &Symbol, r#type: BytecodeType, want_address: bool) -> BytecodeOperand {
        let Some(field) = self.captured_fields.get(symbol).cloned() else {
            return BytecodeOperand::default();
        };

        if want_address {
            self.builder.emit_symbol(
                Op::FieldAddr,
                BytecodeType::Pointer,
                Some(Symbol::Field(field)),
                &[BytecodeOperand::parameter(0)],
            )
        } else {
            self.builder.emit_symbol(Op::FieldLoad, r#type, Some(Symbol::Field(field)), &[BytecodeOperand::parameter(0)])
        }
    }

    /// Terminates a block that fell off the end.
    ///
    /// The verifier requires a terminator, and running off the end of a block is a fault worth
    /// catching. What that terminator is depends on the return type: a void method really does just
    /// return, and a value method cannot — the binder has already proved every path returns, so the
    /// fallthrough is genuinely unreachable. Saying so is both honest and what lets an optimiser drop
    /// the block.
    fn finish(&mut self, function: &FunctionRef) {
        if !self.builder.live() {
            return;
        }

        if function.borrow().return_type.is_void() {
            self.builder.emit_return(BytecodeOperand::default());
            return;
        }

        self.builder.append(BytecodeInstruction {
            op: Op::Unreachable,
            span: self.builder.current_span(),
            ..Default::default()
        });
    }

    pub(crate) fn generate_block(&mut self, block: Option<&BoundBlock>) {
        let Some(block) = block else {
            return;
        };

        for statement in block.statements() {
            self.generate_statement(Some(&statement));
        }
    }

    pub(crate) fn generate_statement(&mut self, statement: Option<&BoundStatement>) {
        let Some(statement) = statement else {
            return;
        };

        // Everything emitted below is attributed to this statement unless something nested says
        // otherwise, so a fault at run time can name the line that raised it.
        let previous = self.builder.set_span(statement.span());

        match statement {
            BoundStatement::Block(block) => self.generate_block(Some(block)),
            BoundStatement::LocalDeclaration(declaration) => self.generate_local_declaration(declaration),
            BoundStatement::ExpressionStatement(expression) => {
                self.generate_expression(Some(&expression.expression()));
            }
            BoundStatement::If(branch) => self.generate_if(branch),
            BoundStatement::While(r#loop) => self.generate_while(r#loop),
            BoundStatement::For(r#loop) => self.generate_for(r#loop),
            BoundStatement::Foreach(r#loop) => self.generate_foreach(r#loop),
            BoundStatement::Switch(selection) => self.generate_switch(selection),
            BoundStatement::Return(returned) => self.generate_return(returned),
            BoundStatement::Try(attempt) => self.generate_try(attempt),
            BoundStatement::Throw(thrown) => self.generate_throw(thrown),

            BoundStatement::YieldReturn(yielded) => self.generate_yield_return(yielded),

            BoundStatement::YieldBreak(_) if self.iterator_done.is_some() => {
                let done = self.iterator_done.clone().expect("checked above");
                self.leave_through(0);
                self.builder.emit_branch(&done);
            }

            BoundStatement::Break(_) if !self.break_targets.is_empty() => {
                self.leave_for_break();
                let target = self.break_targets.last().cloned().expect("checked above");
                self.builder.emit_branch(&target);
            }

            BoundStatement::Continue(_) if !self.continue_targets.is_empty() => {
                self.leave_for_continue();
                let target = self.continue_targets.last().cloned().expect("checked above");
                self.builder.emit_branch(&target);
            }

            _ => {}
        }

        self.builder.set_span(previous);
    }

    fn generate_local_declaration(&mut self, declaration: &BoundLocalDeclaration) {
        for declarator in declaration.declarations() {
            let local = declarator.local.clone();
            let local_type = local.r#type();
            let r#type = self.type_of(Some(&local_type));

            // A ref local is no slot of its own: the place it names, every read and write going there
            if local.is_ref() {
                let place = self.place_of(declarator.initializer.as_ref());
                self.ref_places.insert(local, place);
                continue;
            }

            // Inside an iterator the local is already a field: it has to survive the return that
            // every yield performs, and a frame does not.
            if self.captured_fields.contains_key(&Symbol::Local(local.clone())) {
                if let Some(hoisted) = &declarator.initializer {
                    let value = self.generate_expression(Some(hoisted));
                    self.store_hoisted(&Symbol::Local(local.clone()), r#type, value);
                }

                continue;
            }

            let slot = self.builder.emit_alloca(r#type.clone());
            self.locals.insert(local.clone(), slot.clone());

            if let Some(initializer) = &declarator.initializer {
                // Through the place: assigning a struct copies its bytes into this local's slots, and
                // assigning anything else writes one value.
                let value = self.generate_expression(Some(initializer));
                self.builder.store_to(&Place::of_slot(slot), value, Some(&local_type));
            } else if let Some(struct_type) = self
                .concrete(&local_type)
                .as_aggregate()
                .filter(|a| a.definition().aggregate_kind() == AggregateKind::Struct)
            {
                // Without an initialiser a frame's slot starts zeroed, which is what `int n;` means.
                // A struct is an object of its own, so `Vec v;` makes one, all zero: a zero word
                // would be a null, and `v.X = 1` would fault.
                let struct_type: ASLType = struct_type.into();
                let definition = self
                    .instantiated_type(Some(&struct_type))
                    .unwrap_or_else(|| struct_type.as_aggregate().expect("an aggregate").definition());
                let made = self.builder.emit_symbol(Op::New, r#type, Some(Symbol::Type(definition)), &[]);
                self.builder.store_to(&Place::of_slot(slot), made, Some(&local_type));
            }
        }
    }

    fn generate_if(&mut self, statement: &BoundIf) {
        let condition = self.generate_expression(Some(&statement.condition()));
        let then_block = self.builder.new_block("if.then");
        let else_branch = statement.else_branch();
        let else_block = else_branch.as_ref().map(|_| self.builder.new_block("if.else"));
        let end_block = self.builder.new_block("if.end");

        self.builder.emit_branch_if(condition, &then_block, else_block.as_ref().unwrap_or(&end_block));

        self.builder.set_block(Some(then_block));
        self.generate_statement(Some(&statement.then_branch()));
        self.builder.emit_branch(&end_block);

        if let Some(else_block) = else_block {
            self.builder.set_block(Some(else_block));
            self.generate_statement(else_branch.as_ref());
            self.builder.emit_branch(&end_block);
        }

        self.builder.set_block(Some(end_block));
    }

    fn generate_while(&mut self, statement: &BoundWhile) {
        let condition_block = self.builder.new_block("loop.cond");
        let body_block = self.builder.new_block("loop.body");
        let end_block = self.builder.new_block("loop.end");

        // A `do` runs its body before testing; the only difference between the two is which block the
        // entry branch goes to.
        self.builder.emit_branch(if statement.is_do_while() { &body_block } else { &condition_block });

        self.builder.set_block(Some(condition_block.clone()));
        let condition = self.generate_expression(Some(&statement.condition()));
        self.builder.emit_branch_if(condition, &body_block, &end_block);

        self.builder.set_block(Some(body_block));
        self.generate_loop_body(&statement.body(), &end_block, &condition_block);
        self.builder.emit_branch(&condition_block);

        self.builder.set_block(Some(end_block));
    }

    fn generate_for(&mut self, statement: &BoundFor) {
        self.generate_statement(statement.initializer().as_ref());

        let condition_block = self.builder.new_block("for.cond");
        let body_block = self.builder.new_block("for.body");
        let step_block = self.builder.new_block("for.step");
        let end_block = self.builder.new_block("for.end");

        self.builder.emit_branch(&condition_block);

        self.builder.set_block(Some(condition_block.clone()));
        if let Some(condition) = statement.condition() {
            let condition = self.generate_expression(Some(&condition));
            self.builder.emit_branch_if(condition, &body_block, &end_block);
        } else {
            self.builder.emit_branch(&body_block);
        }

        self.builder.set_block(Some(body_block));

        // `continue` in a `for` runs the step, which is why the step is its own block rather than the
        // tail of the body.
        self.generate_loop_body(&statement.body(), &end_block, &step_block);
        self.builder.emit_branch(&step_block);

        self.builder.set_block(Some(step_block));
        // A pass's shared loop variables into new boxes first: what the pass's functions captured keeps its value
        for renewal in statement.renewals() {
            self.generate_expression(Some(&renewal));
        }

        for increment in statement.increments() {
            self.generate_expression(Some(&increment));
        }

        self.builder.emit_branch(&condition_block);
        self.builder.set_block(Some(end_block));
    }

    pub(crate) fn generate_loop_body(&mut self, body: &BoundStatement, break_to: &BlockRef, continue_to: &BlockRef) {
        self.break_targets.push(break_to.clone());
        self.continue_targets.push(continue_to.clone());
        self.generate_statement(Some(body));
        self.break_targets.pop();
        self.continue_targets.pop();
    }

    // A case label's number: a literal, an enum member (its value, not 0), either converted
    fn label_value(label: &BoundExpression) -> Option<i64> {
        match label {
            BoundExpression::Literal(literal)
                if !literal.is_null()
                    && !matches!(literal.r#type().kind(), TypeKind::String | TypeKind::Float | TypeKind::Double) =>
            {
                Some(literal.int_value())
            }
            BoundExpression::EnumMemberAccess(member) => Some(member.member().value()),
            BoundExpression::Conversion(conversion) => Self::label_value(&conversion.operand()),
            _ => None,
        }
    }

    fn generate_switch(&mut self, statement: &BoundSwitch) {
        let switched = statement.value();
        let value = self.generate_expression(Some(&switched));
        let end_block = self.builder.new_block("switch.end");

        let sections = statement.sections();
        let mut section_blocks: Vec<BlockRef> = Vec::with_capacity(sections.len());
        let mut default_block = end_block.clone();

        for section in &sections {
            let block = self.builder.new_block("case");
            section_blocks.push(block.clone());
            if section.has_default {
                default_block = block;
            }
        }

        // A string or a real is not a jump table's number: each label compared in turn, as an
        // `if`/`else if` chain would (a string label folded to a number matched nothing)
        // So is a label that is not a number known now (a `const` the binder did not fold)
        let value_kind = switched.r#type().kind();
        let chained = matches!(value_kind, TypeKind::String | TypeKind::Float | TypeKind::Double)
            || sections.iter().any(|s| s.labels.iter().any(|l| Self::label_value(l).is_none()));
        if self.builder.live() && chained {
            let text = value_kind == TypeKind::String;
            let real = matches!(value_kind, TypeKind::Float | TypeKind::Double);
            if let Some(receiver) = statement.receiver() {
                self.receivers.insert(receiver, value.clone());
            }

            for i in 0..sections.len() {
                for label in &sections[i].labels {
                    // A pattern (`case int n when n < 0:`): its test, in order with the constants around it
                    if let BoundExpression::PatternLabel(pattern) = label {
                        let Some(condition) = pattern.condition() else {
                            self.builder.emit_branch(&section_blocks[i]);
                            let unreached = self.builder.new_block("case.unreached");
                            self.builder.set_block(Some(unreached));
                            continue;
                        };

                        let untried = self.builder.new_block("case.test");
                        let test = self.generate_expression(Some(&condition));
                        self.builder.emit_branch_if(test, &section_blocks[i], &untried);
                        self.builder.set_block(Some(untried));
                        continue;
                    }

                    let wanted = self.generate_expression(Some(label));
                    let test = BytecodeInstruction {
                        op: if text {
                            Op::StrEq
                        } else if real {
                            Op::CmpEqReal
                        } else {
                            Op::CmpEq
                        },
                        r#type: if text { BytecodeType::Bool } else { self.type_of(Some(&switched.r#type())) },
                        span: self.builder.current_span(),
                        result: self.builder.next_register(),
                        operands: vec![value.clone(), wanted],
                        ..Default::default()
                    };
                    let result = test.result;
                    self.builder.append(test);
                    let next = self.builder.new_block("case.test");
                    self.builder.emit_branch_if(BytecodeOperand::register(result), &section_blocks[i], &next);
                    self.builder.set_block(Some(next));
                }
            }

            self.builder.emit_branch(&default_block);
        } else if self.builder.live() {
            let mut instruction = BytecodeInstruction {
                op: Op::Switch,
                r#type: self.type_of(Some(&switched.r#type())),
                span: self.builder.current_span(),
                operands: vec![value, BytecodeOperand::for_block(&default_block)],
                ..Default::default()
            };

            for i in 0..sections.len() {
                for label in &sections[i].labels {
                    // Case labels are constants by definition, so they go in the table rather than
                    // being evaluated — which is the whole reason a switch can be a jump table.
                    instruction.case_values.push(Self::label_value(label).expect("a constant label"));
                    instruction.case_targets.push(section_blocks[i].clone());
                }
            }

            self.builder.append(instruction);
        }

        self.break_targets.push(end_block.clone());
        for i in 0..sections.len() {
            self.builder.set_block(Some(section_blocks[i].clone()));
            for inner in &sections[i].statements {
                self.generate_statement(Some(inner));
            }

            // Falling out of a section leaves the switch. There is no implicit fall-through to the
            // next one; a section that wants it branches there itself.
            self.builder.emit_branch(&end_block);
        }

        self.break_targets.pop();
        self.builder.set_block(Some(end_block));
    }

    fn generate_return(&mut self, statement: &BoundReturn) {
        // A bare `return;` in an iterator ends the sequence rather than the function; the binder has
        // already refused one with a value.
        if self.iterator.is_some() {
            if let Some(done) = self.iterator_done.clone() {
                self.leave_through(0);
                self.builder.emit_branch(&done);
            }

            return;
        }

        if self.generate_async_return(statement) {
            return;
        }

        // The value first, then every finally the return leaves, then the return
        let value = match statement.value() {
            Some(value) => self.generate_expression(Some(&value)),
            None => BytecodeOperand::default(),
        };
        self.leave_through(0);
        self.builder.emit_return(value);
    }

    fn generate_throw(&mut self, statement: &BoundThrow) {
        let mut value = match statement.value() {
            Some(value) => self.generate_expression(Some(&value)),
            None => BytecodeOperand::default(),
        };
        if !self.builder.live() {
            return;
        }

        let mut instruction = BytecodeInstruction { span: self.builder.current_span(), ..Default::default() };

        // Inside a try, the handler is in THIS frame, so the throw branches to it rather than leaving.
        // `throw;` with no value rethrows what the frame is already holding, and that belongs to the
        // enclosing try — so it leaves, which is what a rethrow means.
        let mut landing = if value.is_none() { None } else { self.builder.current_unwind() };

        // `throw;` in a handler with a try around it (in this frame): the exception it is handling, to that try
        if value.is_none() && !self.caught.is_empty() {
            if let Some(around) = self.builder.current_unwind() {
                value = self.caught.last().cloned().expect("checked above");
                landing = Some(around);
            }
        }

        if let Some(landing) = landing {
            instruction.op = Op::ThrowTo;
            instruction.operands.push(value);
            instruction.operands.push(BytecodeOperand::for_block(&landing));
        } else {
            instruction.op = Op::Throw;
            if !value.is_none() {
                instruction.operands.push(value);
            }
        }

        self.builder.append(instruction);
    }

    /// Carries an exception past a try that did not handle it.
    ///
    /// To the try around it when there is one, and out of the frame when there is not. A plain resume
    /// leaves the function, which is right at the outermost try and wrong at every nested one — a
    /// nested throw would leave past a handler that wanted it.
    pub(crate) fn emit_unwind_onward(&mut self, exception: BytecodeOperand, outer_unwind: Option<&BlockRef>) {
        if !self.builder.live() {
            return;
        }

        let mut instruction = BytecodeInstruction { span: self.builder.current_span(), ..Default::default() };
        if let Some(outer_unwind) = outer_unwind {
            instruction.op = Op::ThrowTo;
            instruction.operands.push(exception);
            instruction.operands.push(BytecodeOperand::for_block(outer_unwind));
        } else {
            instruction.op = Op::Resume;
            instruction.operands.push(exception);
        }

        self.builder.append(instruction);
    }

    fn generate_try(&mut self, statement: &BoundTry) {
        // The try around THIS one, if there is one. An exception this try does not handle belongs to
        // it, and it is in the same frame — so carrying on means branching there, not leaving.
        let outer_unwind = self.builder.current_unwind();
        let landing_block = self.builder.new_block("catch.land");
        let end_block = self.builder.new_block("try.end");
        let finally_block = statement.finally_block();

        // The body runs with the landing pad as its unwind target, so every call inside it — at any
        // depth — becomes an invoke that names it.
        let depth = self.builder.unwind_depth();
        self.enter_finally(finally_block.as_ref(), depth);
        self.builder.push_unwind(&landing_block);
        self.generate_block(Some(&statement.body()));
        self.builder.pop_unwind();
        self.exit_finally(finally_block.as_ref());

        // A finally has to run on the way out of the normal path too, so it is emitted on every path
        // rather than existing once and being jumped to. That duplication is the same one a compiler
        // without funclets makes: a shared block would need to know which path arrived and where to go
        // back to, which is a second control-flow mechanism for one construct.
        self.generate_block(finally_block.as_ref());
        self.builder.emit_branch(&end_block);

        self.builder.set_block(Some(landing_block));
        let exception = self.builder.emit(Op::LandingPad, BytecodeType::Pointer, &[]);

        for handler in statement.catches() {
            self.generate_catch(statement, &handler, &exception, &end_block, outer_unwind.as_ref());
        }

        // Nothing matched: run the finally, then carry the exception onward. A resume is a terminator,
        // so the block it ends is complete and the verifier is satisfied.
        self.generate_block(finally_block.as_ref());
        self.emit_unwind_onward(exception, outer_unwind.as_ref());

        self.builder.set_block(Some(end_block));
    }

    fn generate_catch(
        &mut self,
        statement: &BoundTry,
        handler: &BoundCatch,
        exception: &BytecodeOperand,
        end_block: &BlockRef,
        outer_unwind: Option<&BlockRef>,
    ) {
        let handler_block = self.builder.new_block("catch.body");
        let next_test = self.builder.new_block("catch.test");

        if let Some(caught) = handler.exception_type.as_ref().and_then(|t| t.as_aggregate()) {
            let matches = self.builder.emit_symbol(
                Op::IsInst,
                BytecodeType::Bool,
                Some(Symbol::Type(caught.definition())),
                std::slice::from_ref(exception),
            );
            self.builder.emit_branch_if(matches, &handler_block, &next_test);
        } else {
            // `catch { }` with no type takes everything.
            self.builder.emit_branch(&handler_block);
        }

        self.builder.set_block(Some(handler_block));
        // In an iterator or an async function the name is a field of the machine, as every local is
        if let Some(local) = &handler.local {
            let local_type = self.type_of(Some(&local.r#type()));
            if !self.store_hoisted(&Symbol::Local(local.clone()), local_type.clone(), exception.clone()) {
                let slot = self.builder.emit_alloca(local_type.clone());
                self.locals.insert(local.clone(), slot.clone());
                self.builder.emit_void(Op::Store, local_type, None, &[exception.clone(), slot]);
            }
        }

        // A handler that throws still has to run the finally on its way out — `finally` means every
        // path, and a handler raising a more meaningful failure is one of them.
        let finally_block = statement.finally_block();
        let mut unwind_through_finally: Option<BlockRef> = None;
        let outside = self.builder.unwind_depth();
        if finally_block.is_some() {
            let block = self.builder.new_block("finally.unwind");
            self.builder.push_unwind(&block);
            unwind_through_finally = Some(block);
        }

        // A return or break in the handler runs the finally too; a `throw;` in it rethrows this exception
        self.enter_finally(finally_block.as_ref(), outside);
        self.caught.push(exception.clone());
        self.generate_block(Some(&handler.body));
        self.caught.pop();
        self.exit_finally(finally_block.as_ref());

        if finally_block.is_some() {
            self.builder.pop_unwind();
            self.generate_block(finally_block.as_ref());
        }

        self.builder.emit_branch(end_block);

        if let Some(unwind_through_finally) = unwind_through_finally {
            self.builder.set_block(Some(unwind_through_finally));

            // What the HANDLER threw, not what the try did. A handler that catches one failure and
            // raises a more meaningful one has replaced it, and carrying the old one past the finally
            // would hand the caller the exception it already dealt with.
            let raised = self.builder.emit(Op::LandingPad, BytecodeType::Pointer, &[]);
            self.generate_block(finally_block.as_ref());
            self.emit_unwind_onward(raised, outer_unwind);
        }

        self.builder.set_block(Some(next_test));
    }

    // A generic struct as its instantiation (KeyValue<int, int>, not KeyValue): which of its fields hold
    // references depends on the arguments, and a runtime that lays it out or collects it reads that here
    pub(crate) fn type_of(&self, r#type: Option<&ASLType>) -> BytecodeType {
        let concrete = r#type.map(|t| self.concrete(t));
        let made = BytecodeType::of(concrete.as_ref());
        if made.kind == BytecodeTypeKind::Struct
            && concrete.as_ref().and_then(|c| c.as_aggregate()).is_some_and(|a| !a.type_arguments().is_empty())
        {
            if let Some(instantiated) = self.instantiated_type(r#type) {
                return BytecodeType::new(BytecodeTypeKind::Struct, Some(instantiated));
            }
        }

        made
    }
}
