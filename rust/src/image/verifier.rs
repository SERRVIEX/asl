//! Whether a file's tables hold together before anything is made of them.
//!
//! Every index in range and of the kind its place needs, no chain that loops (containers, bases, generics), every
//! function's blocks ending in exactly one terminator, every register defined once and read only where every path
//! to the read defined it, every slot inside the frame, every instruction of a shape Forge runs, every call to a
//! function of the file passing what it takes, and the budget what the code says.

use std::collections::{HashMap, HashSet, VecDeque};

use super::codec::{ASLXException, ASLXResult};
use super::file::*;
use super::origins;
use super::shapes;
use crate::bytecode::op::{Op, Ops};
use crate::lexing::token_kind::TokenKind;

/// What a symbol number names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    None,
    Module,
    Type,
    TypeParameter,
    Field,
    EnumMember,
    Parameter,
    Method,
}

/// How many intrinsics there are (`Intrinsic::CompareTo` is the last).
pub(crate) const INTRINSIC_COUNT: i32 = crate::semantics::builtins::Intrinsic::CompareTo as i32 + 1;

/// How many token kinds there are (`TokenKind::Count` is the last).
pub(crate) fn token_kind_count() -> i32 {
    TokenKind::Count as i32 + 1
}

pub(crate) struct ASLXVerifier;

impl ASLXVerifier {
    /// Every problem the file has (the first twenty), none when it holds together.
    pub fn verify(file: &ASLXFile) -> Vec<String> {
        let mut problems = Vec::new();
        if let Err(e) = Self::check(file, &mut problems) {
            // the exception carries a copy of the problems found so far, or one of its own: each once
            for problem in e.problems {
                if !problems.contains(&problem) {
                    problems.push(problem);
                }
            }
        }

        problems
    }

    /// What each symbol number names.
    pub fn kinds_of(file: &ASLXFile) -> Vec<Kind> {
        let mut kinds = Vec::with_capacity(file.symbol_count());
        for import in &file.imports {
            kinds.push(match import.kind {
                ASLXImport::MODULE => Kind::Module,
                ASLXImport::TYPE | ASLXImport::NESTED_TYPE => Kind::Type,
                ASLXImport::FIELD => Kind::Field,
                ASLXImport::METHOD => Kind::Method,
                ASLXImport::ENUM_MEMBER => Kind::EnumMember,
                ASLXImport::PARAMETER => Kind::Parameter,
                ASLXImport::TYPE_PARAMETER => Kind::TypeParameter,
                _ => Kind::None,
            });
        }

        for d in &file.definitions {
            kinds.push(match d.kind {
                ASLXDefinition::MODULE_KIND => Kind::Module,
                ASLXDefinition::TYPE_KIND => Kind::Type,
                ASLXDefinition::TYPE_PARAMETER_KIND => Kind::TypeParameter,
                ASLXDefinition::FIELD_KIND => Kind::Field,
                ASLXDefinition::ENUM_MEMBER_KIND => Kind::EnumMember,
                ASLXDefinition::PARAMETER_KIND => Kind::Parameter,
                ASLXDefinition::METHOD_KIND => Kind::Method,
                _ => Kind::None,
            });
        }

        kinds
    }

    /// What the code takes: functions, instructions, the most registers and slots, statics, string bytes.
    pub fn budget_of(file: &ASLXFile) -> ASLXBudget {
        let mut budget = ASLXBudget { functions: file.functions.len() as i64, ..Default::default() };
        let mut statics = HashSet::new();
        for function in &file.functions {
            budget.most_registers = budget.most_registers.max(function.register_count as i64);
            budget.most_slots = budget.most_slots.max(Self::slot_limit(function));
            for block in &function.blocks {
                budget.instructions += block.len() as i64;
                for ip in block {
                    let is_static = ip.op == Op::StaticAddr as u8 || ip.op == Op::StaticLoad as u8 || ip.op == Op::StaticStore as u8;
                    if is_static && ip.symbol >= 0 {
                        statics.insert(ip.symbol);
                    }
                }
            }
        }

        budget.static_words = statics.len() as i64;
        budget.string_bytes = file.strings.iter().map(|s| crate::image::codec::WTF8::encode(s).len() as i64).sum();
        budget
    }

    /// The slots a function reserves: every `alloca` its entry block opens with.
    pub fn slot_limit(function: &ASLXFunction) -> i64 {
        let mut limit: i64 = 0;
        let Some(entry) = function.blocks.first() else { return 0 };
        for ip in entry {
            if ip.op != Op::Alloca as u8 {
                break;
            }

            let words = ip.integer.max(1);
            if words > ASLXFormat::MOST_REGISTERS as i64 - limit {
                return ASLXFormat::MOST_REGISTERS as i64 + 1;
            }
            limit += words;
        }

        limit
    }

