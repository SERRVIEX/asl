//! The order the static initialisers run in, a part of
//! [`Compilation`] whose fields (`static_initializers`, `bodies`) are in `compilation.rs` with the rest.
//!
//! They used to run in declaration order, which is only right when no module's statics are built out of
//! another's. The moment one is, declaration order is a coin toss: a module whose initialiser reads a const
//! of a module that has not run yet reads that const as its zero — an empty string, a 0, a null — and
//! carries on without a word. Nothing throws, nothing is logged, and the value is wrong for the life of
//! the program.
//!
//! It surfaced as a theme: one module held the colours, every screen built its stylesheet from them in its
//! own module-level const, and the screens that happened to be listed first got empty strings for every
//! colour. Transparent panels and black text, while the module that owned the colours drew perfectly,
//! because its own initialiser had of course already run by the time it read itself. The colours that were
//! plain literals came out right too — the folder inlines those into the reader at compile time, so they
//! never go near a static — which left only the computed ones wrong and made it look like arithmetic was
//! broken rather than ordering.
//!
//! So the order is worked out instead of assumed: an initialiser runs after every initialiser whose statics
//! it reads, directly or through the functions it calls. A cycle cannot be ordered — two modules each
//! needing the other's statics is a question with no answer — so the first back edge is ignored and
//! each initialiser still runs exactly once.

use std::collections::HashSet;

use crate::semantics::bound_tree::{BoundArgument, BoundExpression, BoundNode, BoundStatement};
use crate::semantics::compilation::Compilation;
use crate::semantics::net_map::NetSet;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{MethodSymbol, TypeSymbol};

impl Compilation {
    /// The static initialisers, each after the ones whose statics it reads.
    ///
    /// Returns every initialiser exactly once, in an order that is safe to run top to bottom.
    pub(crate) fn in_dependency_order(&self) -> Vec<MethodSymbol> {
        let initializers: Vec<(TypeSymbol, MethodSymbol)> =
            self.static_initializers.borrow().iter().map(|(t, m)| (t.clone(), m.clone())).collect();
        let mut order = DependencyOrder {
            compilation: self,
            ordered: Vec::with_capacity(initializers.len()),
            placed: HashSet::new(),
            on_path: HashSet::new(),
        };

        for (r#type, _) in &initializers {
            order.visit(r#type);
        }

        order.ordered
    }

    /// Every type whose statics this initialiser reads, through the calls it makes as well as
    /// directly.
    ///
    /// * `initializer` - The static initialiser to read.
    ///
    /// Returns the types it depends on, which may include its own.
    fn statics_read(&self, initializer: &MethodSymbol) -> Vec<TypeSymbol> {
        let mut reads = StaticReads { compilation: self, found: NetSet::new(), walked: HashSet::new() };
        reads.walk_body(Some(initializer.clone()));
        reads.found.iter().cloned().collect()
    }
}

// The walk placing each initialiser after the ones it needs
struct DependencyOrder<'c> {
    compilation: &'c Compilation,
    ordered: Vec<MethodSymbol>,
    placed: HashSet<TypeSymbol>,
    on_path: HashSet<TypeSymbol>,
}

impl DependencyOrder<'_> {
    fn visit(&mut self, r#type: &TypeSymbol) {
        if self.placed.contains(r#type) {
            return;
        }

        let Some(initializer) = self.compilation.static_initializers.borrow().get(r#type).cloned() else {
            return;
        };

        // Already being placed further up this walk: ignore the cycle's back edge.
        if !self.on_path.insert(r#type.clone()) {
            return;
        }

        for needed in self.compilation.statics_read(&initializer) {
            self.visit(&needed);
        }

        self.on_path.remove(r#type);
        if self.placed.insert(r#type.clone()) {
            self.ordered.push(initializer);
        }
    }
}

// What one initialiser reads: the types found, in the order they were found, and the methods walked
struct StaticReads<'c> {
    compilation: &'c Compilation,
    found: NetSet<TypeSymbol>,
    walked: HashSet<MethodSymbol>,
}

