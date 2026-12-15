//! The C# binder is one partial class over sixteen files. The struct (every field of every part, each
//! part's fields together, in the order of the files) is here; each other `binder_*.rs` adds an
//! `impl Binder` block with that file's properties and methods.
//!
//! Held as `symbol.rs` describes: symbols, types and bound nodes are cheap `Rc` handles compared by
//! identity, a property is a getter and a `set_` setter taking `&self`. A bound node the C# makes with an
//! object initializer (`new BoundCall { Method = m, Type = t }`) is made with [`bound!`]
//! (`bound!(BoundCall { set_method: m, set_type: t })`).

use std::cell::RefMut;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::diagnostics::{DiagId, DiagnosticBag, Note};
use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder_async::AsyncContext;
use crate::semantics::binder_narrowing::Reference;
use crate::semantics::binder_overloads::GivenProp;
use crate::semantics::bound_tree::*;
use crate::semantics::compilation::{Compilation, ParsedFile};
use crate::semantics::conversion::{ConversionKind, Conversions};
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::semantics::type_scope::TypeScope;
use crate::source::{SourceFile, Span};
use crate::syntax::node::{ParameterMode, TypeSyntax};

/// Makes a bound node as C#'s object initializer does: `new BoundX { A = a, B = b }` is
/// `bound!(BoundX { set_a: a, set_b: b })`, the node made by its parameterless `new()` and each
/// property set in the order written.
macro_rules! bound {
    ($T:ident { $($set:ident : $value:expr),* $(,)? }) => {{
        let node = $T::new();
        $( node.$set($value); )*
        node
    }};
}

pub(crate) use bound;

/// A note pointing into a file of its own (C#'s `new Note(span, message) { File = file }`).
pub(crate) fn note_in(span: Span, message: impl Into<String>, file: Option<Rc<SourceFile>>) -> Note {
    let mut note = Note::new(span, message);
    note.file = file;
    note
}

/// A note with no place (C#'s `new Note(default, message)`).
pub(crate) fn note(message: impl Into<String>) -> Note {
    Note::new(Span::default(), message)
}

/// Works out what one method body means: syntax in, a bound tree out.
///
/// Binding is resolving every name to the declaration it refers to, giving every expression a type,
/// choosing which overload each call means, inserting the conversions the language implies but nobody
/// wrote, and reporting the mistakes that only become visible once types are known.
///
/// One binder per body, because everything it carries — the local scopes, whether it is inside a
/// loop, whether it has seen a `yield` — belongs to that body and to nothing else. Bodies are
/// independent of one another by construction, which is what makes this the phase that could run in
/// parallel.
pub struct Binder {
    // ---- Binder.cs ----
    pub(crate) compilation: Compilation,
    pub(crate) types: TypeSystem,
    pub(crate) conversions: Conversions,
    pub(crate) r#type: Option<TypeSymbol>,
    pub(crate) method: Option<MethodSymbol>,
    pub(crate) file: ParsedFile,
    pub(crate) scopes: Vec<Vec<LocalSymbol>>,
    pub(crate) all_locals: Vec<LocalSymbol>,
    pub(crate) is_static: bool,

    pub(crate) loop_depth: i32,
    pub(crate) switch_depth: i32,
    pub(crate) catch_depth: i32,
    pub(crate) saw_yield: bool,
    pub(crate) uses_self: bool,

    // The names an anonymous function in the body being bound shares with it (see SharedVariables)
    pub(crate) shared: HashSet<String>,

    // ---- BinderAsync.cs ----
    // What the body being bound is, when it is an async function's
    pub(crate) r#async: Option<AsyncContext>,
    pub(crate) spilled: i32,

    // ---- BinderClosures.cs ----
    pub(crate) closures: Vec<BoundAnonymousMethod>,
    pub(crate) dynamic_lambdas: HashMap<BoundUntypedLambda, BoundAnonymousMethod>,
    pub(crate) closure_stack: Vec<BoundAnonymousMethod>,

    /// The scope index below which a name belongs to the enclosing method, per closure being bound.
    ///
    /// Everything declared at or above a closure's floor belongs to it; anything referenced below is
    /// a capture. Keeping it as an index rather than a set of symbols is what makes the test one
    /// comparison however many locals are in scope.
    pub(crate) closure_scope_floor: Vec<usize>,

    pub(crate) receivers: Vec<BoundConditionalReceiver>,

    // Above zero while an expression is bound on trial (what an arrow function gives back): a function
    // inside it is bound for its type and nothing of it is kept
    pub(crate) trial: i32,

    // The bodies written as arrows (`x => x * 2`), by identity (`Rc::as_ptr` of the block)
    pub(crate) arrows: HashSet<usize>,
    pub(crate) current_closure: Option<BoundAnonymousMethod>,
    pub(crate) closure_counter: i32,

    // ---- BinderComponents.cs ----
    pub(crate) component_values: i32,

    // ---- BinderExpressions.cs ----
    /// The syntax node being assigned to, while its target is being bound.
    ///
    /// A property with only a `set` is legal to write and not to read, and the two look identical
    /// until you know which side of an assignment the access is on. Compared by node identity, so a
    /// read nested inside the target — `a.B.C = x` reads `a.B` — is still a read. Held as the node's `id()`.
    pub(crate) write_target: Option<usize>,

    // ---- BinderNarrowing.cs ----
    /// What is known at this point of the body.
    pub(crate) facts: HashMap<Reference, ASLType>,

    /// Every reference written, in order, so a scope can forget what was written inside it.
    pub(crate) written: Vec<Reference>,

    /// The conversions narrowing made, seen through when a reference is named again.
    pub(crate) narrowings: HashSet<BoundExpression>,

    /// The syntax being bound as a place (written, incremented, passed by `ref`), which is the
    /// variable and not what is known of its value.
    pub(crate) place: Option<usize>,

    // ---- BinderOperators.cs ----
    // A `?:` of two object types, made their union: its branches as they were before
    pub(crate) union_branches: HashMap<BoundConditional, (BoundExpression, BoundExpression)>,

    // ---- BinderOverloads.cs ----
    pub(crate) lambda_results: HashMap<(BoundUntypedLambda, ASLType), Option<ASLType>>,

    // The props each call's arguments were given, by the arguments built (C# keys the list itself; here
    // its first argument, which is that list's alone)
    pub(crate) given_props: HashMap<BoundArgument, Vec<GivenProp>>,

    // ---- BinderRecords.cs ----
    // The fields of records being written (`counts[k] = n`), each with what the record holds
    pub(crate) record_items: HashMap<BoundExpression, ASLType>,

    // ---- BinderStatements.cs ----
    pub(crate) is_iterator: bool,
    pub(crate) element_type: Option<ASLType>,