    fn check(file: &ASLXFile, problems: &mut Vec<String>) -> ASLXResult<()> {
        // Reports a problem; twenty end the check
        fn fail(problems: &mut Vec<String>, what: String) -> ASLXResult<()> {
            problems.push(what);
            if problems.len() >= 20 {
                return Err(ASLXException::new(problems.clone()));
            }

            Ok(())
        }

        if file.compiler_version != ASLXFormat::COMPILER_VERSION {
            fail(
                problems,
                format!("compiled by '{}': this runtime loads '{}'", file.compiler_version, ASLXFormat::COMPILER_VERSION),
            )?;
            return Ok(());
        }

        let symbols = file.symbol_count() as i64;
        let types = file.types.len() as i64;
        let kinds = Self::kinds_of(file);
        let sym = |index: i32| index >= 0 && (index as i64) < symbols;
        let is = |index: i32, kind: Kind| sym(index) && kinds[index as usize] == kind;
        let optional_type = |index: i32| index >= -1 && (index as i64) < types;
        let type_ok = |index: i32| index >= 0 && (index as i64) < types;
        let types_ok = |indices: &[i32]| indices.iter().all(|i| type_ok(*i));

        // TYPEREFS: each built from earlier types and from symbols of the right kind
        for (i, t) in file.types.iter().enumerate() {
            let earlier = |index: i32| index >= 0 && (index as usize) < i;
            let ok = match t.tag {
                0..=ASLXTypeRef::OBJECT => true,
                ASLXTypeRef::AGGREGATE => is(t.symbol, Kind::Type) && t.types.iter().all(|x| earlier(*x)),
                ASLXTypeRef::PARAMETER => is(t.symbol, Kind::TypeParameter),
                ASLXTypeRef::ARRAY => earlier(t.element) && (1..=32).contains(&t.rank),
                ASLXTypeRef::TUPLE => t.types.iter().all(|x| earlier(*x)),
                ASLXTypeRef::UNION => !t.types.is_empty() && t.types.iter().all(|x| earlier(*x)),
                ASLXTypeRef::NULLABLE => earlier(t.element),
                ASLXTypeRef::RECORD => earlier(t.element) && earlier(t.second),
                ASLXTypeRef::LITERAL => earlier(t.element),
                _ => false,
            };
            if !ok {
                fail(problems, format!("type {} (tag {}) names what it may not", i, t.tag))?;
            }
        }

        // IMPORTS: parents earlier, of the kind the import needs
        for (i, import) in file.imports.iter().enumerate() {
            let parent = |allowed: &[Kind]| {
                import.parent >= 0 && (import.parent as usize) < i && allowed.contains(&kinds[import.parent as usize])
            };
            let ok = match import.kind {
                ASLXImport::MODULE | ASLXImport::TYPE => true,
                ASLXImport::NESTED_TYPE | ASLXImport::FIELD | ASLXImport::ENUM_MEMBER => parent(&[Kind::Type]),
                ASLXImport::METHOD => parent(&[Kind::Type]) && (4..=8).contains(&import.symbol_kind) && import.flags <= 3,
                ASLXImport::PARAMETER => parent(&[Kind::Method]),
                ASLXImport::TYPE_PARAMETER => parent(&[Kind::Type, Kind::Method]),
                _ => false,
            };
            if !ok {
                fail(problems, format!("import {} ({}) has a parent or kind it may not have", i, import.name))?;
            }
        }

        for native in &file.natives {
            if !is(native.symbol, Kind::Method) {
                fail(problems, format!("the native {} names no method", native.name))?;
            }
        }

        // TYPES: references in range and of their kinds
        const KNOWN_MODIFIERS: i32 = 0x1FFF;
        for (j, d) in file.definitions.iter().enumerate() {
            let me = (file.imports.len() + j) as i32;
            // Formatted only when a check fails: a sound file makes no text for each of its definitions
            let name = DefinitionLocation(me, &d.name);
            if d.container < -1 || d.container as i64 >= symbols || d.container == me {
                fail(problems, format!("{} has a container out of range", name))?;
            }

            if d.modifiers & !KNOWN_MODIFIERS != 0 {
                fail(problems, format!("{} has unknown modifiers", name))?;
            }

            if d.file as i64 > file.file_count() as i64 {
                fail(problems, format!("{} names a file there is not", name))?;
            }

            match d.kind {
                ASLXDefinition::MODULE_KIND => {
                    if d.container != -1 {
                        fail(problems, format!("{}: a module is in nothing", name))?;
                    }
                }
                ASLXDefinition::TYPE_KIND => {
                    if d.aggregate_kind > 4 {
                        fail(problems, format!("{} has aggregate kind {}", name, d.aggregate_kind))?;
                    }

                    if d.type_flags > 3 {
                        fail(problems, format!("{} has unknown flags", name))?;
                    }

                    if sym(d.container) && !matches!(kinds[d.container as usize], Kind::Module | Kind::Type) {
                        fail(problems, format!("{} is inside what holds no types", name))?;
                    }

                    if d.instantiated_from != -1 && !is(d.instantiated_from, Kind::Type) {
                        fail(problems, format!("{} is instantiated from what is no type", name))?;
                    }

                    if !types_ok(&d.type_arguments)
                        || !types_ok(&d.interfaces)
                        || !optional_type(d.constructed_self)
                        || !optional_type(d.base_type)
                        || !optional_type(d.backing_type)
                    {
                        fail(problems, format!("{} names a type there is not", name))?;
                    }

                    if !d.type_parameters.iter().all(|p| is(*p, Kind::TypeParameter)) {
                        fail(problems, format!("{} has a type parameter that is not one", name))?;
                    }

                    if !d.members.iter().all(|m| {
                        sym(*m) && matches!(kinds[*m as usize], Kind::Field | Kind::Method | Kind::Type | Kind::EnumMember)
                    }) {
                        fail(problems, format!("{} has a member that cannot be one", name))?;
                    }
                }
                ASLXDefinition::TYPE_PARAMETER_KIND => {
                    if !optional_type(d.base_constraint) || !types_ok(&d.interface_constraints) {
                        fail(problems, format!("{} names a type there is not", name))?;
                    }
                }
                ASLXDefinition::FIELD_KIND => {
                    if !type_ok(d.r#type) {
                        fail(problems, format!("{} has a type there is not", name))?;
                    }

                    if d.field_flags > 3 {
                        fail(problems, format!("{} has unknown flags", name))?;
                    }

                    if sym(d.container) && kinds[d.container as usize] != Kind::Type {
                        fail(problems, format!("{} is a field of what is no type", name))?;
                    }
                }
                ASLXDefinition::ENUM_MEMBER_KIND => {}
                ASLXDefinition::PARAMETER_KIND => {
                    if !type_ok(d.r#type) || !optional_type(d.group_props) {
                        fail(problems, format!("{} has a type there is not", name))?;
                    }

                    if d.mode > 3 || d.parameter_flags > 7 {
                        fail(problems, format!("{} has an unknown mode or flags", name))?;
                    }

                    if (d.default_kind == 1 || d.default_kind == 2) && !(1..=8).contains(&d.default_literal) {
                        fail(problems, format!("{} has an unknown default", name))?;
                    }

                    if sym(d.container) && kinds[d.container as usize] != Kind::Method {
                        fail(problems, format!("{} is a parameter of what is no method", name))?;
                    }
                }
                ASLXDefinition::METHOD_KIND => {
                    if !(4..=8).contains(&d.symbol_kind) {
                        fail(problems, format!("{} has symbol kind {}", name, d.symbol_kind))?;
                    }

                    if d.intrinsic >= INTRINSIC_COUNT {
                        fail(problems, format!("{} has intrinsic {}, which does not exist", name, d.intrinsic))?;
                    }

                    if d.operator >= token_kind_count() {
                        fail(problems, format!("{} has operator {}, which does not exist", name, d.operator))?;
                    }

                    if d.method_flags > 255 {
                        fail(problems, format!("{} has unknown flags", name))?;
                    }

                    if d.instantiated_from != -1 && !is(d.instantiated_from, Kind::Method) {
                        fail(problems, format!("{} is instantiated from what is no method", name))?;
                    }

                    if !types_ok(&d.type_arguments) || !type_ok(d.return_type) {
                        fail(problems, format!("{} names a type there is not", name))?;
                    }

                    if !d.type_parameters.iter().all(|p| is(*p, Kind::TypeParameter)) {
                        fail(problems, format!("{} has a type parameter that is not one", name))?;
                    }

                    for (p, parameter) in d.parameters.iter().enumerate() {
                        let parameter = *parameter;
                        if !is(parameter, Kind::Parameter) {
                            fail(problems, format!("{} has a parameter that is not one", name))?;
                            break;
                        }

                        if parameter as usize >= file.imports.len() {
                            let ordinal = file.definitions[parameter as usize - file.imports.len()].ordinal;
                            if ordinal != p as i32 {
                                fail(problems, format!("{}'s parameter {} says it is at {}", name, p, ordinal))?;
                            }
                        }
                    }

                    if sym(d.container) && kinds[d.container as usize] != Kind::Type {
                        fail(problems, format!("{} is a method of what is no type", name))?;
                    }
                }
                _ => {}
            }
        }

        if !problems.is_empty() {
            return Err(ASLXException::new(problems.clone()));
        }

        // No walk can loop: containers, bases and generics each end
        Self::acyclic(file, "container", |j| file.definitions[j].container)?;
        Self::acyclic(file, "base type", |j| {
            let d = &file.definitions[j];
            if d.kind == ASLXDefinition::TYPE_KIND && d.base_type >= 0 {
                let base = &file.types[d.base_type as usize];
                if base.tag == ASLXTypeRef::AGGREGATE {
                    return base.symbol;
                }
            }

            -1
        })?;
        Self::acyclic(file, "generic", |j| file.definitions[j].instantiated_from)?;

        // CODE
        for function in &file.functions {
            Self::check_function(file, function, &kinds, problems)?;
        }

        if !problems.is_empty() {
            return Err(ASLXException::new(problems.clone()));
        }

        Self::check_calls(file, problems)?;
        for function in &file.functions {
            Self::check_classes(function, problems)?;
        }

        // EXPORTS and DYNAMIC
        for export in &file.exports {
            if export.function < 0 || export.function as usize >= file.functions.len() || !(1..=2).contains(&export.kind) {
                fail(problems, format!("the export {} names no function", export.name))?;
            }
        }

        if !file.static_initializers.iter().all(|s| is(*s, Kind::Method))
            || !file.generic_static_initializers.iter().all(|s| is(*s, Kind::Method))
        {
            fail(problems, "a static initialiser is no method".to_string())?;
        }

        if !file.constructed_bases.iter().all(|s| is(*s, Kind::Type)) {
            fail(problems, "a constructed base is no type".to_string())?;
        }

        if !file.dynamic_delegates.iter().all(|s| is(*s, Kind::Method)) {
            fail(problems, "a dynamic delegate is no method".to_string())?;
        }

        if !file.dynamic_parameters.iter().all(|(m, ps)| is(*m, Kind::Method) && ps.iter().all(|p| is(*p, Kind::Parameter))) {
            fail(problems, "a dynamic parameter table names what it may not".to_string())?;
        }

        if !file.dynamic_functions.iter().all(|(m, os)| is(*m, Kind::Method) && os.iter().all(|p| is(*p, Kind::Method))) {
            fail(problems, "a dynamic function table names what it may not".to_string())?;
        }

        if !file.dynamic_methods.iter().all(|(t, _, os)| is(*t, Kind::Type) && os.iter().all(|p| is(*p, Kind::Method))) {
            fail(problems, "a dynamic method table names what it may not".to_string())?;
        }

        if !file.dynamic_array_methods.iter().all(|(_, os)| os.iter().all(|p| is(*p, Kind::Method))) {
            fail(problems, "a dynamic array method table names what it may not".to_string())?;
        }

        if !file.dynamic_type_methods.iter().all(|(_, os)| os.iter().all(|p| is(*p, Kind::Method))) {
            fail(problems, "a dynamic type method table names what it may not".to_string())?;
        }

        // DEBUG lines up with CODE
        if let Some(debug) = &file.debug {
            if debug.len() != file.functions.len() {
                fail(problems, "the DEBUG section does not describe every function".to_string())?;
            }

            for function in debug {
                if function.file as i64 > file.file_count() as i64 {
                    fail(problems, "a line table names a file there is not".to_string())?;
                }
            }
        }

        // BUDGET: what the code says
        let counted = Self::budget_of(file);
        if counted != file.budget {
            fail(problems, format!("the budget says {}, the code {}", Self::describe(&file.budget), Self::describe(&counted)))?;
        }

        if !problems.is_empty() {
            return Err(ASLXException::new(problems.clone()));
        }

        Ok(())
    }

