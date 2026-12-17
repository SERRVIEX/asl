use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::BytecodeOperand;
use super::bytecode_type::BytecodeTypeKind;
use crate::forge::forge_library::ForgeLibrary;
use crate::lexing::token_kind::TokenKind;
use crate::semantics::bound_tree::{BoundArgument, BoundExpression, BoundNode, BoundStatement};
use crate::semantics::compilation_static_order::static_children;
use crate::semantics::symbol::{AggregateKind, MethodSymbol, Symbol, SymbolKind};
use crate::syntax::node::{Modifier, ParameterMode};

// Where a struct argument is read from
enum Root {
    // A variable only this body can change, by its name
    Own(Symbol),

    // A variable something else can change too: a `ref`
    Shared(Symbol),

    // A place others can see
    Elsewhere,

    // No place: a struct just made
    Made,
}

impl Root {
    fn variable(&self) -> Option<&Symbol> {
        match self {
            Root::Own(variable) | Root::Shared(variable) => Some(variable),
            _ => None,
        }
    }
}

/// Struct arguments. One is passed by where it is and copied by whoever keeps it, so it has to be copied here when an
/// argument after it may change it first: `move(body.pos, body.step())` moves from where the body was.
impl BytecodeGenerator<'_> {
    pub(crate) fn generate_argument<'e>(
        &mut self,
        value: &BoundExpression,
        later: impl IntoIterator<Item = &'e BoundExpression>,
    ) -> BytecodeOperand {
        let mut later = later.into_iter();
        let copied = self.type_of(Some(&value.r#type())).kind == BytecodeTypeKind::Struct
            && match self.root_of(value) {
                Root::Made => false,
                Root::Own(variable) => later.any(|one| self.changes(&BoundNode::Expression(one.clone()), &variable)),
                Root::Shared(_) | Root::Elsewhere => later.any(|one| !self.changes_only(&BoundNode::Expression(one.clone()), None)),
            };
        if copied {
            self.copy_of(value)
        } else {
            self.generate_expression(Some(value))
        }
    }

    pub(crate) fn generate_arguments(&mut self, arguments: &[BoundArgument], operands: &mut Vec<BytecodeOperand>) {
        for (i, argument) in arguments.iter().enumerate() {
            operands.push(self.generate_argument(&argument.value, arguments[i + 1..].iter().map(|a| &a.value)));
        }
    }

    fn root_of(&self, value: &BoundExpression) -> Root {
        match value {
            BoundExpression::Local(local) => {
                let local = local.local();
                if self.ref_places.contains_key(&local) {
                    Root::Shared(Symbol::Local(local))
                } else {
                    Root::Own(Symbol::Local(local))
                }
            }
            BoundExpression::Parameter(parameter) => {
                let parameter = parameter.parameter();
                let is_own = parameter.mode() == ParameterMode::Value;
                let variable = Symbol::Parameter(parameter);
                if is_own {
                    Root::Own(variable)
                } else {
                    Root::Shared(variable)
                }
            }
            BoundExpression::FieldAccess(access) => match access.target() {
                Some(target) if !access.field().is_static() && self.type_of(Some(&target.r#type())).kind == BytecodeTypeKind::Struct => {
                    self.root_of(&target)
                }
                _ => Root::Elsewhere,
            },
            BoundExpression::ElementAccess(access) if access.indexer().is_none() => Root::Elsewhere,
            BoundExpression::Conversion(conversion) if conversion.method().is_none() => Root::Elsewhere,
            BoundExpression::Self_(_) | BoundExpression::Assignment(_) => Root::Elsewhere,
            _ => Root::Made,
        }
    }

    // Whether an expression changes a variable of this body: assigns it or something in it, passes it by reference, or
    // calls a method on it
    fn changes(&self, node: &BoundNode, variable: &Symbol) -> bool {
        let names = |place: &BoundExpression| self.root_of(place).variable() == Some(variable);
        let here = match node {
            BoundNode::Expression(BoundExpression::AnonymousMethod(_)) => return false,
            BoundNode::Expression(BoundExpression::Assignment(assignment)) => names(&assignment.target()),
            BoundNode::Expression(BoundExpression::Unary(step)) if is_step(step.operator()) => names(&step.operand()),
            BoundNode::Expression(BoundExpression::Call(call)) => {
                call.target().is_some_and(|target| names(&target))
                    || call.arguments().iter().any(|a| matches!(a.mode, ParameterMode::Ref | ParameterMode::Out) && names(&a.value))
            }
            BoundNode::Expression(BoundExpression::PropertyAccess(property)) => property.target().is_some_and(|target| names(&target)),
            BoundNode::Expression(BoundExpression::ElementAccess(element)) => element.indexer().is_some() && names(&element.target()),
            _ => false,
        };
        here || static_children(node).iter().any(|child| self.changes(child, variable))
    }

    // Whether everything a node does is read, work out, and change a body's own variables (none, with no body)
    fn changes_only(&mut self, node: &BoundNode, body: Option<&MethodSymbol>) -> bool {
        let allowed = match node {
            BoundNode::Statement(statement) => matches!(
                statement,
                BoundStatement::Block(_)
                    | BoundStatement::LocalDeclaration(_)
                    | BoundStatement::ExpressionStatement(_)
                    | BoundStatement::If(_)
                    | BoundStatement::While(_)
                    | BoundStatement::DoWhile(_)
                    | BoundStatement::For(_)
                    | BoundStatement::Switch(_)
                    | BoundStatement::Return(_)
                    | BoundStatement::Break(_)
                    | BoundStatement::Continue(_)
                    | BoundStatement::NoOp(_)
            ),
            BoundNode::Expression(expression) => match expression {
                BoundExpression::AnonymousMethod(_) | BoundExpression::MethodReference(_) => return true,
                BoundExpression::DelegateCreation(creation) if creation.receiver().is_none() => return true,
                BoundExpression::Assignment(assignment) => {
                    return assignment.compound_method().is_none()
                        && self.is_own(&assignment.target(), body)
                        && self.changes_only(&BoundNode::Expression(assignment.value()), body);
                }
                BoundExpression::Unary(step) if is_step(step.operator()) => {
                    return step.method().is_none() && self.is_own(&step.operand(), body);
                }
                BoundExpression::Call(call) => {
                    call.arguments().iter().all(|a| matches!(a.mode, ParameterMode::Value | ParameterMode::In))
                        && self.changes_nothing(Some(call.method()))
                }
                BoundExpression::ObjectCreation(creation) => {
                    let made = creation.r#type().as_aggregate().map(|made| made.definition());
                    self.changes_nothing(creation.constructor())
                        && made.is_none_or(|made| self.compilation.field_initializer_for(&made).is_none())
                }
                BoundExpression::Binary(binary) => self.changes_nothing(binary.method()),
                BoundExpression::Unary(unary) => self.changes_nothing(unary.method()),
                BoundExpression::Conversion(conversion) => self.changes_nothing(conversion.method()),
                BoundExpression::ElementAccess(element) => self.changes_nothing(element.indexer()),
                BoundExpression::PropertyAccess(property) => property.getter().is_some() && self.changes_nothing(property.getter()),
                _ => matches!(
                    expression,
                    BoundExpression::Literal(_)
                        | BoundExpression::Local(_)
                        | BoundExpression::Parameter(_)
                        | BoundExpression::Self_(_)
                        | BoundExpression::FieldAccess(_)
                        | BoundExpression::EnumMemberAccess(_)
                        | BoundExpression::ArrayLength(_)
                        | BoundExpression::StringLength(_)
                        | BoundExpression::StringIndex(_)
                        | BoundExpression::Conditional(_)
                        | BoundExpression::ArrayCreation(_)
                        | BoundExpression::TypeExpression(_)
                        | BoundExpression::Typeof(_)
                        | BoundExpression::TypeTest(_)
                        | BoundExpression::TypeCast(_)
                        | BoundExpression::DefaultValue(_)
                        | BoundExpression::ConditionalReceiver(_)
                        | BoundExpression::ConditionalAccess(_)
                ),
            },
        };
        allowed && static_children(node).iter().all(|child| self.changes_only(child, body))
    }

    // Whether a place is the body's own: a variable of it, or a field of what a constructor makes
    fn is_own(&self, place: &BoundExpression, body: Option<&MethodSymbol>) -> bool {
        let Some(body) = body else { return false };
        matches!(self.root_of(place), Root::Own(_))
            || body.kind() == SymbolKind::Constructor
                && matches!(place, BoundExpression::FieldAccess(access)
                    if !access.field().is_static() && matches!(access.target(), Some(BoundExpression::Self_(_))))
    }

    // Whether a method changes nothing others can see (no method: nothing to change)
    fn changes_nothing(&mut self, method: Option<MethodSymbol>) -> bool {
        let Some(method) = method else { return true };
        if let Some(known) = self.changes_nothing.get(&method) {
            return *known == Some(true);
        }

        let modifiers = method.modifiers();
        let elsewhere = Modifier::Abstract | Modifier::Virtual | Modifier::Override | Modifier::Async;
        let of_interface =
            method.container().and_then(|c| c.as_type().cloned()).is_some_and(|c| c.aggregate_kind() == AggregateKind::Interface);
        if (modifiers & elsewhere) != Modifier::None || of_interface {
            return false;
        }
        if modifiers.has_flag(Modifier::Extern) {
            return ForgeLibrary::is_native_math(&method);
        }

        // While it is being looked at (it calls itself): not known to change nothing
        self.changes_nothing.insert(method.clone(), None);
        let body = self.compilation.body_of(&method);
        let answer = body.is_some_and(|body| self.changes_only(&BoundNode::Statement(body.into()), Some(&method)));
        self.changes_nothing.insert(method, Some(answer));
        answer
    }
}

fn is_step(operator: TokenKind) -> bool {
    matches!(operator, TokenKind::PlusPlus | TokenKind::MinusMinus)
}
