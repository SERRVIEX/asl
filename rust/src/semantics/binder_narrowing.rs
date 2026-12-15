use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::semantics::binder::{bound, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::semantics::symbol::*;
use crate::syntax::expressions::{AssignmentExpression, BinaryExpression, Expression};
use crate::syntax::node::{Node, ParameterMode};
use crate::syntax::statements::{IfStatement, Statement};
use crate::syntax::syntax_walker::{walk_expression, walk_statement, SyntaxWalker};

/// What is known at a point of the body: reference to type.
pub(crate) type Facts = HashMap<Reference, ASLType>;

/// A union of objects' field read (`shape.kind`): the reference it is read off, that reference's union, the
/// type it was declared with, and the field.
pub(crate) type Discriminant = (Reference, UnionType, ASLType, String);

/// Narrowing: what a check has proved about a variable holds where control can only arrive having passed it.
///
/// Flow typing: after `if (x != null)` an `int?` is an `int`, after `if (u is string)` a `string | int` is a
/// `string` (and in the `else` an `int`), after `if (a is Dog)` an `Animal` is a `Dog`, and so after
/// `if (x == null) return;` for the rest of the block. A reference is a local, a parameter, `self` or a
/// static field, and the fields and properties read off one (`card.price.bucks`).
///
/// What is known is a set of facts, reference to type, carried through the body as it is bound: a branch adds its
/// condition's, an assignment ends what was known of what it writes (and may start a fact of its own:
/// `x = 5` makes an `int?` an `int`), two paths meeting keep what both knew. A loop forgets what it
/// writes anywhere inside it before its body is bound, since the next turn arrives by the back edge; a function
/// written inside keeps only what its constants are, since it may run when anything has changed.
///
/// A narrowed read is a checked conversion (a nullable's value, a cast), so a fact made wrong behind the binder's
/// back (another reference to the same object writing the field) is an exception where it is read, never a word
/// read as what it is not.
impl Binder {
    /// The root of a reference to `self` (C#'s `SelfRoot` object): no symbol.
    pub(crate) const SELF_ROOT: Option<Symbol> = None;

    // ---- reading -------------------------------------------------------------------------------------------------

    /// A reference read where something is known of it: the value as that type.
    pub(crate) fn narrowed(&mut self, syntax: &Expression, bound: BoundExpression) -> BoundExpression {
        if bound.is_error() || self.place == Some(syntax.id()) || self.facts.is_empty() {
            return bound;
        }
        let Some(reference) = self.reference_of(Some(&bound)) else {
            return bound;
        };
        let Some(known) = self.facts.get(&reference).cloned() else {
            return bound;
        };
        if known == bound.r#type() || !self.conversions.classify(&bound.r#type(), &known).exists() {
            return bound;
        }

        let span = bound.span();
        let narrowed = self.convert_explicit(bound, &known, span);
        self.narrowings.insert(narrowed.clone());
        narrowed
    }

    /// A place bound as itself, nothing known of it applied.
    pub(crate) fn bind_place(&mut self, syntax: Option<&Expression>) -> BoundExpression {
        let outer = self.place;
        self.place = Self::unparenthesized(syntax).map(|s| s.id());
        let bound = self.bind_expression(syntax);
        self.place = outer;
        bound
    }

    pub(crate) fn unparenthesized(mut syntax: Option<&Expression>) -> Option<&Expression> {
        while let Some(Expression::ParenthesizedExpression(parenthesized)) = syntax {
            syntax = parenthesized.inner.as_ref();
        }
        syntax
    }

    /// A value with what narrowing did to it taken off: the variable's own type (`x != null` is asked of
    /// the `int?`, not of the `int` it was narrowed to).
    pub(crate) fn unnarrowed(&self, value: &BoundExpression) -> BoundExpression {
        match value {
            BoundExpression::Conversion(conversion) if self.narrowings.contains(value) => conversion.operand(),
            _ => value.clone(),
        }
    }

    /// The reference a bound expression reads, or null when it is no reference.
    pub(crate) fn reference_of(&self, bound: Option<&BoundExpression>) -> Option<Reference> {
        let bound = bound?;
        match bound {
            BoundExpression::Conversion(conversion) if self.narrowings.contains(bound) => self.reference_of(Some(&conversion.operand())),
            BoundExpression::Local(local) => Some(Reference::new(Some(Symbol::Local(local.local())), "")),
            BoundExpression::Parameter(parameter) => Some(Reference::new(Some(Symbol::Parameter(parameter.parameter())), "")),
            BoundExpression::Self_(_) => Some(Reference::new(Self::SELF_ROOT, "")),
            BoundExpression::FieldAccess(access) => {
                let field = access.field();
                match access.target() {
                    // A local a function shares is a field of its box: the local all the same
                    Some(BoundExpression::Local(boxed)) if boxed.local().shared_value().as_ref() == Some(&field) => {
                        Some(Reference::new(Some(Symbol::Local(boxed.local())), ""))
                    }
                    None => Some(Reference::new(Some(Symbol::Field(field)), "")),
                    Some(target) => {
                        let owner = self.reference_of(Some(&target))?;
                        Some(Reference { path: format!("{}.{}", owner.path, field.name()), ..owner })
                    }
                }
            }
            BoundExpression::PropertyAccess(property) if property.indices().is_empty() => {
                let target = property.target()?;
                let accessor = property.getter().or_else(|| property.setter())?;
                let holder = self.reference_of(Some(&target))?;
                Some(Reference { path: format!("{}.{}", holder.path, accessor.name()), ..holder })
            }
            _ => None,
        }
    }

    // ---- writing -------------------------------------------------------------------------------------------------

    /// A reference written: nothing is known of it or of what is read off it any more.
    pub(crate) fn forget(&mut self, target: &BoundExpression) {
        if let Some(reference) = self.reference_of(Some(target)) {
            self.forget_reference(reference);
        }
    }

    pub(crate) fn forget_reference(&mut self, reference: Reference) {
        if !self.facts.is_empty() {
            let facts = std::mem::take(&mut self.facts);
            self.facts = Self::without(facts, &reference);
        }
        self.written.push(reference);
    }

    pub(crate) fn without(mut facts: Facts, written: &Reference) -> Facts {
        let prefix = format!("{}.", written.path);
        facts.retain(|known, _| !(known.root == written.root && (known.path == written.path || known.path.starts_with(&prefix))));
        facts
    }

    /// An assignment: what it writes is no longer known, and `x = 5` knows x holds an int.
    pub(crate) fn bind_assignment(&mut self, syntax: &Rc<AssignmentExpression>) -> BoundExpression {
        let bound = self.bind_assignment_written(syntax);
        match &bound {
            BoundExpression::Assignment(assignment) if !assignment.target().is_error() => {
                let (target, value) = (assignment.target(), assignment.value());
                if syntax.operator == TokenKind::Equal {
                    let value = match &value {
                        BoundExpression::Conversion(widened) if !widened.is_explicit() => widened.operand(),
                        _ => value.clone(),
                    };
                    self.assigned(&target, &value);
                } else {
                    self.forget(&target);
                }
            }
            _ => self.forget_named(&Expression::AssignmentExpression(syntax.clone())),
        }

        bound
    }

    /// What a piece of syntax writes, forgotten by name (where it was not bound to a reference).
    pub(crate) fn forget_named(&mut self, syntax: &Expression) {
        if self.facts.is_empty() {
            return;
        }
        let mut writes = WrittenNames::new();
        writes.visit_expression(Some(syntax));
        let known: Vec<Reference> = self.facts.keys().filter(|k| writes.names.contains(&Self::root_name(k))).cloned().collect();
        for reference in known {
            self.forget_reference(reference);
        }
    }

    pub(crate) fn root_name(reference: &Reference) -> String {
        match &reference.root {
            Some(Symbol::Local(local)) => local.name().to_string(),
            Some(Symbol::Parameter(parameter)) => parameter.name().to_string(),
            Some(Symbol::Field(field)) => field.name().to_string(),
            _ => "self".to_string(),
        }
    }

    /// After `x = value`: what the value's own type says of x, when it is narrower than x's (an
    /// `int` put in an `int?`, a `string` in a `string | int`).
    pub(crate) fn assigned(&mut self, target: &BoundExpression, value: &BoundExpression) {
        self.forget(target);
        let Some(reference) = self.reference_of(Some(target)) else {
            return;
        };
        if value.is_error() {
            return;
        }

        let given = value.r#type();
        if given.is_null() {
            return;
        }
        let target_type = target.r#type();
        let narrower = if let Some(nullable) = target_type.as_nullable() {
            given == nullable.element()
        } else if let Some(union) = target_type.as_union() {
            union.members().contains(&given)
        } else {
            false
        };

        if narrower && self.conversions.classify(&target_type, &given).exists() {
            self.facts.insert(reference, given);
        }
    }

    /// The facts as they were before a part bound since `from`, less what that part wrote.
    pub(crate) fn restored(&self, mut before: Facts, from: usize) -> Facts {
        let mut i = from;
        while i < self.written.len() && !before.is_empty() {
            before = Self::without(before, &self.written[i]);
            i += 1;
        }

        before
    }

    /// Where two paths meet: what both knew alike.
    pub(crate) fn joined(a: &Facts, b: &Facts) -> Facts {
        if a.is_empty() || b.is_empty() {
            return Facts::new();
        }
        a.iter().filter(|(reference, r#type)| b.get(*reference) == Some(*r#type)).map(|(r, t)| (r.clone(), t.clone())).collect()
    }

    pub(crate) fn with(facts: &Facts, more: &Facts) -> Facts {
        let mut all = facts.clone();
        for (reference, r#type) in more {
            all.insert(reference.clone(), r#type.clone());
        }
        all
    }

    // ---- what a condition proves ---------------------------------------------------------------------------------

    /// What a condition proves when it is true, and when it is false.
    pub(crate) fn proves(&mut self, condition: &BoundExpression) -> (Facts, Facts) {
        let none = Facts::new();

        // `shape.kind == "circle"` of a `Circle | Square`: the members whose `kind` can be that (discriminated
        // unions); where it is false, the others
        if let BoundExpression::Binary(discriminated) = condition {
            if matches!(discriminated.operator(), TokenKind::EqualEqual | TokenKind::BangEqual) {
                let (left, right) = (discriminated.left(), discriminated.right());
                let found = match (self.discriminant(&left), Self::literal_value(&right)) {
                    (Some(field), Some(value)) => Some((field, value)),
                    _ => match (self.discriminant(&right), Self::literal_value(&left)) {
                        (Some(field), Some(value)) => Some((field, value)),
                        _ => None,
                    },
                };
                if let Some((field, value)) = found {
                    let (matched, rest) = self.by_discriminant(&field, &[value]);
                    return if discriminated.operator() == TokenKind::EqualEqual { (matched, rest) } else { (rest, matched) };
                }
            }
        }

        match condition {
            BoundExpression::Unary(unary) if unary.operator() == TokenKind::Bang => {
                let (t, f) = self.proves(&unary.operand());
                (f, t)
            }

            BoundExpression::Binary(binary) if binary.operator() == TokenKind::AmpersandAmpersand && binary.method().is_none() => {
                let (lt, lf) = self.proves(&binary.left());
                let (rt, rf) = self.proves(&binary.right());
                (Self::with(&lt, &rt), Self::joined(&lf, &Self::with(&lt, &rf)))
            }

            BoundExpression::Binary(binary) if binary.operator() == TokenKind::PipePipe && binary.method().is_none() => {
                let (lt, lf) = self.proves(&binary.left());
                let (rt, rf) = self.proves(&binary.right());
                (Self::joined(&lt, &Self::with(&lf, &rt)), Self::with(&lf, &rf))
            }

            // `x != null`, `null == x`: an `int?` holds an int where it is not null
            BoundExpression::Binary(compared)
                if matches!(compared.operator(), TokenKind::EqualEqual | TokenKind::BangEqual) && compared.method().is_none() =>
            {
                let other = if compared.right().r#type().is_null() {
                    Some(compared.left())
                } else if compared.left().r#type().is_null() {
                    Some(compared.right())
                } else {
                    None
                };
                let Some(other) = other else {
                    return (none.clone(), none);
                };
                let Some(reference) = self.reference_of(Some(&other)) else {
                    return (none.clone(), none);
                };
                let Some(element) = self.unnarrowed(&other).r#type().as_nullable().map(|n| n.element()) else {
                    return (none.clone(), none);
                };

                let mut not_null = none.clone();
                not_null.insert(reference, element);
                if compared.operator() == TokenKind::BangEqual {
                    (not_null, none)
                } else {
                    (none, not_null)
                }
            }

            // `if (card.rare)` of a `bool?` (bound as `rare ?? false`): true only when it holds true
            BoundExpression::Binary(binary)
                if binary.operator() == TokenKind::QuestionQuestion
                    && matches!(&binary.right(), BoundExpression::Literal(l) if !l.bool_value())
                    && binary.left().r#type().as_nullable().is_some_and(|n| n.element().kind() == TypeKind::Bool) =>
            {
                let held = binary.left();
                match self.reference_of(Some(&held)) {
                    Some(reference) => {
                        let mut known = none.clone();
                        known.insert(reference, held.r#type().as_nullable().map(|n| n.element()).expect("a bool?"));
                        (known, none)
                    }
                    None => (none.clone(), none),
                }
            }

            // `x is T`: x is a T where it passed, and where it did not, a union is what is left of it
            BoundExpression::TypeTest(test) if !test.target_type().is_error() => {
                let (operand, target) = (test.operand(), test.target_type());
                let Some(reference) = self.reference_of(Some(&operand)) else {
                    return (none.clone(), none);
                };
                let current = operand.r#type();
                let mut passed = none.clone();
                if let Some(narrowed) = self.tested_as(&current, &target) {
                    passed.insert(reference.clone(), narrowed);
                }
                let mut failed = none.clone();
                if let Some(union) = current.as_union() {
                    let rest: Vec<ASLType> = union.members().iter().filter(|m| !self.conversions.has_implicit(m, &target)).cloned().collect();
                    if !rest.is_empty() && rest.len() < union.members().len() {
                        let left = if rest.len() == 1 { rest[0].clone() } else { self.types.union(rest) };
                        if self.conversions.classify(&self.unnarrowed(&operand).r#type(), &left).exists() {
                            failed.insert(reference, left);
                        }
                    }
                }

                (passed, failed)
            }

            // `isCard(x)` of a `function isCard(x: any): x is Card`: as `x is Card`
            BoundExpression::Call(call) if call.method().predicate().is_some_and(|(index, _)| index >= 0 && (index as usize) < call.arguments().len()) => {
                let (index, proven) = call.method().predicate().expect("a predicate");
                let mut given = call.arguments()[index as usize].value.clone();
                loop {
                    match &given {
                        BoundExpression::Conversion(conversion) if !conversion.is_explicit() && !self.narrowings.contains(&given) => {
                            given = conversion.operand();
                        }
                        _ => break,
                    }
                }
                let test: BoundExpression =
                    bound!(BoundTypeTest { set_operand: given, set_target_type: proven, set_type: self.types.bool(), set_span: condition.span() }).into();
                self.proves(&test)
            }

            _ => (none.clone(), none),
        }
    }

    /// A union of objects' field read (`shape.kind`): the reference it is read off, that reference's
    /// union, and the field; null for anything else.
    pub(crate) fn discriminant(&self, read: &BoundExpression) -> Option<Discriminant> {
        let mut read = read.clone();
        loop {
            match &read {
                BoundExpression::Conversion(conversion) if !self.narrowings.contains(&read) => read = conversion.operand(),
                _ => break,
            }
        }
        let BoundExpression::DynamicMember(member) = &read else {
            return None;
        };
        let (mut target, name) = (member.target(), member.name());
        loop {
            match &target {
                BoundExpression::Conversion(conversion) if !self.narrowings.contains(&target) => target = conversion.operand(),
                _ => break,
            }
        }
        let union = target.r#type().as_union()?;
        let owner = self.reference_of(Some(&target))?;
        Some((owner, union, self.unnarrowed(&target).r#type(), name))
    }

    /// A constant's value (a string, a whole number, a flag), as a literal type holds it; null for no constant.
    pub(crate) fn literal_value(value: &BoundExpression) -> Option<LiteralValue> {
        let mut value = value.clone();
        while let BoundExpression::Conversion(conversion) = &value {
            value = conversion.operand();
        }
        match &value {
            BoundExpression::Literal(literal) if !literal.is_null() => match literal.r#type().kind() {
                TypeKind::String => Some(LiteralValue::String(literal.text_value())),
                TypeKind::Bool => Some(LiteralValue::Bool(literal.bool_value())),
                TypeKind::Int | TypeKind::Long | TypeKind::Byte | TypeKind::Char => Some(LiteralValue::Long(literal.int_value())),
                _ => None,
            },
            _ => None,
        }
    }

    /// Every whole number as a long (a literal type's value already is one).
    pub(crate) fn normal(value: &LiteralValue) -> LiteralValue {
        value.clone()
    }

    /// The members of a union whose field can hold one of these values, and the members whose cannot (a
    /// member whose field is no literal type is in both).
    pub(crate) fn by_discriminant(&self, discriminant: &Discriminant, values: &[LiteralValue]) -> (Facts, Facts) {
        let (_, union, _, field_name) = discriminant;
        let mut matched: Vec<ASLType> = Vec::new();
        let mut others: Vec<ASLType> = Vec::new();
        for member in union.members() {
            let mut kinds: Vec<ASLType> = Vec::new();
            if member.as_aggregate().is_some() {
                let field = self
                    .lookup_members(Some(member), field_name)
                    .into_iter()
                    .filter_map(|m| m.as_field().cloned())
                    .find(|f| !f.is_static());
                if let Some(field) = field {
                    let r#type = field.r#type();
                    match r#type.as_union() {
                        Some(literals) => kinds.extend(literals.members().iter().cloned()),
                        None => kinds.push(r#type),
                    }
                }
            }
            let holds = |k: &ASLType| k.as_literal().is_some_and(|literal| values.iter().any(|v| Self::normal(v) == Self::normal(literal.value())));
            let exact = !kinds.is_empty() && kinds.iter().all(|k| k.as_literal().is_some());
            let can = !exact || kinds.iter().any(holds);
            let always = exact && kinds.iter().all(holds);
            if can {
                matched.push(member.clone());
            }
            if !always {
                others.push(member.clone());
            }
        }

        (self.fact(discriminant, matched), self.fact(discriminant, others))
    }

    pub(crate) fn fact(&self, discriminant: &Discriminant, members: Vec<ASLType>) -> Facts {
        let (owner, union, declared, _) = discriminant;
        let mut none = Facts::new();
        if members.is_empty() || members.len() == union.members().len() {
            return none;
        }
        let narrowed = if members.len() == 1 { members[0].clone() } else { self.types.union(members) };
        if self.conversions.classify(declared, &narrowed).exists() {
            none.insert(owner.clone(), narrowed);
        }
        none
    }

    /// What a value of one type is known to be once it is a `target`; null when that says
    /// nothing narrower.
    pub(crate) fn tested_as(&self, current: &ASLType, target: &ASLType) -> Option<ASLType> {
        if current == target {
            return None;
        }
        if current.kind() == TypeKind::Any {
            return Some(target.clone());
        }
        if let Some(nullable) = current.as_nullable() {
            return if nullable.element() == *target { Some(nullable.element()) } else { None };
        }
        if let Some(union) = current.as_union() {
            return if union.members().iter().any(|m| m == target) || self.conversions.has_implicit(target, current) { Some(target.clone()) } else { None };
        }

        // A class or an interface to one that derives from it; not the other way, which would make it wider
        if self.conversions.has_implicit(target, current) && !self.conversions.has_implicit(current, target) {
            Some(target.clone())
        } else {
            None
        }
    }

    // ---- expressions ---------------------------------------------------------------------------------------------

    /// `a && b` and `a || b`: b runs only when a was true (false), so it knows what that proves.
    pub(crate) fn bind_logical(&mut self, syntax: &BinaryExpression) -> BoundExpression {
        let context = "left operand of a logical operator";
        let bound_left = self.bind_expression(syntax.left.as_ref());
        let mut left = self.plain(bound_left);
        if !left.is_error() {
            left = self.require_bool(left, context);
        }
        let (when_true, when_false) = if left.is_error() { (Facts::new(), Facts::new()) } else { self.proves(&left) };

        let before = self.facts.clone();
        let from = self.written.len();
        if !left.is_error() {
            self.facts = Self::with(&before, if syntax.operator == TokenKind::AmpersandAmpersand { &when_true } else { &when_false });
        }
        let bound_right = self.bind_expression(syntax.right.as_ref());
        let mut right = self.plain(bound_right);
        if !right.is_error() {
            right = self.require_bool(right, "right operand of a logical operator");
        }
        self.facts = self.restored(before, from);

        if left.is_error() || right.is_error() {
            return self.make_error(syntax.span);
        }

        bound!(BoundBinary { set_operator: syntax.operator, set_left: left, set_right: right, set_type: self.types.bool(), set_span: syntax.span }).into()
    }

    /// `c ? a : b`: each side knows what the condition proves for it.
    pub(crate) fn bind_branches(&mut self, condition: &BoundExpression, when_true: Option<&Expression>, when_false: Option<&Expression>) -> (BoundExpression, BoundExpression) {
        let (proved_true, proved_false) = self.proves(condition);
        let before = self.facts.clone();
        let from = self.written.len();
        self.facts = Self::with(&before, &proved_true);
        let a = self.bind_expression(when_true);
        self.facts = Self::with(&self.restored(before.clone(), from), &proved_false);
        let b = self.bind_expression(when_false);
        self.facts = self.restored(before, from);
        (a, b)
    }

    // ---- statements ----------------------------------------------------------------------------------------------

    /// Whether control cannot go on past a statement to the one after it.
    pub(crate) fn ends_here(statement: Option<&BoundStatement>) -> bool {
        match statement {
            Some(BoundStatement::Return(_) | BoundStatement::Throw(_) | BoundStatement::Break(_) | BoundStatement::Continue(_) | BoundStatement::YieldBreak(_)) => true,
            Some(BoundStatement::Block(block)) => block.statements().iter().any(|s| Self::ends_here(Some(s))),
            Some(BoundStatement::If(branch)) => {
                branch.else_branch().is_some() && Self::ends_here(Some(&branch.then_branch())) && Self::ends_here(branch.else_branch().as_ref())
            }
            _ => Self::always_exits(statement),
        }
    }

    /// A statement bound with some facts added, giving back what is known at its end (null when control
    /// does not get there).
    pub(crate) fn bind_knowing(&mut self, syntax: Option<&Statement>, facts: Facts) -> (Option<BoundStatement>, Option<Facts>) {
        self.facts = facts;
        let bound = self.bind_statement(syntax);
        let after = if Self::ends_here(bound.as_ref()) { None } else { Some(self.facts.clone()) };
        (bound, after)
    }

    pub(crate) fn bind_if_narrowing(&mut self, syntax: &IfStatement) -> BoundStatement {
        let bound_condition = self.bind_expression(syntax.condition.as_ref());
        let condition = self.require_bool(bound_condition, "condition of 'if'");
        let (when_true, when_false) = self.proves(&condition);
        let before = self.facts.clone();

        let (then, after_then) = self.bind_knowing(syntax.then_branch.as_ref(), Self::with(&before, &when_true));
        // No else: the path that skipped the branch knows what the condition being false proves
        let (otherwise, after_else) = match &syntax.else_branch {
            None => (None, Some(Self::with(&before, &when_false))),
            Some(else_branch) => self.bind_knowing(Some(else_branch), Self::with(&before, &when_false)),
        };

        // Where the two meet: what both knew; one that does not get there says nothing
        self.facts = match (after_then, after_else) {
            (None, None) => Facts::new(),
            (None, Some(only)) => only,
            (Some(only), None) => only,
            (Some(a), Some(b)) => Self::joined(&a, &b),
        };

        bound!(BoundIf {
            set_condition: condition,
            set_then_branch: then.unwrap_or_else(|| bound!(BoundNoOp { set_span: syntax.span }).into()),
            set_else_branch: otherwise,
            set_span: syntax.span,
        })
        .into()
    }

    /// Before a loop: what it writes anywhere inside is not known when its body starts again.
    pub(crate) fn forget_written_in(&mut self, r#loop: &Node) {
        if self.facts.is_empty() {
            return;
        }
        let mut writes = WrittenNames::new();
        match r#loop {
            Node::Statement(statement) => writes.visit_statement(Some(statement)),
            Node::Expression(expression) => writes.visit_expression(Some(expression)),
            _ => {}
        }

        if writes.names.is_empty() {
            return;
        }
        self.facts.retain(|known, _| {
            let root = Self::root_name(known);
            !(writes.names.contains(&root) || known.path.split('.').any(|part| writes.members.contains(part)))
        });
    }

    /// A part bound where nothing it proves outlives it, and what it writes is forgotten after it: a
    /// `switch`, a `try`, a `foreach` body.
    pub(crate) fn bind_forgetting(&mut self, syntax: &Statement, bind: impl FnOnce(&mut Binder) -> Option<BoundStatement>) -> Option<BoundStatement> {
        self.forget_written_in(&Node::Statement(syntax.clone()));
        let before = self.facts.clone();
        let from = self.written.len();
        let bound = bind(self);
        self.facts = self.restored(before, from);
        bound
    }

    /// A function written inside the body: it may run when anything has changed, so it knows only what is
    /// known of constants.
    pub(crate) fn bind_inside_function<T>(&mut self, bind: impl FnOnce(&mut Binder) -> T) -> T {
        let before = self.facts.clone();
        let from = self.written.len();
        self.facts.retain(|known, _| matches!(&known.root, Some(Symbol::Local(local)) if local.is_const()));
        let bound = bind(self);

        // What it writes may be written whenever it runs: not known after it either
        self.facts = self.restored(before, from);
        bound
    }
}

/// A reference narrowing can know something of: its root (a local, a parameter, a static field or
/// [`Binder::SELF_ROOT`]) and the members read off it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Reference {
    pub root: Option<Symbol>,
    pub path: String,
}