    fn describe(b: &ASLXBudget) -> String {
        format!(
            "{} functions, {} instructions, {} registers, {} slots, {} statics, {} string bytes",
            b.functions, b.instructions, b.most_registers, b.most_slots, b.static_words, b.string_bytes
        )
    }

    // A definition's chain through `next` (a symbol number, or -1) must end: imports end it, and so does -1
    fn acyclic(file: &ASLXFile, what: &str, next: impl Fn(usize) -> i32) -> ASLXResult<()> {
        let count = file.definitions.len();
        let imports = file.imports.len() as i64;
        let mut state = vec![0u8; count];
        let mut path = Vec::new();
        for start in 0..count {
            if state[start] != 0 {
                continue;
            }

            path.clear();
            let mut at = start;
            loop {
                if state[at] == 2 {
                    break;
                }

                if state[at] == 1 {
                    return Err(ASLXException::one(format!(
                        "definition {} ({}) is its own {}",
                        file.imports.len() + at,
                        file.definitions[at].name,
                        what
                    )));
                }

                state[at] = 1;
                path.push(at);
                let to = next(at) as i64 - imports;
                if to < 0 || to >= count as i64 {
                    break;
                }

                at = to as usize;
            }

            for done in &path {
                state[*done] = 2;
            }
        }

        Ok(())
    }

