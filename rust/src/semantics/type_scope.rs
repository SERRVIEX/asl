//! Every method takes `&self`: the pushed type parameters are in a cell, so a scope can be lent to a
//! closure run by [`TypeScope::with_type_parameters`] and still resolve inside it.

use std::cell::RefCell;
use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::compilation::{Compilation, ParsedFile};
use crate::semantics::literals::Literals;
use crate::semantics::r#type::{ASLType, LiteralValue, TypeKind};
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol, TypeParameterSymbol, TypeSymbol};
use crate::source::{SourceFile, Span};
use crate::syntax::node::{Modifier, NameSegment, NamedTypeSyntax, TypeSyntax};

/// Resolves a written type to a real one, in the scope of one file and one type.
///
/// A name is looked for in a fixed order: the type parameters in scope, then the members of the
/// enclosing type and its bases, then the aliases the file declared, then the file's own module,
/// then whatever it imported. The order is what decides which `List` a file means when two
/// modules offer one, and putting the nearest scope first is what makes a type parameter shadow a
/// type of the same name rather than the other way round.
///
/// A name that resolves to nothing reports once and yields the error type, which absorbs everything
/// done to it afterwards — so a misspelled type produces one diagnostic rather than one per use.
pub struct TypeScope {
    compilation: Compilation,
    file: ParsedFile,
    r#type: Option<TypeSymbol>,
    method: Option<MethodSymbol>,
    type_parameters: RefCell<Vec<Vec<TypeParameterSymbol>>>,
}

impl TypeScope {
    /// The file the name was written in.
    pub fn file(&self) -> Rc<SourceFile> {
        self.file.file()
    }

    /// The type it resolves names in, or null at a module's top.
    pub fn container(&self) -> Option<TypeSymbol> {
        self.r#type.clone()
    }

    /// Creates a scope.
    ///
    /// * `compilation` - Everything being compiled.
    /// * `file` - The file the name was written in.
    /// * `type` - The type it was written inside, if any.
    /// * `method` - The method it was written inside, if any, so that method's own type parameters are in scope.
    pub fn new(compilation: Compilation, file: ParsedFile, r#type: Option<TypeSymbol>, method: Option<MethodSymbol>) -> TypeScope {
        TypeScope { compilation, file, r#type, method, type_parameters: RefCell::new(Vec::new()) }
    }

    /// Runs something with extra type parameters in scope.
    ///
    /// * `parameters` - The parameters to add.
    /// * `body` - What to run.
    ///
    /// For a method's own parameters, and for a type's while its constraints are being resolved —
    /// the point at which the type does not yet carry them. Anything the enclosing types declare is
    /// found without this.
    pub fn with_type_parameters(&self, parameters: &[TypeParameterSymbol], body: impl FnOnce()) {
        if parameters.is_empty() {
            body();
            return;
        }

        self.type_parameters.borrow_mut().push(parameters.to_vec());

        // Popped on the way out whether or not the body unwinds (the C#'s `finally`)
        struct Pop<'a>(&'a RefCell<Vec<Vec<TypeParameterSymbol>>>);
        impl Drop for Pop<'_> {
            fn drop(&mut self) {
                self.0.borrow_mut().pop();
            }
        }

