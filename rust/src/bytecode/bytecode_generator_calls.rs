use super::bytecode_builder::BytecodeBuilder;
use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::{BytecodeInstruction, BytecodeOperand};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::layout::Layout;
use super::op::Op;
use super::place::{Place, PlaceKind};
use crate::lexing::token_kind::TokenKind;
use crate::semantics::bound_tree::{
    BoundAnonymousMethod, BoundArgument, BoundBinary, BoundBlock, BoundCall, BoundConversion, BoundDelegateCall,
    BoundDelegateCreation, BoundExpression, BoundExpressionStatement, BoundObjectCreation, BoundParameter, BoundReturn,
    BoundSelf, BoundStatement,
};
use crate::semantics::builtins::{Builtins, Intrinsic};
use crate::semantics::conversion::Conversions;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, MethodSymbol, ParameterSymbol, Symbol, SymbolKind, TypeSymbol};
use crate::syntax::node::{Modifier, ParameterMode};

// The definition of an aggregate type, when it is one
fn definition_of(r#type: &ASLType) -> Option<TypeSymbol> {
    r#type.as_aggregate().map(|a| a.definition())
}

// Whether a type is an aggregate of this kind
fn is_aggregate_of(r#type: &ASLType, kind: AggregateKind) -> bool {
    r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == kind)
}

/// Calls, operators, conversions and closures.
impl<'a> BytecodeGenerator<'a> {
    /// Which instruction a binary operator becomes.
    pub(crate) fn arithmetic_op(token: TokenKind) -> Op {
        match token {
            TokenKind::Plus => Op::Add,
            TokenKind::Minus => Op::Sub,
            TokenKind::Star => Op::Mul,
            TokenKind::Slash => Op::Div,
            TokenKind::Percent => Op::Rem,
            TokenKind::Ampersand => Op::And,
            TokenKind::Pipe => Op::Or,
            TokenKind::Caret => Op::Xor,
            TokenKind::LessLess => Op::Shl,

            // The lexer has no `>>` token, so the parser spells a right shift with the compound one.
            TokenKind::GreaterGreaterEqual => Op::Shr,
            TokenKind::GreaterGreaterGreater => Op::Ushr,

            TokenKind::EqualEqual => Op::CmpEq,
            TokenKind::BangEqual => Op::CmpNe,
            TokenKind::Less => Op::CmpLt,
            TokenKind::LessEqual => Op::CmpLe,
            TokenKind::Greater => Op::CmpGt,
            TokenKind::GreaterEqual => Op::CmpGe,
            _ => Op::Unreachable,
        }
    }

    pub(crate) fn is_comparison_op(op: Op) -> bool {
        (Op::CmpEq as u8..=Op::CmpGe as u8).contains(&(op as u8))
    }