    // What an instruction makes, as a call passes it: text made of a value is a reference, a comparison a whole number
    // (both typed by what they read)
    fn call_class_of(ip: &ASLXInstruction) -> char {
        match Op::from_u8(ip.op) {
            Some(Op::StringOf) => 'r',
            Some(op) if Ops::is_comparison(op) => 'i',
            _ => Self::class_of(ip.r#type.kind),
        }
    }

    // What a value is, as a call passes it: a whole number, a real one, a reference or a struct
    fn class_of(kind: u8) -> char {
        match kind {
            1..=4 => 'i',
            5 | 6 => 'f',
            7 => 'r',
            8 => 's',
            _ => 'v',
        }
    }

    // No number becomes a reference through a call: a parameter that holds a reference (or a struct, passed by one)
    // is given a reference, a struct, or a slot's word. A number parameter may be given anything (the compiler
    // passes a reference's word for some: a bool test, a handle), which reads it and makes nothing of it.
    fn call_class_fits(wants: char, passes: char, operand_kind: u8) -> bool {
        if wants == passes || operand_kind == ASLXOperand::SLOT {
            return true;
        }

        if wants == 'r' || wants == 's' {
            return (passes == 'r' || passes == 's') && (wants == 's' || passes == 'r');
        }

        true
    }

    // Each call to a function of the file passes as many values as it takes, each of the class its parameter is
    fn check_calls(file: &ASLXFile, problems: &mut Vec<String>) -> ASLXResult<()> {
        let mut bodies: HashMap<i32, &ASLXFunction> = HashMap::new();
        for function in &file.functions {
            if function.symbol >= 0 && bodies.insert(function.symbol, function).is_some() {
                return Err(ASLXException::one(format!("{}: method {} has more than one body", function.name, function.symbol)));
            }
        }

        let calls = [Op::Call as u8, Op::CallVirt as u8, Op::CallIface as u8];
        for function in &file.functions {
            let mut classes = vec!['\0'; function.register_count.max(0) as usize];
            for block in &function.blocks {
                for ip in block {
                    if ip.flags & ASLXInstruction::HAS_RESULT != 0 && ip.flags & ASLXInstruction::RESULT_IS_SLOT == 0 {
                        classes[ip.result as usize] = Self::call_class_of(ip);
                    }
                }
            }

            for (b, block) in function.blocks.iter().enumerate() {
                for ip in block {
                    if !calls.contains(&ip.op) {
                        continue;
                    }

                    let Some(callee) = bodies.get(&ip.symbol) else { continue };
                    if ip.flags & ASLXInstruction::HAS_RESULT != 0 && Self::class_of(ip.r#type.kind) != Self::class_of(callee.return_type.kind) {
                        return Err(ASLXException::one(format!(
                            "{}: block {} uses the wrong result class for {}", function.name, b, callee.name
                        )));
                    }

                    let values: Vec<&ASLXOperand> = ip.operands.iter().filter(|o| o.kind != ASLXOperand::BLOCK).collect();
                    if values.len() != callee.parameter_types.len() {
                        problems.push(format!(
                            "{}: block {} calls {} with {} values, it takes {}",
                            function.name,
                            b,
                            callee.name,
                            values.len(),
                            callee.parameter_types.len()
                        ));
                        if problems.len() >= 20 {
                            return Err(ASLXException::new(problems.clone()));
                        }

                        continue;
                    }

                    for (i, value) in values.iter().enumerate() {
                        let wants = Self::class_of(callee.parameter_types[i].kind);
                        let passes = match value.kind {
                            ASLXOperand::REGISTER => classes[value.index as usize],
                            ASLXOperand::PARAMETER => Self::class_of(function.parameter_types[value.index as usize].kind),
                            ASLXOperand::INTEGER => 'i',
                            ASLXOperand::REAL => 'f',
                            ASLXOperand::SLOT => {
                                if value.is_float {
                                    'f'
                                } else {
                                    'i'
                                }
                            }
                            _ => 'v',
                        };
                        if !Self::call_class_fits(wants, passes, value.kind) {
                            problems.push(format!(
                                "{}: block {} passes {} a value of class {} for parameter {}, which takes {}",
                                function.name,
                                b,
                                callee.name,
                                if passes == '\0' { "\0".to_string() } else { passes.to_string() },
                                i,
                                wants
                            ));
                            if problems.len() >= 20 {
                                return Err(ASLXException::new(problems.clone()));
                            }

                            break;
                        }
                    }
                }
            }
        }

        Ok(())
    }

    // The class of a bytecode type: a reference, a struct, nothing, or a number
    pub(crate) fn kind_class(kind: u8) -> char {
        match kind {
            7 => 'r',
            8 => 's',
            0 => 'v',
            _ => 'n',
        }
    }

    // The class of what an instruction writes: an address (of a local, a field, an element, a static), a comparison's
    // bool, a string; otherwise what its type says
    pub(crate) fn result_class(ip: &ASLXInstruction) -> char {
        match Op::from_u8(ip.op) {
            Some(Op::Alloca | Op::FieldAddr | Op::ArrayAddr | Op::StaticAddr) => 'a',
            Some(Op::StringOf) => 'r',
            Some(op) if Ops::is_comparison(op) => 'n',
            _ => Self::kind_class(ip.r#type.kind),
        }
    }

    // Each frame slot's bytecode type: the local reserved there (the allocas that open the entry block, one slot each,
    // a struct's several), -1 for a slot no single-slot local starts
    fn slot_kinds(function: &ASLXFunction, slots: i64) -> Vec<i32> {
        let mut kinds = vec![-1i32; slots.min(ASLXFormat::MOST_REGISTERS as i64).max(0) as usize];
        let mut next: usize = 0;
        let Some(entry) = function.blocks.first() else { return kinds };
        for ip in entry {
            if ip.op != Op::Alloca as u8 {
                break;
            }

            let words = ip.integer.max(1);
            if ip.integer == 1 && next < kinds.len() {
                kinds[next] = ip.r#type.kind as i32;
            }

            next += words.min(ASLXFormat::MOST_REGISTERS as i64) as usize;
            if next >= kinds.len() {
                break;
            }
        }

        kinds
    }

    /// The class of value an operand holds (`Docs/ASLX.md`, "Value classes"): lower case for what an instruction
    /// wrote, upper case for a parameter, `k` a constant, `w` a slot no local holds.
    pub(crate) fn value_class(
        function: &ASLXFunction,
        definers: &[Option<&ASLXInstruction>],
        slot_kinds: &[i32],
        operand: &ASLXOperand,
    ) -> char {
        match operand.kind {
            ASLXOperand::REGISTER => definers[operand.index as usize].map_or('u', Self::result_class),
            ASLXOperand::PARAMETER => {
                Self::kind_class(function.parameter_types[operand.index as usize].kind).to_ascii_uppercase()
            }
            ASLXOperand::SLOT => match slot_kinds.get(operand.index as usize) {
                Some(kind) if *kind >= 0 => Self::kind_class(*kind as u8),
                _ => 'w',
            },
            ASLXOperand::INTEGER | ASLXOperand::REAL => 'k',
            ASLXOperand::BLOCK => 'b',
            ASLXOperand::SYMBOL => 'y',
            _ => '-',
        }
    }

    // A slot's bytecode type (-1: no local holds it) as a class
    fn kept_class(kind: i32) -> char {
        if kind < 0 {
            'w'
        } else {
            Self::kind_class(kind as u8)
        }
    }

    // Whether a value of a class may be kept where a bytecode type is (-1: a slot no local holds): a reference only
    // from a reference (or null: the constant 0, no operand, a word never written), a struct only from a struct; a
    // number from anything
    fn fits(kind: i32, given: char, value: Option<&ASLXOperand>) -> bool {
        match Self::kept_class(kind) {
            'r' => {
                matches!(given, 'r' | 'R' | 'u' | '-')
                    || (given == 'k' && value.is_some_and(|v| v.kind == ASLXOperand::INTEGER && v.constant == 0))
            }
            's' => matches!(given, 's' | 'S' | 'u'),
            'w' => !matches!(given, 'r' | 'R' | 's' | 'S' | 'a'),
            _ => true,
        }
    }

    // Each operand holds a class of value its instruction takes there, and each write puts a value where one of its
    // class may go (a reference's word only where a reference is kept)
    fn check_classes(function: &ASLXFunction, problems: &mut Vec<String>) -> ASLXResult<()> {
        fn fail(problems: &mut Vec<String>, what: String) -> ASLXResult<()> {
            problems.push(what);
            if problems.len() >= 20 {
                return Err(ASLXException::new(problems.clone()));
            }

            Ok(())
        }

        let mut definers: Vec<Option<&ASLXInstruction>> = vec![None; function.register_count.max(0) as usize];
        for block in &function.blocks {
            for ip in block {
                if ip.flags & ASLXInstruction::HAS_RESULT != 0 && ip.flags & ASLXInstruction::RESULT_IS_SLOT == 0 {
                    definers[ip.result as usize] = Some(ip);
                }
            }
        }

        let slot_kinds = Self::slot_kinds(function, Self::slot_limit(function));
        let of = |operand: &ASLXOperand| Self::value_class(function, &definers, &slot_kinds, operand);
        for (b, block) in function.blocks.iter().enumerate() {
            for (i, ip) in block.iter().enumerate() {
                let op = Op::from_u8(ip.op).unwrap_or(Op::Unreachable);
                let at = || format!("{}: block {}, instruction {} ({})", function.name, b, i, Ops::name_of(op));
                for (k, operand) in ip.operands.iter().enumerate() {
                    let given = of(operand);
                    if !origins::takes(op, k, given) {
                        return fail(
                            problems,
                            format!("{}: operand {} is {}, which it is never given", at(), k, origins::describe(given)),
                        );
                    }
                }

                // What it makes is what this opcode makes (an addition is no reference, whatever its type says), and
                // what it reads out of a local is what the local holds
                if ip.flags & ASLXInstruction::HAS_RESULT != 0 {
                    let made = Self::result_class(ip);
                    if !origins::makes(op, made) {
                        return fail(problems, format!("{}: makes {}, which it never does", at(), origins::describe(made)));
                    }
                }

                if op == Op::Load && ip.operands.len() == 1 && ip.operands[0].kind == ASLXOperand::REGISTER {
                    if let Some(held) = definers[ip.operands[0].index as usize] {
                        if held.op == Op::Alloca as u8 {
                            let reads = Self::kind_class(ip.r#type.kind);
                            let holds = Self::kind_class(held.r#type.kind);
                            if reads != holds && (matches!(reads, 'r' | 's') || matches!(holds, 'r' | 's')) {
                                return fail(
                                    problems,
                                    format!(
                                        "{}: reads {} out of a local that holds {}",
                                        at(),
                                        origins::describe(reads),
                                        origins::describe(holds)
                                    ),
                                );
                            }
                        }
                    }
                }

                // Where it writes: its result slot, or what it stores into
                let both = ASLXInstruction::HAS_RESULT | ASLXInstruction::RESULT_IS_SLOT;
                if ip.flags & both == both {
                    let kind = slot_kinds.get(ip.result as usize).copied().unwrap_or(-1);
                    let made = Self::result_class(ip);
                    if !Self::fits(kind, made, None) {
                        return fail(
                            problems,
                            format!(
                                "{}: writes {} into slot {}, which holds {}",
                                at(),
                                origins::describe(made),
                                ip.result,
                                origins::describe(Self::kept_class(kind))
                            ),
                        );
                    }
                }

                let write: Option<(i32, &ASLXOperand)> = match op {
                    Op::Store if ip.operands.len() == 2 => {
                        let to = &ip.operands[1];
                        let local = if to.kind == ASLXOperand::REGISTER { definers[to.index as usize] } else { None };
                        let kind = match local {
                            Some(local) if local.op == Op::Alloca as u8 => local.r#type.kind,
                            _ => ip.r#type.kind,
                        };
                        Some((kind as i32, &ip.operands[0]))
                    }
                    Op::FieldStore | Op::StaticStore | Op::ArrayStore if !ip.operands.is_empty() => {
                        Some((ip.r#type.kind as i32, ip.operands.last().unwrap()))
                    }
                    Op::Ret if ip.operands.len() == 1 => Some((function.return_type.kind as i32, &ip.operands[0])),
                    _ => None,
                };
                if let Some((kind, value)) = write {
                    let given = of(value);
                    if !Self::fits(kind, given, Some(value)) {
                        return fail(
                            problems,
                            format!(
                                "{}: puts {} where {} is kept",
                                at(),
                                origins::describe(given),
                                origins::describe(Self::kept_class(kind))
                            ),
                        );
                    }
                }
            }
        }

        Ok(())
    }

    fn check_function(file: &ASLXFile, function: &ASLXFunction, kinds: &[Kind], problems: &mut Vec<String>) -> ASLXResult<()> {
        // The flow is followed only through a function whose every index is in range
        let mut broken = false;
        let mut fail = |problems: &mut Vec<String>, problem: String| -> ASLXResult<()> {
            broken = true;
            problems.push(problem);
            if problems.len() >= 20 {
                return Err(ASLXException::new(problems.clone()));
            }

            Ok(())
        };

        let name = &function.name;
        let symbols = kinds.len() as i64;
        let blocks = function.blocks.len();
        let registers = function.register_count;
        let parameters = function.parameter_types.len() as i32;
        let slots = Self::slot_limit(function);
        if function.symbol != -1
            && (function.symbol < 0 || function.symbol as i64 >= symbols || kinds[function.symbol as usize] != Kind::Method)
        {
            fail(problems, format!("{}: its symbol is no method", name))?;
        }

        let bc_ok = |t: &ASLXBytecodeType| {
            t.kind <= 8
                && (if t.kind == 7 || t.kind == 8 {
                    t.aggregate == -1
                        || (t.aggregate >= 0 && (t.aggregate as i64) < symbols && kinds[t.aggregate as usize] == Kind::Type)
                } else {
                    true
                })
                && (t.kind != 8 || t.aggregate >= 0)
        };
        if !bc_ok(&function.return_type) || !function.parameter_types.iter().all(bc_ok) {
            fail(problems, format!("{}: its signature names what it may not", name))?;
        }

        if blocks == 0 {
            fail(problems, format!("{} has no blocks", name))?;
            return Ok(());
        }

        if slots > ASLXFormat::MOST_REGISTERS as i64 {
            fail(problems, format!("{} reserves too many slots", name))?;
        }

        let mut defined_by = vec![-1i32; registers.max(0) as usize];

        // Per block: the edges out of it (its terminator's targets and its unwind blocks)
        let mut successors: Vec<Vec<i32>> = vec![Vec::new(); blocks];
        let mut unwinds: Vec<Vec<i32>> = vec![Vec::new(); blocks];
        let op_count = Ops::count();
        for (b, block) in function.blocks.iter().enumerate() {
            if block.is_empty() {
                fail(problems, format!("{}: block {} is empty", name, b))?;
                continue;
            }

            for (i, ip) in block.iter().enumerate() {
                let at = || format!("{}: block {}, instruction {}", name, b, i);
                if ip.op as usize >= op_count {
                    fail(problems, format!("{}: opcode {} does not exist", at(), ip.op))?;
                    continue;
                }

                let op = Op::from_u8(ip.op).unwrap_or(Op::Unreachable);
                let terminator = Ops::is_terminator(op);
                if terminator != (i == block.len() - 1) {
                    fail(
                        problems,
                        if terminator {
                            format!("{}: a terminator before the end of its block", at())
                        } else {
                            format!("{}: block {} does not end in a terminator", name, b)
                        },
                    )?;
                }

                if !bc_ok(&ip.r#type) || (ip.extras & ASLXInstruction::EXTRA_SECOND_TYPE != 0 && !bc_ok(&ip.second_type)) {
                    fail(problems, format!("{}: its type names what it may not", at()))?;
                }

                if ip.declared_type as i64 >= file.types.len() as i64 {
                    fail(problems, format!("{}: its declared type does not exist", at()))?;
                }

                if ip.symbol as i64 >= symbols {
                    fail(problems, format!("{}: its symbol does not exist", at()))?;
                }

                if ip.flags & ASLXInstruction::HAS_UNWIND != 0 {
                    if ip.unwind < 0 || ip.unwind as usize >= blocks {
                        fail(problems, format!("{}: its unwind block does not exist", at()))?;
                    } else {
                        unwinds[b].push(ip.unwind);
                    }
                }

                if ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0 && ip.flags & ASLXInstruction::HAS_RESULT == 0 {
                    fail(problems, format!("{}: a slot result with no result", at()))?;
                }

                if ip.flags & ASLXInstruction::HAS_RESULT != 0 {
                    if ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0 {
                        if ip.result as i64 >= slots || !matches!(ip.result_slot_width, 0 | 1 | 2 | 4 | 8) {
                            fail(problems, format!("{}: its result slot is outside the frame", at()))?;
                        }
                    } else if ip.result >= registers {
                        fail(problems, format!("{}: register {} is past the function's {}", at(), ip.result, registers))?;
                    } else if defined_by[ip.result as usize] != -1 {
                        fail(problems, format!("{}: register {} is defined twice", at(), ip.result))?;
                    } else {
                        defined_by[ip.result as usize] = b as i32;
                    }
                }

                for operand in &ip.operands {
                    match operand.kind {
                        ASLXOperand::REGISTER if operand.index >= registers => {
                            fail(problems, format!("{}: register {} is past the function's {}", at(), operand.index, registers))?
                        }
                        ASLXOperand::PARAMETER if operand.index >= parameters => {
                            fail(problems, format!("{}: parameter {} is past the function's {}", at(), operand.index, parameters))?
                        }
                        ASLXOperand::BLOCK if operand.index as usize >= blocks => {
                            fail(problems, format!("{}: block {} does not exist", at(), operand.index))?
                        }
                        ASLXOperand::BLOCK => successors[b].push(operand.index),
                        ASLXOperand::SYMBOL if operand.index as i64 >= symbols => {
                            fail(problems, format!("{}: symbol {} does not exist", at(), operand.index))?
                        }
                        ASLXOperand::SLOT if operand.index as i64 >= slots || !matches!(operand.width, 1 | 2 | 4 | 8) => {
                            fail(problems, format!("{}: slot {}:{} is outside the frame", at(), operand.index, operand.width))?
                        }
                        _ => {}
                    }
                }

                for target in &ip.case_blocks {
                    if *target < 0 || *target as usize >= blocks {
                        fail(problems, format!("{}: a case goes to a block there is not", at()))?;
                    } else {
                        successors[b].push(*target);
                    }
                }

                if let Some(shape) = shapes::check(ip, kinds) {
                    fail(problems, format!("{} ({}): {}", at(), Ops::name_of(op), shape))?;
                }
            }
        }

        // The edges out of each block: its terminator's targets, then the unwind blocks only an exception reaches
        let mut edges: Vec<Vec<(i32, bool)>> = Vec::with_capacity(blocks);
        for b in 0..blocks {
            let normal: HashSet<i32> = successors[b].iter().copied().collect();
            let mut sorted: Vec<i32> = normal.iter().copied().collect();
            sorted.sort_unstable();
            let mut out: Vec<(i32, bool)> = sorted.into_iter().map(|t| (t, false)).collect();
            let mut extra: Vec<i32> = Vec::new();
            for t in &unwinds[b] {
                if !normal.contains(t) && !extra.contains(t) {
                    extra.push(*t);
                }
            }

            extra.sort_unstable();
            out.extend(extra.into_iter().map(|t| (t, true)));
            edges.push(out);
        }

        if broken {
            return Ok(());
        }

        // A resumable function (an iterator's or an async function's step: its entry dispatches on its state) may
        // read what an earlier step wrote; a frame's reference words start null, so it reads null. Written somewhere
        // is what it needs. Any other function reads only what every path to the read wrote.
        let entry = &function.blocks[0];
        if entry.last().is_some_and(|last| last.op == Op::Switch as u8) {
            for block in &function.blocks {
                for ip in block {
                    for operand in &ip.operands {
                        if operand.kind == ASLXOperand::REGISTER && defined_by[operand.index as usize] == -1 {
                            problems.push(format!("{}: register {} is read and never written", name, operand.index));
                            if problems.len() >= 20 {
                                return Err(ASLXException::new(problems.clone()));
                            }

                            return Ok(());
                        }
                    }
                }
            }

            return Ok(());
        }

        Self::defined_before_use(function, &edges, problems)
    }

    // A forward must-be-defined analysis: a register read in a block is defined on every path from the entry to it.
    // Bit sets of the registers; each block's out-set only shrinks, so it ends within blocks × registers / 64 rounds.
    fn defined_before_use(function: &ASLXFunction, edges: &[Vec<(i32, bool)>], problems: &mut Vec<String>) -> ASLXResult<()> {
        let blocks = function.blocks.len();
        let registers = function.register_count.max(0) as usize;
        let words = registers.div_ceil(64);
        if words == 0 {
            return Ok(());
        }

        // Bound the product as well as the two dimensions. Each block keeps a bit per register.
        const MAX_FLOW_WORDS: usize = (64 << 20) / std::mem::size_of::<u64>();
        if blocks > MAX_FLOW_WORDS / words {
            return Err(ASLXException::one(format!("{}: register data flow exceeds the verification budget", function.name)));
        }

        let mut into: Vec<Vec<u64>> = vec![vec![u64::MAX; words]; blocks];
        let mut reached = vec![false; blocks];
        into[0].fill(0);
        reached[0] = true;
        let mut queue: VecDeque<usize> = VecDeque::new();
        let mut queued = vec![false; blocks];
        queue.push_back(0);
        queued[0] = true;
        let mut current = vec![0u64; words];
        let mut budget: i64 = blocks as i64 * (words as i64 + 1) * 64 + 1024;

        fn meet(
            target: usize,
            leaving: &[u64],
            into: &mut [Vec<u64>],
            reached: &mut [bool],
            queued: &mut [bool],
            queue: &mut VecDeque<usize>,
        ) {
            let mut changed = false;
            if !reached[target] {
                reached[target] = true;
                into[target].copy_from_slice(leaving);
                changed = true;
            } else {
                for (w, word) in into[target].iter_mut().enumerate() {
                    let met = *word & leaving[w];
                    if met != *word {
                        *word = met;
                        changed = true;
                    }
                }
            }

            if changed && !queued[target] {
                queued[target] = true;
                queue.push_back(target);
            }
        }

        while let Some(b) = queue.pop_front() {
            budget -= 1;
            if budget < 0 {
                return Err(ASLXException::one(format!("{}: its blocks cannot be checked in time", function.name)));
            }

            queued[b] = false;
            current.copy_from_slice(&into[b]);

            // An unwind leaves from its instruction: what was defined before it is sure there, its own result is not
            for ip in &function.blocks[b] {
                if ip.flags & ASLXInstruction::HAS_UNWIND != 0 {
                    meet(ip.unwind as usize, &current, &mut into, &mut reached, &mut queued, &mut queue);
                }

                if ip.flags & ASLXInstruction::HAS_RESULT != 0
                    && ip.flags & ASLXInstruction::RESULT_IS_SLOT == 0
                    && (ip.result as usize) < registers
                {
                    current[ip.result as usize >> 6] |= 1u64 << (ip.result & 63);
                }
            }

            for (target, unwind) in &edges[b] {
                if !unwind {
                    meet(*target as usize, &current, &mut into, &mut reached, &mut queued, &mut queue);
                }
            }
        }

        for b in 0..blocks {
            if !reached[b] {
                continue;
            }

            current.copy_from_slice(&into[b]);
            for (i, ip) in function.blocks[b].iter().enumerate() {
                for operand in &ip.operands {
                    if operand.kind == ASLXOperand::REGISTER
                        && (operand.index as usize) < registers
                        && current[operand.index as usize >> 6] & (1u64 << (operand.index & 63)) == 0
                    {
                        problems.push(format!(
                            "{}: block {}, instruction {} reads register {} before it is defined on every path",
                            function.name, b, i, operand.index
                        ));
                        if problems.len() >= 20 {
                            return Err(ASLXException::new(problems.clone()));
                        }

                        return Ok(());
                    }
                }

                if ip.flags & ASLXInstruction::HAS_RESULT != 0
                    && ip.flags & ASLXInstruction::RESULT_IS_SLOT == 0
                    && (ip.result as usize) < registers
                {
                    current[ip.result as usize >> 6] |= 1u64 << (ip.result & 63);
                }
            }
        }

        Ok(())
    }
}

// A definition as a problem names it
struct DefinitionLocation<'a>(i32, &'a str);

impl std::fmt::Display for DefinitionLocation<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "definition {} ({})", self.0, self.1)
    }
}