impl StaticReads<'_> {
    fn walk_body(&mut self, method: Option<MethodSymbol>) {
        let Some(method) = method else {
            return;
        };

        if !self.walked.insert(method.clone()) {
            return;
        }

        let own = self.compilation.bodies.borrow().get(&method).cloned();
        let shared = || self.compilation.library().and_then(|library| library.bodies.borrow().get(&method).cloned());
        if let Some(body) = own.or_else(shared) {
            self.walk(&BoundNode::Statement(body.into()));
        } else {
            self.walk_body(method.instantiated_from());
        }
    }

    fn note(&mut self, owner: Option<ASLType>) {
        if let Some(owner) = owner.and_then(|o| o.as_aggregate()) {
            self.found.insert(owner.definition());
        }
    }

    fn walk(&mut self, node: &BoundNode) {
        match node {
            // A static field read: the module holding it has to have run
            BoundNode::Expression(BoundExpression::FieldAccess(e)) => self.note(e.static_owner()),

            // A static call: the same, and whatever ITS body reads counts too — a colour built by a
            // helper is still that helper's module's static
            BoundNode::Expression(BoundExpression::Call(e)) => {
                self.note(e.static_owner());
                self.walk_body(Some(e.method()));
            }
            BoundNode::Expression(BoundExpression::PropertyAccess(e)) => {
                self.note(e.static_owner());
                self.walk_body(e.getter());
                self.walk_body(e.setter());
            }
            BoundNode::Expression(BoundExpression::ObjectCreation(e)) => {
                self.walk_body(e.constructor());
                if let Some(created) = e.type_or_none().and_then(|t| t.as_aggregate()) {
                    self.walk_body(self.compilation.field_initializer_for(&created.definition()));
                }
            }
            BoundNode::Expression(BoundExpression::Conversion(e)) => self.walk_body(e.method()),
            BoundNode::Expression(BoundExpression::Unary(e)) => self.walk_body(e.method()),
            BoundNode::Expression(BoundExpression::Binary(e)) => self.walk_body(e.method()),
            BoundNode::Expression(BoundExpression::Assignment(e)) => self.walk_body(e.compound_method()),
            BoundNode::Expression(BoundExpression::ElementAccess(e)) => {
                self.walk_body(e.indexer());
                self.walk_body(e.indexer_set());
            }
            BoundNode::Statement(BoundStatement::Foreach(s)) => {
                self.walk_body(s.get_iterator());
                self.walk_body(s.current());
                self.walk_body(s.next());
            }
            _ => {}
        }

        for child in static_children(node) {
            self.walk(&child);
        }
    }
}

/// What a node is made of, explicitly: also the nodes inside records and tuples (declarations, catches, switch arms,
/// object members), which are not nodes themselves. No runtime reflection, including on iOS.
pub(crate) fn static_children(node: &BoundNode) -> Vec<BoundNode> {
    let mut children = Children(Vec::new());
    match node {
        BoundNode::Statement(statement) => children.of_statement(statement),
        BoundNode::Expression(expression) => children.of_expression(expression),
    }
    children.0
}

struct Children(Vec<BoundNode>);

impl Children {
    fn add(&mut self, expression: BoundExpression) {
        self.0.push(BoundNode::Expression(expression));
    }

    fn add_all(&mut self, expressions: impl IntoIterator<Item = BoundExpression>) {
        self.0.extend(expressions.into_iter().map(BoundNode::Expression));
    }

    fn add_arguments(&mut self, arguments: Vec<BoundArgument>) {
        self.add_all(arguments.into_iter().map(|a| a.value));
    }

    fn add_statements(&mut self, statements: impl IntoIterator<Item = BoundStatement>) {
        self.0.extend(statements.into_iter().map(BoundNode::Statement));
    }

    fn of_statement(&mut self, node: &BoundStatement) {
        match node {
            BoundStatement::Block(s) => self.add_statements(s.statements()),
            BoundStatement::LocalDeclaration(s) => self.add_all(s.declarations().iter().filter_map(|d| d.initializer.clone())),
            BoundStatement::ExpressionStatement(s) => self.add(s.expression()),
            BoundStatement::If(s) => {
                self.add(s.condition());
                self.add_statements([s.then_branch()]);
                self.add_statements(s.else_branch());
            }
            BoundStatement::While(s) => {
                self.add(s.condition());
                self.add_statements([s.body()]);
            }
            BoundStatement::DoWhile(s) => {
                self.add_statements([s.body()]);
                self.add(s.condition());
            }
            BoundStatement::For(s) => {
                self.add_statements(s.initializer());
                self.add_all(s.condition());
                self.add_all(s.renewals());
                self.add_all(s.increments());
                self.add_statements([s.body()]);
            }
            BoundStatement::Foreach(s) => {
                self.add(s.collection());
                self.add_statements([s.body()]);
            }
            BoundStatement::Switch(s) => {
                self.add(s.value());
                for section in s.sections() {
                    self.add_all(section.labels.iter().cloned());
                    self.add_statements(section.statements.iter().cloned());
                }
            }
            BoundStatement::Return(s) => self.add_all(s.value()),
            BoundStatement::YieldReturn(s) => self.add(s.value()),
            BoundStatement::Throw(s) => self.add_all(s.value()),
            BoundStatement::Try(s) => {
                self.add_statements([s.body().into()]);
                self.add_statements(s.catches().iter().map(|c| c.body.clone().into()));
                self.add_statements(s.finally_block().map(BoundStatement::from));
            }
            _ => {}
        }
    }

