use std::rc::Rc;

use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::{BytecodeInstruction, BytecodeOperand, SiteObject};
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::layout::Layout;
use super::op::Op;
use super::place::Place;
use crate::lexing::token_kind::TokenKind;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::semantics::bound_tree::{
    BoundArrayCreation, BoundAssignment, BoundConditional, BoundConditionalAccess, BoundDynamicBinary,
    BoundDynamicIndex, BoundDynamicMember, BoundElementAccess, BoundExpression, BoundFieldAccess,
    BoundInitializedCreation, BoundLiteral, BoundPropertyAccess, BoundSequence, BoundSwitchExpression, BoundTypeCast,
    BoundTypeTest, BoundTypeof, BoundUnary,
};
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, LocalSymbol, Symbol, TypeSymbol};
use crate::source::Span;

// Whether a type is a struct: its value is its storage
fn is_struct(r#type: &ASLType) -> bool {
    r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Struct)
}

// Where a struct read out of an `any` is written back to
struct DynamicBack {
    op: Op,
    name: Option<String>,
    span: Span,
    operands: Vec<BytecodeOperand>,
}

/// Expressions, and the places they denote.
impl<'a> BytecodeGenerator<'a> {
    pub(crate) fn generate_expression(&mut self, expression: Option<&BoundExpression>) -> BytecodeOperand {
        let Some(expression) = expression else {
            return BytecodeOperand::default();
        };

        let previous = self.builder.set_span(expression.span());
        let result = self.generate(expression);
        self.builder.set_span(previous);
        result
    }