impl Reference {
    pub fn new(root: Option<Symbol>, path: &str) -> Reference {
        Reference { root, path: path.to_string() }
    }
}

/// The names a piece of syntax writes: assigned, incremented, passed by `ref` or `out` (each
/// by its root, `a.b.c = 1` writes `a`), and the members written (`c`).
pub(crate) struct WrittenNames {
    pub names: HashSet<String>,
    pub members: HashSet<String>,
}

impl WrittenNames {
    pub fn new() -> WrittenNames {
        WrittenNames { names: HashSet::new(), members: HashSet::new() }
    }

    fn wrote(&mut self, mut target: Option<&Expression>) {
        let mut direct = true;
        loop {
            match target {
                Some(Expression::ParenthesizedExpression(parenthesized)) => target = parenthesized.inner.as_ref(),
                Some(Expression::MemberAccessExpression(member)) => {
                    if direct {
                        self.members.insert(member.name.clone());
                    }
                    direct = false;
                    target = member.target.as_ref();
                }
                Some(Expression::ElementAccessExpression(element)) => {
                    direct = false;
                    target = element.target.as_ref();
                }
                Some(Expression::NameExpression(name)) => {
                    self.names.insert(name.name.clone());
                    return;
                }
                Some(Expression::SelfExpression(_)) => {
                    self.names.insert("self".to_string());
                    return;
                }
                _ => return,
            }
        }
    }
}

impl SyntaxWalker for WrittenNames {
    fn visit_statement(&mut self, statement: Option<&Statement>) {
        walk_statement(self, statement);
    }

    fn visit_expression(&mut self, expression: Option<&Expression>) {
        match expression {
            Some(Expression::AssignmentExpression(assignment)) => self.wrote(assignment.target.as_ref()),
            Some(Expression::UnaryExpression(unary)) if matches!(unary.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) => {
                self.wrote(unary.operand.as_ref())
            }
            Some(Expression::PostfixExpression(postfix)) => self.wrote(postfix.operand.as_ref()),
            Some(Expression::InvocationExpression(invocation)) => {
                for argument in invocation.arguments.iter().filter(|a| matches!(a.mode, ParameterMode::Ref | ParameterMode::Out)) {
                    self.wrote(argument.value.as_ref());
                }
            }
            _ => {}
        }

        walk_expression(self, expression);
    }
}
