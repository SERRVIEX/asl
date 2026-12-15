//! C#'s `out` parameters of `MatchArguments` and `MatchNamed` are `&mut` ones; its `Explain` delegate
//! is [`Explain`], passed as `Option<&mut Explain>`.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::semantics::binder::{bound, note, note_in, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::source::Span;
use crate::syntax::expressions::Expression;
use crate::syntax::node::ParameterMode;
use crate::syntax::statements::{BlockStatement, Statement};
use crate::syntax::syntax_walker::{walk_expression, walk_statement, SyntaxWalker};

/// Says why, when a caller asked (C#'s `whyNot?.Invoke($"...")`).
macro_rules! explain {
    ($why_not:expr, $($arg:tt)*) => {
        if let Some(why) = $why_not.as_deref_mut() {
            why(format!($($arg)*));
        }
    };
}

/// What one call wrote, in the form overload resolution needs.
///
/// Kept as parallel lists rather than a list of records because every stage below asks a different
/// question of a different column — applicability walks the modes, matching walks the names, building
/// walks the values — and none of them wants the others in cache.
///
/// The two readings of a trailing `{ … }` are both here at once. A brace written where an
/// argument goes is an object literal *and* one of the call's named groups; which it is depends on
/// the method the call reaches, so `expanded` holds the second reading and the method
/// picks. The values are bound once and shared, so a mistake inside the braces is reported once.
#[derive(Clone, Default)]
pub struct ArgumentList {
    /// Each argument, bound.
    pub values: Vec<BoundExpression>,

    /// How each is passed.
    pub modes: Vec<ParameterMode>,

    /// Where each was written.
    pub spans: Vec<Span>,

    /// The name each was given, or empty for a positional one.
    pub names: Vec<String>,

    /// Which `{ }` each came out of: 0 bare, 1+ that group, [`ArgumentList::ANY_GROUP`].
    pub from_group: Vec<u8>,

    /// The label written before the dot on an element attribute, or empty.
    pub labels: Vec<String>,

    /// Type arguments written at the call site.
    ///
    /// Written, not inferred. Overload resolution needs them: a parameter typed
    /// `Iterable<T>` only accepts a `List<int>` once `T` is known, and
    /// inference cannot get there from an argument that merely implements the interface.
    pub explicit_type_arguments: Vec<ASLType>,

    /// For each `{ }` written, how many slots came before it.
    ///
    /// A group's place in the list is part of the signature — `f({ }, int)` and `f(int, { })`
    /// are different methods — so the call has to say where it put each one.
    pub group_positions: Vec<i32>,

    /// The same call read as "the last argument is the named group".
    pub expanded: Option<Box<ArgumentList>>,

    /// Whether each one may be null for "not given": an optional field of a value passed for a destructured
    /// parameter (`f(n, opts)`), which takes the parameter's default where it is null.
    pub may_be_not_given: Vec<bool>,

    /// Whether each one is a field of a value passed for a destructured parameter, which the parameter may
    /// not take (a value may have more fields than are destructured; a literal's every key must be taken).
    pub spare: Vec<bool>,
}

impl ArgumentList {
    /// The group number meaning "whichever parameter carries this name".
    ///
    /// An element attribute — `<UI.Button width={2} />` — writes no braces, so its name
    /// reaches a positional parameter or one in any group.
    pub const ANY_GROUP: u8 = 0xFF;

    /// How many arguments there are.
    pub fn count(&self) -> usize {
        self.values.len()
    }

    /// An empty list (C#'s `new ArgumentList()`).
    pub fn new() -> ArgumentList {
        ArgumentList::default()
    }

    /// Adds one argument.
    ///
    /// * `value` - Its bound value.
    /// * `mode` - How it is passed.
    /// * `span` - Where it was written.
    /// * `name` - The name it was given, or empty.
    /// * `group` - Which brace group it came from.
    /// * `label` - The label before the dot, or empty.
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        value: BoundExpression,
        mode: ParameterMode,
        span: Span,
        name: &str,
        group: u8,
        label: &str,
        may_be_not_given: bool,
        spare: bool,
    ) {
        self.spare.push(spare);
        self.values.push(value);
        self.modes.push(mode);
        self.spans.push(span);
        self.names.push(name.to_string());
        self.from_group.push(group);
        self.labels.push(label.to_string());
        self.may_be_not_given.push(may_be_not_given);
    }

    /// [`ArgumentList::add`] with C#'s defaults: no name, no group, no label.
    pub fn add_value(&mut self, value: BoundExpression, mode: ParameterMode, span: Span) {
        self.add(value, mode, span, "", 0, "", false, false);
    }
}

/// Says why a candidate did not fit (C#'s `delegate void Explain(string why)`).
pub type Explain<'a> = dyn FnMut(String) + 'a;

/// The props a call was given, each where it went: a parameter (`parameter`), or a `...rest` (`rest_of`).
#[derive(Clone, Debug)]
pub struct GivenProp {
    pub order: i32,
    pub prop: String,
    pub parameter: i32,
    pub rest_of: i32,
    pub value: BoundExpression,
}

impl GivenProp {
    pub fn new(order: i32, prop: String, parameter: i32, rest_of: i32, value: BoundExpression) -> GivenProp {
        GivenProp { order, prop, parameter, rest_of, value }
    }
}

// A `return value;` in a body, not counting the functions inside it
pub(crate) struct ValueReturns {
    found: bool,
}

impl ValueReturns {
    pub fn new() -> ValueReturns {
        ValueReturns { found: false }
    }

    pub fn find(&mut self, body: &Rc<BlockStatement>) -> bool {
        self.visit_statement(Some(&Statement::BlockStatement(body.clone())));
        self.found
    }
}

impl SyntaxWalker for ValueReturns {
    fn visit_statement(&mut self, statement: Option<&Statement>) {
        if let Some(Statement::ReturnStatement(written)) = statement {
            if written.value.is_some() {
                self.found = true;
            }
        }

        walk_statement(self, statement);
    }

    fn visit_expression(&mut self, expression: Option<&Expression>) {
        if !matches!(expression, Some(Expression::AnonymousMethodExpression(_))) {
            walk_expression(self, expression);
        }
    }
}

/// Choosing which method a call means.
impl Binder {
    /// The argument index standing for a parameter nothing filled.
    pub(crate) const NO_ARGUMENT: i32 = -1;