    pub(crate) fn generate_binary(&mut self, binary: &BoundBinary) -> BytecodeOperand {
        // `&&` and `||` short-circuit, so they are control flow rather than an instruction. Lowering
        // them as one would evaluate the right side always, which is a different program.
        let operator = binary.operator();
        if matches!(operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe) {
            return self.generate_short_circuit(binary);
        }

        // `a ?? b` is control flow too: b only when a is null
        if operator == TokenKind::QuestionQuestion {
            return self.generate_coalesce(binary);
        }

        let left_expression = binary.left();
        let right_expression = binary.right();
        let left = self.generate_argument(&left_expression, std::slice::from_ref(&right_expression));
        let right = self.generate_expression(Some(&right_expression));

        // `"hp: " + n` is text, not arithmetic. Each side becomes text first — which is where an int
        // turns into "5" and an object gets its own text asked for — and then the two are joined.
        if operator == TokenKind::Plus && binary.r#type().kind() == TypeKind::String && binary.method().is_none() {
            if !self.builder.live() {
                return BytecodeOperand::default();
            }

            let left_text = self.as_text(left, &left_expression.r#type());
            let right_text = self.as_text(right, &right_expression.r#type());
            return self.builder.emit(Op::StringConcat, BytecodeType::Pointer, &[left_text, right_text]);
        }

        if let Some(method) = binary.method() {
            let left_type = left_expression.r#type();
            let owner = if matches!((definition_of(&left_type), method.container()), (Some(d), Some(Symbol::Type(c))) if d == c)
            {
                left_type
            } else {
                right_expression.r#type()
            };
            let result_type = self.type_of(Some(&binary.r#type()));
            let callee = self.instantiated(Some(&method), Some(&owner), &[]);
            return self.builder.emit_call(Op::Call, result_type, callee.map(Symbol::Method), &[left, right]);
        }

        // Two structs of one type with no `==` of their own: equal as their `equals` says (their own, or field by field)
        if matches!(operator, TokenKind::EqualEqual | TokenKind::BangEqual) {
            let left_type = self.concrete(&left_expression.r#type());
            if Self::as_struct(&left_type).is_some() && self.concrete(&right_expression.r#type()) == left_type {
                let equal = self.values_equal(left, right, &left_type);
                return if operator == TokenKind::EqualEqual { equal } else { self.builder.emit(Op::Not, BytecodeType::Bool, &[equal]) };
            }
        }

        let op = Self::arithmetic_op(operator);
        if op == Op::Unreachable {
            return BytecodeOperand::default();
        }

        // Strings compare by content. They are objects, so a pointer comparison would ask whether two
        // strings are the same object — which is almost never what equality means, and is false for
        // two separately built empty strings.
        if matches!(op, Op::CmpEq | Op::CmpNe)
            && self.concrete(&left_expression.r#type()).kind() == TypeKind::String
            && self.concrete(&right_expression.r#type()).kind() == TypeKind::String
        {
            return self.builder.emit(
                if op == Op::CmpEq { Op::StrEq } else { Op::StrNe },
                BytecodeType::Bool,
                &[left, right],
            );
        }

        // Functions compare as C#'s delegates do: the same method on the same object is one function, though
        // `hud.onHp` made twice is two values
        if matches!(op, Op::CmpEq | Op::CmpNe)
            && self.is_function(&left_expression.r#type())
            && self.is_function(&right_expression.r#type())
        {
            return self.builder.emit(
                if op == Op::CmpEq { Op::DelegateEq } else { Op::DelegateNe },
                BytecodeType::Bool,
                &[left, right],
            );
        }

        // A comparison names the type of its OPERANDS, not of its result: the result is always a
        // bool, and saying so on the instruction would lose which comparison it is.
        if Self::is_comparison_op(op) {
            if !self.builder.live() {
                return BytecodeOperand::default();
            }

            let operand_type = self.type_of(Some(&left_expression.r#type()));
            let instruction = BytecodeInstruction {
                op,
                r#type: operand_type,
                span: self.builder.current_span(),
                unwind: self.builder.current_unwind(),
                result: self.builder.next_register(),
                operands: vec![left, right],
                ..Default::default()
            };

            let result = instruction.result;
            self.builder.append(instruction);
            return BytecodeOperand::register(result);
        }

        let result_type = self.type_of(Some(&binary.r#type()));
        self.builder.emit(op, result_type, &[left, right])
    }

    // a ?? b: a evaluated once; when it is not null, it (a nullable value's value, unwrapped), else b
    fn generate_coalesce(&mut self, binary: &BoundBinary) -> BytecodeOperand {
        let binary_type = binary.r#type();
        let r#type = self.type_of(Some(&binary_type));
        let slot = self.builder.emit_alloca(r#type);
        let left_expression = binary.left();
        let left = self.generate_expression(Some(&left_expression));
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let nothing = self.builder.emit(Op::ConstNull, BytecodeType::Pointer, &[]);
        let test = BytecodeInstruction {
            op: Op::CmpEq,
            r#type: BytecodeType::Pointer,
            span: self.builder.current_span(),
            result: self.builder.next_register(),
            operands: vec![left.clone(), nothing],
            ..Default::default()
        };
        let test_result = test.result;
        self.builder.append(test);

        let has_value = self.builder.new_block("coalesce.value");
        let otherwise = self.builder.new_block("coalesce.else");
        let end = self.builder.new_block("coalesce.end");
        self.builder.emit_branch_if(BytecodeOperand::register(test_result), &otherwise, &has_value);

        self.builder.set_block(Some(has_value));
        let unwrapped: Option<ASLType> = self
            .concrete(&left_expression.r#type())
            .as_nullable()
            .map(|n| n.element())
            .filter(|element| element.is_value_type());
        let value = match unwrapped {
            Some(element) if !Layout::traces_as_reference(Some(&self.concrete(&binary_type))) => {
                let element = self.concrete(&element);
                self.builder.emit_symbol(
                    Op::Unbox,
                    BytecodeType::of(Some(&element)),
                    definition_of(&element).map(Symbol::Type),
                    &[left],
                )
            }
            _ => left,
        };
        self.builder.store_to(&Place::of_slot(slot.clone()), value, Some(&binary_type));
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(otherwise));
        let other = self.generate_expression(Some(&binary.right()));
        self.builder.store_to(&Place::of_slot(slot.clone()), other, Some(&binary_type));
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
        self.builder.load_from(&Place::of_slot(slot), Some(&binary_type))
    }

    fn generate_short_circuit(&mut self, binary: &BoundBinary) -> BytecodeOperand {
        let is_and = binary.operator() == TokenKind::AmpersandAmpersand;

        let slot = self.builder.emit_alloca(BytecodeType::Bool);
        let left = self.generate_expression(Some(&binary.left()));
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[left.clone(), slot.clone()]);

        let right_block = self.builder.new_block(if is_and { "and.rhs" } else { "or.rhs" });
        let end_block = self.builder.new_block(if is_and { "and.end" } else { "or.end" });

        // `a && b` evaluates b only when a is true; `a || b` only when a is false.
        if is_and {
            self.builder.emit_branch_if(left, &right_block, &end_block);
        } else {
            self.builder.emit_branch_if(left, &end_block, &right_block);
        }

        self.builder.set_block(Some(right_block));
        let right = self.generate_expression(Some(&binary.right()));
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[right, slot.clone()]);
        self.builder.emit_branch(&end_block);

        self.builder.set_block(Some(end_block));
        self.builder.emit(Op::Load, BytecodeType::Bool, &[slot])
    }

    /// One operand of a concatenation, as text.
    ///
    /// The declared type travels with the instruction because an enum generates its backing integer,
    /// so the bytecode type alone cannot tell one from an `int` — and printing `1` where the
    /// source said a member's name loses the whole point of naming the values.
    pub(crate) fn as_text(&mut self, value: BytecodeOperand, r#type: &ASLType) -> BytecodeOperand {
        if r#type.kind() == TypeKind::String {
            return value;
        }

        let instruction = BytecodeInstruction {
            op: Op::StringOf,
            r#type: self.type_of(Some(r#type)),
            declared_type: Some(self.concrete(r#type)),
            span: self.builder.current_span(),
            unwind: self.builder.current_unwind(),
            result: self.builder.next_register(),
            operands: vec![value],
            ..Default::default()
        };

        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    // The same call, to another method: C#'s `new BoundCall { Target = call.Target, Method = ..., ... }`
    fn redirected(call: &BoundCall, method: MethodSymbol, keep_type_arguments: bool) -> BoundCall {
        let made = BoundCall::new();
        made.set_target(call.target());
        made.set_method(method);
        made.set_arguments(call.arguments());
        if keep_type_arguments {
            made.set_method_type_arguments(call.method_type_arguments());
        }

        made.set_static_owner(call.static_owner());
        made.set_type(call.r#type());
        made.set_span(call.span());
        made
    }

    // A function's type (`(e: T) => void`, `Action<T>`, a delegate declared by name), a nullable one too
    fn is_function(&self, r#type: &ASLType) -> bool {
        let concrete = self.concrete(r#type);
        is_aggregate_of(&concrete, AggregateKind::Delegate)
            || concrete.as_nullable().is_some_and(|n| is_aggregate_of(&n.element(), AggregateKind::Delegate))
    }

    // What an `in` parameter is given: the variable's address, read and never written; a value that is no variable (a
    // result, a converted value, a default) or an element of a packed array, which has no address, in a local of its own
    fn in_argument(&mut self, value: &BoundExpression) -> BytecodeOperand {
        let value_type = value.r#type();
        let slot_type = self.type_of(Some(&value_type));
        let variable = match value {
            BoundExpression::Local(_) | BoundExpression::Parameter(_) | BoundExpression::FieldAccess(_) => true,
            BoundExpression::ElementAccess(access) => access.indexer().is_none(),
            _ => false,
        };
        if value.is_storage() && variable {
            let place = self.place_of(Some(value));
            if matches!(place.kind(), PlaceKind::Slot | PlaceKind::Field | PlaceKind::Static | PlaceKind::Element)
                && !self.has_no_address(&place, &value_type)
            {
                return self.builder.address_of(&place);
            }

            if !place.is_none() {
                let held = self.builder.emit_alloca(slot_type);
                let read = self.builder.load_from(&place, Some(&value_type));
                self.builder.store_to(&Place::of_slot(held.clone()), read, Some(&value_type));
                return held;
            }
        }

        let own = self.builder.emit_alloca(slot_type);
        let made = self.generate_expression(Some(value));
        self.builder.store_to(&Place::of_slot(own.clone()), made, Some(&value_type));
        own
    }

    // A place no `ref` can name: an element of an int[], a byte[], a float[] or a bool[], which is packed, and a struct
    // in a static declared a type parameter, which holds a pointer to it
    fn has_no_address(&self, place: &Place, r#type: &ASLType) -> bool {
        let kind = self.type_of(Some(r#type)).kind;
        match place.kind() {
            PlaceKind::Element => {
                matches!(kind, BytecodeTypeKind::I1 | BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::F32)
            }
            PlaceKind::Static => {
                kind == BytecodeTypeKind::Struct && place.field().is_some_and(|f| f.r#type().as_type_parameter().is_some())
            }
            _ => false,
        }
    }

    // A struct's copy, its bytes in a local of its own
    pub(crate) fn copy_of(&mut self, value: &BoundExpression) -> BytecodeOperand {
        let value_type = value.r#type();
        let slot_type = self.type_of(Some(&value_type));
        let copy = self.builder.emit_alloca(slot_type);
        let made = self.generate_expression(Some(value));
        self.builder.store_to(&Place::of_slot(copy.clone()), made, Some(&value_type));
        self.builder.load_from(&Place::of_slot(copy), Some(&value_type))
    }

    pub(crate) fn generate_call(&mut self, call: &BoundCall) -> BytecodeOperand {
        // `changed.invoke(hp)` (C#'s `changed?.Invoke(hp)`): a function's own invoke is calling it, `changed(hp)`
        if let Some(target) = call.target() {
            if matches!(call.method().container(), Some(Symbol::Type(t)) if t.aggregate_kind() == AggregateKind::Delegate) {
                let through = BoundDelegateCall::new();
                through.set_target(target);
                through.set_invoke(call.method());
                through.set_arguments(call.arguments());
                through.set_type(call.r#type());
                through.set_span(call.span());
                return self.generate_delegate_call(&through);
            }
        }

        let mut call = call.clone();

        // A struct reached through an interface or the root, in a generic once it is instantiated (`a.equals(b)` with
        // `T extends IEquatable<T>` and T a struct): its own method, called on the value itself. Dispatch would read the
        // value as an object, and the root's answer compares where two structs are kept, never what they hold
        if let Some(target) = call.target() {
            let declared = call.method();
            if !declared.is_static() {
                if let Some(value) = self
                    .concrete(&target.r#type())
                    .as_aggregate()
                    .map(|a| a.definition())
                    .filter(|d| d.aggregate_kind() == AggregateKind::Struct)
                {
                    let elsewhere = !matches!(declared.container(), Some(Symbol::Type(c)) if c == value);
                    let own = value
                        .members_ref()
                        .iter()
                        .filter_map(|m| m.as_method().cloned())
                        .find(|m| {
                            !m.is_static()
                                && m.name() == declared.name()
                                && m.parameters_ref().len() == declared.parameters_ref().len()
                        });
                    if let (true, Some(own)) = (elsewhere, own) {
                        call = Self::redirected(&call, own, true);
                    }
                }
            }
        }

        // A string reached through an interface in a generic once it is instantiated (`a.compareTo(b)` with
        // `T extends IComparable<T>` and T a string): the root's method, as `"a".compareTo(b)` calls. A string is no
        // object with a table of its own, so dispatching the interface's would find nothing to call
        if let Some(target) = call.target() {
            let named = call.method();
            let through_interface = matches!(named.container(), Some(Symbol::Type(c)) if c.aggregate_kind() == AggregateKind::Interface);
            if !named.is_static() && through_interface && self.concrete(&target.r#type()).kind() == TypeKind::String {
                let root = self.compilation.built_in_types().get(Builtins::ROOT_NAME).cloned();
                let rooted = root.and_then(|root| {
                    root.members_ref().iter().filter_map(|m| m.as_method().cloned()).find(|m| {
                        m.name() == named.name() && m.parameters_ref().len() == named.parameters_ref().len()
                    })
                });
                if let Some(rooted) = rooted {
                    call = Self::redirected(&call, rooted, false);
                }
            }
        }

        let answered = self.generate_root_call_on_value(&call);
        if !answered.is_none() {
            return answered;
        }

        if let Some(inlined) = self.try_inline(&call) {
            return inlined;
        }

        let mut operands: Vec<BytecodeOperand> = Vec::new();
        let target = call.target();
        if let Some(target) = &target {
            // A struct read through an `in` or a `ref final`: its method runs on a copy, as C#'s defensive one, so
            // nothing it does writes what was promised to be only read
            let receiver = if target.is_struct() && target.is_read_only_reference() && !call.method().is_static() {
                self.copy_of(target)
            } else {
                self.generate_expression(Some(target))
            };
            operands.push(receiver);
        }

        // Elements passed by `ref` or `out` that have no address of their own: written back once the call returns
        let mut write_backs: Vec<(Place, BytecodeOperand, ASLType)> = Vec::new();
        let arguments = call.arguments();
        for (i, argument) in arguments.iter().enumerate() {
            // By value means by value: a struct argument the callee mutates must not be the caller's.
            // A `ref` or `out` passes the address, which is the whole of what the keyword means once
            // the language is behind us.
            if argument.mode == ParameterMode::Value {
                operands.push(self.generate_argument(&argument.value, arguments[i + 1..].iter().map(|a| &a.value)));
                continue;
            }

            if argument.mode == ParameterMode::In {
                let given = self.in_argument(&argument.value);
                operands.push(given);
                continue;
            }

            // What has no address goes through a local of its own, read into it first for a `ref`, and written back
            // after the call
            let place = self.place_of(Some(&argument.value));
            let value_type = argument.value.r#type();
            if self.has_no_address(&place, &value_type) {
                let slot_type = self.type_of(Some(&value_type));
                let local = self.builder.emit_alloca(slot_type);
                if argument.mode == ParameterMode::Ref {
                    let read = self.builder.load_from(&place, Some(&value_type));
                    self.builder.store_to(&Place::of_slot(local.clone()), read, Some(&value_type));
                }

                operands.push(local.clone());
                write_backs.push((place, local, value_type));
                continue;
            }

            operands.push(self.builder.address_of(&place));
        }

        // `super.M()` is a direct call, always. Virtual dispatch would find the override again —
        // which is the method doing the calling, so it would call itself until the stack ran out.
        // That is the whole of what `super` means: this one, not whatever replaced it.
        let through_super = matches!(target, Some(BoundExpression::Super(_)));
        let method = call.method();
        let op = if target.is_some() && !through_super {
            BytecodeBuilder::dispatch_op_for(Some(&method))
        } else {
            Op::Call
        };

        // The instantiation, when the receiver or the method is generic. One function per set of
        // arguments, so two instantiations are two bodies rather than one that has to work for both
        // without knowing either.
        let method_type_arguments = call.method_type_arguments();
        if matches!(op, Op::CallVirt | Op::CallIface) {
            self.generic_dispatch(&method, &method_type_arguments);
        }

        let through: Option<ASLType> = match &target {
            Some(target) => Some(target.r#type()),
            None => call.static_owner(),
        };
        let callee = self.instantiated(Some(&method), through.as_ref(), &method_type_arguments);

        let call_type = call.r#type();
        let result_type = self.type_of(Some(&call_type));
        let result = self.builder.emit_call(op, result_type.clone(), callee.map(Symbol::Method), &operands);
        let declared = self.concrete(&call_type);
        if let Some(mut called) = self.builder.last_instruction() {
            called.declared_type = Some(declared);
        }

        for (place, local, r#type) in write_backs {
            let read = self.builder.load_from(&Place::of_slot(local), Some(&r#type));
            self.builder.store_to(&place, read, Some(&r#type));
        }

        // A returned struct is a VALUE, so the caller gets its own. Copied into storage of our own
        // straight away and read back from there — the copy is what the expression produced, and
        // anything the callee still holds is no longer reachable through it.
        if !result.is_none() && result_type.kind == BytecodeTypeKind::Struct {
            let temporary = self.builder.emit_alloca(result_type);
            self.builder.store_to(&Place::of_slot(temporary.clone()), result, Some(&call_type));
            return self.builder.load_from(&Place::of_slot(temporary), Some(&call_type));
        }

        result
    }

    /// One of the root's four methods, called on a value.
    ///
    /// The four every type inherits are declared on the root, and the root is a class — so calling one
    /// on a value type would pass the value where an object reference is expected, and reading a small
    /// integer as an address takes the process with it. Answered here instead, because the generator
    /// knows what the value actually is: no boxing and no allocation, which is the same thing a
    /// constrained call does in CIL.
    fn generate_root_call_on_value(&mut self, call: &BoundCall) -> BytecodeOperand {
        let Some(target) = call.target() else {
            return BytecodeOperand::default();
        };

        // A `T?` is a box or null: the root answers it as it answers any reference (a box by the value it holds)
        let receiver = self.concrete(&target.r#type());
        if receiver.is_reference_type() || receiver.as_nullable().is_some() || receiver.is_error() {
            return BytecodeOperand::default();
        }

        // A struct's own `equals`, `compareTo`, `toString` are its methods, called as any other (answered here they
        // compared where the two structs are kept, never what they hold)
        let method = call.method();
        if method.intrinsic() == Intrinsic::None
            && matches!(method.container(), Some(Symbol::Type(c)) if c.aggregate_kind() == AggregateKind::Struct)
        {
            return BytecodeOperand::default();
        }

        let mut intrinsic = method.intrinsic();
        if intrinsic == Intrinsic::None {
            intrinsic = match (method.name(), method.parameters_ref().len()) {
                ("getHashCode", 0) => Intrinsic::GetHashCode,
                ("toString", 0) => Intrinsic::ToString,
                ("equals", 1) => Intrinsic::Equals,
                ("compareTo", 1) => Intrinsic::CompareTo,
                _ => Intrinsic::None,
            };

            if intrinsic == Intrinsic::None {
                return BytecodeOperand::default();
            }
        }

        // A struct that declares neither: its fields' equality and hash
        if let Some(struct_type) = Self::as_struct(&receiver).filter(|_| matches!(intrinsic, Intrinsic::Equals | Intrinsic::GetHashCode)) {
            let value = self.generate_expression(Some(&target));
            return if intrinsic == Intrinsic::GetHashCode {
                self.struct_hash(value, &struct_type)
            } else {
                let argument = call.arguments()[0].value.clone();
                self.struct_equals_argument(value, &argument, &struct_type)
            };
        }

        let value = self.generate_expression(Some(&target));
        let value_type = self.type_of(Some(&receiver));
        let arguments = call.arguments();

        match intrinsic {
            Intrinsic::ToString => self.as_text(value, &receiver),

            // What a value is, known here (read as an object, its bits were followed as an address)
            Intrinsic::GetType => self.type_handle_of(&receiver, &call.r#type()),

            Intrinsic::GetHashCode => {
                // A machine value hashes as itself, widened to the width a hash is kept at.
                if value_type.kind == BytecodeTypeKind::I32 {
                    value
                } else {
                    self.builder.emit(Op::Conv, BytecodeType::Int, &[value])
                }
            }

            Intrinsic::Equals if arguments.len() == 1 => {
                // In generic code the argument arrives as `any`: compared as the number it was
                let Some(argument) = self.as_compared(&arguments[0].value, &value_type) else {
                    return BytecodeOperand::default();
                };

                let other = self.generate_expression(Some(&argument));
                self.compared(if value_type.is_float() { Op::CmpEqReal } else { Op::CmpEq }, value_type, value, other)
            }

            // -1, 0 or 1
            Intrinsic::CompareTo if arguments.len() == 1 => {
                // In generic code the argument arrives as `any`: compared as the number it was
                let Some(argument) = self.as_compared(&arguments[0].value, &value_type) else {
                    return BytecodeOperand::default();
                };

                let other = self.generate_expression(Some(&argument));

                let slot = self.builder.emit_alloca(BytecodeType::Int);
                let less = self.builder.new_block("compare.less");
                let not_less = self.builder.new_block("compare.not-less");
                let more = self.builder.new_block("compare.more");
                let same = self.builder.new_block("compare.same");
                let end = self.builder.new_block("compare.end");
                let is_less = self.compared(Op::CmpLt, value_type.clone(), value.clone(), other.clone());
                self.builder.emit_branch_if(is_less, &less, &not_less);

                self.builder.set_block(Some(less));
                let minus_one = self.builder.const_int(-1, BytecodeType::Int);
                self.builder.emit_void(Op::Store, BytecodeType::Int, None, &[minus_one, slot.clone()]);
                self.builder.emit_branch(&end);

                self.builder.set_block(Some(not_less));
                let is_more = self.compared(Op::CmpGt, value_type, value, other);
                self.builder.emit_branch_if(is_more, &more, &same);

                self.builder.set_block(Some(more));
                let one = self.builder.const_int(1, BytecodeType::Int);
                self.builder.emit_void(Op::Store, BytecodeType::Int, None, &[one, slot.clone()]);
                self.builder.emit_branch(&end);

                self.builder.set_block(Some(same));
                let zero = self.builder.const_int(0, BytecodeType::Int);
                self.builder.emit_void(Op::Store, BytecodeType::Int, None, &[zero, slot.clone()]);
                self.builder.emit_branch(&end);

                self.builder.set_block(Some(end));
                self.builder.emit(Op::Load, BytecodeType::Int, &[slot])
            }

            _ => BytecodeOperand::default(),
        }
    }

    // The argument of a value's equals or compareTo with the conversions to `any` taken off, when it is a value of
    // the receiver's shape
    fn as_compared(&self, argument: &BoundExpression, value_type: &BytecodeType) -> Option<BoundExpression> {
        let mut argument = argument.clone();
        while self.type_of(Some(&self.concrete(&argument.r#type()))).kind != value_type.kind {
            let BoundExpression::Conversion(conversion) = &argument else {
                break;
            };

            let inner = conversion.operand();
            argument = inner;
        }

        if self.type_of(Some(&self.concrete(&argument.r#type()))).kind != value_type.kind {
            return None;
        }

        Some(argument)
    }

    // A comparison names its operands' type, not its bool result
    pub(crate) fn compared(&mut self, op: Op, r#type: BytecodeType, left: BytecodeOperand, right: BytecodeOperand) -> BytecodeOperand {
        let instruction = BytecodeInstruction {
            op,
            r#type,
            span: self.builder.current_span(),
            unwind: self.builder.current_unwind(),
            result: self.builder.next_register(),
            operands: vec![left, right],
            ..Default::default()
        };
        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    pub(crate) fn generate_object_creation(&mut self, creation: &BoundObjectCreation) -> BytecodeOperand {
        let creation_type = creation.r#type();
        let r#type = self.type_of(Some(&creation_type));

        // The INSTANTIATED type, so the object records what it actually is — which is what its
        // layout and every later dispatch are read from.
        let definition: Option<TypeSymbol> =
            self.instantiated_type(Some(&creation_type)).or_else(|| definition_of(&creation_type));
        let obj = self.builder.emit_symbol(Op::New, r#type, definition.clone().map(Symbol::Type), &[]);

        // Every method this type declares is instantiated here, not only the ones called through a
        // value of the derived type. A virtual call names the method the STATIC type declares, and
        // dispatch then looks for that name on the object's real type — the override only answers if
        // it was instantiated at the same arguments, and this is where those arguments are known.
        let concrete = self.concrete(&creation_type);
        self.instantiate_members(Some(&concrete));

        // Field initialisers run between the allocation and the constructor, base class first — so a
        // constructor sees the declared values and can overwrite them, which is the order the
        // declaration implies.
        // A base given arguments (`class Promise extends Promise<any>`) is its instantiation, so its
        // initialiser runs with them; the bare generic would leave its `T` fields unknown
        let mut chain: Vec<TypeSymbol> = Vec::new();
        let mut current = definition.clone();
        while let Some(link) = current {
            chain.push(link.clone());
            if Some(&link) != definition.as_ref() && link.instantiated_from().is_some() {
                self.module.constructed_bases.insert(link.clone());
            }

            current = match link.base_type().filter(|b| b.as_aggregate().is_some_and(|a| !a.type_arguments().is_empty())) {
                Some(generic) => self.instantiated_type(Some(&generic)),
                None => link.base_symbol(),
            };
        }

        for link in chain.iter().rev() {
            // A generic's initialiser is registered against the DECLARATION, and what is being
            // constructed here is an instantiation of it — a different symbol with the arguments
            // filled in. Asking only the instantiation finds nothing, and every field of every
            // generic then comes back at its default.
            let mut init: Option<MethodSymbol> = self
                .compilation
                .field_initializer_for(link)
                .or_else(|| link.instantiated_from().and_then(|generic| self.compilation.field_initializer_for(&generic)));

            if init.is_none() {
                continue;
            }

            // Instantiated at the receiver's arguments, for the reason the constructor below is: the
            // generic's parameter is a pointer, and the body has to be the one that knows better.
            if !link.type_arguments().is_empty() {
                let own: ASLType = self.types.self_type(link).into();
                init = self.instantiated(init.as_ref(), Some(&own), &[]);
            }

            self.builder.emit_call(Op::Call, BytecodeType::Void, init.map(Symbol::Method), std::slice::from_ref(&obj));
        }

        if let Some(constructor) = creation.constructor() {
            let mut operands: Vec<BytecodeOperand> = vec![obj.clone()];
            self.generate_arguments(&creation.arguments(), &mut operands);

            // The INSTANTIATED constructor. Passing a struct into a parameter typed as a type
            // parameter, where the generic's parameter is a pointer, hands a struct's address to
            // something that reads it as an object reference.
            let callee = self.instantiated(Some(&constructor), Some(&concrete), &[]);
            self.builder.emit_call(Op::Call, BytecodeType::Void, callee.map(Symbol::Method), &operands);
        }

        obj
    }

    pub(crate) fn generate_conversion(&mut self, conversion: &BoundConversion) -> BytecodeOperand {
        let operand_expression = conversion.operand();
        let operand = self.generate_expression(Some(&operand_expression));
        if operand.is_none() {
            return operand;
        }

        let conversion_type = conversion.r#type();
        if let Some(method) = conversion.method() {
            let result_type = self.type_of(Some(&conversion_type));
            let callee = self.instantiated(Some(&method), None, &[]);
            return self.builder.emit_call(Op::Call, result_type, callee.map(Symbol::Method), &[operand]);
        }

        let from = self.type_of(Some(&operand_expression.r#type()));
        let to = self.type_of(Some(&conversion_type));

        // A copy either way: the point of the pair is that a character array can be built and mutated
        // and then frozen into a string that nothing can change behind the holder's back.
        if conversion.is_string_to_chars() {
            return self.builder.emit(Op::StringToChars, to, &[operand]);
        }

        if conversion.is_chars_to_string() {
            return self.builder.emit(Op::CharsToString, to, &[operand]);
        }

        // Decided HERE, not where it was bound. A cast inside a generic is bound while the parameter
        // is still a parameter, so the binder cannot know whether it unboxes — and answering no
        // reinterprets the box's pointer as the value and produces a number with no error at all.
        let cast_to = self.concrete(&conversion_type);
        let cast_from = self.concrete(&operand_expression.r#type());
        if is_aggregate_of(&cast_to, AggregateKind::Delegate)
            && (cast_from.kind() == TypeKind::Any
                || (is_aggregate_of(&cast_from, AggregateKind::Delegate)
                    && !Conversions::new(self.types.clone()).same_function_frame(&cast_from, &cast_to)))
        {
            let adapter = self.dynamic_delegate(&cast_to);
            let adapted =
                self.builder.emit_symbol(Op::DelegateNew, BytecodeType::Pointer, Some(Symbol::Method(adapter)), &[operand]);
            self.typed(&cast_to);
            if let Some(mut last) = self.builder.last_instruction() {
                last.int_constant = 1;
            }

            return adapted;
        }

        // (an `any` to a `T?` is no unboxing: the `T?` holds the same box, or null)
        let unboxes = (conversion.is_unboxing() && cast_to.as_nullable().is_none())
            || (!cast_to.is_void()
                && !Layout::traces_as_reference(Some(&cast_to))
                && Layout::traces_as_reference(Some(&cast_from)));

        if unboxes {
            let unboxed = self.builder.emit_symbol(
                Op::Unbox,
                BytecodeType::of(Some(&cast_to)),
                definition_of(&cast_to).map(Symbol::Type),
                &[operand],
            );
            self.typed(&cast_to);

            // A `T?`'s value (`x!`, a cast, a narrowed read): one that holds none is an exception, not the 0 an `any`
            // holding nothing reads as
            if cast_from.as_nullable().is_some() && self.builder.live() {
                if let Some(mut last) = self.builder.last_instruction() {
                    last.int_constant = 1;
                }
            }

            return unboxed;
        }

        // The same for the other way: a `T` handed to an `any` inside a generic boxes once `T` is a
        // number, and moving its bits into a reference would make a pointer out of a value
        // (a `T?` is a box already, or null: an `any` holds it as it is, a second box around it would read as a number)
        if (conversion.is_boxing() && cast_from.as_nullable().is_none())
            || (!cast_from.is_void()
                && !Layout::traces_as_reference(Some(&cast_from))
                && Layout::traces_as_reference(Some(&cast_to)))
        {
            let boxed = self.builder.emit_symbol(Op::Box, to, definition_of(&cast_from).map(Symbol::Type), &[operand]);

            // What is boxed, kept on the instruction: a literal `true` is a number by itself
            if self.builder.live() {
                if let Some(mut last) = self.builder.last_instruction() {
                    last.second_type = BytecodeType::of(Some(&cast_from));
                    last.declared_type = Some(cast_from.clone());
                }
            }

            return boxed;
        }

        if cast_from.kind() == TypeKind::Any && (cast_to.kind() == TypeKind::String || cast_to.as_array().is_some()) {
            let checked_value = self.builder.emit_symbol(Op::Cast, to, None, &[operand]);
            if let Some(mut last) = self.builder.last_instruction() {
                last.declared_type = Some(cast_to.clone());
            }

            return checked_value;
        }

        // An EXPLICIT conversion between reference types is a checked cast, and has to be checked.
        // The bits do not move — but the guarantee does: a downcast of an unrelated object simply
        // carries on with a type it does not have, and the next virtual call on it runs a method
        // belonging to a class it is not an instance of. Null passes through, because casting null is
        // legal and yields null.
        if conversion.is_explicit() && from.is_managed_pointer() && to.is_managed_pointer() {
            if let Some(target) = cast_to.as_aggregate() {
                // The instantiation when the cast names one: an object made from a closed generic records
                // that, and comparing it against the bare name would answer true for every other one too.
                // Inside a generic, what `T` is in this instantiation: `(T)x` made for an interface checks as `(IPlugin)x`.
                let named = self.instantiated_type(Some(&cast_to)).unwrap_or_else(|| target.definition());
                return self.builder.emit_symbol(Op::Cast, to, Some(Symbol::Type(named)), &[operand]);
            }
        }

        // A reference conversion moves nothing: the bits are the same and only the static type
        // changed, so there is no instruction to emit.
        if from == to || (from.is_managed_pointer() && to.is_managed_pointer()) {
            return operand;
        }

        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let instruction = BytecodeInstruction {
            op: Op::Conv,
            r#type: to,
            declared_type: Some(cast_to),
            second_type: from,
            span: self.builder.current_span(),
            unwind: self.builder.current_unwind(),
            result: self.builder.next_register(),
            operands: vec![operand],
            ..Default::default()
        };

        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    pub(crate) fn generate_delegate_creation(&mut self, creation: &BoundDelegateCreation) -> BytecodeOperand {
        // A static method's delegate carries no receiver, so the call it makes has no extra argument
        // to drop.
        let receiver = creation.receiver();
        let mut operands: Vec<BytecodeOperand> = match &receiver {
            None => Vec::new(),
            Some(receiver) => vec![self.generate_expression(Some(receiver))],
        };

        // A struct's method keeps the struct as it is now, in a box of its own
        let held = receiver.as_ref().map(|r| self.type_of(Some(&r.r#type())));
        if let Some(BytecodeType { kind: BytecodeTypeKind::Struct, aggregate: Some(boxed), .. }) = held {
            operands = vec![self.builder.emit_symbol(Op::Box, BytecodeType::Pointer, Some(Symbol::Type(boxed)), &operands)];
        }

        let mut target: MethodSymbol = if !creation.candidates().is_empty() {
            self.dynamic_group(creation)
        } else {
            let through = receiver.as_ref().map(|r| r.r#type());
            self.instantiated(Some(&creation.method()), through.as_ref(), &[]).expect("a method")
        };
        if target.is_static()
            && (target.modifiers() & Modifier::Extern) != Modifier::None
            && target.type_parameters().is_empty()
        {
            target = self.extern_value(&target);
        }

        let made = self.builder.emit_symbol(Op::DelegateNew, BytecodeType::Pointer, Some(Symbol::Method(target)), &operands);
        self.typed(&creation.r#type());
        made
    }

    // A function that only calls an extern, made the first time the extern is taken as a value: an extern has no body
    // for a delegate to point at, and its call (one native instruction where the runtime has it) is made where it is called
    fn extern_value(&mut self, external: &MethodSymbol) -> MethodSymbol {
        if let Some(known) = self.extern_values.get(external) {
            return known.clone();
        }

        let made = MethodSymbol::new(SymbolKind::Method, format!("$value${}", external.name()));
        made.set_container(external.container());
        made.set_span(external.span());
        made.set_file(external.file());
        made.set_modifiers(Modifier::Internal | Modifier::Static);
        made.set_return_type(external.return_type());
        let parameters: Vec<ParameterSymbol> = external
            .parameters()
            .iter()
            .map(|p| {
                let copy = ParameterSymbol::new(p.name().to_string(), p.r#type(), p.ordinal());
                copy.set_container(Some(Symbol::Method(made.clone())));
                copy.set_mode(p.mode());
                copy.set_span(p.span());
                copy.set_file(p.file());
                copy
            })
            .collect();
        made.set_parameters(parameters);

        let call = BoundCall::new();
        call.set_method(external.clone());
        call.set_arguments(
            made.parameters()
                .iter()
                .map(|p| {
                    let parameter = BoundParameter::new();
                    parameter.set_parameter(p.clone());
                    parameter.set_type(p.r#type());
                    BoundArgument::new(parameter.into(), p.mode())
                })
                .collect(),
        );
        call.set_type(external.return_type());
        call.set_span(external.span());

        let statements: Vec<BoundStatement> = if external.return_type().is_void() {
            let statement = BoundExpressionStatement::new();
            statement.set_expression(call.into());
            vec![statement.into(), BoundReturn::new().into()]
        } else {
            let returned = BoundReturn::new();
            returned.set_value(Some(call.into()));
            vec![returned.into()]
        };
        self.extern_values.insert(external.clone(), made.clone());
        let body = BoundBlock::new();
        body.set_statements(statements);
        self.extern_value_bodies.insert(made.clone(), body);
        made
    }

    // The delegate type a delegate is made as, kept on it: what `handler is Handler` tests
    fn typed(&mut self, r#type: &ASLType) {
        let concrete = self.concrete(r#type);
        let declared: ASLType = if is_aggregate_of(&concrete, AggregateKind::Delegate) {
            match self.instantiated_type(Some(&concrete)) {
                Some(instantiated) => self.types.aggregate(&instantiated, &[]).into(),
                None => concrete,
            }
        } else {
            concrete
        };

        if let Some(mut last) = self.builder.last_instruction() {
            last.declared_type = Some(declared);
        }
    }

    /// Allocates the closure, copies each captured value into it, and hands back a delegate.
    ///
    /// By value, not by reference: the copy happens **here**, once, which is what makes the
    /// captured value the one that was in scope at this point rather than whatever it became later.
    pub(crate) fn generate_anonymous_method(&mut self, anonymous: &BoundAnonymousMethod) -> BytecodeOperand {
        // In a generic instantiation the closure is the closed one (`Make$0<int>`): its fields as wide as
        // what they hold, its Invoke made for these arguments
        let closure_definition = anonymous.closure_type().expect("a closure's type");
        let closure_open: ASLType = self.types.self_type(&closure_definition).into();
        let closed = !closure_definition.type_parameters().is_empty() && !self.substitution.borrow().is_empty();
        let closure_made = if closed {
            self.instantiated_type(Some(&closure_open)).unwrap_or_else(|| closure_definition.clone())
        } else {
            closure_definition.clone()
        };
        let closure_type = BytecodeType::new(BytecodeTypeKind::Ptr, Some(closure_made.clone()));
        let obj = self.builder.emit_symbol(Op::New, closure_type, Some(Symbol::Type(closure_made)), &[]);

        if let Some(self_field) = anonymous.self_field() {
            let reading = BoundSelf::new();
            reading.set_type(self_field.r#type());
            let enclosing = self.generate_expression(Some(&reading.into()));
            let self_type = self.type_of(Some(&self_field.r#type()));
            self.builder.emit_void(
                Op::FieldStore,
                self_type,
                Some(Symbol::Field(self_field)),
                &[obj.clone(), enclosing],
            );
        }

        for capture in anonymous.captures() {
            let field_type = self.type_of(Some(&capture.field.r#type()));
            let slot = match &capture.captured {
                Symbol::Local(local) => self.locals.get(local).cloned(),
                Symbol::Parameter(parameter) => self.parameter_slots.get(parameter).cloned(),
                _ => None,
            };
            let mut value = match slot {
                Some(slot) => self.builder.emit(Op::Load, field_type.clone(), &[slot]),
                None => BytecodeOperand::default(),
            };

            // A closure inside a closure. What it captures belongs to a frame that is not this one —
            // this is the OUTER closure's invoke, and the value it wants is already a field of the
            // receiver. Without this the store is skipped and the field keeps its default, so an
            // inner closure reads nothing for everything it captured, silently and only when nested.
            if value.is_none() {
                value = self.hoisted_field(&capture.captured, field_type.clone(), false);
            }

            if !value.is_none() {
                self.builder.emit_void(
                    Op::FieldStore,
                    field_type,
                    Some(Symbol::Field(capture.field.clone())),
                    &[obj.clone(), value],
                );
            }
        }

        let invoke = if closed {
            let at = self.concrete(&closure_open);
            self.instantiated(Some(&anonymous.invoke()), Some(&at), &[]).unwrap_or_else(|| anonymous.invoke())
        } else {
            anonymous.invoke()
        };
        let made = self.builder.emit_symbol(Op::DelegateNew, BytecodeType::Pointer, Some(Symbol::Method(invoke)), &[obj]);
        self.typed(&anonymous.r#type());
        made
    }

    pub(crate) fn generate_delegate_call(&mut self, call: &BoundDelegateCall) -> BytecodeOperand {
        let mut operands: Vec<BytecodeOperand> = vec![self.generate_expression(Some(&call.target()))];
        self.generate_arguments(&call.arguments(), &mut operands);

        let return_type = self.type_of(Some(&call.r#type()));
        if return_type.is_void() {
            self.builder.emit_void(Op::CallDelegate, return_type, None, &operands);
            return BytecodeOperand::default();
        }

        self.builder.emit(Op::CallDelegate, return_type, &operands)
    }
}