    // Names the element of a `foreach` taken apart is held by, one each
    pub(crate) elements: i32,

    // The values a function returns while its return type is being worked out (null when it is not)
    pub(crate) inferred_returns: Option<Vec<BoundExpression>>,
}

impl Binder {
    /// Whether the body yielded, and so is an iterator.
    pub fn is_iterator(&self) -> bool {
        self.saw_yield
    }

    /// Whether the body read `self`.
    ///
    /// What lets a method that never touches the instance be called without loading one.
    pub fn uses_self(&self) -> bool {
        self.uses_self
    }

    /// Every local declared anywhere in the body, in declaration order.
    ///
    /// Kept past the scope that declared it because an iterator turns every local into a field of its
    /// state machine, and by then the frame it lived in is gone.
    pub fn locals(&self) -> &[LocalSymbol] {
        &self.all_locals
    }

    /// Creates a binder for one body.
    ///
    /// * `compilation` - Everything being compiled.
    /// * `file` - The file the body was written in.
    /// * `type` - The type it belongs to, if any.
    /// * `method` - The method it belongs to, if any.
    pub fn new(compilation: Compilation, file: ParsedFile, r#type: Option<TypeSymbol>, method: Option<MethodSymbol>) -> Binder {
        let types = compilation.types();
        let conversions = Conversions::new(compilation.types());
        let is_static = method.as_ref().is_some_and(|m| m.is_static());
        Binder {
            compilation,
            types,
            conversions,
            r#type,
            method,
            file,
            scopes: Vec::new(),
            all_locals: Vec::new(),
            is_static,
            loop_depth: 0,
            switch_depth: 0,
            catch_depth: 0,
            saw_yield: false,
            uses_self: false,
            shared: HashSet::new(),
            r#async: None,
            spilled: 0,
            closures: Vec::new(),
            dynamic_lambdas: HashMap::new(),
            closure_stack: Vec::new(),
            closure_scope_floor: Vec::new(),
            receivers: Vec::new(),
            trial: 0,
            arrows: HashSet::new(),
            current_closure: None,
            closure_counter: 0,
            component_values: 0,
            write_target: None,
            facts: HashMap::new(),
            written: Vec::new(),
            narrowings: HashSet::new(),
            place: None,
            union_branches: HashMap::new(),
            lambda_results: HashMap::new(),
            given_props: HashMap::new(),
            record_items: HashMap::new(),
            is_iterator: false,
            element_type: None,
            elements: 0,
            inferred_returns: None,
        }
    }

    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(crate) fn find_local(&self, name: &str) -> Option<LocalSymbol> {
        // Innermost first, so an inner block's local shadows an outer one.
        for scope in self.scopes.iter().rev() {
            for local in scope {
                if local.name() == name {
                    return Some(local.clone());
                }
            }
        }

        None
    }

    /// Declares a local in the innermost scope.
    ///
    /// A local may shadow an **outer** local — that is what nested scopes are for — but not one in
    /// the same block, and not a parameter, which would make the parameter unreachable for the rest
    /// of the body.
    pub(crate) fn declare_local(&mut self, name: &str, r#type: ASLType, span: Span, is_const: bool, stands_for_parameter: bool) -> LocalSymbol {
        let existing = self.scopes.last().and_then(|scope| scope.iter().find(|e| e.name() == name).cloned());
        if let Some(existing) = existing {
            self.report(DiagId::DuplicateLocal, span, format!("'{}' is already declared in this block", name))
                .push(note_in(existing.span(), "the first declaration", existing.file()));
        }

        // A shared parameter's box takes its name on purpose: from then on the name means the box
        if let (Some(method), false) = (self.method.clone(), stands_for_parameter) {
            if let Some(parameter) = method.parameters().into_iter().find(|p| p.scope_name() == name) {
                self.report(DiagId::DuplicateLocal, span, format!("'{}' is already a parameter", name))
                    .push(note_in(parameter.span(), "declared here", parameter.file()));
            }
        }

        let local = LocalSymbol::new(name, r#type);
        local.set_container(self.method.clone().map(Symbol::Method));
        local.set_span(span);
        local.set_file(Some(self.file.file()));
        local.set_is_const(is_const);

        if let Some(scope) = self.scopes.last_mut() {
            scope.push(local.clone());
        }

        self.all_locals.push(local.clone());
        local
    }

    // Whether the lint that needs types runs here: the file is the user's, not the library's (loaded as the library, or
    // compiled from its sources, as the editor does when one of its files is open)
    pub(crate) fn linting(&self) -> bool {
        self.compilation.lint()
            && !crate::scripting::standard_library::StandardLibrary::owns(&self.file.file())
            && !crate::semantics::linter::Linter::is_library(&self.file.unit())
    }

    pub(crate) fn report(&self, id: DiagId, span: Span, message: impl Into<String>) -> RefMut<'_, Vec<Note>> {
        let file = self.file.file();
        let message = message.into();
        RefMut::map(self.compilation.diagnostics_mut(), move |d: &mut DiagnosticBag| d.report(id, span, message, Some(&file)))
    }

    pub(crate) fn make_error(&self, span: Span) -> BoundExpression {
        bound!(BoundError { set_type: self.types.error(), set_span: span }).into()
    }