    // The keyword a mode is written with
    pub(crate) fn mode_word(mode: ParameterMode) -> &'static str {
        match mode {
            ParameterMode::Ref => "ref",
            ParameterMode::Out => "out",
            ParameterMode::In => "in",
            _ => "",
        }
    }

    /// A method as a message shows it: its parameters by type, a `{ }` group by name and type as it
    /// is written and passed (`card({ label: string, width?: int })`).
    pub(crate) fn shown(method: &MethodSymbol) -> String {
        let parameters = method.parameters();
        let mut parts: Vec<String> = Vec::new();
        let mut i = 0;
        while i < parameters.len() {
            let parameter = &parameters[i];
            if !parameter.is_named() {
                parts.push(parameter.r#type().to_string());
                i += 1;
                continue;
            }

            let mut group: Vec<String> = Vec::new();
            while i < parameters.len() && parameters[i].is_named() && parameters[i].group() == parameter.group() {
                let member = &parameters[i];
                group.push(format!("{}{}: {}", member.name(), if member.default_value().is_none() { "" } else { "?" }, member.r#type()));
                i += 1;
            }

            parts.push(format!("{{ {} }}", group.join(", ")));
        }

        format!("{}({})", method.name(), parts.join(", "))
    }

    /// The reading of a call that suits one method.
    ///
    /// The group expanded when the method declares one, and the call as written otherwise.
    pub(crate) fn arguments_for(method: &MethodSymbol, arguments: &ArgumentList) -> ArgumentList {
        match &arguments.expanded {
            Some(expanded) if method.parameters().iter().any(|p| p.is_named()) => {
                // Filled after the expansion was built, so it is carried across here rather than at
                // construction.
                let mut expanded = (**expanded).clone();
                expanded.explicit_type_arguments = arguments.explicit_type_arguments.clone();
                expanded
            }
            _ => arguments.clone(),
        }
    }

    /// For each parameter, which argument fills it — or [`Binder::NO_ARGUMENT`] for one left out.
    ///
    /// Applicability and argument building both need exactly this and have to agree, so it is worked
    /// out once here rather than twice in two shapes.
    pub(crate) fn match_arguments(
        method: &MethodSymbol,
        arguments: &ArgumentList,
        slots: &mut Vec<i32>,
        varargs: &mut Vec<i32>,
        mut why_not: Option<&mut Explain>,
    ) -> bool {
        let parameters = method.parameters();
        *slots = vec![Self::NO_ARGUMENT; parameters.len()];
        *varargs = Vec::new();

        let has_varargs = parameters.last().is_some_and(|p| p.is_varargs());
        let varargs_at = if has_varargs { parameters.len() as i32 - 1 } else { Self::NO_ARGUMENT };

        let place = |slots: &mut Vec<i32>, varargs: &mut Vec<i32>, parameter: usize, argument: i32| {
            slots[parameter] = argument;
            if parameter as i32 == varargs_at {
                varargs.push(argument);
            }
        };

        // How many arguments a caller writes without naming them. The group is not among them wherever
        // it sits: `f(int index, { int size }, bool on)` takes TWO positional arguments, with the
        // props written in braces between them.
        let positional_count = parameters.iter().filter(|p| !p.is_named()).count();

        if !Self::check_group_placement(&parameters, arguments, positional_count, why_not.as_deref_mut()) {
            return false;
        }

        let mut next = 0usize;
        for i in 0..arguments.count() {
            if !arguments.names[i].is_empty() {
                // A prop no member of its group takes: the group's `...rest` has it
                if Self::rest_for(&parameters, arguments, i) >= 0 {
                    continue;
                }

                // A field of a given value no parameter of its group takes: left where it is (a spread's go to any
                // parameter of their name, as an attribute does)
                if arguments.spare[i]
                    && !parameters.iter().any(|p| {
                        p.name() == arguments.names[i]
                            && !p.is_props_rest()
                            && (p.group() == arguments.from_group[i] || arguments.from_group[i] == ArgumentList::ANY_GROUP)
                    })
                {
                    continue;
                }

                // A field of the group's props that no member of it takes: given, as TypeScript lets it be (`{ style }:
                // ViewProps` takes only `style`, and a `testID` is still a ViewProps')
                if Self::untaken_field(&parameters, arguments, i).is_some() {
                    continue;
                }

                // `aria-x`, `data-x` that nothing takes: let through, as TypeScript lets a dashed attribute be
                if arguments.from_group[i] == ArgumentList::ANY_GROUP
                    && arguments.names[i].contains('-')
                    && !parameters.iter().any(|p| p.name() == arguments.names[i])
                {
                    continue;
                }

                let mut found = Self::NO_ARGUMENT;
                if !Self::match_named(&parameters, arguments, i, slots, why_not.as_deref_mut(), &mut found) {
                    return false;
                }

                place(slots, varargs, found as usize, i as i32);
                continue;
            }

            // Positional. It fills the next parameter no name has taken, SKIPPING the group wherever
            // it is — a positional argument never reaches into one, because an argument written there
            // could only be told from the next by counting. A varargs parameter is never stepped
            // over: it takes everything that reaches it, so it stays the destination however many
            // have already landed there.
            while next < parameters.len()
                && !parameters[next].is_varargs()
                && (parameters[next].is_named() || slots[next] != Self::NO_ARGUMENT)
            {
                next += 1;
            }

            if next >= parameters.len() {
                if let Some(why_not) = why_not.as_deref_mut() {
                    // Both counts, and "positional" only when some of them are not — a method with no
                    // named group should not explain a distinction it does not make.
                    let any_named = positional_count != parameters.len();
                    let mut why = format!(
                        "takes {}{} argument{}, called with {}",
                        positional_count,
                        if any_named { " positional" } else { "" },
                        if positional_count == 1 { "" } else { "s" },
                        arguments.count()
                    );

                    if let Some(named) = parameters.iter().find(|p| p.is_named()) {
                        why += &format!(" - '{}' is in the '{{ }}' group, so it is passed as '{{ {}: ... }}'", named.name(), named.name());
                    }

                    why_not(why);
                }

                return false;
            }

            place(slots, varargs, next, i as i32);
            if !parameters[next].is_varargs() {
                next += 1;
            }
        }

        for (p, parameter) in parameters.iter().enumerate() {
            // One with a default (`name = value`, `name?: Type`) may be left out; a named one with neither is a field
            // the props type says is needed (`{ label }: CardProps` with `label: string`), and is needed here too
            if slots[p] == Self::NO_ARGUMENT && !parameter.is_varargs() && !parameter.is_props_rest() && parameter.default_value().is_none() {
                if let Some(why_not) = why_not.as_deref_mut() {
                    why_not(if parameter.is_named() {
                        format!("'{}' is needed and not given: '{{ {}: ... }}'", parameter.name(), parameter.name())
                    } else {
                        format!("'{}' has no argument", parameter.name())
                    });
                }
                return false;
            }
        }

        true
    }

    /// Where each pair of braces was written has to be where that group is declared.
    ///
    /// Without this a group is invisible at the call site, and `f(1, { }, true)` matches
    /// `f(int, { }, bool)` and `f({ }, int, bool)` equally well. Only checked when the
    /// positional counts agree: a call missing an argument shifts every brace along with it, and
    /// "'a' has no argument" is what went wrong — not where the braces ended up.
    pub(crate) fn check_group_placement(
        parameters: &[ParameterSymbol],
        arguments: &ArgumentList,
        positional_count: usize,
        why_not: Option<&mut Explain>,
    ) -> bool {
        if arguments.group_positions.is_empty() {
            return true;
        }

        let positional_given = arguments.names.iter().filter(|n| n.is_empty()).count();
        if positional_given != positional_count {
            return true;
        }

        // The declared slot of each group, in order: a positional parameter is one slot, and a whole
        // group is one more however wide it is.
        let mut declared: Vec<i32> = Vec::new();
        let mut slot = 0;
        let mut seen: u8 = 0;
        for parameter in parameters {
            if parameter.group() == 0 {
                slot += 1;
                continue;
            }

            if parameter.group() != seen {
                seen = parameter.group();
                declared.push(slot);
                slot += 1;
            }
        }

        if arguments.group_positions.len() != declared.len() {
            let written = arguments.group_positions.len();
            if let Some(why_not) = why_not {
                why_not(format!(
                    "the call writes {} '{{ }}' group{}, and this takes {}",
                    written,
                    if written == 1 { "" } else { "s" },
                    declared.len()
                ));
            }
            return false;
        }

        for (g, declared_at) in declared.iter().enumerate() {
            if arguments.group_positions[g] == *declared_at {
                continue;
            }

            let at = arguments.group_positions[g];
            if let Some(why_not) = why_not {
                why_not(format!(
                    "a '{{ }}' group is written after {} argument{}, and declared after {}",
                    at,
                    if at == 1 { "" } else { "s" },
                    declared_at
                ));
            }
            return false;
        }

        true
    }

    /// The `...rest` of destructured props a named argument goes into: one in its group, whose object type has the
    /// field, when no other member of the group is named so. -1 when none.
    // The field of its group's props a named argument is when no member of the group takes it (nor a `...rest`), or null
    pub(crate) fn untaken_field(parameters: &[ParameterSymbol], arguments: &ArgumentList, i: usize) -> Option<FieldSymbol> {
        let name = &arguments.names[i];
        let braced = arguments.from_group[i];
        let label = &arguments.labels[i];
        let in_group = |p: &ParameterSymbol| -> bool {
            if braced == ArgumentList::ANY_GROUP {
                p.is_named() && (label.is_empty() || p.group_label() == *label)
            } else {
                p.group() == braced
            }
        };
        if parameters.iter().any(|p| p.name() == name && (in_group(p) || (braced == ArgumentList::ANY_GROUP && p.group() == 0)))
            || Self::rest_for(parameters, arguments, i) >= 0
        {
            return None;
        }

        for p in parameters {
            if !in_group(p) {
                continue;
            }
            if let Some(shape) = p.group_props().and_then(|g| g.as_aggregate()).map(|a| a.definition()) {
                if let Some(field) = shape.members().iter().filter_map(|m| m.as_field().cloned()).find(|f| f.name() == name && !f.is_static()) {
                    return Some(field);
                }
            }
        }

        None
    }

    pub(crate) fn rest_for(parameters: &[ParameterSymbol], arguments: &ArgumentList, i: usize) -> i32 {
        let name = &arguments.names[i];
        let braced = arguments.from_group[i];
        let label = &arguments.labels[i];
        let in_group = |p: &ParameterSymbol| -> bool {
            if braced == ArgumentList::ANY_GROUP {
                p.is_named() && (label.is_empty() || p.group_label() == *label)
            } else {
                p.group() == braced
            }
        };
        if !parameters.iter().any(|p| p.is_props_rest())
            || parameters
                .iter()
                .any(|p| !p.is_props_rest() && p.name() == name && (in_group(p) || (braced == ArgumentList::ANY_GROUP && p.group() == 0)))
        {
            return -1;
        }

        for (q, parameter) in parameters.iter().enumerate() {
            if parameter.is_props_rest() && in_group(parameter) {
                if let Some(shape) = parameter.r#type().as_aggregate().map(|a| a.definition()) {
                    if shape.members().iter().any(|m| m.as_field().is_some() && m.name() == name) {
                        return q as i32;
                    }
                }
            }
        }

        -1
    }

    /// The value a `...rest` of destructured props is given: an object of the props it took, converted to its fields.
    pub(crate) fn build_rest(
        &mut self,
        rest: &ParameterSymbol,
        at: i32,
        arguments: &ArgumentList,
        parameters: &[ParameterSymbol],
        span: Span,
        given: &mut Vec<GivenProp>,
    ) -> BoundExpression {
        let shape = rest.r#type().as_aggregate().expect("a rest of props is an object type").definition();
        let mut members: Vec<(String, BoundExpression)> = Vec::new();
        for i in 0..arguments.count() {
            if arguments.names[i].is_empty() || Self::rest_for(parameters, arguments, i) != at {
                continue;
            }

            // A later one of the same name wins, as a later attribute does (`<View {...a} hitSlop={4} />`)
            let field = shape
                .members()
                .iter()
                .filter_map(|m| m.as_field().cloned())
                .find(|f| f.name() == arguments.names[i])
                .expect("the rest's field");
            members.retain(|(key, _)| key != field.name());
            given.retain(|g| !(g.rest_of == at && g.prop == field.name()));
            let value = self.convert(arguments.values[i].clone(), &field.r#type(), arguments.spans[i]);
            members.push((field.name().to_string(), value.clone()));
            given.push(GivenProp::new(i as i32, field.name().to_string(), -1, at, value));
        }

        let literal: BoundExpression = bound!(BoundObjectLiteral { set_members: members, set_type: self.types.any(), set_span: span }).into();
        self.convert(literal, &rest.r#type(), span)
    }

    /// Finds which parameter a named argument fills.
    ///
    /// A name written inside braces belongs to **that** group; a bare one belongs to the positional
    /// parameters. Keeping them apart is what lets `f(int width, {int width})` exist at all, and
    /// what lets two groups each declare a `width` — the braces say which is meant.
    pub(crate) fn match_named(
        parameters: &[ParameterSymbol],
        arguments: &ArgumentList,
        i: usize,
        slots: &[i32],
        why_not: Option<&mut Explain>,
        found: &mut i32,
    ) -> bool {
        let name = &arguments.names[i];
        let braced = arguments.from_group[i];
        let label = &arguments.labels[i];

        *found = Self::NO_ARGUMENT;
        let mut matches = 0;

        for (p, parameter) in parameters.iter().enumerate() {
            if parameter.is_props_rest() || parameter.name() != name {
                continue;
            }

            if braced != ArgumentList::ANY_GROUP {
                if parameter.group() == braced {
                    *found = p as i32;
                }

                continue;
            }

            // An element attribute writes no braces, so its name reaches whichever parameter carries
            // it. A label narrows it to one group, which is the only way to tell apart two groups
            // that both declare the name.
            if !label.is_empty() {
                if parameter.group_label() == *label {
                    *found = p as i32;
                    matches += 1;
                }

                continue;
            }

            // No label. A POSITIONAL parameter of that name wins outright — that is what makes
            // `Tag View(int a, {int b})` read as `<View a=.. b=..>`, with `a` required and `b`
            // optional. Only when none is positional do the groups compete, and then two of them
            // declaring the name is genuinely ambiguous.
            if parameter.group() == 0 {
                *found = p as i32;
                matches = 1;
                break;
            }

            *found = p as i32;
            matches += 1;
        }

        if matches > 1 {
            if let Some(why_not) = why_not {
                let mut why = format!("'{}' is declared in more than one group", name);
                if let Some(labelled) = parameters.iter().find(|p| p.name() == name && !p.group_label().is_empty()) {
                    why += &format!(" - write '{}.{}' for one of them", labelled.group_label(), name);
                }

                why_not(why);
            }

            return false;
        }

        if *found == Self::NO_ARGUMENT {
            if let Some(why_not) = why_not {
                let kind = match braced {
                    ArgumentList::ANY_GROUP => "parameter",
                    0 => "parameter",
                    _ => "named parameter",
                };

                let mut why = format!("no {} '{}'", kind, name);
                if let Some(exists) = parameters.iter().find(|p| p.name() == name) {
                    why += if exists.is_named() {
                        " - it is in a '{ }' group, so write it inside those braces"
                    } else {
                        " - it is positional, so write it without braces"
                    };
                }

                why_not(why);
            }

            return false;
        }

        if slots[*found as usize] != Self::NO_ARGUMENT {
            if let Some(why_not) = why_not {
                why_not(format!("'{}' is given twice", name));
            }
            return false;
        }

        true
    }

    /// What a generic method's own type parameters are, for one call.
    ///
    /// Read off the arguments: `Id<T>(T v)` called with an int makes `T` an int. What
    /// the call site wrote comes first — an explicit argument is not a guess, and nothing inferred
    /// should overwrite it.
    pub(crate) fn infer_method_types(&mut self, method: &MethodSymbol, arguments: &ArgumentList, receiver: Option<&ASLType>) -> HashMap<TypeParameterSymbol, ASLType> {
        let mut bindings: HashMap<TypeParameterSymbol, ASLType> = HashMap::new();
        let type_parameters = method.type_parameters();
        if type_parameters.is_empty() {
            return bindings;
        }

        let explicit_count = type_parameters.len().min(arguments.explicit_type_arguments.len());
        for i in 0..explicit_count {
            bindings.insert(type_parameters[i].clone(), arguments.explicit_type_arguments[i].clone());
        }

        // Each parameter with the argument that fills it: by name too, wherever it was written
        // (`<FlatList cls="x" data={rows} ... />`), by place when the call cannot be matched at all
        let arguments = Self::arguments_for(method, arguments);
        let parameters = method.parameters();
        let mut pairs: Vec<(ParameterSymbol, BoundExpression)> = Vec::new();
        let mut slots = Vec::new();
        let mut varargs = Vec::new();
        if Self::match_arguments(method, &arguments, &mut slots, &mut varargs, None) {
            for (p, parameter) in parameters.iter().enumerate() {
                if slots[p] >= 0 && (slots[p] as usize) < arguments.values.len() && !parameter.is_varargs() {
                    pairs.push((parameter.clone(), arguments.values[slots[p] as usize].clone()));
                }
            }
        } else {
            let count = parameters.len().min(arguments.count());
            for i in 0..count {
                pairs.push((parameters[i].clone(), arguments.values[i].clone()));
            }
        }

        for (parameter, argument) in &pairs {
            self.unify(&parameter.r#type(), &argument.r#type(), &mut bindings);
        }

        // `useCallback((e: GestureResponderEvent) => ..., [])`: a function whose parameters are all written, where a bare
        // type parameter is wanted, is the function type it naturally is (TypeScript's `T extends Function`)
        for (parameter, argument) in &pairs {
            let Some(own) = parameter.r#type().as_type_parameter().map(|t| t.symbol()) else {
                continue;
            };
            if !type_parameters.iter().skip(explicit_count).any(|t| *t == own) {
                continue;
            }
            if bindings.get(&own).is_some_and(|had| had.kind() != TypeKind::Any) {
                continue;
            }
            if let BoundExpression::AnonymousMethod(written) = argument {
                if written.r#type().kind() == TypeKind::Any {
                    if let Some(natural) = self.natural_delegate(written) {
                        bindings.insert(own, natural);
                    }
                }
            }
        }

        // `xs.Select(x => x * 10)`: what a function gives back says what the method's own type is,
        // once its parameters are known from everything else
        for (parameter, argument) in &pairs {
            let written_function = match argument {
                BoundExpression::UntypedLambda(_) => true,
                BoundExpression::AnonymousMethod(a) => a.r#type().kind() == TypeKind::Any,
                _ => false,
            };
            if !written_function {
                continue;
            }

            let owner = self.owner_of_member(&Symbol::Method(method.clone()), receiver);
            let declared = self.types.substitute_method(&self.substituted(&parameter.r#type(), owner.as_ref()), &bindings);
            let Some(invoke) = Self::delegate_invoke_of(Some(&declared)) else {
                continue;
            };

            let wanted = self.substituted(&invoke.return_type(), Some(&declared));
            if !Self::has_own_type_parameter(&wanted) {
                continue;
            }

            let mut result: Option<ASLType> = None;
            match argument {
                BoundExpression::AnonymousMethod(typed) => {
                    result = typed
                        .returns()
                        .iter()
                        .filter_map(|r| r.value())
                        .find(|v| !matches!(v, BoundExpression::Literal(l) if l.is_null()))
                        .map(|v| v.r#type());
                }
                BoundExpression::UntypedLambda(lambda) => {
                    let invoke_parameters = invoke.parameters();
                    if lambda.syntax().parameters.len() <= invoke_parameters.len() {
                        let types: Vec<ASLType> = invoke_parameters.iter().map(|p| self.substituted(&p.r#type(), Some(&declared))).collect();
                        if !types.iter().any(Self::has_own_type_parameter) {
                            result = self.arrow_result_type(lambda, &types);
                        }
                    }
                }
                _ => {}
            }

            if let Some(result) = result {
                if !result.is_error() && !result.is_void() {
                    self.unify(&wanted, &result, &mut bindings);
                }
            }
        }

        bindings
    }

    // Whether a function written in place gives back a value: its returns, for one in braces; null for
    // an arrow (what it gives back is its expression's type, worked out against each delegate)
    pub(crate) fn returns_value(&self, argument: &BoundExpression) -> Option<bool> {
        match argument {
            BoundExpression::AnonymousMethod(typed) => match typed.syntax() {
                Some(body) if !self.arrows.contains(&(Rc::as_ptr(&body) as usize)) => Some(typed.returns().iter().any(|r| r.value().is_some())),
                _ => None,
            },
            BoundExpression::UntypedLambda(lambda) => {
                let syntax = lambda.syntax();
                match (&syntax.body, syntax.is_arrow) {
                    (Some(body), false) => Some(ValueReturns::new().find(body)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    // What an arrow gives back when given to this delegate type (its parameters known), or null
    pub(crate) fn lambda_result(&mut self, lambda: &BoundUntypedLambda, delegate_type: &ASLType) -> Option<ASLType> {
        let key = (lambda.clone(), delegate_type.clone());
        if let Some(known) = self.lambda_results.get(&key) {
            return known.clone();
        }

        let mut result = None;
        if let Some(invoke) = Self::delegate_invoke_of(Some(delegate_type)) {
            let invoke_parameters = invoke.parameters();
            if lambda.syntax().parameters.len() <= invoke_parameters.len() {
                let types: Vec<ASLType> = invoke_parameters.iter().map(|p| self.substituted(&p.r#type(), Some(delegate_type))).collect();
                if !types.iter().any(Self::has_own_type_parameter) {
                    result = self.arrow_result_type(lambda, &types);
                }
            }
        }

        self.lambda_results.insert(key, result.clone());
        result
    }

    // Whether a type still names a method's own type parameter: not known yet
    pub(crate) fn has_own_type_parameter(r#type: &ASLType) -> bool {
        if let Some(parameter) = r#type.as_type_parameter() {
            return matches!(parameter.symbol().container(), Some(container) if container.as_type().is_none());
        }
        if let Some(array) = r#type.as_array() {
            return Self::has_own_type_parameter(&array.element());
        }
        if let Some(nullable) = r#type.as_nullable() {
            return Self::has_own_type_parameter(&nullable.element());
        }
        if let Some(aggregate) = r#type.as_aggregate() {
            return aggregate.type_arguments().iter().any(Self::has_own_type_parameter);
        }
        false
    }

    // The type a lambda's body would have with these parameters: bound on trial, nothing kept. A block
    // body is read by its last statement, `return value;`, the statements before it bound first (for
    // the locals the value reads).
    pub(crate) fn arrow_result_type(&mut self, lambda: &BoundUntypedLambda, types: &[ASLType]) -> Option<ASLType> {
        let syntax = lambda.syntax();
        let block = syntax.body.clone()?;
        let statements = &block.statements;
        let body = match statements.last() {
            Some(Statement::ReturnStatement(last)) => last.value.clone()?,
            _ => return None,
        };

        let locals = self.all_locals.len();
        let reported = self.compilation.diagnostics_mut().count();
        self.trial += 1;
        self.push_scope();
        let mut made: Vec<LocalSymbol> = Vec::with_capacity(types.len());
        for (i, r#type) in types.iter().enumerate() {
            if i >= syntax.parameters.len() {
                break;
            }
            let local = self.declare_local(&syntax.parameters[i].name, r#type.clone(), syntax.parameters[i].name_span, false, false);
            local.set_is_assigned(true);
            made.push(local);
        }

        let outer_async = self.r#async.clone();
        if syntax.is_async {
            let any = self.types.any();
            self.r#async = self.async_library(&any);
        }
        for statement in &statements[..statements.len() - 1] {
            self.bind_statement(Some(statement));
        }

        let bound = self.bind_expression(Some(&body));
        self.trial -= 1;
        self.r#async = outer_async;

        self.pop_scope();
        for local in &made {
            if let Some(at) = self.all_locals.iter().position(|l| l == local) {
                self.all_locals.remove(at);
            }
        }

        if self.all_locals.len() > locals {
            self.all_locals.truncate(locals);
        }

        self.compilation.diagnostics_mut().truncate_to(reported);
        if bound.is_error() {
            None
        } else if syntax.is_async {
            Some(self.promise_of(&bound.r#type()))
        } else {
            Some(bound.r#type())
        }
    }

    /// Reads a type parameter's value out of an argument that matched a parameter.
    pub(crate) fn unify(&self, parameter_type: &ASLType, argument_type: &ASLType, into: &mut HashMap<TypeParameterSymbol, ASLType>) {
        // A method's own parameter only. One belonging to the enclosing TYPE is already fixed by
        // the receiver, and binding it here would overwrite the answer with the argument's type.
        if let Some(parameter) = parameter_type.as_type_parameter() {
            let symbol = parameter.symbol();
            if matches!(symbol.container(), Some(container) if container.as_type().is_none()) {
                into.entry(symbol).or_insert_with(|| argument_type.clone());
            }
            return;
        }

        if let (Some(wanted), Some(given)) = (parameter_type.as_array(), argument_type.as_array()) {
            self.unify(&wanted.element(), &given.element(), into);
            return;
        }

        if let (Some(wanted), Some(given)) = (parameter_type.as_record(), argument_type.as_record()) {
            self.unify(&wanted.key(), &given.key(), into);
            self.unify(&wanted.value(), &given.value(), into);
            return;
        }

        let Some(wanted) = parameter_type.as_aggregate() else {
            return;
        };

        if let Some(given) = argument_type.as_aggregate() {
            if wanted.definition() == given.definition() {
                let count = wanted.type_arguments().len().min(given.type_arguments().len());
                for i in 0..count {
                    self.unify(&wanted.type_arguments()[i], &given.type_arguments()[i], into);
                }

                return;
            }
        }

        // An array where an Iterable is wanted: the ArrayItems<element> it is
        if wanted.definition().aggregate_kind() == AggregateKind::Interface {
            if let Some(given) = argument_type.as_array().filter(|a| a.rank() == 1) {
                if let Some(as_items) = self.array_items_of(&given.element()) {
                    self.unify(parameter_type, &as_items.into(), into);
                    return;
                }
            }
        }

        // Another type that IS the one wanted, through its base or an interface: a Set<int> where an Iterable<T> is
        // wanted is the Iterable<int> it implements, and T is int
        if let Some(given) = argument_type.as_aggregate() {
            if !wanted.type_arguments().is_empty() {
                if let Some(found) = self.supertype(&given, &wanted.definition()) {
                    self.unify(parameter_type, &found.into(), into);
                }
            }
        }
    }

    /// The base or interface of `type` (up its whole chain) defined as `wanted`, with
    /// the type's arguments put in; null when it has none.
    pub(crate) fn supertype(&self, r#type: &AggregateType, wanted: &TypeSymbol) -> Option<AggregateType> {
        let mut seen: HashSet<TypeSymbol> = HashSet::new();
        let mut pending: Vec<AggregateType> = vec![r#type.clone()];
        while let Some(at) = pending.pop() {
            let definition = at.definition();
            if !seen.insert(definition.clone()) {
                continue;
            }

            if definition == *wanted {
                return Some(at);
            }

            let mut above = definition.interfaces();
            if let Some(base_type) = definition.base_type() {
                above.push(base_type);
            }

            for up in above {
                let next = if !at.type_arguments().is_empty() { self.types.substitute(&up, at.type_arguments()) } else { up };
                if let Some(next) = next.as_aggregate() {
                    pending.push(next);
                }
            }
        }

        None
    }

    /// Whether a method can be called with these arguments at all.
    pub(crate) fn is_applicable(&mut self, method: &MethodSymbol, written: &ArgumentList, receiver: Option<&ASLType>, mut why_not: Option<&mut Explain>) -> bool {
        let arguments = Self::arguments_for(method, written);
        let type_parameters = method.type_parameters();

        // `Stable<Handler>(...)` names a generic of one type parameter; a method of none does not apply
        if !arguments.explicit_type_arguments.is_empty() && type_parameters.len() != arguments.explicit_type_arguments.len() {
            explain!(
                why_not,
                "it takes {} type argument{}, and {} were given",
                type_parameters.len(),
                if type_parameters.len() == 1 { "" } else { "s" },
                arguments.explicit_type_arguments.len()
            );
            return false;
        }

        let parameters = method.parameters();
        let bindings = self.infer_method_types(method, &arguments, receiver);

        let has_varargs = parameters.last().is_some_and(|p| p.is_varargs());
        let fixed_count = if has_varargs { parameters.len() - 1 } else { parameters.len() };

        let mut slots = Vec::new();
        let mut varargs_slots = Vec::new();
        if !Self::match_arguments(method, &arguments, &mut slots, &mut varargs_slots, why_not.as_deref_mut()) {
            return false;
        }

        let is_function = |value: &BoundExpression| {
            matches!(value, BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_) | BoundExpression::MethodReference(_))
        };

        // What a `...rest` takes has to fit its field, and so does a field of the props no parameter takes
        for i in 0..arguments.count() {
            let value = &arguments.values[i];
            if !arguments.names[i].is_empty() {
                if let Some(untaken) = Self::untaken_field(&parameters, &arguments, i) {
                    if !value.is_error() && !is_function(value) && !self.converts_implicitly(value, &untaken.r#type()) {
                        explain!(why_not, "no conversion from '{}' to '{}' for '{}'", value.r#type(), untaken.r#type(), untaken.name());
                        return false;
                    }
                }
            }

            let r = if arguments.names[i].is_empty() { -1 } else { Self::rest_for(&parameters, &arguments, i) };
            if r < 0 || value.is_error() || is_function(value) {
                continue;
            }

            let field = parameters[r as usize]
                .r#type()
                .as_aggregate()
                .expect("a rest of props is an object type")
                .definition()
                .members()
                .iter()
                .filter_map(|m| m.as_field().cloned())
                .find(|f| f.name() == arguments.names[i])
                .expect("the rest's field");
            if !self.converts_implicitly(value, &field.r#type()) {
                explain!(why_not, "no conversion from '{}' to '{}' for '{}'", value.r#type(), field.r#type(), field.name());
                return false;
            }
        }

        // The `T...` parameter takes any number of arguments, so it is checked here rather than in
        // the loop below — which has one slot per parameter and would only see the last of them.
        if has_varargs && !self.varargs_applicable(method, &arguments, &varargs_slots, &bindings, receiver, why_not.as_deref_mut()) {
            return false;
        }

        for p in 0..parameters.len() {
            if has_varargs && p == fixed_count {
                continue;
            }

            let i = slots[p];

            // Left out, which the match already established is allowed: the default answers for it,
            // and a default is checked where it is declared rather than at every call.
            if i == Self::NO_ARGUMENT {
                continue;
            }
            let i = i as usize;

            let argument = arguments.values[i].clone();
            let parameter_type = self.parameter_type_at(method, p, fixed_count, receiver, &bindings);
            let wanted = if p < fixed_count { parameters[p].mode() } else { ParameterMode::Value };

            // Items go one by one into a `...rest`, never into one parameter (a tuple's do: they are known)
            if let BoundExpression::SpreadArgument(_) = argument {
                explain!(
                    why_not,
                    "argument {} is spread, and '{}' is no '...' parameter (a tuple's items can be spread anywhere)",
                    i + 1,
                    parameters[p].name()
                );
                return false;
            }

            // `ref` and `out` are part of the call, not a detail of it: passing by value where an
            // alias is wanted is a different call, so it does not merely fail to convert — it does
            // not apply.
            // `in` may be written at the call or left out, as C# has it
            let given = if arguments.modes[i] == ParameterMode::Value && wanted == ParameterMode::In { ParameterMode::In } else { arguments.modes[i] };
            if wanted != given {
                if wanted == ParameterMode::Value {
                    explain!(why_not, "argument {} is not passed by reference", i + 1);
                } else {
                    explain!(why_not, "argument {} needs '{}'", i + 1, Self::mode_word(wanted));
                }
                return false;
            }

            if argument.is_error() {
                continue;
            }

            // A method GROUP is the same case: `Task.Run(BuildChunk)` names a method, not a value,
            // and it has no type until it meets the delegate it is being passed to.
            if matches!(argument, BoundExpression::MethodReference(_)) && Self::delegate_invoke_of(Some(&parameter_type)).is_some() {
                continue;
            }

            // A function whose parameters say their types fits only a delegate that takes those:
            // `useCallback((string text) => ...)` is the TextHandler overload, not the HandlerOf one
            if let Some(takes_typed) = Self::delegate_invoke_of(Some(&parameter_type)) {
                if !self.parameters_fit(&argument, &takes_typed, &parameter_type, false) {
                    explain!(why_not, "argument {} takes parameters '{}' does not", i + 1, parameter_type);
                    return false;
                }
            }

            // A function that gives back a value fits a delegate that returns one, and only that; one that
            // returns nothing fits a void delegate: `useEffect(() { ... })` and `useEffect(() { ...;
            // return cleanup; })` choose their overloads by it
            let written_function = match &argument {
                BoundExpression::UntypedLambda(_) => true,
                BoundExpression::AnonymousMethod(a) => a.r#type().kind() == TypeKind::Any,
                _ => false,
            };
            if written_function {
                if let Some(shape) = Self::delegate_invoke_of(Some(&parameter_type)) {
                    if let Some(gives) = self.returns_value(&argument) {
                        if gives == self.substituted(&shape.return_type(), Some(&parameter_type)).is_void() {
                            if gives {
                                explain!(why_not, "argument {} gives back a value, and '{}' returns nothing", i + 1, parameter_type);
                            } else {
                                explain!(why_not, "argument {} gives back nothing, and '{}' returns a value", i + 1, parameter_type);
                            }
                            return false;
                        }
                    }
                }
            }

            // A function where a union of function types is wanted: one of them takes as many parameters as it has (which,
            // settled when it is converted)
            if let (Some(arity), Some(functions)) = (Self::function_arity(&argument), Self::function_choices(&parameter_type)) {
                if functions.iter().any(|f| Self::delegate_invoke_of(Some(f)).is_some_and(|shape| arity as usize <= shape.parameters().len())) {
                    continue;
                }
                explain!(
                    why_not,
                    "argument {} is a function, and none of '{}' takes {} parameter{}",
                    i + 1,
                    parameter_type,
                    arity,
                    if arity == 1 { "" } else { "s" }
                );
                return false;
            }

            if let BoundExpression::UntypedLambda(untyped) = &argument {
                if parameter_type == self.types.any() {
                    continue;
                }
                let takes = Self::delegate_invoke_of(Some(&parameter_type));
                // (fewer parameters than the delegate passes is fine, as TypeScript's: `onPress={() => go()}`)
                if let Some(takes) = takes.as_ref().filter(|t| untyped.syntax().parameters.len() <= t.parameters().len()) {
                    // What it gives back has to fit what the delegate returns
                    let returns = self.substituted(&takes.return_type(), Some(&parameter_type));
                    if !returns.is_void() && !Self::has_own_type_parameter(&returns) {
                        if let Some(result) = self.lambda_result(untyped, &parameter_type) {
                            if !self.conversions.has_implicit(&result, &returns) {
                                explain!(why_not, "argument {} gives back '{}', and '{}' returns '{}'", i + 1, result, parameter_type, returns);
                                return false;
                            }
                        }
                    }

                    continue;
                }

                explain!(
                    why_not,
                    "argument {} is a function, and '{}'{}",
                    i + 1,
                    parameter_type,
                    if takes.is_none() { " is not a delegate" } else { " takes a different number of parameters" }
                );
                return false;
            }

            if let BoundExpression::AnonymousMethod(closure) = &argument {
                if argument.r#type().kind() == TypeKind::Any {
                    // An anonymous method converts from nothing, and would make every overload taking one
                    // inapplicable. The parameter is the delegate it is measured against; whether it
                    // really fits is settled when the argument is converted.
                    let invoke = Self::delegate_invoke_of(Some(&parameter_type));
                    if let Some(invoke) = invoke.as_ref().filter(|i| closure.parameters().len() <= i.parameters().len()) {
                        let mut returns = self.substituted(&invoke.return_type(), Some(&parameter_type));

                        // An async one's returns give what its promise holds
                        if closure.is_async() && !returns.is_void() && returns.kind() != TypeKind::Any {
                            if !returns.as_aggregate().is_some_and(|promised| Self::is_promise(&promised.definition())) {
                                explain!(why_not, "argument {} is an async function, and '{}' returns no promise", i + 1, parameter_type);
                                return false;
                            }

                            returns = self.awaited_type(&returns).expect("a promise's value");
                        }

                        if !returns.is_void() && !Self::has_own_type_parameter(&returns) {
                            let mut misfit = false;
                            for r in closure.returns() {
                                match r.value() {
                                    None => misfit = true,
                                    Some(value) => misfit = !self.converts_implicitly(&value, &returns),
                                }
                                if misfit {
                                    break;
                                }
                            }
                            if misfit {
                                explain!(why_not, "argument {} gives back a value that '{}' cannot take", i + 1, returns);
                                return false;
                            }
                        }

                        continue;
                    }

                    // Given to an `any` (a callback prop): it goes as its own type, when its parameters say what that is
                    if p < fixed_count && parameters[p].r#type() == self.types.any() && self.natural_delegate(closure).is_some() {
                        continue;
                    }

                    explain!(
                        why_not,
                        "argument {} is an anonymous method, and '{}'{}",
                        i + 1,
                        parameter_type,
                        if invoke.is_none() { " is not a delegate" } else { " takes a different number of parameters" }
                    );
                    return false;
                }
            }

            // An alias must match exactly. A conversion would need somewhere to put the converted
            // value, and writing back through it would write the wrong type. An `in` converts into a copy it reads.
            if matches!(wanted, ParameterMode::Ref | ParameterMode::Out) {
                if argument.r#type() != parameter_type {
                    explain!(why_not, "argument {} is '{}', and a reference parameter needs '{}' exactly", i + 1, argument.r#type(), parameter_type);
                    return false;
                }

                continue;
            }

            // An optional field given for a destructured parameter with a default: its `T?` is the parameter's `T`, the
            // default where it holds none
            let has_default = match parameters[p].default_value() {
                None => false,
                Some(value) => !matches!(&value, Expression::LiteralExpression(l) if l.literal == crate::lexing::token_kind::TokenKind::Null),
            };
            let falls_back = arguments.may_be_not_given[i]
                && has_default
                && match argument.r#type().as_nullable() {
                    Some(nullable) => {
                        let default: BoundExpression = bound!(BoundDefaultValue { set_type: nullable.element(), set_span: argument.span() }).into();
                        self.converts_implicitly(&default, &parameter_type)
                    }
                    None => false,
                };
            if !falls_back && !self.converts_implicitly(&argument, &parameter_type) {
                explain!(why_not, "no conversion from '{}' to '{}' for argument {}", argument.r#type(), parameter_type, i + 1);
                return false;
            }
        }

        true
    }

    /// Whether the arguments that landed on a `T...` parameter can be passed to it.
    ///
    /// Two shapes are allowed: the elements
    /// written out one by one, and a ready-made array passed straight through. The second is what
    /// lets a method that collects its arguments also be called with a collection somebody has.
    pub(crate) fn varargs_applicable(
        &mut self,
        method: &MethodSymbol,
        arguments: &ArgumentList,
        varargs_slots: &[i32],
        bindings: &HashMap<TypeParameterSymbol, ASLType>,
        receiver: Option<&ASLType>,
        mut why_not: Option<&mut Explain>,
    ) -> bool {
        let (whole, element) = self.varargs_types(method, receiver, bindings);

        if varargs_slots.len() == 1 && self.converts_implicitly(&arguments.values[varargs_slots[0] as usize], &whole) {
            return true;
        }

        for &i in varargs_slots {
            let i = i as usize;
            if arguments.modes[i] != ParameterMode::Value {
                explain!(why_not, "argument {} is not passed by value, and a '...' parameter takes no aliases", i + 1);
                return false;
            }

            if let BoundExpression::SpreadArgument(spread) = &arguments.values[i] {
                if !self.conversions.has_implicit(&self.spread_item(&spread.operand()), &element) {
                    explain!(why_not, "the items of '{}' are not '{}' for argument {}", spread.operand().r#type(), element, i + 1);
                    return false;
                }

                continue;
            }

            if !self.converts_implicitly(&arguments.values[i], &element) {
                explain!(why_not, "no conversion from '{}' to '{}' for argument {}", arguments.values[i].r#type(), element, i + 1);
                return false;
            }
        }

        true
    }

    /// Picks one method from a set.
    ///
    /// When nothing applies it reports the candidates **and** why each one failed, which is the
    /// whole difference between a message someone can act on and one they have to guess at.
    pub(crate) fn resolve_overload(
        &mut self,
        candidates: &[Symbol],
        arguments: &ArgumentList,
        name: &str,
        span: Span,
        receiver: Option<&ASLType>,
    ) -> Option<MethodSymbol> {
        let mut applicable: Vec<MethodSymbol> = Vec::new();
        let mut rejected: Vec<(MethodSymbol, String)> = Vec::new();

        for candidate in candidates {
            let Some(method) = candidate.as_method().filter(|m| matches!(m.kind(), SymbolKind::Method | SymbolKind::Constructor)).cloned() else {
                continue;
            };

            let mut why = String::new();
            let mut reason = |text: String| why = text;
            if self.is_applicable(&method, arguments, receiver, Some(&mut reason)) {
                applicable.push(method);
            } else {
                rejected.push((method, why));
            }
        }

        if applicable.len() == 1 {
            return applicable.pop();
        }

        if applicable.is_empty() {
            if rejected.is_empty() {
                return None;
            }

            let argument_text: Vec<String> = arguments.values.iter().map(|v| v.r#type().to_string()).collect();
            let mut notes = self.report(DiagId::NoMatchingOverload, span, format!("no overload of '{}' matches ({})", name, argument_text.join(", ")));

            for (method, why) in &rejected {
                notes.push(note_in(method.span(), format!("candidate '{}' - {}", Self::shown(method), why), method.file()));
            }

            return None;
        }

        Some(self.best_of(&applicable, arguments, name, span, receiver))
    }

    /// The one applicable method that is better than every other for every argument.
    pub(crate) fn best_of(&mut self, applicable: &[MethodSymbol], arguments: &ArgumentList, name: &str, span: Span, receiver: Option<&ASLType>) -> MethodSymbol {
        // Each method's parameter type for each argument, in the order the arguments were met
        type Typed = Vec<(BoundExpression, ASLType)>;
        fn set(types: &mut Typed, argument: BoundExpression, r#type: ASLType) {
            match types.iter_mut().find(|(a, _)| *a == argument) {
                Some(entry) => entry.1 = r#type,
                None => types.push((argument, r#type)),
            }
        }
        fn get<'a>(types: &'a Typed, argument: &BoundExpression) -> Option<&'a ASLType> {
            types.iter().find(|(a, _)| a == argument).map(|(_, t)| t)
        }

        let mut parameter_types: HashMap<MethodSymbol, Typed> = HashMap::new();
        for method in applicable {
            let given = Self::arguments_for(method, arguments);
            let bindings = self.infer_method_types(method, &given, receiver);
            let mut slots = Vec::new();
            let mut rest = Vec::new();
            Self::match_arguments(method, &given, &mut slots, &mut rest, None);
            let mut types: Typed = Vec::new();
            let parameters = method.parameters();
            let fixed_count = parameters.len() - if parameters.last().is_some_and(|p| p.is_varargs()) { 1 } else { 0 };
            for (p, slot) in slots.iter().enumerate() {
                if *slot >= 0 {
                    let r#type = self.parameter_type_at(method, p, fixed_count, receiver, &bindings);
                    set(&mut types, given.values[*slot as usize].clone(), r#type);
                }
            }
            for a in &rest {
                let r#type = self.parameter_type_at(method, fixed_count, fixed_count, receiver, &bindings);
                set(&mut types, given.values[*a as usize].clone(), r#type);
            }
            parameter_types.insert(method.clone(), types);
        }

        // Better for at least one argument and worse for none
        fn beats(binder: &mut Binder, parameter_types: &HashMap<MethodSymbol, Typed>, one: &MethodSymbol, other: &MethodSymbol) -> bool {
            let mut better = false;
            for (argument, one_type) in &parameter_types[one] {
                let Some(other_type) = get(&parameter_types[other], argument).cloned() else {
                    continue;
                };
                if argument.is_error() {
                    continue;
                }

                // A function fits the delegate passing it the fewest parameters it does not take: `map(x => ...)` is
                // the overload of `(item: T)`, not of `(item: T, index: int)`
                if Binder::function_arity(argument).is_some() {
                    if let (Some(one_takes), Some(other_takes)) = (Binder::delegate_invoke_of(Some(one_type)), Binder::delegate_invoke_of(Some(&other_type))) {
                        if one_takes.parameters().len() != other_takes.parameters().len() {
                            if other_takes.parameters().len() < one_takes.parameters().len() {
                                return false;
                            }
                            better = true;
                            continue;
                        }
                    }
                }

                // A function whose parameters are written as the delegate's beats one its `any` parameters only take:
                // `useCallback((e: any) => ...)` is the HandlerOf overload, not the TextHandler one
                if Binder::function_arity(argument).is_some() {
                    if let (Some(one_shape), Some(other_shape)) = (Binder::delegate_invoke_of(Some(one_type)), Binder::delegate_invoke_of(Some(&other_type))) {
                        let one_exact = binder.parameters_fit(argument, &one_shape, one_type, true);
                        let other_exact = binder.parameters_fit(argument, &other_shape, &other_type, true);
                        if one_exact != other_exact {
                            if other_exact {
                                return false;
                            }
                            better = true;
                            continue;
                        }
                    }
                }

                // An `any` where a number is wanted is a double, the overload taking one wins
                if !matches!(argument, BoundExpression::UntypedLambda(_) | BoundExpression::AnonymousMethod(_)) && argument.r#type() == binder.types.any() {
                    let one_function = Binder::delegate_invoke_of(Some(one_type)).is_some();
                    let other_function = Binder::delegate_invoke_of(Some(&other_type)).is_some();
                    if one_function != other_function {
                        if one_function {
                            return false;
                        }
                        better = true;
                        continue;
                    }

                    let (one_kind, other_kind) = (one_type.kind(), other_type.kind());
                    if one_kind != other_kind && one_type.is_numeric() && other_type.is_numeric() {
                        if other_kind == TypeKind::Double {
                            return false;
                        }
                        if one_kind == TypeKind::Double {
                            better = true;
                        }
                        continue;
                    }
                }

                // A function is judged by what it gives back: `x => x` fits Func<T, int> better than Func<T, double>
                if let BoundExpression::UntypedLambda(lambda) = argument {
                    if let Some(gives) = binder.lambda_result(lambda, one_type) {
                        if let (Some(one_invoke), Some(other_invoke)) = (Binder::delegate_invoke_of(Some(one_type)), Binder::delegate_invoke_of(Some(&other_type))) {
                            let one_returns = binder.substituted(&one_invoke.return_type(), Some(one_type));
                            let other_returns = binder.substituted(&other_invoke.return_type(), Some(&other_type));

                            // A value given back is better kept than dropped
                            if !gives.is_void() && one_returns.is_void() != other_returns.is_void() {
                                if one_returns.is_void() {
                                    return false;
                                }

                                better = true;
                                continue;
                            }

                            if binder.conversions.is_better_conversion(&gives, &other_returns, &one_returns) {
                                return false;
                            }

                            better |= binder.conversions.is_better_conversion(&gives, &one_returns, &other_returns);
                        }
                    }

                    continue;
                }

                // A spread one's items, against what each rest holds
                let from = match argument {
                    BoundExpression::SpreadArgument(spread) => binder.spread_item(&spread.operand()),
                    _ => argument.r#type(),
                };

                if binder.conversions.is_better_conversion(&from, &other_type, one_type) {
                    return false;
                }

                better |= binder.conversions.is_better_conversion(&from, one_type, &other_type);
            }

            // Nothing else between them: the one that is not generic, as C# chooses (`useCallback(() => n, [])` is the
            // overload of a Func, not of `T` made the function's own type)
            // Then the one whose parameters are written more specifically, as C# chooses: `then(Func<T, Promise<R>>)`
            // over `then(Func<T, R>)` for a function giving back a promise
            better
                || (one.type_parameters().is_empty() && !other.type_parameters().is_empty())
                || Binder::more_specific(&one.instantiated_from().unwrap_or_else(|| one.clone()), &other.instantiated_from().unwrap_or_else(|| other.clone()))
        }

        fn mixed(binder: &Binder, parameter_types: &HashMap<MethodSymbol, Typed>, one: &MethodSymbol, other: &MethodSymbol) -> bool {
            for (argument, one_type) in &parameter_types[one] {
                if argument.is_error() {
                    continue;
                }
                if let Some(other_type) = get(&parameter_types[other], argument) {
                    if binder.conversions.is_better_conversion(&argument.r#type(), one_type, other_type)
                        || binder.conversions.is_better_conversion(&argument.r#type(), other_type, one_type)
                    {
                        return true;
                    }
                }
            }

            false
        }

        // A tie does not settle anything: `Of(int)` after `Of(double)` and `Of(long)` beats both
        let mut best = applicable[0].clone();
        for candidate in &applicable[1..] {
            if beats(self, &parameter_types, candidate, &best) {
                best = candidate.clone();
            }
        }

        // Ambiguous only when nothing tells them apart; better for some arguments and worse for
        // others keeps the one found first
        for other in applicable {
            let (best_types, other_types) = (&parameter_types[&best], &parameter_types[other]);
            if best_types.len() == other_types.len() && best_types.iter().all(|(a, t)| get(other_types, a) == Some(t)) {
                continue;
            }
            if *other != best && !beats(self, &parameter_types, &best, other) && !beats(self, &parameter_types, other, &best) && !mixed(self, &parameter_types, &best, other) {
                let mut notes = self.report(DiagId::AmbiguousCall, span, format!("'{}' is ambiguous between two overloads", name));
                notes.push(note_in(best.span(), format!("'{}'", best.signature()), best.file()));
                notes.push(note_in(other.span(), format!("'{}'", other.signature()), other.file()));
                return best;
            }
        }

        best
    }

    /// Builds the arguments a chosen method is actually called with.
    ///
    /// In **parameter** order, not argument order. A named argument may be written anywhere and
    /// the call that comes out of this is positional, so this is where the two orders are reconciled.
    pub(crate) fn build_call_arguments(&mut self, method: &MethodSymbol, written: &ArgumentList, span: Span, receiver: Option<&ASLType>) -> Vec<BoundArgument> {
        let arguments = Self::arguments_for(method, written);
        let parameters = method.parameters();

        // The same bindings applicability used, so the conversion aims at the concrete type rather
        // than at `T`.
        let bindings = self.infer_method_types(method, &arguments, receiver);
        let has_varargs = parameters.last().is_some_and(|p| p.is_varargs());
        let fixed_count = if has_varargs { parameters.len() - 1 } else { parameters.len() };

        let mut slots = Vec::new();
        let mut varargs_slots = Vec::new();
        Self::match_arguments(method, &arguments, &mut slots, &mut varargs_slots, None);

        let mut built: Vec<BoundArgument> = Vec::with_capacity(slots.len());
        let mut given: Vec<GivenProp> = Vec::new();
        for p in 0..slots.len() {
            if has_varargs && p == fixed_count {
                built.push(self.build_varargs_argument(method, &arguments, &varargs_slots, &bindings, receiver, span));
                continue;
            }

            let parameter_type = self.parameter_type_at(method, p, fixed_count, receiver, &bindings);
            let i = slots[p];

            if parameters[p].is_props_rest() {
                let rest = self.build_rest(&parameters[p], p as i32, &arguments, &parameters, span, &mut given);
                built.push(BoundArgument::new(rest, ParameterMode::Value));
                continue;
            }

            if i == Self::NO_ARGUMENT {
                // Left out. Its declared default if it has one, and the type's zero if it does not —
                // bound here, in the CALLER's scope, which is why a default has to be a constant.
                let value = match parameters[p].default_value() {
                    Some(fallback) => {
                        let bound = self.bind_expression(Some(&fallback));
                        self.convert(bound, &parameter_type, span)
                    }
                    None => bound!(BoundDefaultValue { set_type: parameter_type.clone(), set_span: span }).into(),
                };
                let passed = if parameters[p].mode() == ParameterMode::In { ParameterMode::In } else { ParameterMode::Value };
                built.push(BoundArgument::new(value, passed));
                continue;
            }
            let i = i as usize;

            if let BoundExpression::SpreadArgument(misplaced) = &arguments.values[i] {
                self.report(
                    DiagId::CannotConvert,
                    misplaced.span(),
                    format!("items are spread into a '...' parameter, and '{}' is none (a tuple's can be spread anywhere)", parameters[p].name()),
                );
                built.push(BoundArgument::new(self.make_error(misplaced.span()), ParameterMode::Value));
                continue;
            }

            let mode = arguments.modes[i];
            let passed = if parameters[p].mode() == ParameterMode::In { ParameterMode::In } else { ParameterMode::Value };
            if matches!(mode, ParameterMode::Ref | ParameterMode::Out) {
                // Only a variable can be aliased. A `ref` to a computed value would write into a
                // temporary that stops existing before the caller could read it.
                if !arguments.values[i].is_error() && !arguments.values[i].is_variable() {
                    self.report(DiagId::RefArgNotVariable, arguments.spans[i], format!("'{}' needs a variable", Self::mode_word(mode)))
                        .push(note("a literal, a result or a constant has nowhere to write back to"));
                }

                // Written through the alias: what tells `let` from `const`
                Self::note_write(&arguments.values[i]);
                built.push(BoundArgument::new(arguments.values[i].clone(), mode));
                continue;
            }

            // An optional field of a value given for a destructured parameter: the default where it is null
            if arguments.may_be_not_given[i] {
                if let Some(otherwise) = parameters[p].default_value() {
                    if !matches!(&otherwise, Expression::LiteralExpression(l) if l.literal == crate::lexing::token_kind::TokenKind::Null) {
                        let fallback = self.bind_expression(Some(&otherwise));
                        let right = self.convert(fallback, &parameter_type, span);
                        built.push(BoundArgument::new(
                            bound!(BoundBinary {
                                set_operator: crate::lexing::token_kind::TokenKind::QuestionQuestion,
                                set_left: arguments.values[i].clone(),
                                set_right: right,
                                set_type: parameter_type.clone(),
                                set_span: arguments.spans[i],
                            })
                            .into(),
                            passed,
                        ));
                        continue;
                    }
                }
            }

            let value = self.convert(arguments.values[i].clone(), &parameter_type, arguments.spans[i]);
            built.push(BoundArgument::new(value, passed));
        }

        // What it was given by name, in the order written: a component's props (KeepComponentProps)
        for p in 0..slots.len().min(built.len()) {
            if slots[p] != Self::NO_ARGUMENT && !parameters[p].is_varargs() && !arguments.names[slots[p] as usize].is_empty() {
                let label = &arguments.labels[slots[p] as usize];
                let prop = if !label.is_empty() { format!("{}.{}", label, parameters[p].name()) } else { parameters[p].name().to_string() };
                given.push(GivenProp::new(slots[p], prop, p as i32, -1, built[p].value.clone()));
            }
        }

        // A field of the props no parameter takes: checked as its field's type, and not passed (the function does not read it)
        for i in 0..arguments.count() {
            if !arguments.names[i].is_empty() {
                if let Some(untaken) = Self::untaken_field(&parameters, &arguments, i) {
                    self.convert(arguments.values[i].clone(), &untaken.r#type(), arguments.spans[i]);
                }
            }
        }

        given.sort_by_key(|g| g.order);
        if let Some(first) = built.first() {
            self.given_props.insert(first.clone(), given);
        }
        built
    }

    /// The `T...` argument: one array holding everything the call wrote after the fixed
    /// parameters.
    ///
    /// Empty when nothing was written — `Total()` passes a zero-length array, not null, because
    /// the body walks it and a null would be a crash at the first `foreach`.
    pub(crate) fn build_varargs_argument(
        &mut self,
        method: &MethodSymbol,
        arguments: &ArgumentList,
        varargs_slots: &[i32],
        bindings: &HashMap<TypeParameterSymbol, ASLType>,
        receiver: Option<&ASLType>,
        span: Span,
    ) -> BoundArgument {
        let (whole, element) = self.varargs_types(method, receiver, bindings);

        // `f(a, ...items)`: everything written there, spread or not, one array
        if varargs_slots.iter().any(|&i| matches!(arguments.values[i as usize], BoundExpression::SpreadArgument(_))) {
            if let Some(whole_array) = whole.as_array() {
                let values: Vec<BoundExpression> = varargs_slots.iter().map(|&i| arguments.values[i as usize].clone()).collect();
                return BoundArgument::new(self.spread_arguments(values, &whole_array, span), ParameterMode::Value);
            }
        }

        // An array already of the right type is the argument, not the first element of a new one.
        if varargs_slots.len() == 1 {
            let only = varargs_slots[0] as usize;
            if !arguments.values[only].is_error() && self.conversions.has_implicit(&arguments.values[only].r#type(), &whole) {
                return BoundArgument::new(self.convert(arguments.values[only].clone(), &whole, arguments.spans[only]), ParameterMode::Value);
            }
        }

        let elements: Vec<BoundExpression> =
            varargs_slots.iter().map(|&i| self.convert(arguments.values[i as usize].clone(), &element, arguments.spans[i as usize])).collect();
        let array = bound!(BoundArrayCreation {
            set_element_type: element.clone(),
            set_length: Some(bound!(BoundLiteral { set_int_value: varargs_slots.len() as i64, set_type: self.types.int(), set_span: span }).into()),
            set_elements: elements,
            set_type: self.types.array(&element, 1).into(),
            set_span: span,
        });

        BoundArgument::new(array.into(), ParameterMode::Value)
    }

    pub(crate) fn varargs_types(&self, method: &MethodSymbol, receiver: Option<&ASLType>, bindings: &HashMap<TypeParameterSymbol, ASLType>) -> (ASLType, ASLType) {
        let parameter = method.parameters().last().cloned().expect("a varargs parameter");
        let owner = self.owner_of_member(&Symbol::Method(method.clone()), receiver);
        let whole = self.types.substitute_method(&self.substituted(&parameter.r#type(), owner.as_ref()), bindings);
        let element = match parameter.r#type().as_array() {
            Some(array) => self.types.substitute_method(&self.substituted(&array.element(), owner.as_ref()), bindings),
            None => self.types.error(),
        };

        (whole, element)
    }

    pub(crate) fn parameter_type_at(
        &self,
        method: &MethodSymbol,
        p: usize,
        fixed_count: usize,
        receiver: Option<&ASLType>,
        bindings: &HashMap<TypeParameterSymbol, ASLType>,
    ) -> ASLType {
        let parameters = method.parameters();
        let declared = if p < fixed_count {
            parameters[p].r#type()
        } else {
            match parameters.last().and_then(|l| l.r#type().as_array()) {
                Some(array) => array.element(),
                None => self.types.error(),
            }
        };

        let owner = self.owner_of_member(&Symbol::Method(method.clone()), receiver);
        self.types.substitute_method(&self.substituted(&declared, owner.as_ref()), bindings)
    }

    pub(crate) fn converts_implicitly(&mut self, argument: &BoundExpression, target: &ASLType) -> bool {
        if argument.is_error() {
            return true;
        }

        if let (BoundExpression::ArrayLiteral(listed), Some(array)) = (argument, target.as_array()) {
            if !listed.splices_arrays() || array.element().kind() == TypeKind::Any {
                return match array.items() {
                    Some(slots) => {
                        let elements = listed.elements();
                        if listed.spreads().contains(&true) || elements.len() != slots.len() {
                            return false;
                        }
                        let slots = slots.to_vec();
                        elements.iter().enumerate().all(|(i, e)| self.converts_implicitly(e, &slots[i]))
                    }
                    None => self.items_fit(listed, &array.element()),
                };
            }
        }

        if let BoundExpression::ObjectLiteral(literal) = argument {
            if let Some(shape) = Self::shape_of(target) {
                return self.fits_shape(literal, &shape, target, &mut |binder, value, wanted| binder.converts_implicitly(value, wanted));
            }
        }

        // An array (or array literal) where an Iterable is wanted: as its items
        if target.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Interface) {
            let items = if argument.r#type().as_array().is_some_and(|a| a.rank() == 1) {
                Some(argument.r#type())
            } else if let BoundExpression::ArrayLiteral(_) = argument {
                self.natural_type(argument)
            } else {
                None
            };
            if let Some(items) = items.and_then(|t| t.as_array()).filter(|a| a.rank() == 1) {
                if let Some(as_items) = self.array_items_of(&items.element()) {
                    return self.conversions.has_implicit(&as_items.into(), target);
                }
            }
        }

        let argument_type = argument.r#type();
        if argument_type != *target && Self::shape_of(&argument_type).is_some() && Self::shape_of(target).is_some() {
            return self.shape_fits(&argument_type, target, 0).is_none();
        }

        if argument_type != *target && (Self::is_union_like(target) || Self::is_union_like(&argument_type)) {
            return if Self::is_union_like(target) {
                self.union_accepts(argument, target)
            } else {
                Self::members_of(&argument_type).iter().all(|m| self.type_fits(m, target))
            };
        }

        let (is_integer_literal, value) = match argument {
            BoundExpression::Literal(literal) if argument_type.is_integral() => (true, literal.int_value()),
            _ => (false, 0),
        };
        let conversion = self.conversions.classify_from_literal(&argument_type, target, is_integer_literal, value);
        // An `any` goes into anything when it is put there, but chooses no function overload: `Set(value)` is the value,
        // not an updater
        conversion.is_implicit() || (conversion.exists() && argument_type == self.types.any())
    }

    // Whether the types a written function gives its parameters are the delegate's (a parameter with no
    // type written takes the delegate's; one written `any` takes whatever it is passed, as TypeScript's, unless strict)
    pub(crate) fn parameters_fit(&mut self, argument: &BoundExpression, takes: &MethodSymbol, delegate_type: &ASLType, strict: bool) -> bool {
        let takes_parameters = takes.parameters();
        match argument {
            BoundExpression::UntypedLambda(untyped) if untyped.syntax().parameters.len() <= takes_parameters.len() => {
                let syntax = untyped.syntax();
                for (i, parameter) in syntax.parameters.iter().enumerate() {
                    let Some(written) = &parameter.r#type else {
                        continue;
                    };

                    let reported = self.compilation.diagnostics_mut().count();
                    let r#type = self.resolve_type_syntax(Some(written));
                    self.compilation.diagnostics_mut().truncate_to(reported);
                    let wanted = self.substituted(&takes_parameters[i].r#type(), Some(delegate_type));
                    if !r#type.is_error() && !Self::has_own_type_parameter(&wanted) && r#type != wanted && (strict || r#type != self.types.any()) {
                        return false;
                    }
                }

                true
            }

            BoundExpression::AnonymousMethod(anonymous) if anonymous.r#type().kind() == TypeKind::Any && anonymous.parameters().len() <= takes_parameters.len() => {
                for (i, parameter) in anonymous.parameters().iter().enumerate() {
                    let wanted = self.substituted(&takes_parameters[i].r#type(), Some(delegate_type));
                    if !Self::has_own_type_parameter(&wanted) && parameter.r#type() != wanted && (strict || parameter.r#type() != self.types.any()) {
                        return false;
                    }
                }

                true
            }

            _ => true,
        }
    }

    // How many parameters a function written in place takes, or null for any other value
    pub(crate) fn function_arity(argument: &BoundExpression) -> Option<i32> {
        match argument {
            BoundExpression::UntypedLambda(untyped) => Some(untyped.syntax().parameters.len() as i32),
            BoundExpression::AnonymousMethod(anonymous) if anonymous.r#type().kind() == TypeKind::Any => Some(anonymous.parameters().len() as i32),
            _ => None,
        }
    }

    /// The `Invoke` of a delegate type, or null when the type is not one.
    pub(crate) fn delegate_invoke_of(r#type: Option<&ASLType>) -> Option<MethodSymbol> {
        let aggregate = r#type?.as_aggregate()?;
        let definition = aggregate.definition();
        if definition.aggregate_kind() != AggregateKind::Delegate {
            return None;
        }
        let members = definition.members();
        members.iter().filter_map(|m| m.as_method().cloned()).find(|m| m.name() == "invoke")
    }

    // Whether one method's parameters are written at least as specifically as another's, and one more so: a type
    // parameter is the least specific type, a type made of others as specific as they are
    pub(crate) fn more_specific(one: &MethodSymbol, other: &MethodSymbol) -> bool {
        let (ones, others) = (one.parameters(), other.parameters());
        if ones.len() != others.len() || one.type_parameters().is_empty() || other.type_parameters().is_empty() {
            return false;
        }
        let mut more = false;
        for i in 0..ones.len() {
            let compared = Self::specificity(&ones[i].r#type(), &others[i].r#type());
            if compared < 0 {
                return false;
            }
            more |= compared > 0;
        }

        more
    }

    // 1 when the first is more specific, -1 when the second is, 0 when neither
    pub(crate) fn specificity(one: &ASLType, other: &ASLType) -> i32 {
        let (one_open, other_open) = (one.as_type_parameter().is_some(), other.as_type_parameter().is_some());
        if one_open || other_open {
            return if one_open == other_open { 0 } else if one_open { -1 } else { 1 };
        }
        if let (Some(a), Some(b)) = (one.as_aggregate(), other.as_aggregate()) {
            if a.definition() == b.definition() && a.type_arguments().len() == b.type_arguments().len() {
                let mut result = 0;
                for i in 0..a.type_arguments().len() {
                    let compared = Self::specificity(&a.type_arguments()[i], &b.type_arguments()[i]);
                    if compared != 0 && result != 0 && compared != result {
                        return 0;
                    }
                    if compared != 0 {
                        result = compared;
                    }
                }

                return result;
            }
        }

        if let (Some(x), Some(y)) = (one.as_array(), other.as_array()) {
            return Self::specificity(&x.element(), &y.element());
        }
        0
    }
}