    fn generate(&mut self, expression: &BoundExpression) -> BytecodeOperand {
        match expression {
            BoundExpression::Literal(literal) => self.generate_literal(literal),
            BoundExpression::Binary(binary) => self.generate_binary(binary),
            BoundExpression::Unary(unary) => self.generate_unary(unary),
            BoundExpression::Assignment(assignment) => self.generate_assignment(assignment),
            BoundExpression::Call(call) => self.generate_call(call),
            BoundExpression::Conversion(conversion) => self.generate_conversion(conversion),
            BoundExpression::Conditional(conditional) => self.generate_conditional(conditional),
            BoundExpression::ConditionalAccess(conditional) => self.generate_conditional_access(conditional),
            BoundExpression::InitializedCreation(initialized) => self.generate_initialized_creation(initialized),
            BoundExpression::Sequence(sequence) => self.generate_sequence(sequence),
            BoundExpression::SwitchExpression(selection) => self.generate_switch_expression(selection),
            BoundExpression::ConditionalReceiver(receiver) => self.receivers.get(receiver).cloned().unwrap_or_default(),
            BoundExpression::ElementAccess(access) => self.generate_element_access(access),
            BoundExpression::ObjectCreation(creation) => self.generate_object_creation(creation),
            BoundExpression::ArrayCreation(creation) => self.generate_array_creation(creation),
            BoundExpression::ArrayLiteral(array) => {
                let natural = array.natural().expect("an array literal with no type reached the generator");
                self.generate_expression(Some(&natural))
            }
            BoundExpression::ObjectLiteral(written) => {
                let natural = written.natural().expect("an object literal with no type reached the generator");
                self.generate_expression(Some(&natural))
            }
            BoundExpression::DynamicMember(member) => self.generate_dynamic(member, None),
            BoundExpression::DynamicIndex(index) => self.generate_dynamic_index(index, None),
            BoundExpression::DynamicBinary(binary) => self.generate_dynamic_binary(binary),
            BoundExpression::DynamicMethodCall(method) => self.generate_dynamic_op(
                Op::DynamicCall,
                &method.target(),
                &method.arguments(),
                &method.name(),
                method.span(),
            ),
            BoundExpression::DynamicInvoke(invoke) => self.generate_dynamic_op(
                Op::DynamicInvoke,
                &invoke.callee(),
                &invoke.arguments(),
                &invoke.name(),
                invoke.span(),
            ),
            BoundExpression::ObjectSpread(spread) => {
                let parts = self.generate_expression(Some(&spread.parts()));
                self.builder.emit(Op::ObjectSpread, BytecodeType::Pointer, &[parts])
            }
            BoundExpression::DynamicTruthy(truthy) => {
                let value = self.generate_expression(Some(&truthy.value()));
                self.builder.emit(Op::DynamicTruthy, BytecodeType::Bool, &[value])
            }
            BoundExpression::DefaultValue(_) => self.generate_default(expression),
            BoundExpression::DelegateCreation(creation) => self.generate_delegate_creation(creation),
            BoundExpression::AnonymousMethod(anonymous) => self.generate_anonymous_method(anonymous),
            BoundExpression::DelegateCall(call) => self.generate_delegate_call(call),

            // Through the place, so a struct reads as WHERE it is rather than as the first eight bytes of
            // what it holds. A struct's value is its storage.
            // A captured one read in a closure is a field of the closure: loaded as one, not through its
            // address, which is what lets the closure compile like any other method
            BoundExpression::Local(local)
                if self.captured_fields.contains_key(&Symbol::Local(local.local())) && !is_struct(&expression.r#type()) =>
            {
                let r#type = self.type_of(Some(&expression.r#type()));
                self.hoisted_field(&Symbol::Local(local.local()), r#type, false)
            }
            BoundExpression::Parameter(parameter)
                if self.captured_fields.contains_key(&Symbol::Parameter(parameter.parameter()))
                    && !is_struct(&expression.r#type()) =>
            {
                let r#type = self.type_of(Some(&expression.r#type()));
                self.hoisted_field(&Symbol::Parameter(parameter.parameter()), r#type, false)
            }
            BoundExpression::Local(_) | BoundExpression::Parameter(_) | BoundExpression::PropertyAccess(_) => {
                let place = self.place_of(Some(expression));
                self.builder.load_from(&place, Some(&expression.r#type()))
            }

            // Parameter 0, always — except inside a closure, where parameter 0 is the closure object and
            // the enclosing instance is one of its fields, and in an `@Inline` method's pasted answer, its receiver.
            BoundExpression::Self_(_) if !self.inlined_self.is_empty() => self.inlined_self.last().cloned().unwrap_or_default(),
            BoundExpression::Self_(_) => match self.captured_self.clone() {
                Some(field) => {
                    let r#type = self.type_of(Some(&expression.r#type()));
                    self.builder.emit_symbol(Op::FieldLoad, r#type, Some(Symbol::Field(field)), &[BytecodeOperand::parameter(0)])
                }
                None => BytecodeOperand::parameter(0),
            },
            BoundExpression::Super(_) => BytecodeOperand::parameter(0),

            // A `const` IS its value. The binder worked it out; this writes it where the read was, so a
            // const in a loop is an operand rather than a slot resolved and loaded once per iteration.
            BoundExpression::FieldAccess(access) if access.field().is_constant() && access.field().constant().is_some() => {
                let folded = access.field().constant().expect("checked");
                self.generate_folded(&folded, &expression.r#type())
            }

            BoundExpression::FieldAccess(_) => {
                let place = self.place_of(Some(expression));
                self.builder.load_from(&place, Some(&expression.r#type()))
            }

            // An enum member is a constant of the backing type. Nothing about the enum survives here.
            BoundExpression::EnumMemberAccess(member) => {
                let r#type = self.type_of(Some(&expression.r#type()));
                self.builder.const_int(member.member().value(), r#type)
            }

            BoundExpression::Await(awaited) => self.generate_await(awaited),

            BoundExpression::Typeof(node) => self.generate_typeof(node),
            BoundExpression::TypeTest(test) => self.generate_type_test(test),
            BoundExpression::TypeCast(cast) => self.generate_type_cast(cast),

            BoundExpression::StringIndex(indexed) => {
                let r#type = self.type_of(Some(&expression.r#type()));
                let target = self.generate_expression(Some(&indexed.target()));
                let index = self.generate_expression(Some(&indexed.index()));
                self.builder.emit(Op::StringIndex, r#type, &[target, index])
            }

            BoundExpression::StringLength(length) => {
                let target = self.generate_expression(Some(&length.target()));
                self.builder.emit(Op::StringLen, BytecodeType::Int, &[target])
            }

            BoundExpression::ArrayLength(length) => {
                let target = self.generate_expression(Some(&length.target()));
                self.builder.emit(Op::ArrayLen, BytecodeType::Int, &[target])
            }

            _ => BytecodeOperand::default(),
        }
    }

    fn generate_literal(&mut self, literal: &BoundLiteral) -> BytecodeOperand {
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let literal_type = literal.r#type();
        let r#type = self.type_of(Some(&literal_type));
        let is_float = r#type.is_float();
        let mut instruction = BytecodeInstruction { r#type, span: literal.span(), ..Default::default() };

        if literal.is_null() {
            instruction.op = Op::ConstNull;
        } else if literal_type.kind() == TypeKind::Bool {
            instruction.op = Op::ConstBool;
            instruction.int_constant = if literal.bool_value() { 1 } else { 0 };
        } else if literal_type.kind() == TypeKind::String {
            instruction.op = Op::ConstString;
            instruction.text_constant = literal.text_value();
        } else if is_float {
            instruction.op = Op::ConstFloat;
            instruction.float_constant = literal.real_value();
        } else {
            instruction.op = Op::ConstInt;
            instruction.int_constant = literal.int_value();
        }

        instruction.result = self.builder.next_register();
        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    /// A folded constant, written as the constant it is.
    ///
    /// The same instructions a literal generates, chosen from what the binder recorded rather than
    /// from a syntax node — and typed as the READ, so a const int assigned to a long widens here
    /// exactly as it would have where it was declared.
    fn generate_folded(&mut self, folded: &BoundLiteral, read: &ASLType) -> BytecodeOperand {
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let r#type = self.type_of(Some(read));
        let kind = r#type.kind;
        let is_float = r#type.is_float();
        let mut instruction = BytecodeInstruction { r#type, span: self.builder.current_span(), ..Default::default() };
        let folded_real = folded.r#type().is_floating_point();

        if folded.is_null() {
            instruction.op = Op::ConstNull;
        } else if kind == BytecodeTypeKind::I1 {
            instruction.op = Op::ConstBool;
            instruction.int_constant = if folded.bool_value() || folded.int_value() != 0 { 1 } else { 0 };
        } else if read.kind() == TypeKind::String {
            instruction.op = Op::ConstString;
            instruction.text_constant = folded.text_value();
        } else if is_float {
            instruction.op = Op::ConstFloat;
            instruction.float_constant = if folded_real { folded.real_value() } else { folded.int_value() as f64 };
        } else {
            instruction.op = Op::ConstInt;
            instruction.int_constant =
                if folded_real { IntegerConversion::from_real(folded.real_value()) } else { folded.int_value() };
        }

        instruction.result = self.builder.next_register();
        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    fn generate_default(&mut self, expression: &BoundExpression) -> BytecodeOperand {
        let r#type = self.type_of(Some(&expression.r#type()));

        // A struct's value is its storage, and frame storage starts zeroed — so the slot IS the zero,
        // with nothing to write into it.
        if r#type.kind == BytecodeTypeKind::Struct {
            return self.builder.emit_alloca(r#type);
        }

        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let op = if r#type.is_managed_pointer() {
            Op::ConstNull
        } else if r#type.is_float() {
            Op::ConstFloat
        } else {
            Op::ConstInt
        };

        let instruction = BytecodeInstruction {
            op,
            r#type,
            span: expression.span(),
            result: self.builder.next_register(),
            ..Default::default()
        };

        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    // A call on an `any` worked out when it runs (DynamicCall, DynamicInvoke): the value, then its arguments as an any[]
    fn generate_dynamic_op(
        &mut self,
        op: Op,
        value: &BoundExpression,
        arguments: &BoundExpression,
        name: &str,
        span: Span,
    ) -> BytecodeOperand {
        // What a method called on a struct read out of a place (`data.pos.reset()`) changes is changed there
        let mut back = Vec::new();
        let target = match op {
            Op::DynamicCall => self.generate_dynamic_place(value, &mut back),
            _ => self.generate_expression(Some(value)),
        };
        let given = self.generate_expression(Some(arguments));
        let result = self.emit_dynamic(op, Some(name), span, 0, &[target, given]);
        self.write_dynamic_back(back);
        result
    }

    // A member of an `any`, read (value null) or written
    fn generate_dynamic(&mut self, member: &BoundDynamicMember, value: Option<&BoundExpression>) -> BytecodeOperand {
        let name = member.name();
        let Some(value) = value else {
            let target = self.generate_expression(Some(&member.target()));
            return self.emit_dynamic(Op::DynamicGet, Some(&name), member.span(), 0, &[target]);
        };

        let mut back = Vec::new();
        let target = self.generate_dynamic_place(&member.target(), &mut back);
        let written = self.generate_expression(Some(value));
        self.emit_dynamic(Op::DynamicSet, Some(&name), member.span(), 0, &[target, written.clone()]);
        self.write_dynamic_back(back);
        if self.builder.live() { written } else { BytecodeOperand::default() }
    }

    fn generate_dynamic_index(&mut self, index: &BoundDynamicIndex, value: Option<&BoundExpression>) -> BytecodeOperand {
        let Some(value) = value else {
            let target = self.generate_expression(Some(&index.target()));
            let position = self.generate_expression(Some(&index.index()));
            return self.emit_dynamic(Op::DynamicIndexGet, None, index.span(), 0, &[target, position]);
        };

        let mut back = Vec::new();
        let target = self.generate_dynamic_place(&index.target(), &mut back);
        let position = self.generate_expression(Some(&index.index()));
        let written = self.generate_expression(Some(value));
        self.emit_dynamic(Op::DynamicIndexSet, None, index.span(), 0, &[target, position, written.clone()]);
        self.write_dynamic_back(back);
        if self.builder.live() { written } else { BytecodeOperand::default() }
    }

    // What something of an `any` is about to be written in. One read out of another `any` may be a copy of a struct there:
    // `back` says where each came from, outermost first, for write_dynamic_back to put it there once it is written
    fn generate_dynamic_place(&mut self, value: &BoundExpression, back: &mut Vec<DynamicBack>) -> BytecodeOperand {
        match value {
            BoundExpression::DynamicMember(member) => {
                let owner = self.generate_dynamic_place(&member.target(), back);
                let name = member.name();
                let read = self.emit_dynamic(Op::DynamicGet, Some(&name), member.span(), 0, std::slice::from_ref(&owner));
                back.push(DynamicBack { op: Op::DynamicSet, name: Some(name), span: member.span(), operands: vec![owner, read.clone()] });
                read
            }
            BoundExpression::DynamicIndex(index) => {
                let owner = self.generate_dynamic_place(&index.target(), back);
                let position = self.generate_expression(Some(&index.index()));
                let read = self.emit_dynamic(Op::DynamicIndexGet, None, index.span(), 0, &[owner.clone(), position.clone()]);
                back.push(DynamicBack {
                    op: Op::DynamicIndexSet,
                    name: None,
                    span: index.span(),
                    operands: vec![owner, position, read.clone()],
                });
                read
            }
            _ => self.generate_expression(Some(value)),
        }
    }

    // The innermost first: each is put in the one read before it
    fn write_dynamic_back(&mut self, back: Vec<DynamicBack>) {
        for one in back.iter().rev() {
            self.emit_dynamic(one.op, one.name.as_deref(), one.span, 1, &one.operands);
        }
    }

    fn emit_dynamic(&mut self, op: Op, name: Option<&str>, span: Span, constant: i64, operands: &[BytecodeOperand]) -> BytecodeOperand {
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let writes = matches!(op, Op::DynamicSet | Op::DynamicIndexSet);
        let result = if writes { BytecodeInstruction::NO_RESULT } else { self.builder.next_register() };
        self.builder.append(BytecodeInstruction {
            op,
            unwind: self.builder.current_unwind(),
            r#type: BytecodeType::Pointer,
            site_target: name.map(|name| Rc::new(name.to_string()) as SiteObject),
            int_constant: constant,
            span,
            result,
            operands: operands.to_vec(),
            ..Default::default()
        });
        if writes { BytecodeOperand::default() } else { BytecodeOperand::register(result) }
    }

    fn generate_dynamic_binary(&mut self, binary: &BoundDynamicBinary) -> BytecodeOperand {
        let left = self.generate_expression(Some(&binary.left()));
        let right = self.generate_expression(Some(&binary.right()));
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let instruction = BytecodeInstruction {
            op: Op::DynamicBinary,
            unwind: self.builder.current_unwind(),
            r#type: self.type_of(Some(&binary.r#type())),
            int_constant: binary.operator() as i64,
            span: binary.span(),
            result: self.builder.next_register(),
            operands: vec![left, right],
            ..Default::default()
        };

        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    fn generate_typeof(&mut self, node: &BoundTypeof) -> BytecodeOperand {
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let referenced = self.concrete(&node.referenced());
        self.type_handle_of(&referenced, &node.r#type())
    }

    // A type's handle, as `typeof` makes it (and `getType()` of a value, whose type is known here)
    pub(crate) fn type_handle_of(&mut self, referenced: &ASLType, handle_type: &ASLType) -> BytecodeOperand {
        // By NAME. A primitive has no declaration behind it, and a name is also the only thing a
        // library file can carry across. The QUALIFIED name for a declared type, because that is the
        // key a runtime interns its handles under — a short name builds a second handle for a type
        // that already has one, and the comparison the whole feature exists for comes out false.
        let name = match referenced.as_aggregate() {
            Some(aggregate) => aggregate.definition().qualified_name(),
            None => referenced.to_string(),
        };

        let instruction = BytecodeInstruction {
            op: Op::TypeHandle,
            r#type: self.type_of(Some(handle_type)),
            text_constant: name,
            // The declaration too, for reflection to find a type nothing else in the module names (a struct only
            // asked about, an enum)
            symbol: referenced.as_aggregate().map(|a| Symbol::Type(a.definition())),
            span: self.builder.current_span(),
            unwind: self.builder.current_unwind(),
            result: self.builder.next_register(),
            ..Default::default()
        };

        let result = instruction.result;
        self.builder.append(instruction);
        BytecodeOperand::register(result)
    }

    fn generate_type_test(&mut self, test: &BoundTypeTest) -> BytecodeOperand {
        let operand = self.generate_expression(Some(&test.operand()));

        // The instantiation when the test names one: an object made from a closed generic records
        // that, and testing against the bare name would answer true for every other one too.
        let target_type = test.target_type();
        let definition: Option<TypeSymbol> = self
            .instantiated_type(Some(&target_type))
            .or_else(|| target_type.as_aggregate().map(|a| a.definition()));
        let result =
            self.builder.emit_symbol(Op::IsInst, BytecodeType::Bool, definition.clone().map(Symbol::Type), std::slice::from_ref(&operand));
        self.primitive(definition.as_ref(), &target_type);
        if let Some(local) = test.declared() {
            if self.builder.live() {
                self.designate(&local, &target_type, definition.as_ref(), operand, result.clone());
            }
        }

        result
    }

    // `x is Dog d`: d is x as a Dog when the test passed, its zero when it did not
    fn designate(
        &mut self,
        local: &LocalSymbol,
        target: &ASLType,
        definition: Option<&TypeSymbol>,
        operand: BytecodeOperand,
        passed: BytecodeOperand,
    ) {
        let r#type = self.concrete(target);
        let slot_type = self.type_of(Some(&r#type));
        let slot = match self.locals.get(local).cloned() {
            Some(slot) => slot,
            None => {
                let slot = self.builder.emit_alloca(slot_type.clone());
                self.locals.insert(local.clone(), slot.clone());
                slot
            }
        };

        if !r#type.is_value_type() {
            let cast =
                self.builder.emit_symbol(Op::AsInst, slot_type, definition.cloned().map(Symbol::Type), &[operand]);
            self.primitive(definition, target);
            self.builder.store_to(&Place::of_slot(slot), cast, Some(&r#type));
            return;
        }

        // A number: unboxed only when it passed
        let yes = self.builder.new_block("is.value");
        let no = self.builder.new_block("is.zero");
        let end = self.builder.new_block("is.end");
        self.builder.emit_branch_if(passed, &yes, &no);

        self.builder.set_block(Some(yes));
        let unboxed = self.builder.emit_symbol(
            Op::Unbox,
            slot_type.clone(),
            r#type.as_aggregate().map(|a| Symbol::Type(a.definition())),
            &[operand],
        );
        self.builder.store_to(&Place::of_slot(slot.clone()), unboxed, Some(&r#type));
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(no));
        // A struct's zero is one made all zero, as `Vec v;` makes it: a zero word would be a null
        let zero = match Self::as_struct(&r#type) {
            Some(struct_type) => {
                let made = self.instantiated_type(Some(&r#type)).unwrap_or_else(|| struct_type.definition());
                self.builder.emit_symbol(Op::New, slot_type, Some(Symbol::Type(made)), &[])
            }
            None => self.builder.const_int(0, slot_type),
        };
        self.builder.store_to(&Place::of_slot(slot), zero, Some(&r#type));
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
    }

    // `is string`, `as string`, `is int`: no class behind the type, so the test says which kind it is
    fn primitive(&mut self, definition: Option<&TypeSymbol>, target: &ASLType) {
        if definition.is_none() && self.builder.live() {
            let concrete = self.concrete(target);
            if let Some(mut last) = self.builder.last_instruction() {
                last.declared_type = Some(concrete);
            }
        }
    }

    fn generate_type_cast(&mut self, cast: &BoundTypeCast) -> BytecodeOperand {
        let operand = self.generate_expression(Some(&cast.operand()));
        let target_type = cast.target_type();
        let definition: Option<TypeSymbol> = self
            .instantiated_type(Some(&target_type))
            .or_else(|| target_type.as_aggregate().map(|a| a.definition()));
        let result_type = self.type_of(Some(&cast.r#type()));
        let result = self.builder.emit_symbol(Op::AsInst, result_type, definition.clone().map(Symbol::Type), &[operand]);
        self.primitive(definition.as_ref(), &target_type);
        result
    }

    fn generate_array_creation(&mut self, creation: &BoundArrayCreation) -> BytecodeOperand {
        let length = self.generate_expression(creation.length().as_ref());
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let element = creation.element_type();
        let concrete_element = self.concrete(&element);
        let mut instruction = BytecodeInstruction {
            op: Op::ArrayNew,
            r#type: self.type_of(Some(&creation.r#type())),
            declared_type: Some(concrete_element.clone()),

            // The ELEMENT type, so the collector knows whether to trace what the array holds. A guess
            // there would either free live objects or trace integers that happen to look like
            // addresses, and neither is acceptable in a precise collector.
            second_type: self.type_of(Some(&element)),
            span: creation.span(),
            unwind: self.builder.current_unwind(),
            result: self.builder.next_register(),
            ..Default::default()
        };

        // For a struct element type, the definition too: an array of structs holds structs from the
        // moment it exists, the same way a declared struct local does. Without this every element
        // starts null and the first field access on one is a fault rather than a zero.
        if let Some(definition) = Layout::struct_of(Some(&concrete_element)) {
            // Instantiated, as a struct local is: KeyValue<int, int> holds no references, KeyValue does
            let made = self.instantiated_type(Some(&element)).unwrap_or(definition);
            instruction.symbol = Some(Symbol::Type(made));
        }

        instruction.operands.push(length);
        let result = instruction.result;
        self.builder.append(instruction);
        let array = BytecodeOperand::register(result);

        // An initialiser is a store per element. No shortcut: the values are expressions, and one of
        // them may be a call.
        for (i, item) in creation.elements().iter().enumerate() {
            let value = self.generate_expression(Some(item));
            let at = self.builder.const_int(i as i64, BytecodeType::Int);
            self.builder.store_to(&Place::of_element(array.clone(), at), value, Some(&element));
        }

        array
    }

    /// Where a target lives, with its receiver and index evaluated once.
    pub(crate) fn place_of(&mut self, target: Option<&BoundExpression>) -> Place {
        let Some(target) = target else {
            return Place::default();
        };

        match target {
            // A captured variable is a field of the closure's receiver, not a slot in a frame that has
            // gone. Its address is what a slot is, so the rest of the generator needs no second case.
            BoundExpression::Local(local) if self.captured_fields.contains_key(&Symbol::Local(local.local())) => {
                let r#type = self.type_of(Some(&target.r#type()));
                Place::of_slot(self.hoisted_field(&Symbol::Local(local.local()), r#type, true))
            }

            BoundExpression::Parameter(captured)
                if self.captured_fields.contains_key(&Symbol::Parameter(captured.parameter())) =>
            {
                let r#type = self.type_of(Some(&target.r#type()));
                Place::of_slot(self.hoisted_field(&Symbol::Parameter(captured.parameter()), r#type, true))
            }

            BoundExpression::Local(named) if self.ref_places.contains_key(&named.local()) => {
                self.ref_places.get(&named.local()).cloned().unwrap_or_default()
            }

            BoundExpression::Local(local) => match self.locals.get(&local.local()) {
                Some(slot) => Place::of_slot(slot.clone()),
                None => Place::default(),
            },

            BoundExpression::Parameter(parameter) => match self.parameter_slots.get(&parameter.parameter()) {
                Some(slot) => Place::of_slot(slot.clone()),
                None => Place::default(),
            },

            BoundExpression::FieldAccess(access) => self.place_of_field(access),
            BoundExpression::PropertyAccess(access) => self.place_of_property(access),
            BoundExpression::ElementAccess(access) => self.place_of_element(access),

            // A struct's method assigns `self` whole: where the struct is, or the copy a closure holds
            BoundExpression::Self_(_) => Place::of_slot(match self.captured_self.clone() {
                Some(field) => self.builder.emit_symbol(
                    Op::FieldAddr,
                    BytecodeType::Pointer,
                    Some(Symbol::Field(field)),
                    &[BytecodeOperand::parameter(0)],
                ),
                None => BytecodeOperand::parameter(0),
            }),
            _ => Place::default(),
        }
    }

    fn place_of_field(&mut self, access: &BoundFieldAccess) -> Place {
        let field = access.field();
        let target = access.target();
        if field.is_static() {
            // Still generated, because it may have side effects: a call on the left of a static
            // access still runs. The value is then discarded, which is what a static access means.
            if let Some(target) = &target {
                self.generate_expression(Some(target));
            }

            let through: Option<ASLType> = match &target {
                Some(target) => Some(target.r#type()),
                None => access.static_owner(),
            };
            let instantiated = self.instantiated_field(Some(&field), through.as_ref()).unwrap_or(field);
            return Place::of_static(instantiated);
        }

        let receiver = self.generate_expression(target.as_ref());
        Place::of_field(receiver, field)
    }

    fn place_of_property(&mut self, access: &BoundPropertyAccess) -> Place {
        let target = access.target();
        let receiver = match &target {
            None => BytecodeOperand::default(),
            Some(target) => self.generate_expression(Some(target)),
        };

        // Instantiated, like every other call: a property on a closed generic runs the body generated
        // for those arguments, not the one where the parameter is still a parameter.
        let through: Option<ASLType> = match &target {
            None => access.static_owner(),
            Some(target) => Some(self.concrete(&target.r#type())),
        };

        let getter = self.instantiated(access.getter().as_ref(), through.as_ref(), &[]);
        let setter = self.instantiated(access.setter().as_ref(), through.as_ref(), &[]);
        Place::of_property(receiver, getter, setter, target.is_some())
    }

    fn place_of_element(&mut self, access: &BoundElementAccess) -> Place {
        let target = access.target();
        let receiver = self.generate_expression(Some(&target));
        let indices = access.indices();
        let index = match indices.first() {
            None => BytecodeOperand::default(),
            Some(first) => self.generate_argument(first, &indices[1..]),
        };

        let Some(indexer) = access.indexer() else {
            return Place::of_element(receiver, index);
        };

        // Every index, in order: `g[r, c]` passes `r` and then `c`
        let mut more: Vec<BytecodeOperand> = Vec::new();
        for further in indices.iter().skip(1) {
            more.push(self.generate_expression(Some(further)));
        }

        let through = self.concrete(&target.r#type());
        let getter = self.instantiated(Some(&indexer), Some(&through), &[]);
        let setter = self.instantiated(access.indexer_set().as_ref(), Some(&through), &[]);
        Place::of_indexer(receiver, index, getter, setter, Some(more))
    }

    fn generate_element_access(&mut self, access: &BoundElementAccess) -> BytecodeOperand {
        let place = self.place_of(Some(&BoundExpression::ElementAccess(access.clone())));
        self.builder.load_from(&place, Some(&access.r#type()))
    }

    fn generate_assignment(&mut self, assignment: &BoundAssignment) -> BytecodeOperand {
        let target = assignment.target();
        let value = assignment.value();
        if let BoundExpression::DynamicMember(member) = &target {
            if assignment.compound_method().is_none() {
                return self.generate_dynamic(member, Some(&value));
            }
        }

        if let BoundExpression::DynamicIndex(item) = &target {
            if assignment.compound_method().is_none() {
                return self.generate_dynamic_index(item, Some(&value));
            }
        }

        let target_type = target.r#type();
        if let Some(in_place) = assignment.compound_method() {
            // The receiver goes in as a VALUE, not as its slot address. A struct value is already a
            // reference to the storage holding its fields, so passing it is what lets the operator
            // mutate what the caller holds — which is the entire reason an in-place operator exists.
            // Passing the slot address instead hands the operator a pointer to the pointer, and every
            // field read inside it reads the wrong memory. An object is only read: the operator changes
            // it, nothing is stored back, so `health.changed += f` works on a final field, as C# 14's
            // instance `operator +=` does on a reference type.
            let receiver = if target_type.is_value_type() {
                let place = self.place_of(Some(&target));
                self.builder.load_from(&place, Some(&target_type))
            } else {
                self.generate_expression(Some(&target))
            };
            let argument = self.generate_expression(Some(&value));
            let callee = self.instantiated(Some(&in_place), Some(&target_type), &[]).unwrap_or(in_place);
            self.builder.emit_call(Op::Call, BytecodeType::Void, Some(Symbol::Method(callee)), &[receiver.clone(), argument]);
            return receiver;
        }

        // One Place for both halves. Taking the address and then generating the target again to read
        // it back evaluates the target twice — two calls to whatever produced the receiver.
        let place = self.place_of(Some(&target));

        let written = self.generate_expression(Some(&value));
        self.builder.store_to(&place, written.clone(), Some(&target_type));

        // An assignment is an expression, so it yields the value it wrote. Returning the stored
        // register rather than re-reading the target is both cheaper and what the language means.
        written
    }

    fn generate_conditional(&mut self, conditional: &BoundConditional) -> BytecodeOperand {
        let r#type = self.type_of(Some(&conditional.r#type()));
        let slot = self.builder.emit_alloca(r#type.clone());
        let condition = self.generate_expression(Some(&conditional.condition()));

        let true_block = self.builder.new_block("cond.true");
        let false_block = self.builder.new_block("cond.false");
        let end_block = self.builder.new_block("cond.end");

        self.builder.emit_branch_if(condition, &true_block, &false_block);

        self.builder.set_block(Some(true_block));
        let when_true = self.generate_expression(Some(&conditional.when_true()));
        self.builder.emit_void(Op::Store, r#type.clone(), None, &[when_true, slot.clone()]);
        self.builder.emit_branch(&end_block);

        self.builder.set_block(Some(false_block));
        let when_false = self.generate_expression(Some(&conditional.when_false()));
        self.builder.emit_void(Op::Store, r#type.clone(), None, &[when_false, slot.clone()]);
        self.builder.emit_branch(&end_block);

        self.builder.set_block(Some(end_block));
        self.builder.emit(Op::Load, r#type, &[slot])
    }

    fn generate_initialized_creation(&mut self, initialized: &BoundInitializedCreation) -> BytecodeOperand {
        let made = self.generate_expression(Some(&initialized.creation()));
        let receiver = initialized.receiver();
        self.receivers.insert(receiver.clone(), made.clone());
        for action in initialized.actions() {
            self.generate_expression(Some(&action));
        }

        self.receivers.remove(&receiver);
        made
    }

    fn generate_sequence(&mut self, sequence: &BoundSequence) -> BytecodeOperand {
        for local in sequence.locals() {
            if !self.captured_fields.contains_key(&Symbol::Local(local.clone())) {
                let r#type = self.type_of(Some(&local.r#type()));
                let slot = self.builder.emit_alloca(r#type);
                self.locals.insert(local, slot);
            }
        }

        for before in sequence.before() {
            self.generate_expression(Some(&before));
        }

        self.generate_expression(Some(&sequence.value()))
    }

    fn generate_switch_expression(&mut self, selection: &BoundSwitchExpression) -> BytecodeOperand {
        let selection_type = selection.r#type();
        let r#type = self.type_of(Some(&selection_type));
        let slot = self.builder.emit_alloca(r#type);
        let value = self.generate_expression(Some(&selection.value()));
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let receiver = selection.receiver();
        self.receivers.insert(receiver.clone(), value);
        let end = self.builder.new_block("switch.value");
        for (condition, result) in selection.arms() {
            if !self.builder.live() {
                break;
            }

            let mut next = None;
            if let Some(condition) = &condition {
                let arm = self.builder.new_block("switch.arm");
                let otherwise = self.builder.new_block("switch.next");
                let test = self.generate_expression(Some(condition));
                self.builder.emit_branch_if(test, &arm, &otherwise);
                self.builder.set_block(Some(arm));
                next = Some(otherwise);
            }

            let produced = self.generate_expression(Some(&result));
            self.builder.store_to(&Place::of_slot(slot.clone()), produced, Some(&selection_type));
            self.builder.emit_branch(&end);
            let Some(next) = next else {
                break;
            };

            self.builder.set_block(Some(next));
        }

        if self.builder.live() {
            if let Some(unmatched) = selection.unmatched() {
                self.generate_statement(Some(&unmatched));
            }
        }

        self.receivers.remove(&receiver);
        self.builder.set_block(Some(end));
        self.builder.load_from(&Place::of_slot(slot), Some(&selection_type))
    }

    // `a?.B`: `a` once; null without touching B when it is null
    fn generate_conditional_access(&mut self, conditional: &BoundConditionalAccess) -> BytecodeOperand {
        let conditional_type = conditional.r#type();
        let has_value = !conditional_type.is_void();
        let r#type = if has_value { self.type_of(Some(&conditional_type)) } else { BytecodeType::Pointer };
        let slot = if has_value { self.builder.emit_alloca(r#type) } else { BytecodeOperand::default() };
        let target = self.generate_expression(Some(&conditional.target()));
        if !self.builder.live() {
            return BytecodeOperand::default();
        }

        let nothing = self.builder.emit(Op::ConstNull, BytecodeType::Pointer, &[]);
        let test = BytecodeInstruction {
            op: Op::CmpEq,
            r#type: BytecodeType::Pointer,
            span: self.builder.current_span(),
            result: self.builder.next_register(),
            operands: vec![target.clone(), nothing],
            ..Default::default()
        };
        let test_result = test.result;
        self.builder.append(test);

        let present = self.builder.new_block("access.value");
        let absent = self.builder.new_block("access.null");
        let end = self.builder.new_block("access.end");
        self.builder.emit_branch_if(BytecodeOperand::register(test_result), &absent, &present);

        self.builder.set_block(Some(present));
        let receiver = conditional.receiver();
        self.receivers.insert(receiver.clone(), target);
        let value = self.generate_expression(Some(&conditional.access()));
        self.receivers.remove(&receiver);
        if self.builder.live() {
            if has_value {
                self.builder.store_to(&Place::of_slot(slot.clone()), value, Some(&conditional_type));
            }

            self.builder.emit_branch(&end);
        }

        self.builder.set_block(Some(absent));
        if has_value {
            let null = self.builder.emit(Op::ConstNull, BytecodeType::Pointer, &[]);
            self.builder.store_to(&Place::of_slot(slot.clone()), null, Some(&conditional_type));
        }

        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
        if has_value {
            self.builder.load_from(&Place::of_slot(slot), Some(&conditional_type))
        } else {
            BytecodeOperand::default()
        }
    }

    fn generate_unary(&mut self, unary: &BoundUnary) -> BytecodeOperand {
        // `++` and `--` are a load, an add and a store. There is no increment opcode: it would save
        // one dispatch on a pattern an optimiser already reduces, and cost an opcode everything below
        // has to know about. Through the place, as `+=` goes, not through an address: an element of an
        // int[] or a byte[] is packed and has none of its own (one made as a whole word wrote the
        // element after it, or past the array's end), and a property's is a pair of calls.
        // A type's own `++`: the value read, the operator called on it, its answer written back
        let operator = unary.operator();
        let operand_expression = unary.operand();
        let operand_type = operand_expression.r#type();
        let stepping = matches!(operator, TokenKind::PlusPlus | TokenKind::MinusMinus);
        if stepping {
            if let Some(method) = unary.method() {
                let place = self.place_of(Some(&operand_expression));
                let old = self.builder.load_from(&place, Some(&operand_type));
                let result_type = self.type_of(Some(&operand_type));
                let callee = self.instantiated(Some(&method), Some(&operand_type), &[]);
                let made = self.builder.emit_call(Op::Call, result_type, callee.map(Symbol::Method), std::slice::from_ref(&old));
                self.builder.store_to(&place, made.clone(), Some(&operand_type));
                return if unary.is_prefix() { made } else { old };
            }
        }

        if stepping {
            let r#type = self.type_of(Some(&unary.r#type()));
            let place = self.place_of(Some(&operand_expression));
            let before = self.builder.load_from(&place, Some(&operand_type));
            if before.is_none() {
                return BytecodeOperand::default();
            }

            let one = self.builder.const_int(1, r#type.clone());
            let after = self.builder.emit(
                if operator == TokenKind::PlusPlus { Op::Add } else { Op::Sub },
                r#type,
                &[before.clone(), one],
            );
            self.builder.store_to(&place, after.clone(), Some(&operand_type));

            // Prefix yields the new value, postfix the old one. That is the entire difference, and it
            // is decided here rather than by two opcodes.
            return if unary.is_prefix() { after } else { before };
        }

        let operand = self.generate_expression(Some(&operand_expression));
        if let Some(method) = unary.method() {
            let result_type = self.type_of(Some(&unary.r#type()));
            let callee = self.instantiated(Some(&method), Some(&operand_type), &[]);
            return self.builder.emit_call(Op::Call, result_type, callee.map(Symbol::Method), &[operand]);
        }

        match operator {
            TokenKind::Minus => {
                let r#type = self.type_of(Some(&unary.r#type()));
                self.builder.emit(Op::Neg, r#type, &[operand])
            }
            TokenKind::Bang | TokenKind::Tilde => {
                let r#type = self.type_of(Some(&unary.r#type()));
                self.builder.emit(Op::Not, r#type, &[operand])
            }

            // A no-op that only exists for symmetry in the source.
            TokenKind::Plus => operand,
            _ => BytecodeOperand::default(),
        }
    }
}