    pub(crate) fn resolve_type_syntax(&self, syntax: Option<&TypeSyntax>) -> ASLType {
        match syntax {
            None => self.types.error(),
            Some(syntax) => TypeScope::new(self.compilation.clone(), self.file.clone(), self.r#type.clone(), self.method.clone()).resolve_type(syntax),
        }
    }

    /// A literal or union value as the plain type it is held as, for operators and tests: `"row" | "column"` is a
    /// string, `1 | 2` an int. A union held as any is left as it is (it has to be narrowed first).
    pub(crate) fn plain(&self, value: BoundExpression) -> BoundExpression {
        if let Some(literal) = value.r#type().as_literal() {
            let span = value.span();
            return bound!(BoundConversion { set_operand: value, set_type: literal.base(), set_span: span }).into();
        }

        let r#type = value.r#type();
        if r#type.as_union().is_some() && r#type.kind() != TypeKind::Any {
            let span = value.span();
            return bound!(BoundConversion { set_operand: value, set_type: self.types.primitive_of(r#type.kind()), set_span: span }).into();
        }

        value
    }

    /// Whether a type is a literal type or a union (checked by value as well as by type).
    pub(crate) fn is_union_like(r#type: &ASLType) -> bool {
        r#type.as_literal().is_some() || r#type.as_union().is_some()
    }

    /// The types a literal type or a union is made of (any other type: itself).
    pub(crate) fn members_of(r#type: &ASLType) -> Vec<ASLType> {
        match r#type.as_union() {
            Some(union) => union.members().to_vec(),
            None => vec![r#type.clone()],
        }
    }

    /// Whether a constant is a literal type's value.
    pub(crate) fn is_literal(constant: &BoundLiteral, literal: &LiteralType) -> bool {
        match literal.value() {
            LiteralValue::String(text) => constant.r#type().kind() == TypeKind::String && constant.text_value() == *text,
            LiteralValue::Long(whole) => constant.r#type().is_integral() && constant.int_value() == *whole,
            LiteralValue::Double(real) => {
                (constant.r#type().is_floating_point() && constant.real_value() == *real)
                    || (constant.r#type().is_integral() && constant.int_value() as f64 == *real)
            }
            LiteralValue::Bool(flag) => constant.r#type().kind() == TypeKind::Bool && constant.bool_value() == *flag,
        }
    }

    /// Whether a type (a member of a union, perhaps) fits another without its value being known.
    pub(crate) fn type_fits(&self, from: &ASLType, to: &ASLType) -> bool {
        if from == to {
            return true;
        }
        if from.is_null() {
            return to.is_null() || (to.as_literal().is_none() && to.is_reference_type());
        }
        if to.as_literal().is_some() || to.is_null() {
            return false;
        }
        if let Some(union) = to.as_union() {
            return union.members().iter().any(|m| self.type_fits(from, m));
        }
        let plain = match from.as_literal() {
            Some(literal) => literal.base(),
            None => from.clone(),
        };
        self.conversions.classify_from_literal(&plain, to, false, 0).is_implicit()
    }

    /// Whether a value may be given where a literal type or a union is wanted: one of its members takes it — a literal by
    /// the value being that constant, any other by its type fitting; a union's or literal's value when all of what it may
    /// hold fits.
    pub(crate) fn union_accepts(&mut self, value: &BoundExpression, target: &ASLType) -> bool {
        // An `any` goes in as TypeScript's does: what it holds is its own affair (ConvertUnion holds it as the union is)
        if value.r#type() == self.types.any() {
            return true;
        }

        // `c ? "auto" : "none"`: each branch is what is wanted, as TypeScript checks it
        if let BoundExpression::Conditional(conditional) = value {
            let written = match self.union_branches.get(conditional) {
                Some(kept) => kept.clone(),
                None => (conditional.when_true(), conditional.when_false()),
            };
            return self.union_accepts(&written.0, target) && self.union_accepts(&written.1, target);
        }

        if Self::is_union_like(&value.r#type()) {
            return Self::members_of(&value.r#type()).iter().all(|m| self.type_fits(m, target));
        }

        let constant = Self::fold_constant(value);
        for wanted in Self::members_of(target) {
            if let Some(literal) = wanted.as_literal() {
                if let Some(constant) = &constant {
                    if !constant.is_null() && Self::is_literal(constant, &literal) {
                        return true;
                    }
                }
            } else if wanted.is_null() {
                if value.r#type().is_null() {
                    return true;
                }
            } else if self.converts_implicitly(value, &wanted) {
                return true;
            }
        }

        false
    }

    /// A conversion into or out of a literal type or a union. In: checked against its members, then held as it is held
    /// (a string for a union of strings, else boxed as any). Out: only when everything it may hold fits the target
    /// (`"row" | "column"` is a string); else it has to be narrowed first (`if (size is int n)`).
    pub(crate) fn convert_union(&mut self, mut value: BoundExpression, target: &ASLType, span: Span) -> BoundExpression {
        if Self::is_union_like(target) {
            if !self.union_accepts(&value, target) {
                let what = match Self::fold_constant(&value) {
                    Some(constant) if !constant.is_null() && constant.r#type().kind() == TypeKind::String => {
                        format!("\"{}\"", constant.text_value())
                    }
                    _ => value.r#type().to_string(),
                };
                self.report(DiagId::CannotConvert, span, format!("{} is not '{}'", what, target));
                return self.make_error(span);
            }

            // An `any` first as what the union is held as (a string for a union of strings): it is unboxed when it runs
            if value.r#type() == self.types.any() {
                let held = match target.as_literal() {
                    Some(literal) => literal.base(),
                    None => self.types.primitive_of(target.kind()),
                };
                if held.kind() != TypeKind::Any {
                    value = self.convert(value, &held, span);
                }
            }

            return bound!(BoundConversion { set_operand: value, set_type: target.clone(), set_span: span }).into();
        }

        if Self::members_of(&value.r#type()).iter().all(|m| self.type_fits(m, target)) {
            return bound!(BoundConversion { set_operand: value, set_type: target.clone(), set_span: span }).into();
        }

        self.report(DiagId::CannotConvert, span, format!("'{}' may not be '{}'", value.r#type(), target))
            .push(note(format!("narrow it first: 'if (value is {} it) {{ ... }}'", target)));
        self.make_error(span)
    }

    /// A value as a declaration with no type takes it: an object literal is an object of its own
    /// type (`{ d: 23, asd: "asd" }` a `{ d: int, asd: string }`), an array literal an array of what its items
    /// are; anything else as it is.
    pub(crate) fn natural(&mut self, value: BoundExpression) -> BoundExpression {
        if matches!(value, BoundExpression::ObjectLiteral(_) | BoundExpression::ArrayLiteral(_)) {
            if let Some(r#type) = self.natural_type(&value) {
                let span = value.span();
                return self.convert(value, &r#type, span);
            }
        }

        value
    }

    /// The type a literal has standing alone, or null when it cannot have one (it names a type parameter, or
    /// holds a function with no types).
    pub(crate) fn natural_type(&mut self, value: &BoundExpression) -> Option<ASLType> {
        match value {
            BoundExpression::ObjectLiteral(literal) => {
                let members = literal.members();
                let mut fields: Vec<(String, ASLType)> = Vec::with_capacity(members.len());
                for (key, member) in &members {
                    let r#type = self.natural_type(member)?;
                    fields.push((key.clone(), r#type));
                }

                return Some(self.object_type(&fields).into());
            }

            BoundExpression::ArrayLiteral(listed) => {
                // A common element type when all items fit it and lose nothing in it; otherwise the union of their types.
                if listed.splices_arrays() {
                    return None;
                }
                let elements = listed.elements();
                let mut types: Vec<ASLType> = Vec::with_capacity(elements.len());
                for (i, element) in elements.iter().enumerate() {
                    if Self::is_spread(listed, i) {
                        types.push(self.spread_item(element));
                        continue;
                    }
                    let r#type = if element.r#type().is_null() { Some(self.types.null()) } else { self.natural_type(element) };
                    types.push(r#type?);
                }

                let mut common = None;
                for t in &types {
                    if types.iter().all(|item| Self::keeps(item, t, 0)) && self.items_fit(listed, t) {
                        common = Some(t.clone());
                        break;
                    }
                }
                let common = match common {
                    Some(common) => common,
                    None if types.is_empty() => self.types.any(),
                    None => self.types.union(types),
                };
                return Some(self.types.array(&common, 1).into());
            }

            // A function whose parameters are typed has its own type, as a declaration gives it (`{ twice: (x: int) =>
            // x * 2 }`); one whose parameters have none cannot say
            BoundExpression::AnonymousMethod(anonymous) if value.r#type().kind() == TypeKind::Any => {
                return self.natural_delegate(anonymous);
            }

            BoundExpression::UntypedLambda(lambda) => {
                return Some(self.dynamic_lambda(lambda).r#type());
            }

            _ => {}
        }

        // `{ a: null }`: nothing says what it will hold
        let r#type = value.r#type();
        if r#type.is_null() {
            return Some(self.types.any());
        }
        if r#type.is_void() || r#type.is_error() || Self::has_type_parameter(&r#type) {
            return None;
        }
        Some(r#type)
    }

    pub(crate) fn has_type_parameter(r#type: &ASLType) -> bool {
        if r#type.as_type_parameter().is_some() {
            return true;
        }
        if let Some(array) = r#type.as_array() {
            return Self::has_type_parameter(&array.element());
        }
        if let Some(nullable) = r#type.as_nullable() {
            return Self::has_type_parameter(&nullable.element());
        }
        if let Some(aggregate) = r#type.as_aggregate() {
            return aggregate.type_arguments().iter().any(Self::has_type_parameter);
        }
        false
    }

    /// The object type with these fields, a member of the type that first makes one (as a closure's type is: what
    /// makes it part of the program).
    pub(crate) fn object_type(&mut self, fields: &[(String, ASLType)]) -> AggregateType {
        let with: Vec<(String, bool, ASLType)> = fields.iter().map(|(n, t)| (n.clone(), false, t.clone())).collect();
        self.object_type_optional(&with)
    }

    /// [`Binder::object_type`] with fields that may be left out (C#'s second `ObjectType` overload).
    pub(crate) fn object_type_optional(&mut self, fields: &[(String, bool, ASLType)]) -> AggregateType {
        let shape = self.compilation.object_type(fields, self.r#type.clone(), Some(self.file.file()));
        if self.trial == 0 {
            if let Some(r#type) = &self.r#type {
                if self.compilation.unplaced_object_types_mut().remove(&shape) {
                    shape.set_container(Some(Symbol::Type(r#type.clone())));
                    r#type.members_mut().push(Symbol::Type(shape.clone()));
                }
            }
        }

        self.types.aggregate(&shape, &[])
    }

    /// Whether an object type has what another needs: every field it may not leave out, of a type that goes
    /// into the other's; null when it does, else what is wrong.
    pub(crate) fn shape_fits(&self, given: &ASLType, wanted: &ASLType, depth: i32) -> Option<String> {
        let (given_shape, wanted_shape) = match (Self::shape_of(given), Self::shape_of(wanted)) {
            (Some(a), Some(b)) => (a, b),
            _ => return Some("it is not an object type".to_string()),
        };

        // A field's type as this instance has it: `Box<int>`'s `value: T` an int
        let field_type = |field: &FieldSymbol, owner: &ASLType| -> ASLType {
            match owner.as_aggregate() {
                Some(generic) if !generic.type_arguments().is_empty() => self.substituted(&field.r#type(), Some(owner)),
                _ => field.r#type(),
            }
        };

        let given_fields: Vec<FieldSymbol> = given_shape.members().iter().filter_map(|m| m.as_field().cloned()).collect();
        for field in wanted_shape.members().iter().filter_map(|m| m.as_field().cloned()) {
            let Some(found) = given_fields.iter().find(|f| f.name() == field.name()) else {
                if field.is_optional() {
                    continue;
                }
                return Some(format!("it has no '{}'", field.name()));
            };

            let has = field_type(found, given);
            let needs = field_type(&field, wanted);
            if has == needs || self.conversions.has_implicit(&has, &needs) {
                continue;
            }
            if depth < 8 && Self::shape_of(&has).is_some() && Self::shape_of(&needs).is_some() && self.shape_fits(&has, &needs, depth + 1).is_none() {
                continue;
            }
            if depth < 8 {
                if let (Some(from), Some(to)) = (has.as_array(), needs.as_array()) {
                    if Self::shape_of(&from.element()).is_some()
                        && Self::shape_of(&to.element()).is_some()
                        && self.shape_fits(&from.element(), &to.element(), depth + 1).is_none()
                    {
                        continue;
                    }
                }
            }
            return Some(format!("its '{}' is a '{}', not a '{}'", field.name(), has, needs));
        }

        None
    }

    // A value as an array: itself when it is one, an array literal made the array of its own type; null for anything else
    pub(crate) fn array_for(&mut self, value: &BoundExpression) -> Option<BoundExpression> {
        if let BoundExpression::ArrayLiteral(listed) = value {
            if !listed.splices_arrays() {
                if let Some(natural) = self.natural_type(value).and_then(|t| t.as_array()) {
                    return Some(self.make_array(listed, &natural));
                }
            }
        }
        if value.r#type().as_array().is_some_and(|a| a.rank() == 1) {
            return Some(value.clone());
        }
        None
    }

    // Whether an object going into another object type keeps every field it has (`{ width, color }` in a `{ color }` is
    // without its width); what is no object loses nothing
    fn keeps(given: &ASLType, wanted: &ASLType, depth: i32) -> bool {
        if given == wanted || depth >= 8 {
            return true;
        }
        if let Some(nullable) = given.as_nullable() {
            return Self::keeps(&nullable.element(), wanted, depth);
        }
        if let Some(nullable) = wanted.as_nullable() {
            return Self::keeps(given, &nullable.element(), depth);
        }
        if let (Some(from), Some(to)) = (given.as_array(), wanted.as_array()) {
            return Self::keeps(&from.element(), &to.element(), depth + 1);
        }
        let (Some(given), Some(wanted)) = (Self::shape_of(given), Self::shape_of(wanted)) else {
            return true;
        };
        let fields: Vec<FieldSymbol> = wanted.members().iter().filter_map(|m| m.as_field().cloned()).collect();
        let kept = given.members().iter().filter_map(|m| m.as_field()).all(|has| {
            fields.iter().find(|f| f.name() == has.name()).is_some_and(|field| Self::keeps(&has.r#type(), &field.r#type(), depth + 1))
        });
        kept
    }

    // Whether every item of an array literal is a `type` (a spread one's items)
    pub(crate) fn items_fit(&mut self, listed: &BoundArrayLiteral, r#type: &ASLType) -> bool {
        for (i, e) in listed.elements().iter().enumerate() {
            let fits = if Self::is_spread(listed, i) {
                e.is_error() || self.conversions.has_implicit(&self.spread_item(e), r#type)
            } else {
                self.converts_implicitly(e, r#type)
            };
            if !fits {
                return false;
            }
        }
        true
    }

    /// An array literal made the array wanted, each item converted to what it holds; one with spread elements
    /// made by `Arrays.spread`, each item converted to it here.
    pub(crate) fn make_array(&mut self, listed: &BoundArrayLiteral, array: &ArrayType) -> BoundExpression {
        let elements = listed.elements();
        let spreads_any = listed.spreads().contains(&true);
        let span = listed.span();
        let array_type: ASLType = array.clone().into();
        if let Some(items) = array.items() {
            // A tuple: as many items as it has, each its own type (held as the array of their union)
            if spreads_any || elements.len() != items.len() {
                let message = if spreads_any {
                    format!("a '{}' is written item by item, not spread", array_type)
                } else {
                    format!(
                        "a '{}' has {} item{}, and this has {}",
                        array_type,
                        items.len(),
                        if items.len() == 1 { "" } else { "s" },
                        elements.len()
                    )
                };
                self.report(DiagId::CannotConvert, span, message);
                return self.make_error(span);
            }

            let mut converted = Vec::with_capacity(elements.len());
            for (i, e) in elements.iter().enumerate() {
                let item = self.convert(e.clone(), &items[i], e.span());
                converted.push(self.convert(item, &array.element(), e.span()));
            }
            return bound!(BoundArrayCreation {
                set_element_type: array.element(),
                set_elements: converted,
                set_length: Some(bound!(BoundLiteral { set_type: self.types.int(), set_int_value: items.len() as i64, set_span: span }).into()),
                set_type: array_type,
                set_span: span,
            })
            .into();
        }

        if !spreads_any {
            return self.make_items(listed, array);
        }
        let mut parts = Vec::with_capacity(elements.len());
        for (i, element) in elements.iter().enumerate() {
            if !Self::is_spread(listed, i) {
                let item = self.convert(element.clone(), &array.element(), element.span());
                let any = self.types.any();
                parts.push(self.convert(item, &any, element.span()));
                continue;
            }

            if !element.is_error() && !self.conversions.has_implicit(&self.spread_item(element), &array.element()) {
                self.report(DiagId::CannotConvert, element.span(), format!("the items of '{}' are not '{}'", element.r#type(), array.element()));
                return self.make_error(span);
            }

            let any = self.types.any();
            parts.push(self.convert(element.clone(), &any, element.span()));
        }

        let Some(spread) = self.array_methods("spread").first().and_then(|m| m.as_method().cloned()) else {
            return self.make_error(span);
        };
        let items = |binder: &Self, r#type: ASLType, items: Vec<BoundExpression>| -> BoundExpression {
            let count = items.len() as i64;
            bound!(BoundArrayCreation {
                set_element_type: r#type.clone(),
                set_elements: items,
                set_type: binder.types.array(&r#type, 1).into(),
                set_span: span,
                set_length: Some(bound!(BoundLiteral { set_type: binder.types.int(), set_int_value: count, set_span: span }).into()),
            })
            .into()
        };

        let flags: Vec<BoundExpression> = (0..elements.len())
            .map(|i| bound!(BoundLiteral { set_type: self.types.bool(), set_bool_value: Self::is_spread(listed, i), set_span: span }).into())
            .collect();
        let holder = spread.container().and_then(|c| c.as_type().cloned()).expect("a library method's holder");
        bound!(BoundCall {
            set_method: spread,
            set_method_type_arguments: vec![array.element()],
            set_static_owner: Some(self.types.aggregate(&holder, &[]).into()),
            set_arguments: vec![
                BoundArgument::new(items(self, self.types.any(), parts), ParameterMode::Value),
                BoundArgument::new(items(self, self.types.bool(), flags), ParameterMode::Value),
            ],
            set_type: array_type,
            set_span: span,
        })
        .into()
    }

    pub(crate) fn make_items(&mut self, listed: &BoundArrayLiteral, array: &ArrayType) -> BoundExpression {
        let elements = listed.elements();
        let count = elements.len() as i64;
        let element_type = array.element();
        let converted: Vec<BoundExpression> = elements
            .into_iter()
            .map(|e| {
                let span = e.span();
                self.convert(e, &element_type, span)
            })
            .collect();
        bound!(BoundArrayCreation {
            set_element_type: element_type,
            set_elements: converted,
            set_length: Some(bound!(BoundLiteral { set_type: self.types.int(), set_int_value: count, set_span: listed.span() }).into()),
            set_type: array.clone().into(),
            set_span: listed.span(),
        })
        .into()
    }

    /// A literal standing alone: of its own type ([`Binder::natural_type`]), with what it is made as kept for
    /// when nothing converts it (`{ a: 1 }.a`, `"" + [1, 2]`); `any` when it cannot have one.
    pub(crate) fn typed(&mut self, literal: BoundExpression) -> BoundExpression {
        literal.set_type(self.types.any());
        if let Some(natural) = self.natural_type(&literal) {
            literal.set_type(natural.clone());
            let made = match (&literal, natural.as_aggregate(), natural.as_array()) {
                (BoundExpression::ObjectLiteral(written), Some(aggregate), _) => {
                    let definition = aggregate.definition();
                    self.make_shape(written, &aggregate, &definition)
                }
                (BoundExpression::ArrayLiteral(listed), _, Some(array)) => self.make_array(listed, &array),
                _ => literal.clone(),
            };
            if let BoundExpression::ObjectLiteral(o) = &literal {
                o.set_natural(Some(made.clone()));
            }
            if let BoundExpression::ArrayLiteral(a) = &literal {
                a.set_natural(Some(made));
            }
        }

        literal
    }

    /// The shape a type is (`type Card = { ... };`), or null.
    pub(crate) fn shape_of(r#type: &ASLType) -> Option<TypeSymbol> {
        let definition = r#type.as_aggregate()?.definition();
        if definition.is_shape() {
            Some(definition)
        } else {
            None
        }
    }

    /// Whether an object literal makes a shape: each of its keys one of the shape's fields, its value fitting
    /// that field, and every field that may not be left out given.
    // `target` is the shape as it is wanted: a generic one's fields are read at its arguments (`Job<string>`'s `item: T`
    // is a string)
    pub(crate) fn fits_shape(
        &mut self,
        literal: &BoundObjectLiteral,
        shape: &TypeSymbol,
        target: &ASLType,
        fits: &mut dyn FnMut(&mut Binder, &BoundExpression, &ASLType) -> bool,
    ) -> bool {
        let fields: Vec<FieldSymbol> = shape.members().iter().filter_map(|m| m.as_field().cloned()).collect();
        let arguments: Vec<ASLType> = match target.as_aggregate() {
            Some(generic) if !generic.type_arguments().is_empty() => generic.type_arguments().to_vec(),
            _ => Vec::new(),
        };
        let members = literal.members();
        for (key, value) in &members {
            let Some(field) = fields.iter().find(|f| f.name() == key) else {
                return false;
            };
            let wanted = if !arguments.is_empty() { self.types.substitute(&field.r#type(), &arguments) } else { field.r#type() };
            if !fits(self, value, &wanted) {
                return false;
            }
        }

        fields.iter().all(|f| f.is_optional() || members.iter().any(|(k, _)| k == f.name()))
    }

    /// An object literal made into a shape: a new one, each given field set to its value (converted to the field's type);
    /// a key that is no field and a field that may not be left out and is are reported.
    pub(crate) fn make_shape(&mut self, literal: &BoundObjectLiteral, target: &AggregateType, shape: &TypeSymbol) -> BoundExpression {
        let fields: Vec<FieldSymbol> = shape.members().iter().filter_map(|m| m.as_field().cloned()).collect();
        let target_type: ASLType = target.clone().into();
        let span = literal.span();
        let receiver = bound!(BoundConditionalReceiver { set_type: target_type.clone(), set_span: span, set_category: ValueCategory::Variable });
        let members = literal.members();
        let mut actions: Vec<BoundExpression> = Vec::with_capacity(members.len());
        let mut failed = false;
        for (key, value) in &members {
            let Some(field) = fields.iter().find(|f| f.name() == key).cloned() else {
                let listed: Vec<String> = fields.iter().map(|f| format!("{}{}", f.name(), if f.is_optional() { "?" } else { "" })).collect();
                self.report(DiagId::UnknownMember, value.span(), format!("'{}' has no field '{}'", shape.name(), key))
                    .push(note(format!("its fields: {}", listed.join(", "))));
                failed = true;
                continue;
            };

            // A generic one's fields as this instance has them (`Box<int>`'s `value: T` an int)
            let field_type = if !target.type_arguments().is_empty() { self.substituted(&field.r#type(), Some(&target_type)) } else { field.r#type() };
            let converted = self.convert(value.clone(), &field_type, value.span());
            actions.push(
                bound!(BoundAssignment {
                    set_target: bound!(BoundFieldAccess {
                        set_target: Some(receiver.clone().into()),
                        set_field: field,
                        set_type: field_type.clone(),
                        set_span: value.span(),
                        set_category: ValueCategory::Variable,
                    })
                    .into(),
                    set_value: converted,
                    set_type: field_type,
                    set_span: value.span(),
                })
                .into(),
            );
        }

        for missing in fields.iter().filter(|f| !f.is_optional() && !members.iter().any(|(k, _)| k == f.name())) {
            self.report(DiagId::CannotConvert, span, format!("'{}' needs '{}'", shape.name(), missing.name()))
                .push(note(format!("give it, or make it one that may be left out: '{}?: {}'", missing.name(), missing.r#type())));
            failed = true;
        }

        if failed {
            return self.make_error(span);
        }
        bound!(BoundInitializedCreation {
            set_creation: bound!(BoundObjectCreation { set_type: target_type.clone(), set_span: span }).into(),
            set_receiver: receiver,
            set_actions: actions,
            set_type: target_type,
            set_span: span,
        })
        .into()
    }

    // The function types a union (or a nullable one) may hold, in the order written
    pub(crate) fn function_choices(target: &ASLType) -> Option<Vec<ASLType>> {
        let held = match target.as_nullable() {
            Some(nullable) => nullable.element(),
            None => target.clone(),
        };
        let union = held.as_union()?;
        let members = union.members();
        let functions: Vec<ASLType> = members
            .iter()
            .filter(|m| m.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Delegate))
            .cloned()
            .collect();
        // (one is enough beside other types: `PressableStyle | any`, a function of its state or a style)
        if functions.len() > 1 || (functions.len() == 1 && members.len() > 1) {
            Some(functions)
        } else {
            None
        }
    }

    // Whether a union of functions holds `any` too, which a function that is none of them still is
    pub(crate) fn function_choices_hold_any(target: &ASLType) -> bool {
        let held = match target.as_nullable() {
            Some(nullable) => nullable.element(),
            None => target.clone(),
        };
        held.as_union().is_some_and(|u| u.members().iter().any(|m| m.kind() == TypeKind::Any))
    }

    /// Applies an implicit conversion, or reports why it could not.
    ///
    /// Always returns a node of the target type, so a failure costs one diagnostic and never changes
    /// the shape of the tree — every caller can go on reading the result as if it had worked.
    pub(crate) fn convert(&mut self, value: BoundExpression, target: &ASLType, span: Span) -> BoundExpression {
        if value.is_error() || target.is_error() {
            return value;
        }

        let value_type = value.r#type();

        // Into a Record<string, V> and out of one (BinderRecords)
        if value_type != *target && (target.as_record().is_some() || value_type.as_record().is_some()) {
            return self.convert_record(value, target, span);
        }

        // An object or array literal put in an `any` (or an `object`) is an object of its own type
        let splices = matches!(&value, BoundExpression::ArrayLiteral(l) if l.splices_arrays());
        let is_object = matches!(&value, BoundExpression::ObjectLiteral(_));
        if target.kind() == TypeKind::Any
            && (is_object || matches!(&value, BoundExpression::ArrayLiteral(_)))
            && !splices
            && !(is_object && target.as_union().is_some_and(|u| u.members().iter().any(|m| Self::shape_of(m).is_some())))
        {
            let Some(natural) = self.natural_type(&value) else {
                self.report(DiagId::CannotConvert, value.span(), "this object's type cannot be told: a function in it has no type of its own")
                    .push(note("type the function's parameters, or give the object a type: 'const o: Handlers = { ... };'"));
                return self.make_error(span);
            };

            let made = self.convert(value, &natural, span);
            return self.convert(made, target, span);
        }

        // An element's children put in an `any` (`children?: any`): an `any[]`, as they are where an `any[]` is wanted,
        // what takes them spreading the lists among them
        if target.kind() == TypeKind::Any {
            if let BoundExpression::ArrayLiteral(spliced) = &value {
                if spliced.splices_arrays() {
                    let any_array = self.types.array(&self.types.any(), 1);
                    let made = self.make_array(spliced, &any_array);
                    return self.convert(made, target, span);
                }
            }
        }

        // A function written in place where a union of function types is wanted (`((e: Event) => void) | TextHandler`):
        // the first of them it is, so `is` tells them apart (TypeScript would give it the type they share)
        let written_function = matches!(&value, BoundExpression::UntypedLambda(_))
            || (matches!(&value, BoundExpression::AnonymousMethod(_)) && value_type.kind() == TypeKind::Any);
        let is_delegate = value_type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Delegate);
        if written_function || is_delegate {
            if let Some(functions) = Self::function_choices(target) {
                if !functions.is_empty() && !functions.contains(&value_type) {
                    // (one written in place is given the type again: an object literal gives its functions their own first)
                    let into = |binder: &mut Binder, choice: &ASLType| -> BoundExpression {
                        match &value {
                            BoundExpression::AnonymousMethod(anonymous) => binder.bind_anonymous_method_to(anonymous, choice, span),
                            _ => binder.convert(value.clone(), choice, span),
                        }
                    };

                    // A function value that already is one of them, but for its name (`(e: any) => void` where `HandlerOf` is
                    // one), stays that one: it is not made to take what the first of them passes
                    if !matches!(&value, BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_)) {
                        if let Some(same) = functions.iter().find(|f| self.conversions.same_function_frame(&value_type, f)).cloned() {
                            // (made that one through an `any`: a delegate keeps the type it was made as, which is what `is` tests)
                            let made = if value_type == same {
                                value.clone()
                            } else {
                                let any = self.types.any();
                                let boxed = self.convert(value.clone(), &any, span);
                                self.convert(boxed, &same, span)
                            };
                            return bound!(BoundConversion { set_operand: made, set_type: target.clone(), set_span: span }).into();
                        }
                    }

                    // (one whose parameters are written as a member's is that member before one an `any` parameter only takes:
                    // `(e: any) => e.layout` is the `HandlerOf` of `LayoutHandler | HandlerOf`)
                    let mut ordered: Vec<(i32, ASLType)> = Vec::with_capacity(functions.len());
                    for f in &functions {
                        let exact = match Self::delegate_invoke_of(Some(f)) {
                            Some(takes) => self.parameters_fit(&value, &takes, f, true),
                            None => false,
                        };
                        ordered.push((if exact { 0 } else { 1 }, f.clone()));
                    }
                    ordered.sort_by_key(|(rank, _)| *rank);
                    for (_, choice) in &ordered {
                        let reported = self.compilation.diagnostics_mut().count();
                        self.trial += 1;
                        let clean = !into(self, choice).is_error() && self.compilation.diagnostics_mut().count() == reported;
                        self.trial -= 1;
                        self.compilation.diagnostics_mut().truncate_to(reported);

                        if clean {
                            let operand = into(self, choice);
                            return bound!(BoundConversion { set_operand: operand, set_type: target.clone(), set_span: span }).into();
                        }
                    }

                    // None of them, where the union holds `any` too (Pressable's `style`: a function of its state or a style): that
                    if !Self::function_choices_hold_any(target) {
                        self.report(DiagId::HandlerMismatch, span, format!("this function is none of '{}'", target));
                        return self.make_error(span);
                    }
                }
            }
        }

        // An anonymous method has no type until it meets a delegate; this is where it gets one.
        if let BoundExpression::AnonymousMethod(anonymous) = &value {
            if value_type.kind() == TypeKind::Any {
                if target.kind() == TypeKind::Any {
                    let made: BoundExpression = self.dynamic_anonymous(anonymous).into();
                    return self.convert(made, target, span);
                }

                return self.bind_anonymous_method_to(anonymous, target, span);
            }
        }

        if let BoundExpression::UntypedLambda(lambda) = &value {
            if let Some(made) = self.dynamic_lambdas.get(lambda) {
                if made.r#type() == *target {
                    return made.clone().into();
                }
            }
            return if target.kind() == TypeKind::Any {
                let made: BoundExpression = self.dynamic_lambda(lambda).into();
                self.convert(made, target, span)
            } else {
                self.bind_untyped_lambda_to(lambda, target, span)
            };
        }

        // `[a, b]` where an array is wanted is that array: dependencies (`any[]`), each item
        // converted to the element type
        // (An element's children, which splice, only where the items are `any`: what takes them spreads
        // lists itself.)
        if let (BoundExpression::ArrayLiteral(listed), Some(array)) = (&value, target.as_array()) {
            if !listed.splices_arrays() || array.element().kind() == TypeKind::Any {
                return self.make_array(listed, &array);
            }
        }

        // `c ? "column" : "row"` where a union or an object type is wanted: each branch is what is wanted,
        // so two literals are the union's members and two object literals its shape, not first the string or the
        // object type the two had in common
        if let BoundExpression::Conditional(conditional) = &value {
            if value_type != *target && (Self::is_union_like(target) || target.as_nullable().is_some() || Self::shape_of(target).is_some()) {
                // Two object types made their union: each branch as it was written, to be what is wanted
                let (when_true, when_false) = match self.union_branches.remove(conditional) {
                    Some(kept) => kept,
                    None => (conditional.when_true(), conditional.when_false()),
                };
                let when_true = self.convert(when_true, target, span);
                let when_false = self.convert(when_false, target, span);
                if when_true.is_error() || when_false.is_error() {
                    return self.make_error(span);
                }

                conditional.set_when_true(when_true);
                conditional.set_when_false(when_false);
                conditional.set_type(target.clone());
                return value;
            }
        }

        // `{ kind: "a", x: 1 }` where an `A | B` of object types is wanted: the first of them it makes, without a mistake
        if let (BoundExpression::ObjectLiteral(_), Some(union)) = (&value, target.as_union()) {
            let choices = union.members().to_vec();
            if choices.iter().any(|c| Self::shape_of(c).is_some()) {
                for choice in choices.iter().filter(|c| Self::shape_of(c).is_some()) {
                    let reported = self.compilation.diagnostics_mut().count();
                    let made = self.convert(value.clone(), choice, span);
                    let clean = !made.is_error() && self.compilation.diagnostics_mut().count() == reported;
                    self.compilation.diagnostics_mut().truncate_to(reported);
                    if clean {
                        return bound!(BoundConversion { set_operand: made, set_type: target.clone(), set_span: span }).into();
                    }
                }

                self.report(DiagId::CannotConvert, span, format!("this object is none of '{}'", target))
                    .push(note("it has to be one of them: every field it needs, of its type, and no other"));
                return self.make_error(span);
            }
        }

        // An array where an Iterable is wanted (`Query.where(xs, ...)`): the array's items, as the language gives them
        if target.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Interface) {
            if let Some(items) = self.array_for(&value) {
                if let Some(iterable) = self.array_as_items(&items) {
                    if self.conversions.has_implicit(&iterable.r#type(), target) {
                        return self.convert(iterable, target, span);
                    }
                }
            }
        }

        // Into a literal type or a union: only what it may hold; out of one: when everything it may hold fits
        if value_type != *target && (Self::is_union_like(target) || Self::is_union_like(&value_type)) {
            return self.convert_union(value, target, span);
        }

        // `{ title: "Wheat", price: 3 }` where a shape is wanted is that shape
        if let BoundExpression::ObjectLiteral(literal) = &value {
            if let (Some(shape), Some(aggregate)) = (Self::shape_of(target), target.as_aggregate()) {
                return self.make_shape(literal, &aggregate, &shape);
            }
        }

        // An object of one object type where another is wanted: an object type is its fields, so it is that
        // type when it has every field the other needs (made it when it runs)
        if value_type != *target && Self::shape_of(&value_type).is_some() && Self::shape_of(target).is_some() {
            if let Some(missing) = self.shape_fits(&value_type, target, 0) {
                self.report(DiagId::CannotConvert, span, format!("'{}' is not a '{}': {}", value_type, target, missing));
                return self.make_error(span);
            }

            let any = self.types.any();
            let boxed = self.convert(value, &any, span);
            return self.convert_explicit(boxed, target, span);
        }

        // And so does a method named but not called.
        if let BoundExpression::MethodReference(reference) = &value {
            return self.bind_method_reference_to(reference, target, span);
        }

        // `const half: double = count / 2`: whole numbers divided, the fraction gone before the value widens
        if self.linting() && target.is_floating_point() {
            if let BoundExpression::Binary(division) = &value {
                if division.operator() == TokenKind::Slash
                    && division.method().is_none()
                    && division.left().r#type().is_integral()
                    && division.right().r#type().is_integral()
                {
                    let at = if value.span().length() == 0 { span } else { value.span() };
                    self.report(DiagId::IntegerDivision, at, format!("whole numbers divided: the fraction is dropped before it becomes '{}'", target))
                        .push(note("make one of them a double ('count / 2.0', or '(double)count / 2') to keep it"));
                }
            }
        }

        let (is_integer_literal, literal_value, wide) = match &value {
            BoundExpression::Literal(l) if value_type.is_integral() => (true, l.int_value(), l.is_wide_bit_pattern()),
            _ => (false, 0, false),
        };

        if is_integer_literal && target.kind() == TypeKind::Long && wide {
            // Reported at the literal rather than at whatever it is being assigned to: the literal is
            // the thing to change.
            let at = if value.span().length() == 0 { span } else { value.span() };
            self.report(DiagId::BitPatternWidened, at, format!("this is an int bit pattern, and widens to {} as a 'long'", literal_value))
                .push(note("add 'L' to spell the value the digits read as, or cast if the bits are the point"));
        }

        let conversion = self.conversions.classify_from_literal(&value_type, target, is_integer_literal, literal_value);

        if conversion.is_identity() || conversion.kind == ConversionKind::ErrorTolerant {
            return value;
        }

        // An `any` goes wherever it is put, checked when it runs as a cast is; an `object` must be narrowed
        if !conversion.is_implicit() && conversion.exists() && value_type == self.types.any() {
            return self.convert_explicit(value, target, span);
        }

        if !conversion.is_implicit() {
            // A conversion that EXISTS but has to be asked for is a different mistake from one that
            // does not exist, and the fix is different too — so they are different diagnostics.
            if conversion.exists() {
                self.report(DiagId::NeedsCast, span, format!("'{}' does not convert to '{}' on its own", value_type, target))
                    .push(note(format!("write '({})' to convert it explicitly", target)));
            } else {
                self.report(DiagId::CannotConvert, span, format!("cannot convert '{}' to '{}'", value_type, target));
            }

            return self.make_error(span);
        }

        self.fold_conversion(&bound!(BoundConversion {
            set_operand: value,
            set_type: target.clone(),
            set_span: span,
            set_method: conversion.method.clone(),
            set_is_boxing: conversion.kind == ConversionKind::Boxing,
            set_is_string_to_chars: conversion.kind == ConversionKind::StringToChars,
            set_is_chars_to_string: conversion.kind == ConversionKind::CharsToString,
        }))
    }

    /// Applies a conversion the source asked for with a cast.
    pub(crate) fn convert_explicit(&mut self, value: BoundExpression, target: &ASLType, span: Span) -> BoundExpression {
        if value.is_error() || target.is_error() {
            return value;
        }

        let conversion = self.conversions.classify(&value.r#type(), target);
        if conversion.is_identity() || conversion.kind == ConversionKind::ErrorTolerant {
            return value;
        }

        if !conversion.exists() {
            self.report(DiagId::CannotConvert, span, format!("there is no conversion from '{}' to '{}', with or without a cast", value.r#type(), target));
            return self.make_error(span);
        }

        self.fold_conversion(&bound!(BoundConversion {
            set_operand: value,
            set_type: target.clone(),
            set_span: span,
            set_method: conversion.method.clone(),
            set_is_explicit: true,
            set_is_boxing: conversion.kind == ConversionKind::Boxing,
            set_is_unboxing: conversion.kind == ConversionKind::Unboxing,
            set_is_string_to_chars: conversion.kind == ConversionKind::StringToChars,
            set_is_chars_to_string: conversion.kind == ConversionKind::CharsToString,
        }))
    }

    /// Requires a condition to be a `bool`.
    ///
    /// There is no conversion from a number, which is what makes `if (n = 0)` a diagnostic here
    /// rather than a bug that runs.
    pub(crate) fn require_bool(&mut self, value: BoundExpression, context: &str) -> BoundExpression {
        let value = self.plain(value);
        let r#type = value.r#type();
        if value.is_error() || r#type.kind() == TypeKind::Bool {
            return value;
        }

        // An `any` is true or false: null, false, 0, NaN and "" are false, anything else true
        if r#type == self.types.any() {
            let span = value.span();
            return bound!(BoundDynamicTruthy { set_value: value, set_type: self.types.bool(), set_span: span }).into();
        }

        // A `bool?` (an optional flag, `rare?: bool`) is true only when it holds true: `value ?? false`
        if r#type.as_nullable().map_or(false, |n| n.element().kind() == TypeKind::Bool) {
            let span = value.span();
            return bound!(BoundBinary {
                set_operator: TokenKind::QuestionQuestion,
                set_left: value,
                set_right: bound!(BoundLiteral { set_type: self.types.bool(), set_bool_value: false, set_span: span }).into(),
                set_type: self.types.bool(),
                set_span: span,
            })
            .into();
        }

        self.report(DiagId::ConditionNotBool, value.span(), format!("the {} must be 'bool', and this is '{}'", context, r#type))
            .push(note("there is no implicit conversion from a number to 'bool'"));
        self.make_error(value.span())
    }
}