        let _pop = Pop(&self.type_parameters);
        body();
    }

    /// Looks a type name up without reporting when it finds nothing.
    ///
    /// * `name` - The simple or dotted name.
    ///
    /// Returns the type, or null.
    ///
    /// For the places that are asking a question rather than resolving a type: whether a bare name is
    /// a type before deciding it is a module, and whether it is one before reporting it unknown.
    pub fn find_type_silently(&self, name: &str) -> Option<TypeSymbol> {
        self.find(&[NameSegment::new(name, Span::default(), Vec::new())])
    }

    /// Resolves a bare name used as a type, arguments and all.
    ///
    /// * `name` - The name as written.
    /// * `type_arguments` - What was written between the angle brackets.
    /// * `span` - Where, for a diagnostic.
    ///
    /// Returns the definition and the instantiation, or null when the name is not a type.
    ///
    /// The arguments are part of the question, not decoration on the answer: `Task` and
    /// `Task<T>` are two types with one name, so resolving the name and then applying the
    /// arguments picks the wrong one and instantiates it with arguments it does not take.
    pub fn find_type_use(&self, name: &str, type_arguments: &[TypeSyntax], span: Span) -> Option<(TypeSymbol, ASLType)> {
        let syntax = NamedTypeSyntax { segments: vec![NameSegment::new(name, span, type_arguments.to_vec())], span };

        let found = self.find(&syntax.segments)?;

        // An alias in an expression is the type it names: `type Clock = System.DateTime;` then
        // `Clock.fromUnixMilliseconds(0)` reaches DateTime's static members
        let declaration = found.declaration();
        let is_alias = match &declaration {
            Some(d) => d.alias_of.is_some(),
            None => self.compilation.known_alias(&found).is_some(),
        };
        if is_alias {
            let aliased = self.resolve_named(&syntax);
            if let Some(aggregate) = aliased.as_aggregate() {
                return Some((aggregate.definition(), aliased.clone()));
            }
        }

        // Written with no arguments where it takes some: the name means the type as it stands, which
        // is what `Context.s_next` inside `Context<T>` says. An arity mistake in an expression is
        // reported where a type is written, not where one is named.
        let r#type = if type_arguments.is_empty() && found.arity() > 0 {
            self.compilation.types().self_type(&found).into()
        } else {
            self.instantiate(&found, &syntax)
        };

        Some((found, r#type))
    }

    /// Resolves a written type.
    ///
    /// * `syntax` - What was written.
    ///
    /// Returns the type, or the error type when it did not resolve.
    pub fn resolve_type(&self, syntax: &TypeSyntax) -> ASLType {
        let types = self.compilation.types();

        match syntax {
            TypeSyntax::PredefinedTypeSyntax(predefined) => self.predefined(predefined.keyword),

            TypeSyntax::TupleTypeSyntax(tuple) => {
                let items: Vec<ASLType> = tuple.items.iter().map(|item| self.resolve_type(item)).collect();
                types.tuple(&items).into()
            }

            TypeSyntax::ArrayTypeSyntax(array) => {
                let element = match &array.element {
                    Some(element) => self.resolve_type(element),
                    None => types.error(),
                };
                types.array(&element, array.rank).into()
            }

            TypeSyntax::NullableTypeSyntax(nullable) => {
                let element = match &nullable.element {
                    Some(element) => self.resolve_type(element),
                    None => types.error(),
                };
                types.nullable(&element)
            }

            TypeSyntax::NamedTypeSyntax(named) => self.resolve_named(named),

            TypeSyntax::LiteralTypeSyntax(literal) => match literal.literal {
                TokenKind::StringLiteral => {
                    types.literal(&types.string(), LiteralValue::String(Literals::text(&literal.text)), &literal.text)
                }
                TokenKind::IntLiteral => {
                    types.literal(&types.int(), LiteralValue::Long(Literals::integer(&literal.text).value), &literal.text)
                }
                TokenKind::DoubleLiteral => {
                    types.literal(&types.double(), LiteralValue::Double(Literals::real(&literal.text)), &literal.text)
                }
                TokenKind::True => types.literal(&types.bool(), LiteralValue::Bool(true), "true"),
                TokenKind::False => types.literal(&types.bool(), LiteralValue::Bool(false), "false"),
                _ => types.null(),
            },

            TypeSyntax::UnionTypeSyntax(union) => {
                let members: Vec<ASLType> = union.members.iter().map(|m| self.resolve_type(m)).collect();
                types.union(members)
            }

            // `keyof Card`: the names of its fields, `"title" | "price"`
            TypeSyntax::KeyofTypeSyntax(keyof) => {
                let of = match &keyof.r#type {
                    Some(of) => self.resolve_type(of),
                    None => types.error(),
                };
                if of.is_error() {
                    return of;
                }

                if let Some(record) = of.as_record() {
                    return record.key();
                }

                if let Some(aggregate) = of.as_aggregate() {
                    let definition = aggregate.definition();
                    if definition.aggregate_kind() != AggregateKind::Delegate {
                        let mut names: Vec<String> = Vec::new();
                        for member in definition.members_ref().iter() {
                            let named = match member {
                                Symbol::Field(_) => true,
                                Symbol::Method(method) => method.is_property_get(),
                                _ => false,
                            };
                            if !member.is_static()
                                && (member.modifiers() & Modifier::Public) != Modifier::None
                                && named
                                && !names.iter().any(|n| n == member.name())
                            {
                                names.push(member.name().to_string());
                            }
                        }

                        if !names.is_empty() {
                            let literals: Vec<ASLType> = names
                                .iter()
                                .map(|n| types.literal(&types.string(), LiteralValue::String(n.clone()), &format!("\"{n}\"")))
                                .collect();
                            return types.union(literals);
                        }
                    }
                }

                self.compilation.diagnostics_mut().error(
                    DiagId::CannotConvert,
                    keyof.span,
                    format!("'{of}' has no fields to name"),
                    Some(&self.file()),
                );
                types.error()
            }

            // `x is Card`: a bool, saying what x is when it is true (the method keeps that)
            TypeSyntax::PredicateTypeSyntax(_) => types.bool(),

            TypeSyntax::IntersectionTypeSyntax(_) => self.compilation.object_type_of(syntax, self, self.r#type.clone()),

            TypeSyntax::ObjectTypeSyntax(shape) => {
                let fields: Vec<(String, bool, ASLType)> =
                    shape.fields.iter().map(|(name, optional, r#type)| (name.clone(), *optional, self.resolve_type(r#type))).collect();
                let made = self.compilation.object_type(&fields, self.r#type.clone(), Some(self.file()));
                types.aggregate(&made, &[]).into()
            }

            #[allow(unreachable_patterns)]
            _ => types.error(),
        }
    }

    /// Whether a name is one of TypeScript's utility types over object types (`Omit<T, K>`, `Pick<T, K>`,
    /// `Partial<T>`, `Required<T>`), and not a type of that name in scope.
    pub(crate) fn is_utility_type(&self, syntax: &TypeSyntax) -> bool {
        let TypeSyntax::NamedTypeSyntax(named) = syntax else {
            return false;
        };

        let [segment] = named.segments.as_slice() else {
            return false;
        };

        let (name, count) = (segment.name.as_str(), segment.type_arguments.len());
        ((matches!(name, "Omit" | "Pick") && count == 2) || (matches!(name, "Partial" | "Required") && count == 1))
            && self.find_type_parameter(name).is_none()
            && self.find(&named.segments).is_none()
    }

    fn predefined(&self, keyword: TokenKind) -> ASLType {
        let types = self.compilation.types();
        match keyword {
            TokenKind::Void => types.void(),
            TokenKind::Bool => types.bool(),
            TokenKind::Byte => types.byte(),
            TokenKind::Int => types.int(),
            TokenKind::Long => types.long(),
            TokenKind::Float => types.float(),
            TokenKind::Double => types.double(),
            TokenKind::Char => types.char(),
            TokenKind::String => types.string(),
            TokenKind::Any => types.any(),
            TokenKind::ObjectKeyword => types.object(),

            // `auto` is not a type; it is a request to infer one, and it reaches here only where the
            // grammar allowed it and the binder has not yet replaced it.
            _ => types.error(),
        }
    }

    fn resolve_named(&self, syntax: &NamedTypeSyntax) -> ASLType {
        let types = self.compilation.types();
        if syntax.segments.is_empty() {
            return types.error();
        }

        let first = &syntax.segments[0];

        if syntax.segments.len() == 1 {
            if let Some(parameter) = self.find_type_parameter(&first.name) {
                return types.parameter(&parameter).into();
            }
        }

        let as_syntax = TypeSyntax::NamedTypeSyntax(Rc::new(syntax.clone()));
        if self.is_utility_type(&as_syntax) {
            return self.compilation.object_type_of(&as_syntax, self, self.r#type.clone());
        }

        // `Record<string, int>`: fields named when it runs, each an int (and not a type of that name in scope)
        if first.name == "Record" && first.type_arguments.len() == 2 && syntax.segments.len() == 1 && self.find(&syntax.segments).is_none() {
            let key = self.resolve_type(&first.type_arguments[0]);
            let value = self.resolve_type(&first.type_arguments[1]);
            if key.is_error() || value.is_error() {
                return types.error();
            }

            if key.kind() != TypeKind::String {
                self.compilation.diagnostics_mut().error(
                    DiagId::CannotConvert,
                    first.type_arguments[0].span(),
                    format!("a Record is keyed by text: 'string', or a union of texts, not '{key}'"),
                    Some(&self.file()),
                );
                return types.error();
            }

            return types.record(&key, &value).into();
        }

        let Some(found) = self.find(&syntax.segments) else {
            let written = syntax.segments.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
            self.compilation.diagnostics_mut().error(
                DiagId::UnresolvedName,
                syntax.span,
                format!("'{written}' does not name a type"),
                Some(&self.file()),
            );
            return types.error();
        };

        // An alias means the type it names
        let declaration = found.declaration();
        if let Some(aliased) = declaration.as_ref().and_then(|d| d.alias_of.clone()) {
            return self.compilation.alias_target(&found, &aliased);
        }

        if declaration.is_none() {
            if let Some(known) = self.compilation.known_alias(&found) {
                return known;
            }
        }

        // `Promise<void>`: a promise with no value is the Promise with no type argument
        if found.arity() == 1 && found.qualified_name() == "System.Promise" {
            if let [only] = syntax.segments[syntax.segments.len() - 1].type_arguments.as_slice() {
                if self.resolve_type(only).is_void() {
                    if let Some(plain) = self.compilation.find_type("System.Promise", 0) {
                        return types.aggregate(&plain, &[]).into();
                    }
                }
            }
        }

        self.instantiate(&found, syntax)
    }

    /// Applies the arguments a name was written with, and the ones it never writes.
    ///
    /// A nested type's first parameters are its enclosing type's, and a name never writes those:
    /// inside `Box<T>`, `Pair` already means `Box<T>.Pair`, and from
    /// outside `Box<int>.Pair` says it once at the front. So they are supplied here rather
    /// than demanded of the writer.
    fn instantiate(&self, found: &TypeSymbol, syntax: &NamedTypeSyntax) -> ASLType {
        let types = self.compilation.types();
        let arity = found.arity() as usize;
        let mut arguments: Vec<ASLType> = Vec::with_capacity(arity);

        if found.inherited_type_parameters() > 0 {
            arguments.extend(self.outer_arguments(found, syntax));
        }

        for argument in &syntax.segments[syntax.segments.len() - 1].type_arguments {
            arguments.push(self.resolve_type(argument));
        }

        if arguments.len() != arity {
            // Reported once with both counts. A generic named without its arguments is the common
            // mistake, and "takes 2, found 0" is the whole of what the writer needs.
            self.compilation.diagnostics_mut().error(
                DiagId::TypeArgumentCount,
                syntax.span,
                format!(
                    "'{}' takes {} type argument{}, found {}",
                    found.name(),
                    arity,
                    if arity == 1 { "" } else { "s" },
                    arguments.len()
                ),
                Some(&self.file()),
            );

            // Padded with the error type, so one arity mistake does not become a second diagnostic at
            // every use of the result.
            while arguments.len() < arity {
                arguments.push(types.error());
            }

            arguments.truncate(arity);
        }

        self.compilation.note_constrained(found, &arguments, syntax.span, Some(self.file()));
        types.aggregate(found, &arguments).into()
    }

    fn outer_arguments(&self, found: &TypeSymbol, syntax: &NamedTypeSyntax) -> Vec<ASLType> {
        let inherited = found.inherited_type_parameters() as usize;
        let types = self.compilation.types();

        // Written as `Box<int>.Pair`: the segment before the last carries them.
        if syntax.segments.len() > 1 {
            let before = &syntax.segments[syntax.segments.len() - 2];
            if before.type_arguments.len() == inherited {
                return before.type_arguments.iter().map(|a| self.resolve_type(a)).collect();
            }
        }

        // Written from inside the enclosing type, or one nested in it: its own parameters are what
        // the bare name means there.
        let mut enclosing = self.r#type.clone();
        while let Some(at) = enclosing {
            let parameters = at.type_parameters();
            if parameters.len() >= inherited {
                return parameters.iter().take(inherited).map(|p| types.parameter(p).into()).collect();
            }

            enclosing = match at.container() {
                Some(Symbol::Type(outer)) => Some(outer),
                _ => None,
            };
        }

        vec![types.error(); inherited]
    }

    /// The enclosing types are read at the moment of the lookup rather than copied when the scope was
    /// made. That is not a style choice: a type's own parameters are created by the very pass that
    /// then resolves its base list, so a scope holding a snapshot would resolve
    /// `class Labelled<T> extends Box<T>` against a list that was empty when it was
    /// taken. Reading through also gives a nested type its outer type's parameters for free, with no
    /// dependency on which of the two was declared first. The method's own list comes first of all,
    /// so a method's `T` shadows its type's.
    fn find_type_parameter(&self, name: &str) -> Option<TypeParameterSymbol> {
        // Innermost first, so a method's parameter shadows its type's of the same name.
        for pushed in self.type_parameters.borrow().iter().rev() {
            if let Some(found) = Self::r#match(pushed, name) {
                return Some(found);
            }
        }

        if let Some(method) = &self.method {
            if let Some(own) = Self::r#match(&method.type_parameters(), name) {
                return Some(own);
            }
        }

        let mut owner: Option<Symbol> = self.r#type.clone().map(Symbol::Type);
        while let Some(at) = owner {
            if let Symbol::Type(enclosing) = &at {
                if let Some(declared) = Self::r#match(&enclosing.type_parameters(), name) {
                    return Some(declared);
                }
            }

            owner = at.container();
        }

        None
    }

    fn r#match(parameters: &[TypeParameterSymbol], name: &str) -> Option<TypeParameterSymbol> {
        parameters.iter().find(|p| p.name() == name).cloned()
    }

    /// Resolves a written name, following the dots into nested types.
    ///
    /// A dotted name is either a type nested in a type or a name qualified by its module, and which
    /// one it is depends only on whether the head names a type. Without the nested walk a dotted name
    /// silently resolves to its *first* segment, so `Events.HandlerOf` means
    /// `Events` — and the mistake surfaces far away, as a conversion failure at every call that
    /// passes one.
    fn find(&self, segments: &[NameSegment]) -> Option<TypeSymbol> {
        if segments.len() == 1 {
            return self.find_head(segments);
        }

        // The nested reading first: `Events.HandlerOf` names a type inside a type, and the head has
        // to BE a type for that to mean anything. When it is not — `System.Exception` — the head is a
        // module and the whole thing is one qualified name.
        let mut nested = self.find_head(&segments[..1]);
        let mut i = 1;
        while i < segments.len() {
            let Some(at) = nested else {
                break;
            };

            nested = Self::nested_named(&at, &segments[i].name);
            i += 1;
        }

        nested.or_else(|| self.find_head(segments))
    }

    // The type of this name among a type's members
    fn nested_named(owner: &TypeSymbol, name: &str) -> Option<TypeSymbol> {
        owner.members_ref().iter().find_map(|m| match m {
            Symbol::Type(t) if t.name() == name => Some(t.clone()),
            _ => None,
        })
    }

    fn find_head(&self, segments: &[NameSegment]) -> Option<TypeSymbol> {
        let simple = segments[0].name.as_str();
        let arity = segments[segments.len() - 1].type_arguments.len() as i32;
        let qualified = segments.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");

        // A nested type of the enclosing type, or of one of its bases.
        let mut enclosing = self.r#type.clone();
        while let Some(at) = enclosing {
            if let Some(nested) = Self::nested_named(&at, simple) {
                return Some(nested);
            }

            enclosing = at.base_symbol();
        }

        let unit = self.file.unit();

        // The file's own module, before anything it imported: a type declared beside you wins over
        // one you asked for.
        let own_module = unit.module_name.join(".");
        if let Some(own) = self.compilation.module_named(&own_module).and_then(|m| m.find(simple, arity)) {
            return Some(own);
        }

        for import in &unit.imports {
            // `import { A, B } from M` brings in exactly those names; `import M` brings in the lot.
            if !import.names.is_empty() && !import.names.iter().any(|n| n == simple) {
                continue;
            }

            let imported = import.parts.join(".");
            if let Some(found) = self.compilation.module_named(&imported).and_then(|m| m.find(simple, arity)) {
                return Some(found);
            }
        }

        self.compilation.find_type(&qualified, arity).or_else(|| self.compilation.find_type(simple, arity))
    }
}
