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

use crate::semantics::bound_tree::{BoundBlock, BoundExpression, BoundStatement};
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
            self.walk_block(&body);
        } else {
            self.walk_body(method.instantiated_from());
        }
    }

    fn note(&mut self, owner: Option<ASLType>) {
        if let Some(owner) = owner.and_then(|o| o.as_aggregate()) {
            self.found.insert(owner.definition());
        }
    }

    fn walk_block(&mut self, block: &BoundBlock) {
        for statement in block.statements() {
            self.walk_statement(Some(&statement));
        }
    }

    // The statements' children, explicitly: also those inside records and tuples (declarations, catches,
    // switch sections). No runtime reflection, including on iOS.
    fn walk_statement(&mut self, node: Option<&BoundStatement>) {
        let Some(node) = node else {
            return;
        };

        match node {
            BoundStatement::Block(s) => self.walk_block(s),
            BoundStatement::LocalDeclaration(s) => {
                for declaration in &s.declarations() {
                    self.walk(declaration.initializer.as_ref());
                }
            }
            BoundStatement::ExpressionStatement(s) => self.walk(Some(&s.expression())),
            BoundStatement::If(s) => {
                self.walk(Some(&s.condition()));
                self.walk_statement(Some(&s.then_branch()));
                self.walk_statement(s.else_branch().as_ref());
            }
            BoundStatement::While(s) => {
                self.walk(Some(&s.condition()));
                self.walk_statement(Some(&s.body()));
            }
            BoundStatement::DoWhile(s) => {
                self.walk_statement(Some(&s.body()));
                self.walk(Some(&s.condition()));
            }
            BoundStatement::For(s) => {
                self.walk_statement(s.initializer().as_ref());
                self.walk(s.condition().as_ref());
                for renewal in s.renewals() {
                    self.walk(Some(&renewal));
                }

                for increment in s.increments() {
                    self.walk(Some(&increment));
                }

                self.walk_statement(Some(&s.body()));
            }
            BoundStatement::Foreach(s) => {
                self.walk_body(s.get_iterator());
                self.walk_body(s.current());
                self.walk_body(s.next());
                self.walk(Some(&s.collection()));
                self.walk_statement(Some(&s.body()));
            }
            BoundStatement::Switch(s) => {
                self.walk(Some(&s.value()));
                for section in s.sections() {
                    for label in &section.labels {
                        self.walk(Some(label));
                    }

                    for statement in &section.statements {
                        self.walk_statement(Some(statement));
                    }
                }
            }
            BoundStatement::Return(s) => self.walk(s.value().as_ref()),
            BoundStatement::YieldReturn(s) => self.walk(Some(&s.value())),
            BoundStatement::Throw(s) => self.walk(s.value().as_ref()),
            BoundStatement::Try(s) => {
                self.walk_block(&s.body());
                for catch in s.catches() {
                    self.walk_block(&catch.body);
                }

                if let Some(finally) = s.finally_block() {
                    self.walk_block(&finally);
                }
            }
            _ => {}
        }
    }

    fn walk_arguments(&mut self, arguments: &[crate::semantics::bound_tree::BoundArgument]) {
        for argument in arguments {
            self.walk(Some(&argument.value));
        }
    }

    fn walk_all(&mut self, expressions: &[BoundExpression]) {
        for expression in expressions {
            self.walk(Some(expression));
        }
    }

    fn walk(&mut self, node: Option<&BoundExpression>) {
        let Some(node) = node else {
            return;
        };

        match node {
            // A static field read: the module holding it has to have run
            BoundExpression::FieldAccess(e) => {
                self.note(e.static_owner());
                self.walk(e.target().as_ref());
            }

            // A static call: the same, and whatever ITS body reads counts too — a colour built by a
            // helper is still that helper's module's static
            BoundExpression::Call(e) => {
                self.note(e.static_owner());
                self.walk_body(Some(e.method()));
                self.walk(e.target().as_ref());
                self.walk_arguments(&e.arguments());
            }
            BoundExpression::PropertyAccess(e) => {
                self.note(e.static_owner());
                self.walk_body(e.getter());
                self.walk_body(e.setter());
                self.walk(e.target().as_ref());
                self.walk_all(&e.indices());
            }
            BoundExpression::ObjectCreation(e) => {
                self.walk_body(e.constructor());
                if let Some(created) = e.type_or_none().and_then(|t| t.as_aggregate()) {
                    self.walk_body(self.compilation.field_initializer_for(&created.definition()));
                }

                self.walk_arguments(&e.arguments());
            }
            BoundExpression::Conversion(e) => {
                self.walk_body(e.method());
                self.walk(Some(&e.operand()));
            }
            BoundExpression::Unary(e) => {
                self.walk_body(e.method());
                self.walk(Some(&e.operand()));
            }
            BoundExpression::Binary(e) => {
                self.walk_body(e.method());
                self.walk(Some(&e.left()));
                self.walk(Some(&e.right()));
            }
            BoundExpression::Assignment(e) => {
                self.walk_body(e.compound_method());
                self.walk(Some(&e.target()));
                self.walk(Some(&e.value()));
            }
            BoundExpression::ElementAccess(e) => {
                self.walk_body(e.indexer());
                self.walk_body(e.indexer_set());
                self.walk(Some(&e.target()));
                self.walk_all(&e.indices());
            }
            BoundExpression::ArrayCreation(e) => {
                self.walk(e.length().as_ref());
                self.walk_all(&e.elements());
            }
            BoundExpression::ArrayLength(e) => self.walk(Some(&e.target())),
            BoundExpression::DynamicMember(e) => self.walk(Some(&e.target())),
            BoundExpression::DynamicBinary(e) => {
                self.walk(Some(&e.left()));
                self.walk(Some(&e.right()));
            }
            BoundExpression::DynamicMethodCall(e) => {
                self.walk(Some(&e.target()));
                self.walk(Some(&e.arguments()));
            }
            BoundExpression::DynamicInvoke(e) => {
                self.walk(Some(&e.callee()));
                self.walk(Some(&e.arguments()));
            }
            BoundExpression::DynamicIndex(e) => {
                self.walk(Some(&e.target()));
                self.walk(Some(&e.index()));
            }
            BoundExpression::ObjectSpread(e) => self.walk(Some(&e.parts())),
            BoundExpression::DynamicTruthy(e) => self.walk(Some(&e.value())),
            BoundExpression::StringLength(e) => self.walk(Some(&e.target())),
            BoundExpression::StringIndex(e) => {
                self.walk(Some(&e.target()));
                self.walk(Some(&e.index()));
            }
            BoundExpression::Conditional(e) => {
                self.walk(Some(&e.condition()));
                self.walk(Some(&e.when_true()));
                self.walk(Some(&e.when_false()));
            }
            BoundExpression::ConditionalAccess(e) => {
                self.walk(Some(&e.target()));
                self.walk(Some(&e.access()));
            }
            BoundExpression::InitializedCreation(e) => {
                self.walk(Some(&e.creation()));
                self.walk_all(&e.actions());
            }
            BoundExpression::Sequence(e) => {
                self.walk_all(&e.before());
                self.walk(Some(&e.value()));
            }
            BoundExpression::SwitchExpression(e) => {
                self.walk(Some(&e.value()));
                for (condition, result) in e.arms() {
                    self.walk(condition.as_ref());
                    self.walk(Some(&result));
                }

                self.walk_statement(e.unmatched().as_ref());
            }
            BoundExpression::PatternLabel(e) => self.walk(e.condition().as_ref()),
            BoundExpression::Await(e) => self.walk(Some(&e.promise())),
            BoundExpression::TypeTest(e) => self.walk(Some(&e.operand())),
            BoundExpression::TypeCast(e) => self.walk(Some(&e.operand())),
            BoundExpression::ObjectLiteral(e) => {
                for (_, value) in e.members() {
                    self.walk(Some(&value));
                }

                self.walk(e.natural().as_ref());
            }
            BoundExpression::ArrayLiteral(e) => {
                self.walk(e.natural().as_ref());
                self.walk_all(&e.elements());
            }
            BoundExpression::MethodReference(e) => self.walk(e.receiver().as_ref()),
            BoundExpression::DelegateCreation(e) => self.walk(e.receiver().as_ref()),
            BoundExpression::DelegateCall(e) => {
                self.walk(Some(&e.target()));
                self.walk_arguments(&e.arguments());
            }
            BoundExpression::SpreadArgument(e) => self.walk(Some(&e.operand())),
            BoundExpression::AnonymousMethod(e) => {
                if let Some(body) = e.body() {
                    self.walk_block(&body);
                }
            }
            _ => {}
        }
    }
}
