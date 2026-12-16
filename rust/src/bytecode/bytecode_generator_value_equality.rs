//! The equality and hash of a struct that declares neither: field by field, as C#'s `ValueType.Equals` and
//! `GetHashCode`. Numbers compare by value, text by content, a struct by its own `equals` (or its fields), an object by
//! its `equals` when it is not null, and anything else (an `any`, an array, an interface) as the root compares it: text
//! by content, a boxed number by value, an object by identity.

use super::bytecode_builder::BytecodeBuilder;
use super::bytecode_generator::BytecodeGenerator;
use super::bytecode_instruction::BytecodeOperand;
use super::bytecode_type::{BytecodeType, BytecodeTypeKind};
use super::op::Op;
use super::place::Place;
use crate::semantics::bound_tree::BoundExpression;
use crate::semantics::builtins::Builtins;
use crate::semantics::r#type::{AggregateType, ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, FieldSymbol, MethodSymbol, Symbol};

impl BytecodeGenerator<'_> {
    // A struct's own instance fields, in the order written (constants and statics are no part of its value)
    fn value_fields(r#type: &AggregateType) -> Vec<FieldSymbol> {
        r#type
            .definition()
            .members_ref()
            .iter()
            .filter_map(|m| m.as_field().cloned())
            .filter(|field| !field.is_static() && !field.is_constant())
            .collect()
    }

    /// A struct type, or None.
    pub(crate) fn as_struct(r#type: &ASLType) -> Option<AggregateType> {
        r#type.as_aggregate().filter(|a| a.definition().aggregate_kind() == AggregateKind::Struct)
    }

    // The method a struct declares itself (`equals` with one parameter, `getHashCode` with none), or None
    fn own_method(&mut self, r#type: &AggregateType, name: &str, arity: usize) -> Option<MethodSymbol> {
        let own = r#type
            .definition()
            .members_ref()
            .iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|method| !method.is_static() && method.name() == name && method.parameters().len() == arity)?;
        let owner: ASLType = r#type.clone().into();
        Some(self.instantiated(Some(&own), Some(&owner), &[]).unwrap_or(own))
    }

    // The root's method every value has (`equals`, `getHashCode`)
    fn root_method(&self, name: &str, arity: usize) -> MethodSymbol {
        self.compilation.built_in_types()[Builtins::ROOT_NAME]
            .members_ref()
            .iter()
            .filter_map(|m| m.as_method().cloned())
            .find(|method| method.name() == name && method.parameters().len() == arity)
            .expect("the root has equals and getHashCode")
    }

    // A field's type in this struct: its type parameters replaced by the struct's arguments
    fn value_field_type(&self, owner: &AggregateType, field: &FieldSymbol) -> ASLType {
        let declared = if owner.type_arguments().is_empty() { field.r#type() } else { self.types.substitute(&field.r#type(), owner.type_arguments()) };
        self.concrete(&declared)
    }

    /// Whether two structs of one type hold equal values, field by field: a bool register.
    pub(crate) fn structs_equal(&mut self, left: BytecodeOperand, right: BytecodeOperand, r#type: &AggregateType) -> BytecodeOperand {
        let mut equal = self.builder.const_int(1, BytecodeType::Bool);
        for field in Self::value_fields(r#type) {
            let field_type = self.value_field_type(r#type, &field);
            let mine = self.builder.load_from(&Place::of_field(left.clone(), field.clone()), Some(&field_type));
            let theirs = self.builder.load_from(&Place::of_field(right.clone(), field.clone()), Some(&field_type));
            let same = self.values_equal(mine, theirs, &field_type);
            equal = self.builder.emit(Op::And, BytecodeType::Bool, &[equal, same]);
        }

        equal
    }

    /// Whether a struct equals what its `equals` was given: a struct of its type field by field, anything else (an
    /// `any` holding one) when it holds one of its type and that is equal. A bool register.
    pub(crate) fn struct_equals_argument(&mut self, value: BytecodeOperand, argument: &BoundExpression, r#type: &AggregateType) -> BytecodeOperand {
        let wanted: ASLType = r#type.clone().into();
        let mut unwrapped = argument.clone();
        while self.concrete(&unwrapped.r#type()) != wanted {
            let Some(conversion) = unwrapped.as_conversion() else {
                break;
            };

            let inner = conversion.operand();
            unwrapped = inner;
        }

        if self.concrete(&unwrapped.r#type()) == wanted {
            let other = self.generate_expression(Some(&unwrapped));
            return self.structs_equal(value, other, r#type);
        }

        let other = self.generate_expression(Some(argument));
        let definition = self.instantiated_type(Some(&wanted)).unwrap_or_else(|| r#type.definition());
        let answer = self.builder.emit_alloca(BytecodeType::Bool);
        let holds = self.builder.new_block("equal.holds");
        let other_type = self.builder.new_block("equal.other-type");
        let end = self.builder.new_block("equal.end");
        let is = self.builder.emit_symbol(Op::IsInst, BytecodeType::Bool, Some(Symbol::Type(definition.clone())), std::slice::from_ref(&other));
        self.builder.emit_branch_if(is, &holds, &other_type);

        self.builder.set_block(Some(holds));
        let struct_type = self.type_of(Some(&wanted));
        let unboxed = self.builder.emit_symbol(Op::Unbox, struct_type, Some(Symbol::Type(definition)), &[other]);
        let equal = self.structs_equal(value, unboxed, r#type);
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[equal, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(other_type));
        let no = self.builder.const_int(0, BytecodeType::Bool);
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[no, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
        self.builder.emit(Op::Load, BytecodeType::Bool, &[answer])
    }

    /// A struct's hash, from its fields' hashes: an int register.
    pub(crate) fn struct_hash(&mut self, value: BytecodeOperand, r#type: &AggregateType) -> BytecodeOperand {
        let mut hash = self.builder.const_int(17, BytecodeType::Int);
        let multiplier = self.builder.const_int(31, BytecodeType::Int);
        for field in Self::value_fields(r#type) {
            let field_type = self.value_field_type(r#type, &field);
            let held = self.builder.load_from(&Place::of_field(value.clone(), field.clone()), Some(&field_type));
            let field_hash = self.value_hash(held, &field_type);
            let scaled = self.builder.emit(Op::Mul, BytecodeType::Int, &[hash, multiplier.clone()]);
            hash = self.builder.emit(Op::Add, BytecodeType::Int, &[scaled, field_hash]);
        }

        hash
    }

    /// Whether two values of one type are equal, as a struct's field compares.
    pub(crate) fn values_equal(&mut self, left: BytecodeOperand, right: BytecodeOperand, r#type: &ASLType) -> BytecodeOperand {
        let machine = self.type_of(Some(r#type));
        if let Some(value) = Self::as_struct(r#type) {
            return match self.own_method(&value, "equals", 1) {
                Some(own) => {
                    let boxed = self.boxed(right, &value);
                    self.builder.emit_call(Op::Call, BytecodeType::Bool, Some(Symbol::Method(own)), &[left, boxed])
                }
                None => self.structs_equal(left, right, &value),
            };
        }

        if r#type.kind() == TypeKind::String {
            return self.builder.emit(Op::StrEq, BytecodeType::Bool, &[left, right]);
        }

        if !machine.is_managed_pointer() {
            return self.compared(if machine.is_float() { Op::CmpEqReal } else { Op::CmpEq }, machine, left, right);
        }

        if r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Class) {
            return self.objects_equal(left, right);
        }

        let equals = self.root_method("equals", 1);
        self.builder.emit_call(Op::Call, BytecodeType::Bool, Some(Symbol::Method(equals)), &[left, right])
    }

    // A value's hash, as a struct's field gives it
    fn value_hash(&mut self, value: BytecodeOperand, r#type: &ASLType) -> BytecodeOperand {
        let machine = self.type_of(Some(r#type));
        if let Some(struct_type) = Self::as_struct(r#type) {
            return match self.own_method(&struct_type, "getHashCode", 0) {
                Some(own) => self.builder.emit_call(Op::Call, BytecodeType::Int, Some(Symbol::Method(own)), &[value]),
                None => self.struct_hash(value, &struct_type),
            };
        }

        // A number hashes as its bits (a real too, which no conversion to an int keeps apart)
        if !machine.is_managed_pointer() {
            if machine.kind == BytecodeTypeKind::I32 {
                return value;
            }

            let hash = self.root_method("getHashCode", 0);
            return self.builder.emit_call(Op::Call, BytecodeType::Int, Some(Symbol::Method(hash)), &[value]);
        }

        if r#type.as_aggregate().is_some_and(|a| a.definition().aggregate_kind() == AggregateKind::Class) {
            return self.object_hash(value);
        }

        let hash = self.root_method("getHashCode", 0);
        self.builder.emit_call(Op::Call, BytecodeType::Int, Some(Symbol::Method(hash)), &[value])
    }

    // Two objects: the same one, or both there and the left's `equals` (its own when it has one) says so
    fn objects_equal(&mut self, left: BytecodeOperand, right: BytecodeOperand) -> BytecodeOperand {
        let equals = self.root_method("equals", 1);
        let answer = self.builder.emit_alloca(BytecodeType::Bool);
        let same = self.builder.new_block("equal.same");
        let not_same = self.builder.new_block("equal.not-same");
        let asked = self.builder.new_block("equal.asked");
        let nothing = self.builder.new_block("equal.null");
        let end = self.builder.new_block("equal.end");
        let identical = self.compared(Op::CmpEq, BytecodeType::Pointer, left.clone(), right.clone());
        self.builder.emit_branch_if(identical, &same, &not_same);

        self.builder.set_block(Some(same));
        let yes = self.builder.const_int(1, BytecodeType::Bool);
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[yes, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(not_same));
        let null = self.builder.emit(Op::ConstNull, BytecodeType::Pointer, &[]);
        let is_null = self.compared(Op::CmpEq, BytecodeType::Pointer, left.clone(), null);
        self.builder.emit_branch_if(is_null, &nothing, &asked);

        self.builder.set_block(Some(nothing));
        let no = self.builder.const_int(0, BytecodeType::Bool);
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[no, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(asked));
        let op = BytecodeBuilder::dispatch_op_for(Some(&equals));
        let said = self.builder.emit_call(op, BytecodeType::Bool, Some(Symbol::Method(equals)), &[left, right]);
        self.builder.emit_void(Op::Store, BytecodeType::Bool, None, &[said, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
        self.builder.emit(Op::Load, BytecodeType::Bool, &[answer])
    }

    // An object's hash, its own when it has one; null hashes as 0
    fn object_hash(&mut self, value: BytecodeOperand) -> BytecodeOperand {
        let get_hash_code = self.root_method("getHashCode", 0);
        let answer = self.builder.emit_alloca(BytecodeType::Int);
        let asked = self.builder.new_block("hash.asked");
        let nothing = self.builder.new_block("hash.null");
        let end = self.builder.new_block("hash.end");
        let null = self.builder.emit(Op::ConstNull, BytecodeType::Pointer, &[]);
        let is_null = self.compared(Op::CmpEq, BytecodeType::Pointer, value.clone(), null);
        self.builder.emit_branch_if(is_null, &nothing, &asked);

        self.builder.set_block(Some(nothing));
        let zero = self.builder.const_int(0, BytecodeType::Int);
        self.builder.emit_void(Op::Store, BytecodeType::Int, None, &[zero, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(asked));
        let op = BytecodeBuilder::dispatch_op_for(Some(&get_hash_code));
        let hash = self.builder.emit_call(op, BytecodeType::Int, Some(Symbol::Method(get_hash_code)), &[value]);
        self.builder.emit_void(Op::Store, BytecodeType::Int, None, &[hash, answer.clone()]);
        self.builder.emit_branch(&end);

        self.builder.set_block(Some(end));
        self.builder.emit(Op::Load, BytecodeType::Int, &[answer])
    }

    // A struct put in a reference, for a parameter that takes an `any`
    fn boxed(&mut self, value: BytecodeOperand, r#type: &AggregateType) -> BytecodeOperand {
        let boxed = self.builder.emit_symbol(Op::Box, BytecodeType::Pointer, Some(Symbol::Type(r#type.definition())), &[value]);
        let held: ASLType = r#type.clone().into();
        let second = self.type_of(Some(&held));
        if self.builder.live() {
            if let Some(mut last) = self.builder.last_instruction() {
                last.second_type = second;
                last.declared_type = Some(held);
            }
        }

        boxed
    }
}