    fn of_expression(&mut self, node: &BoundExpression) {
        match node {
            BoundExpression::FieldAccess(e) => self.add_all(e.target()),
            BoundExpression::Call(e) => {
                self.add_all(e.target());
                self.add_arguments(e.arguments());
            }
            BoundExpression::ObjectCreation(e) => self.add_arguments(e.arguments()),
            BoundExpression::ArrayCreation(e) => {
                self.add_all(e.length());
                self.add_all(e.elements());
            }
            BoundExpression::ArrayLength(e) => self.add(e.target()),
            BoundExpression::DynamicMember(e) => self.add(e.target()),
            BoundExpression::DynamicBinary(e) => self.add_all([e.left(), e.right()]),
            BoundExpression::DynamicMethodCall(e) => self.add_all([e.target(), e.arguments()]),
            BoundExpression::DynamicInvoke(e) => self.add_all([e.callee(), e.arguments()]),
            BoundExpression::DynamicIndex(e) => self.add_all([e.target(), e.index()]),
            BoundExpression::ObjectSpread(e) => self.add(e.parts()),
            BoundExpression::DynamicTruthy(e) => self.add(e.value()),
            BoundExpression::StringLength(e) => self.add(e.target()),
            BoundExpression::StringIndex(e) => self.add_all([e.target(), e.index()]),
            BoundExpression::ElementAccess(e) => {
                self.add(e.target());
                self.add_all(e.indices());
            }
            BoundExpression::Conversion(e) => self.add(e.operand()),
            BoundExpression::Unary(e) => self.add(e.operand()),
            BoundExpression::Binary(e) => self.add_all([e.left(), e.right()]),
            BoundExpression::Assignment(e) => self.add_all([e.target(), e.value()]),
            BoundExpression::Conditional(e) => self.add_all([e.condition(), e.when_true(), e.when_false()]),
            BoundExpression::ConditionalAccess(e) => self.add_all([e.target(), e.access()]),
            BoundExpression::InitializedCreation(e) => {
                self.add(e.creation());
                self.add_all(e.actions());
            }
            BoundExpression::Sequence(e) => {
                self.add_all(e.before());
                self.add(e.value());
            }
            BoundExpression::SwitchExpression(e) => {
                self.add(e.value());
                for (condition, result) in e.arms() {
                    self.add_all(condition);
                    self.add(result);
                }
                self.add_statements(e.unmatched());
            }
            BoundExpression::PatternLabel(e) => self.add_all(e.condition()),
            BoundExpression::Await(e) => self.add(e.promise()),
            BoundExpression::TypeTest(e) => self.add(e.operand()),
            BoundExpression::TypeCast(e) => self.add(e.operand()),
            BoundExpression::PropertyAccess(e) => {
                self.add_all(e.target());
                self.add_all(e.indices());
            }
            BoundExpression::ObjectLiteral(e) => {
                self.add_all(e.members().into_iter().map(|(_, value)| value));
                self.add_all(e.natural());
            }
            BoundExpression::ArrayLiteral(e) => {
                self.add_all(e.natural());
                self.add_all(e.elements());
            }
            BoundExpression::MethodReference(e) => self.add_all(e.receiver()),
            BoundExpression::DelegateCreation(e) => self.add_all(e.receiver()),
            BoundExpression::DelegateCall(e) => {
                self.add(e.target());
                self.add_arguments(e.arguments());
            }
            BoundExpression::SpreadArgument(e) => self.add(e.operand()),
            BoundExpression::AnonymousMethod(e) => self.add_statements(e.body().map(BoundStatement::from)),
            _ => {}
        }
    }
}
