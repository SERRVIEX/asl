use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::layout::Layout;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic_calls::ForgeDynamicCalls;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_ops::{ByteElement, IElement, IFitInt, IntElement, LongElement, SingleElement};
use crate::forge::forge_properties::ForgeProperties;
use crate::forge::forge_runtime::{bridge, ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::forge_structs::ForgeStructs;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::lexing::token_kind::TokenKind;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, TypeSymbol};

/// A member of an `any` read or written by its name: looked up on what the value is when it
/// runs: an object's field or property, a string's or an array's `length`. A missing member reads as null;
/// reading through null is a fault. A write must fit the field's or setter's type.
///
/// The name is the instruction's table: its id in [`ForgeExceptions`]' names.
pub struct ForgeDynamic;

// Each class's fields by name, found once (by its symbol: an id is used again once its script is gone)
static FIELDS: ForgeGlobal<HashMap<TypeSymbol, Rc<HashMap<String, Found>>>> = ForgeGlobal::new(HashMap::new);

// A bounded set of hot instruction sites. Hits need neither a module lookup nor the two field dictionaries.
// Only declared field metadata is cached: an object's current value and its added properties are always read.
const SITE_COUNT: usize = 256;
static SITES: ForgeGlobal<Vec<Option<Box<FieldSite>>>> = ForgeGlobal::new(|| (0..SITE_COUNT).map(|_| None).collect());

// The declared fields found last, by the instruction that asked and the class it met: no name is compared
pub(crate) const HIT_COUNT: usize = 512;
static HITS: ForgeGlobal<[FieldHit; HIT_COUNT]> = ForgeGlobal::new(|| [FieldHit::NONE; HIT_COUNT]);

// A frame word (`f[i]`)
macro_rules! w {
    ($f:expr, $i:expr) => {
        *$f.offset(($i) as isize)
    };
}

impl ForgeDynamic {
    // Get: A the result, B the value. A member it has not is null
    #[inline(never)]
    pub unsafe fn get(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        let hit = Self::hit_of(ip, f, target);
        if !hit.is_null() && (*hit).kind != BytecodeTypeKind::Struct {
            let mut word = ForgeCells::read(target, (*hit).place);
            if (*hit).kind != BytecodeTypeKind::Ptr {
                let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, (*hit).tag as u64));
                *r#box.add(1) = word;
                word = r#box as u64;
            }

            w!(f, (*ip).a) = word;
            return ip.add(1);
        }

        Self::read(ip, f, target, ForgeExceptions::name_ref((*ip).table as isize as i32))
    }

    // A single-use read immediately unboxed: a declared primitive needs no temporary heap box.
    // Keep the original unbox next in memory, so every other receiver follows exactly the old path.
    #[inline(never)]
    pub unsafe fn get_unboxed<TFit: IFitInt>(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        let hit = Self::hit_of(ip, f, target);
        if !hit.is_null() && (*hit).number {
            let unbox = ip.add(1);
            let word = ForgeCells::read(target, (*hit).place);
            let fitted = if (*hit).kind as u8 == (*unbox).d as u8 {
                Some(word)
            } else {
                let wanted = ForgeCasts::kind_of_tag((*unbox).d as u32).unwrap_or(BytecodeTypeKind::Void);
                Self::fit_number_bits((*hit).tag, word, wanted, (*unbox).d == ForgeCasts::CHAR_TAG)
            };
            if let Some(word) = fitted {
                w!(f, (*ip).a) = 0; // release any box left by an earlier fallback at this loop site
                w!(f, (*unbox).a) = TFit::fit(word as i64);
                return ip.add(2);
            }
        }

        Self::read(ip, f, target, ForgeExceptions::name_ref((*ip).table as isize as i32))
    }

    // Set: B the object, C the value
    #[inline(never)]
    pub unsafe fn set(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let target = w!(f, (*ip).b) as *mut u64;
        let value = w!(f, (*ip).c) as *mut u64;
        let hit = Self::hit_of(ip, f, target);
        if !hit.is_null() {
            if (*hit).open {
                ForgeCells::write(target, (*hit).place, value as u64);
                return ip.add(1);
            }

            if (*hit).number && !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_BOX && *value as u32 == (*hit).tag {
                ForgeCells::write(target, (*hit).place, *value.add(1));
                return ip.add(1);
            }
        }

        Self::write(ip, f, target, ForgeExceptions::name_ref((*ip).table as isize as i32), value)
    }

    // What is written in a struct read out of a place (`data.pos.x = 1`) is written in that place: the struct read (C)
    // copied back over the one it is a copy of, in an object (B, by the instruction's name). What was read is no such
    // copy: nothing
    #[inline(never)]
    pub unsafe fn set_back(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).c) as *mut u64;
        if Self::is_struct(value) {
            Self::back(ip, f, w!(f, (*ip).b) as *mut u64, ForgeExceptions::name_ref((*ip).table as isize as i32), value);
        }

        ip.add(1)
    }

    // The same for an array's element (`list[0].x = 1`): C its index, D the struct
    #[inline(never)]
    pub unsafe fn set_item_back(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).d) as *mut u64;
        let owner = w!(f, (*ip).b) as *mut u64;
        let indices = w!(f, (*ip).c) as *mut u64;
        if !Self::is_struct(value) || !Self::is_list(indices) || *indices.add(1) != 1 {
            return ip.add(1);
        }

        let at = *indices.add(2) as *mut u64;
        if let Some(member) = Self::key(at) {
            if !Self::is_position(owner, &member) {
                Self::back(ip, f, owner, &member, value);
                return ip.add(1);
            }
        }

        let mut index = 0i64;
        let mut fault = std::ptr::null_mut();
        if Sweeper::kind_of(*owner) == Sweeper::KIND_ARRAY
            && Self::item_kind(owner) == BytecodeTypeKind::Struct
            && Self::is_of(value, ForgeArrays::struct_of(*owner))
            && Self::position(ip, f, owner, at, &mut index, &mut fault)
        {
            ForgeStructs::write_element(f, owner, index, value);
        }

        ip.add(1)
    }

    unsafe fn is_struct(value: *mut u64) -> bool {
        !value.is_null()
            && Sweeper::kind_of(*value) == Sweeper::KIND_OBJECT
            && *value as u32 != 0
            && (*value as u32) < ForgeCasts::BOX_TAG
            && ForgeTypes::type_of(*value as i32).aggregate_kind() == AggregateKind::Struct
    }

    unsafe fn back(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, name: &str, value: *mut u64) {
        let Some(field) = Self::field_of(ip, f, target, name).filter(|field| field.kind == BytecodeTypeKind::Struct) else {
            return;
        };

        let (inside, class) = Self::inside(target, &field);
        if !inside.is_null() && Self::is_of(value, class) {
            ForgeStructs::copy_deep(f, inside, value);
        }
    }

    /// The field the instruction's own name is in an object of this class, or null for none (or no object).
    #[inline(always)]
    unsafe fn hit_of(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64) -> *const FieldHit {
        if target.is_null() {
            return std::ptr::null();
        }

        let receiver = *target & Self::RECEIVER_BITS;
        let hit = (HITS.get() as *const FieldHit).add(Self::hit_at(ip, receiver));
        if (*hit).address == ip && (*hit).receiver == receiver {
            hit
        } else {
            Self::learn(ip, f, target)
        }
    }

    /// A header's kind and class: what a hit was found for.
    pub(crate) const RECEIVER_BITS: u64 = 0x3F_FFFF_FFFF;

    /// Where an instruction's hit on a receiver is, in a table of [`HIT_COUNT`].
    #[inline(always)]
    pub(crate) fn hit_at(ip: *mut ForgeInstruction, receiver: u64) -> usize {
        let address = ip as usize;
        (address >> 3 ^ address >> 12 ^ receiver as usize ^ receiver as usize >> 9) & (HIT_COUNT - 1)
    }

    // Only by the name the instruction itself has: `o[key]` reads by another each time
    #[cold]
    #[inline(never)]
    unsafe fn learn(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64) -> *const FieldHit {
        let Some(field) = Self::field_of(ip, f, target, ForgeExceptions::name_ref((*ip).table as isize as i32)) else {
            return std::ptr::null();
        };

        let receiver = *target & Self::RECEIVER_BITS;
        let number = !matches!(field.kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct);
        let hit = (HITS.get() as *mut FieldHit).add(Self::hit_at(ip, receiver));
        *hit = FieldHit {
            address: ip,
            receiver,
            place: field.place,
            tag: if number { ForgeCasts::tag_of(&field.r#type) as u32 } else { 0 },
            kind: field.kind,
            number: number
                && matches!(
                    field.r#type.kind(),
                    TypeKind::Bool | TypeKind::Byte | TypeKind::Char | TypeKind::Int | TypeKind::Long | TypeKind::Float | TypeKind::Double
                ),
            open: field.kind == BytecodeTypeKind::Ptr && field.r#type.kind() == TypeKind::Any,
        };
        hit
    }

    /// Forgets what was found of a script's classes, once the script is gone.
    pub fn forget(owned: &Owned) {
        unsafe {
            (*FIELDS.get()).retain(|r#type, _| !owned.owns(r#type));
            (*SITES.get()).iter_mut().for_each(|site| *site = None);
            *HITS.get() = [FieldHit::NONE; HIT_COUNT];
        }

        ForgeDynamicCalls::forget_types();
        crate::forge::forge_style_changes::ForgeStyleChanges::forget();
        crate::forge::forge_json_plans::ForgeJSONPlans::forget();
    }

    /// Releases a module's field sites before their instruction addresses can be reused.
    pub fn forget_module(module: i32) {
        unsafe {
            for site in (*SITES.get()).iter_mut() {
                if site.as_ref().is_some_and(|s| s.module == module) {
                    *site = None;
                }
            }

            *HITS.get() = [FieldHit::NONE; HIT_COUNT];
        }
    }

    /// A boxed value's text, as the value's own type writes it.
    pub unsafe fn text_of_box(f: *mut u64, r#box: *mut u64) -> *mut u64 {
        let info = (*r#box & 0xFFFFFFFF) as u32;
        let word = *r#box.add(1);
        if info == ForgeCasts::CHAR_TAG as u32 {
            return ForgeStrings::make(f, ForgeCasts::char_text(word));
        }

        if (info & ForgeCasts::BOX_TAG) != ForgeCasts::BOX_TAG {
            let r#type = ForgeTypes::type_of(info as i32);
            let name = bridge::enum_members(&r#type).into_iter().find(|m| m.value() == word as i64).map(|m| m.name().to_string());
            return match name {
                None => ForgeStrings::of_long(f, word as i64),
                Some(name) => ForgeStrings::make(f, name),
            };
        }

        match ForgeCasts::kind_of_tag(info) {
            Some(BytecodeTypeKind::I1) => ForgeStrings::make(f, if word != 0 { "true" } else { "false" }),
            Some(BytecodeTypeKind::F64) => ForgeStrings::make(f, RuntimeRules::text_of_real(f64::from_bits(word))),
            Some(BytecodeTypeKind::F32) => ForgeStrings::make(f, RuntimeRules::text_of_single(f64::from_bits(word) as f32)),
            _ => ForgeStrings::of_long(f, word as i64),
        }
    }

    // Binary: A the result, B and C the operands, D the operator (a TokenKind). Numbers as numbers (two whole ones stay
    // whole one type for both), `+` with a string joins texts, == and != any two values
    #[inline(never)]
    pub unsafe fn binary(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let left = w!(f, (*ip).b) as *mut u64;
        let right = w!(f, (*ip).c) as *mut u64;
        let op = TokenKind::from_index((*ip).d as usize).unwrap_or_default();
        let (mut whole_left, mut real_left, mut left_real) = (0i64, 0f64, false);
        let (mut whole_right, mut real_right, mut right_real) = (0i64, 0f64, false);
        let has_left = Self::number(left, &mut whole_left, &mut real_left, &mut left_real);
        let has_right = Self::number(right, &mut whole_right, &mut real_right, &mut right_real);
        if op == TokenKind::EqualEqual || op == TokenKind::BangEqual {
            let mut flag_left = false;
            let mut flag_right = false;
            let same = if has_left && has_right {
                if left_real || right_real {
                    real_left == real_right
                } else {
                    whole_left == whole_right
                }
            } else {
                ForgeDynamicCalls::function_value(left) == ForgeDynamicCalls::function_value(right)
                    || Self::is_text(left) && Self::is_text(right) && Self::text(left) == Self::text(right)
                    || Self::is_flag(left, &mut flag_left) && Self::is_flag(right, &mut flag_right) && flag_left == flag_right
            };
            w!(f, (*ip).a) = if same == (op == TokenKind::EqualEqual) { 1 } else { 0 };
            return ip.add(1);
        }

        if op == TokenKind::Plus && (Self::is_text(left) || Self::is_text(right)) {
            let joined = Self::text_of(f, left) + &Self::text_of(f, w!(f, (*ip).c) as *mut u64);
            w!(f, (*ip).a) = ForgeStrings::make(f, joined) as u64;
            return ip.add(1);
        }

        if !has_left {
            real_left = Self::coerced_number(left);
            left_real = true;
        }

        if !has_right {
            real_right = Self::coerced_number(right);
            right_real = true;
        }

        let mut real = left_real || right_real;
        if op == TokenKind::Less || op == TokenKind::LessEqual || op == TokenKind::Greater || op == TokenKind::GreaterEqual {
            let texts = Self::is_text(left) && Self::is_text(right);
            if !texts && (real_left.is_nan() || real_right.is_nan()) {
                w!(f, (*ip).a) = 0;
                return ip.add(1);
            }

            let order = if texts {
                Self::text(left).cmp(Self::text(right))
            } else if real {
                real_left.partial_cmp(&real_right).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                whole_left.cmp(&whole_right)
            };
            let holds = match op {
                TokenKind::Less => order.is_lt(),
                TokenKind::LessEqual => order.is_le(),
                TokenKind::Greater => order.is_gt(),
                _ => order.is_ge(),
            };
            w!(f, (*ip).a) = if holds { 1 } else { 0 };
            return ip.add(1);
        }

        // Whole numbers divide exactly when they can (7 / 2 is 3.5)
        if !real && op == TokenKind::Slash && (whole_right == 0 || whole_left.wrapping_rem(whole_right) != 0) {
            real = true;
        }

        if real {
            let result = match op {
                TokenKind::Plus => real_left + real_right,
                TokenKind::Minus => real_left - real_right,
                TokenKind::Star => real_left * real_right,
                TokenKind::Slash => real_left / real_right,
                _ => real_left % real_right,
            };
            return Self::boxed(ip, f, result.to_bits(), BytecodeTypeKind::F64, None);
        }

        if op == TokenKind::Percent && whole_right == 0 {
            return Self::boxed(ip, f, f64::NAN.to_bits(), BytecodeTypeKind::F64, None);
        }

        let whole = match op {
            TokenKind::Plus => whole_left.wrapping_add(whole_right),
            TokenKind::Minus => whole_left.wrapping_sub(whole_right),
            TokenKind::Star => whole_left.wrapping_mul(whole_right),
            TokenKind::Slash => whole_left.wrapping_div(whole_right),
            _ => whole_left.wrapping_rem(whole_right),
        };
        if whole >= i32::MIN as i64 && whole <= i32::MAX as i64 {
            Self::boxed(ip, f, whole as u64, BytecodeTypeKind::I32, None)
        } else {
            Self::boxed(ip, f, whole as u64, BytecodeTypeKind::I64, None)
        }
    }

    // Item: A the result, B the array, C the position
    #[inline(never)]
    pub unsafe fn item(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let indices = w!(f, (*ip).c) as *mut u64;
        if !Self::is_list(indices) {
            return Self::not_a_list(ip, f);
        }

        let arguments: Vec<u64> = std::slice::from_raw_parts(indices.add(2), *indices.add(1) as usize).to_vec();
        let mut next = std::ptr::null_mut();
        if !array.is_null()
            && Sweeper::kind_of(*array) != Sweeper::KIND_ARRAY
            && ForgeDynamicCalls::access(ip, f, array, "operator[]", &arguments, &mut next)
        {
            return next;
        }

        let at = if arguments.len() == 1 { arguments[0] as *mut u64 } else { std::ptr::null_mut() };

        // `o["name"]`: a member by its name; an array's "0" is its first item
        if let Some(member) = Self::key(at) {
            if !Self::is_position(array, &member) {
                return Self::read(ip, f, array, &member);
            }
        }

        let mut index = 0i64;
        let mut fault = std::ptr::null_mut();
        if !Self::position(ip, f, array, at, &mut index, &mut fault) {
            return fault;
        }

        let kind = Self::item_kind(array);
        let data = array.add(2) as *mut u8;
        if kind == BytecodeTypeKind::Ptr {
            w!(f, (*ip).a) = *array.add(2 + index as usize);
            return ip.add(1);
        }

        // A struct: a copy of its own, as a field's is
        if kind == BytecodeTypeKind::Struct {
            w!(f, (*ip).a) = ForgeStructs::read_element(f, array, index) as u64;
            return ip.add(1);
        }

        let word = match kind {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => ByteElement::load(data, index),
            BytecodeTypeKind::I32 => IntElement::load(data, index),
            BytecodeTypeKind::F32 => SingleElement::load(data, index),
            _ => LongElement::load(data, index),
        };
        let element = ForgeArrays::element(array);
        Self::boxed(ip, f, word, kind, Some(&element))
    }

    // SetItem: B the array, C the position, D the value
    #[inline(never)]
    pub unsafe fn set_item(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = w!(f, (*ip).b) as *mut u64;
        let indices = w!(f, (*ip).c) as *mut u64;
        if !Self::is_list(indices) {
            return Self::not_a_list(ip, f);
        }

        let count = *indices.add(1) as usize;
        let mut arguments: Vec<u64> = vec![0; count + 1];
        for i in 0..count {
            arguments[i] = *indices.add(2 + i);
        }

        arguments[count] = w!(f, (*ip).d);
        let mut next = std::ptr::null_mut();
        if !array.is_null()
            && Sweeper::kind_of(*array) != Sweeper::KIND_ARRAY
            && ForgeDynamicCalls::access(ip, f, array, "operator[]=", &arguments, &mut next)
        {
            return next;
        }

        let at = if arguments.len() == 2 { arguments[0] as *mut u64 } else { std::ptr::null_mut() };
        if let Some(member) = Self::key(at) {
            if !Self::is_position(array, &member) {
                return Self::write(ip, f, array, &member, w!(f, (*ip).d) as *mut u64);
            }
        }

        let mut index = 0i64;
        let mut fault = std::ptr::null_mut();
        if !Self::position(ip, f, array, at, &mut index, &mut fault) {
            return fault;
        }

        let kind = Self::item_kind(array);
        let value = w!(f, (*ip).d) as *mut u64;
        if kind == BytecodeTypeKind::Ptr {
            // An array that says what it holds no further than references: anything, as `any[]` does
            *array.add(2 + index as usize) = value as u64;
            return ip.add(1);
        }

        if kind == BytecodeTypeKind::Struct {
            if !Self::is_of(value, ForgeArrays::struct_of(*array)) {
                return ForgeExceptions::raise(
                    ip,
                    f,
                    "System.InvalidCastException",
                    &format!("an array of '{}' cannot hold {}", ForgeArrays::element(array), Self::describe(value)),
                );
            }

            ForgeStructs::write_element(f, array, index, value);
            return ip.add(1);
        }

        let Some(word) = Self::fit_number(value, kind, ForgeArrays::element(array).kind() == TypeKind::Char) else {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("an array of {} cannot hold {}", Self::number_type(kind), Self::describe(value)),
            );
        };

        let data = array.add(2) as *mut u8;
        match kind {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => ByteElement::store(data, index, word),
            BytecodeTypeKind::I32 => IntElement::store(data, index, word),
            BytecodeTypeKind::F32 => SingleElement::store(data, index, word),
            _ => LongElement::store(data, index, word),
        }

        ForgeInstruction::next(ip.add(1), f)
    }

    // Spread: A the new object, B an array of the objects whose fields it takes, in order, a later one of a name
    // winning (where the first had it); a part that is no object (null) gives none
    #[inline(never)]
    pub unsafe fn spread(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeJSONObjects::collect_shapes_if_needed(f);
        let parts = w!(f, (*ip).b) as *mut u64;
        if !parts.is_null() && !Self::is_list(parts) {
            return Self::not_a_list(ip, f);
        }

        let mut fields: Vec<(String, ASLType, u64)> = Vec::new();
        let count = if parts.is_null() { 0 } else { *parts.add(1) as usize };
        for p in 0..count {
            let part = *parts.add(2 + p) as *mut u64;
            if part.is_null() || Sweeper::kind_of(*part) != Sweeper::KIND_OBJECT {
                continue;
            }

            let id = (*part & 0xFFFFFFFF) as u32;
            if id == 0 || id >= ForgeCasts::BOX_TAG {
                continue;
            }

            let r#type = ForgeTypes::type_of(id as i32);
            let layout = bridge::layout(&r#type);
            for (field, index) in bridge::indexed_fields(&r#type) {
                let index = index as usize;
                let place = layout.places()[index];
                let word = if layout.inline()[index] { ForgeCells::inside(part, place) as u64 } else { ForgeCells::read(part, place) };
                if field.is_optional() && layout.references()[index] && word == 0 {
                    continue;
                }

                let entry = (field.name().to_string(), Self::resolved(&field.r#type(), &r#type), word);
                match fields.iter().position(|e| e.0 == field.name()) {
                    Some(at) => fields[at] = entry,
                    None => fields.push(entry),
                }
            }

            let pairs = ForgeProperties::pairs(part);
            let mut i = 0;
            while i < pairs.len() && pairs[i] != 0 {
                let name = ForgeStrings::text(pairs[i] as *mut u64);
                let entry = (name.clone(), ForgeArrays::primitive(TypeKind::Any), pairs[i + 1]);
                match fields.iter().position(|e| e.0 == name) {
                    Some(at) => fields[at] = entry,
                    None => fields.push(entry),
                }

                i += 2;
            }
        }

        let shape: Vec<(String, ASLType)> = fields.iter().map(|e| (e.0.clone(), e.1.clone())).collect();
        let made = ForgeJSONObjects::shape_of(&shape);
        let layout = bridge::layout(&made);
        ForgeTemporaries::hold(parts);
        let block = ForgeStructs::make(f, &made);
        ForgeTemporaries::hold(block);
        for (field, index) in bridge::indexed_fields(&made) {
            let word = fields.iter().find(|e| e.0 == field.name()).map_or(0, |e| e.2);
            ForgeStructs::write_field(f, block, &layout, index as usize, word);
        }

        ForgeTemporaries::release(2);
        w!(f, (*ip).a) = block as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    // Truthy: A whether B is true: null, false, 0, NaN and "" are false
    #[inline(never)]
    pub unsafe fn truthy(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).b) as *mut u64;
        let truth = !value.is_null() && {
            let kind = Sweeper::kind_of(*value);
            let (mut whole, mut real, mut is_real) = (0i64, 0f64, false);
            let mut flag = false;
            if kind == Sweeper::KIND_STRING {
                !ForgeStrings::span(value).is_empty()
            } else if kind == Sweeper::KIND_BOX && Self::number(value, &mut whole, &mut real, &mut is_real) {
                if is_real {
                    real != 0.0 && !real.is_nan()
                } else {
                    whole != 0
                }
            } else if kind == Sweeper::KIND_BOX && Self::is_flag(value, &mut flag) {
                flag
            } else {
                true
            }
        };
        w!(f, (*ip).a) = if truth { 1 } else { 0 };
        ForgeInstruction::next(ip.add(1), f)
    }

    /// `Object.keys(o)`: an object's fields (an optional one not given left out), an array's or a
    /// string's positions as text; nothing else has any.
    #[inline(never)]
    pub unsafe fn keys(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = w!(f, (*ip).b) as *mut u64;
        let mut keys: Vec<String> = Vec::new();
        if !value.is_null() {
            let kind = Sweeper::kind_of(*value);
            let id = (*value & 0xFFFFFFFF) as u32;
            if kind == Sweeper::KIND_OBJECT && id > 0 && id < ForgeCasts::BOX_TAG {
                let r#type = ForgeTypes::type_of(id as i32);
                let layout = bridge::layout(&r#type);
                for (field, index) in bridge::indexed_fields(&r#type) {
                    if field.is_optional() && layout.references()[index as usize] && ForgeCells::read(value, layout.places()[index as usize]) == 0 {
                        continue;
                    }

                    keys.push(field.name().to_string());
                }

                let pairs = ForgeProperties::pairs(value);
                let mut i = 0;
                while i < pairs.len() && pairs[i] != 0 {
                    keys.push(ForgeStrings::text(pairs[i] as *mut u64));
                    i += 2;
                }
            } else if kind == Sweeper::KIND_ARRAY || kind == Sweeper::KIND_STRING {
                let length = if kind == Sweeper::KIND_ARRAY { *value.add(1) as i64 } else { ForgeStrings::code_points(value) as i64 };
                for i in 0..length {
                    keys.push(i.to_string());
                }
            }
        }

        let made = Sweeper::allocate(f, 2 + keys.len() as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::String)));
        *made.add(1) = keys.len() as u64;
        ForgeTemporaries::hold(made);
        for (i, key) in keys.iter().enumerate() {
            *made.add(2 + i) = ForgeStrings::make(f, key) as u64;
        }

        ForgeTemporaries::release(1);
        w!(f, (*ip).a) = made as u64;
        ForgeInstruction::next(ip.add(1), f)
    }

    /// An array of numbers (or flags, or characters, or structs) as an `any[]` of their boxes, made anew; an array of
    /// references as it is: an array held in an any given where an `any[]` is wanted.
    pub unsafe fn boxed_items(f: *mut u64, array: *mut u64) -> *mut u64 {
        let kind = Self::item_kind(array);
        if kind == BytecodeTypeKind::Ptr {
            return array;
        }

        let element = ForgeArrays::element(array);
        let length = *array.add(1) as usize;
        ForgeTemporaries::hold(array);
        let made = Sweeper::allocate(f, 2 + length as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
        ForgeTemporaries::release(1);
        *made.add(1) = length as u64;
        for i in 0..length {
            *made.add(2 + i) = 0;
        }

        ForgeTemporaries::hold(made);
        ForgeTemporaries::hold(array);
        let tag = ForgeCasts::tag_of(&element);
        for i in 0..length {
            if kind == BytecodeTypeKind::Struct {
                *made.add(2 + i) = ForgeStructs::read_element(f, array, i as i64) as u64;
                continue;
            }

            let data = array.add(2) as *mut u8;
            let word = match kind {
                BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => ByteElement::load(data, i as i64),
                BytecodeTypeKind::I32 => IntElement::load(data, i as i64),
                BytecodeTypeKind::F32 => SingleElement::load(data, i as i64),
                _ => LongElement::load(data, i as i64),
            };
            let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, tag as u32 as u64));
            *r#box.add(1) = word;
            *made.add(2 + i) = r#box as u64;
        }

        ForgeTemporaries::release(2);
        made
    }

    /// A member of an object by its name, as an `any` holds it (a number boxed, a struct copied): what a call
    /// of a name no method has finds instead (`o.go()`, its field holding a function); false when it has none.
    pub unsafe fn member(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, name: &str, value: &mut u64) -> bool {
        *value = 0;
        let field = if target.is_null() { None } else { Self::field_of(ip, f, target, name) };
        let Some(field) = field else {
            return ForgeProperties::get(target, name, value);
        };

        let word = ForgeCells::read(target, field.place);
        if field.kind == BytecodeTypeKind::Ptr {
            *value = word;
        } else if field.kind == BytecodeTypeKind::Struct {
            *value = Self::struct_of(f, target, &field) as u64;
        } else {
            let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, ForgeCasts::tag_of(&field.r#type) as u32 as u64));
            *r#box.add(1) = word;
            *value = r#box as u64;
        }

        true
    }

    // A field's type in this instantiation: a generic's `T` is what it was given
    pub fn resolved(r#type: &ASLType, owner: &TypeSymbol) -> ASLType {
        if let (Some(parameter), Some(generic)) = (r#type.as_type_parameter(), owner.instantiated_from()) {
            let parameters = generic.type_parameters();
            let mut at: i32 = -1;
            for (i, p) in parameters.iter().enumerate() {
                if *p == parameter.symbol() {
                    at = i as i32;
                }
            }

            let arguments = owner.type_arguments();
            if at >= 0 && (at as usize) < arguments.len() {
                return arguments[at as usize].clone();
            }
        }

        r#type.clone()
    }

    /// A boxed number converted to the requested kind, or None for incompatible values.
    pub unsafe fn fit_number(value: *mut u64, wanted: BytecodeTypeKind, character: bool) -> Option<u64> {
        if value.is_null() || Sweeper::kind_of(*value) != Sweeper::KIND_BOX {
            return None;
        }

        Self::fit_number_bits((*value & 0xFFFFFFFF) as u32, *value.add(1), wanted, character)
    }

    fn fit_number_bits(mut info: u32, word: u64, wanted: BytecodeTypeKind, character: bool) -> Option<u64> {
        if (info & ForgeCasts::BOX_TAG) != ForgeCasts::BOX_TAG {
            info = ForgeCasts::tag(BytecodeTypeKind::I32) as u32;
        }

        let boxed = ForgeCasts::kind_of_tag(info).unwrap_or(BytecodeTypeKind::Void);
        let whole = matches!(boxed, BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::I64);
        if matches!(boxed, BytecodeTypeKind::F32 | BytecodeTypeKind::F64)
            && matches!(wanted, BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::I64)
        {
            let integer = IntegerConversion::from_real(f64::from_bits(word));
            return Some(if character {
                integer as u16 as u64
            } else {
                match wanted {
                    BytecodeTypeKind::I8 => integer as u8 as u64,
                    BytecodeTypeKind::I32 => integer as i32 as i64 as u64,
                    _ => integer as u64,
                }
            });
        }

        match wanted {
            BytecodeTypeKind::I1 => (boxed == BytecodeTypeKind::I1).then_some(word),
            BytecodeTypeKind::I8 => (boxed == BytecodeTypeKind::I8).then_some(word),
            BytecodeTypeKind::I32 => {
                if matches!(boxed, BytecodeTypeKind::I8 | BytecodeTypeKind::I32)
                    || boxed == BytecodeTypeKind::I64 && (word as i64) >= i32::MIN as i64 && (word as i64) <= i32::MAX as i64
                {
                    Some(word)
                } else {
                    None
                }
            }
            BytecodeTypeKind::I64 => whole.then_some(word),
            BytecodeTypeKind::F32 => {
                if boxed == BytecodeTypeKind::F32 {
                    Some(word)
                } else if boxed == BytecodeTypeKind::F64 {
                    Some(((f64::from_bits(word) as f32) as f64).to_bits())
                } else if whole {
                    Some(((word as i64 as f32) as f64).to_bits())
                } else {
                    None
                }
            }
            BytecodeTypeKind::F64 => {
                if matches!(boxed, BytecodeTypeKind::F64 | BytecodeTypeKind::F32) {
                    Some(word)
                } else if whole {
                    Some((word as i64 as f64).to_bits())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// A boxed number made what a `T?` of a number or a flag holds (an optional field, `level?: int`): a box of
    /// T's own kind, the one given when it already is, or None when it is no number T takes.
    pub unsafe fn fit_nullable(f: *mut u64, value: *mut u64, element: &ASLType) -> Option<u64> {
        let kind = BytecodeType::of(Some(element)).kind;
        let word = Self::fit_number(value, kind, element.kind() == TypeKind::Char)?;
        if (*value & 0xFFFFFFFF) as u32 == ForgeCasts::tag(kind) as u32 {
            return Some(value as u64);
        }

        ForgeTemporaries::hold(value);
        let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, ForgeCasts::tag(kind) as u32 as u64));
        ForgeTemporaries::release(1);
        *r#box.add(1) = word;
        Some(r#box as u64)
    }

    /// Whether a `T?` holds a number or a flag in a box (a struct's is a struct block).
    pub fn holds_boxed_number(r#type: &ASLType, element: &mut Option<ASLType>) -> bool {
        *element = r#type.as_nullable().map(|n| n.element());
        match element {
            Some(element) => !matches!(
                BytecodeType::of(Some(element)).kind,
                BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct | BytecodeTypeKind::Void
            ),
            None => false,
        }
    }

    // The arguments, positions or parts a dynamic instruction is given: an array of references (an any[]). The
    // compiler always makes one; a compiled file that gives something else is refused here, not read past its end
    pub unsafe fn is_list(value: *mut u64) -> bool {
        !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_ARRAY && (*value & Sweeper::ARRAY_OF_REFERENCES) != 0
    }

    #[inline(never)]
    pub unsafe fn not_a_list(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        ForgeExceptions::raise(ip, f, "System.InvalidOperationException", "a dynamic access was given arguments that are not a list")
    }

    pub unsafe fn item_kind(array: *mut u64) -> BytecodeTypeKind {
        if (*array & Sweeper::ARRAY_OF_REFERENCES) != 0 {
            BytecodeTypeKind::Ptr
        } else {
            BytecodeType::of(Some(&ForgeArrays::element(array))).kind
        }
    }

    // A boxed number: whole or not (a bool is none)
    pub unsafe fn number(value: *mut u64, whole: &mut i64, real: &mut f64, is_real: &mut bool) -> bool {
        *whole = 0;
        *real = 0.0;
        *is_real = false;
        if value.is_null() || Sweeper::kind_of(*value) != Sweeper::KIND_BOX {
            return false;
        }

        let mut info = (*value & 0xFFFFFFFF) as u32;
        if (info & ForgeCasts::BOX_TAG) != ForgeCasts::BOX_TAG {
            info = ForgeCasts::tag(BytecodeTypeKind::I32) as u32;
        }

        match ForgeCasts::kind_of_tag(info) {
            Some(BytecodeTypeKind::I8 | BytecodeTypeKind::I32 | BytecodeTypeKind::I64) => {
                *whole = *value.add(1) as i64;
                *real = *whole as f64;
                true
            }
            Some(BytecodeTypeKind::F32 | BytecodeTypeKind::F64) => {
                *real = f64::from_bits(*value.add(1));
                *is_real = true;
                true
            }
            _ => false,
        }
    }

    pub unsafe fn describe(value: *mut u64) -> String {
        if value.is_null() {
            return "null".to_string();
        }

        let kind = Sweeper::kind_of(*value);
        if kind == Sweeper::KIND_STRING {
            "a string".to_string()
        } else if kind == Sweeper::KIND_ARRAY {
            "an array".to_string()
        } else if kind == Sweeper::KIND_DELEGATE {
            "a function".to_string()
        } else if kind == Sweeper::KIND_BOX {
            // The C# names the host type of the value (`ValueOf(value).GetType().Name`)
            let held = ForgeCasts::value_of(value);
            if held.is::<i32>() {
                "an int".to_string()
            } else if held.is::<i64>() {
                "a long".to_string()
            } else if held.is::<bool>() {
                "a bool".to_string()
            } else if held.is::<f32>() {
                "a float".to_string()
            } else if held.is::<f64>() {
                "a double".to_string()
            } else if held.is::<u8>() {
                "a byte".to_string()
            } else {
                "a string".to_string()
            }
        } else if kind == Sweeper::KIND_OBJECT {
            format!("'{}'", ForgeTypes::type_of((*value & 0xFFFFFFFF) as i32).name())
        } else {
            "a value".to_string()
        }
    }

    unsafe fn read(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, name: &str) -> *mut ForgeInstruction {
        if target.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", &format!("'{}' was read through a null", name));
        }

        let kind = Sweeper::kind_of(*target);
        if (kind == Sweeper::KIND_STRING || kind == Sweeper::KIND_ARRAY) && name == "length" {
            let length = if kind == Sweeper::KIND_STRING { ForgeStrings::code_points(target) as i64 } else { *target.add(1) as i64 };
            return Self::boxed(ip, f, length as u64, BytecodeTypeKind::I32, None);
        }

        let Some(field) = Self::field_of(ip, f, target, name) else {
            let mut added = 0u64;
            if ForgeProperties::get(target, name, &mut added) {
                w!(f, (*ip).a) = added;
                return ip.add(1);
            }

            let mut next = std::ptr::null_mut();
            if ForgeDynamicCalls::access(ip, f, target, &format!("$get${}", name), &[], &mut next) {
                return next;
            }

            w!(f, (*ip).a) = 0;
            return ip.add(1);
        };

        let word = ForgeCells::read(target, field.place);
        if field.kind == BytecodeTypeKind::Ptr {
            w!(f, (*ip).a) = word;
            return ip.add(1);
        }

        // A struct inside: a copy of its own, as reading a struct gives one (what the `any` is handed cannot change it)
        if field.kind == BytecodeTypeKind::Struct {
            w!(f, (*ip).a) = Self::struct_of(f, target, &field) as u64;
            return ip.add(1);
        }

        Self::boxed(ip, f, word, field.kind, Some(&field.r#type))
    }

    unsafe fn write(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, name: &str, value: *mut u64) -> *mut ForgeInstruction {
        if target.is_null() {
            return ForgeExceptions::raise(ip, f, "System.NullReferenceException", &format!("'{}' was written through a null", name));
        }

        let Some(field) = Self::field_of(ip, f, target, name) else {
            let mut next = std::ptr::null_mut();
            if ForgeDynamicCalls::access(ip, f, target, &format!("$set${}", name), &[value as u64], &mut next) {
                return next;
            }

            if Sweeper::kind_of(*target) == Sweeper::KIND_OBJECT && !Self::has_property(&ForgeTypes::type_of(*target as u32 as i32), name) {
                ForgeProperties::set(f, target, name, value);
                return ip.add(1);
            }

            return ForgeExceptions::raise(
                ip,
                f,
                "System.MissingMemberException",
                &format!("{} has no member '{}'", Self::describe(target), name),
            );
        };

        // A struct inside: the struct given copied into it, when it is one of its class
        if field.kind == BytecodeTypeKind::Struct {
            let (inside, class) = Self::inside(target, &field);
            if inside.is_null() || !Self::is_of(value, class) {
                return ForgeExceptions::raise(
                    ip,
                    f,
                    "System.InvalidCastException",
                    &format!("'{}' is a '{}' and cannot hold {}", name, field.r#type, Self::describe(value)),
                );
            }

            ForgeStructs::copy_deep(f, inside, value);
            return ip.add(1);
        }

        ForgeTemporaries::hold(target);
        let fitted = Self::fit(f, value, &field);
        ForgeTemporaries::release(1);
        let Some(word) = fitted else {
            return ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("'{}' is a '{}' and cannot hold {}", name, field.r#type, Self::describe(value)),
            );
        };

        ForgeCells::write(target, field.place, word);
        ip.add(1)
    }

    // A struct an object holds, as a copy of its own
    unsafe fn struct_of(f: *mut u64, target: *mut u64, field: &Found) -> *mut u64 {
        match Self::inside(target, field) {
            (inside, _) if inside.is_null() => inside,
            (inside, class) => ForgeStructs::boxed(f, inside, class),
        }
    }

    // A struct an object holds where it is, and its class
    unsafe fn inside(target: *mut u64, field: &Found) -> (*mut u64, i32) {
        if field.inline != 0 {
            return (ForgeCells::inside(target, field.place), field.inline);
        }

        let held = ForgeCells::read(target, field.place) as *mut u64;
        (held, if held.is_null() { 0 } else { *held as i32 })
    }

    // Whether a value is an object of exactly this class
    unsafe fn is_of(value: *mut u64, class: i32) -> bool {
        !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_OBJECT && *value as i32 == class
    }

    unsafe fn boxed(ip: *mut ForgeInstruction, f: *mut u64, word: u64, kind: BytecodeTypeKind, r#type: Option<&ASLType>) -> *mut ForgeInstruction {
        let tag = match r#type {
            None => ForgeCasts::tag(kind),
            Some(r#type) => ForgeCasts::tag_of(r#type),
        };
        let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, tag as u32 as u64));
        *r#box.add(1) = word;
        w!(f, (*ip).a) = r#box as u64;
        ip.add(1)
    }

    // An object's field of this name: where it is, what it holds (a struct inside it its own kind); None for no field
    unsafe fn field_of(ip: *mut ForgeInstruction, f: *mut u64, target: *mut u64, name: &str) -> Option<Found> {
        let id = (*target & 0xFFFFFFFF) as u32;
        if Sweeper::kind_of(*target) != Sweeper::KIND_OBJECT || id == 0 || id >= ForgeCasts::BOX_TAG {
            return None;
        }

        let r#type = ForgeTypes::type_of(id as i32);
        let module = (*(*f.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).module;
        let address = ip as usize;
        let index = ((address >> 3) ^ (address >> 11)) & (SITE_COUNT - 1);
        let site = (&mut *SITES.get())[index].get_or_insert_with(|| Box::new(FieldSite::default()));
        if site.address == address && site.module == module {
            for entry in site.entries.iter() {
                if let Some(known) = &entry.r#type {
                    if TypeSymbol::ptr_eq(known, &r#type) && &*entry.name == name {
                        return entry.field.clone();
                    }
                }
            }
        } else {
            site.address = address;
            site.module = module;
            site.next = 0;
            site.entries = Default::default();
        }

        let found = Self::fields_of(&r#type).get(name).cloned();
        let next = site.next;
        site.entries[next] = FieldEntry { r#type: Some(r#type), name: name.into(), field: found.clone() };
        site.next = (next + 1) & (site.entries.len() - 1);
        found
    }

    fn has_property(r#type: &TypeSymbol, name: &str) -> bool {
        let mut at = Some(r#type.clone());
        while let Some(t) = at {
            if bridge::methods(&t).iter().any(|m| m.name() == name && (m.is_property_get() || m.is_property_set())) {
                return true;
            }

            at = t.base_symbol();
        }

        false
    }

    fn fields_of(r#type: &TypeSymbol) -> Rc<HashMap<String, Found>> {
        unsafe {
            if let Some(known) = (*FIELDS.get()).get(r#type) {
                return known.clone();
            }
        }

        let layout = bridge::layout(r#type);
        let mut found: HashMap<String, Found> = HashMap::new();
        for (field, index) in bridge::indexed_fields(r#type) {
            let held = Self::resolved(&field.r#type(), r#type);
            let kind = if layout.struct_fields()[index as usize].is_some() {
                BytecodeTypeKind::Struct
            } else if layout.references()[index as usize] {
                BytecodeTypeKind::Ptr
            } else {
                BytecodeType::of(Some(&held)).kind
            };
            let inline = match &layout.struct_fields()[index as usize] {
                Some(plain) if layout.inline()[index as usize] => ForgeTypes::id(plain),
                _ => 0,
            };
            found.insert(field.name().to_string(), Found { place: layout.places()[index as usize], kind, r#type: held, inline });
        }

        let found = Rc::new(found);
        unsafe { (*FIELDS.get()).insert(r#type.clone(), found.clone()) };
        found
    }

    // The word a value is in a field of this type, or None when it does not fit
    unsafe fn fit(f: *mut u64, value: *mut u64, field: &Found) -> Option<u64> {
        if field.kind == BytecodeTypeKind::Ptr {
            if value.is_null() || field.r#type.kind() == TypeKind::Any {
                return Some(value as u64);
            }

            let mut element = None;
            if Self::holds_boxed_number(&field.r#type, &mut element) {
                return Self::fit_nullable(f, value, &element.unwrap());
            }

            let kind = Sweeper::kind_of(*value);
            if field.r#type.kind() == TypeKind::String {
                return (kind == Sweeper::KIND_STRING).then_some(value as u64);
            }

            if let Some(array) = field.r#type.as_array() {
                return (kind == Sweeper::KIND_ARRAY && Self::holds_items_of(value, &array.element())).then_some(value as u64);
            }

            if let Some(aggregate) = field.r#type.as_aggregate() {
                let id = (*value & 0xFFFFFFFF) as u32;
                let fits = (kind == Sweeper::KIND_OBJECT || kind == Sweeper::KIND_DELEGATE)
                    && id > 0
                    && id < ForgeCasts::BOX_TAG
                    && RuntimeRules::derives(Some(&ForgeTypes::type_of(id as i32)), &aggregate.definition());
                return fits.then_some(value as u64);
            }

            return None;
        }

        Self::fit_number(value, field.kind, field.r#type.kind() == TypeKind::Char)
    }

    /// Whether an array's items are laid out as those of an array of this: code that knows it as one can read it.
    pub(crate) unsafe fn holds_items_of(array: *mut u64, element: &ASLType) -> bool {
        if Layout::struct_of(Some(element)).is_some() {
            *array as u32 == ForgeArrays::info(element) as u32
        } else {
            Self::item_kind(array) == BytecodeType::of(Some(element)).kind
        }
    }

    unsafe fn is_position(target: *mut u64, key: &str) -> bool {
        !target.is_null() && Sweeper::kind_of(*target) == Sweeper::KIND_ARRAY && key.trim().parse::<i64>().is_ok()
    }

    // A position that is text: the member's name
    unsafe fn key(at: *mut u64) -> Option<String> {
        if !at.is_null() && Sweeper::kind_of(*at) == Sweeper::KIND_STRING {
            Some(ForgeStrings::text(at))
        } else {
            None
        }
    }

    unsafe fn position(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        array: *mut u64,
        at: *mut u64,
        index: &mut i64,
        fault: &mut *mut ForgeInstruction,
    ) -> bool {
        *index = 0;
        *fault = std::ptr::null_mut();
        if array.is_null() {
            *fault = ForgeExceptions::raise(ip, f, "System.NullReferenceException", "an item was read through a null");
            return false;
        }

        if Sweeper::kind_of(*array) != Sweeper::KIND_ARRAY {
            *fault = ForgeExceptions::raise(ip, f, "System.InvalidOperationException", &format!("{} cannot be indexed", Self::describe(array)));
            return false;
        }

        let (mut real, mut is_real) = (0f64, false);
        if let Some(parsed) = Self::key(at).and_then(|text| text.trim().parse::<i64>().ok()) {
            *index = parsed;
        } else if !Self::number(at, index, &mut real, &mut is_real) || is_real && real != real.floor() {
            *fault = ForgeExceptions::raise(
                ip,
                f,
                "System.InvalidCastException",
                &format!("an array's position is a whole number, not {}", Self::describe(at)),
            );
            return false;
        } else if is_real {
            *index = real as i64;
        }

        if *index as u64 >= *array.add(1) {
            *fault = ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &ForgeExceptions::outside(*index, *array.add(1) as i64, "an array"));
            return false;
        }

        true
    }

    fn number_type(kind: BytecodeTypeKind) -> &'static str {
        match kind {
            BytecodeTypeKind::I1 => "bool",
            BytecodeTypeKind::I8 => "byte",
            BytecodeTypeKind::I32 => "int",
            BytecodeTypeKind::F32 => "float",
            BytecodeTypeKind::F64 => "double",
            _ => "long",
        }
    }

    unsafe fn coerced_number(value: *mut u64) -> f64 {
        if value.is_null() {
            return 0.0;
        }

        let mut flag = false;
        if Self::is_flag(value, &mut flag) {
            return if flag { 1.0 } else { 0.0 };
        }

        if !Self::is_text(value) {
            return f64::NAN;
        }

        let whole_text = ForgeStrings::text(value);
        let text = whole_text.trim();
        if text.is_empty() {
            return 0.0;
        }

        let chars: Vec<char> = text.chars().collect();
        if chars.len() > 2 && chars[0] == '0' {
            let radix = match chars[1] {
                'x' | 'X' => 16,
                'b' | 'B' => 2,
                'o' | 'O' => 8,
                _ => 0,
            };
            if radix != 0 {
                let mut whole = 0f64;
                for &c in &chars[2..] {
                    let digit = match c.to_digit(16) {
                        Some(d) => d as i32,
                        None => -1,
                    };
                    if digit < 0 || digit >= radix {
                        return f64::NAN;
                    }

                    whole = whole * radix as f64 + digit as f64;
                }

                return whole;
            }
        }

        // double.TryParse with NumberStyles.Float: "Infinity" and "NaN" as .NET writes them, a sign, an exponent
        match text {
            "Infinity" | "+Infinity" | "∞" => f64::INFINITY,
            "-Infinity" | "-∞" => f64::NEG_INFINITY,
            "NaN" => f64::NAN,
            _ if text.chars().any(|c| c.is_alphabetic() && c != 'e' && c != 'E') => f64::NAN,
            _ => text.parse::<f64>().unwrap_or(f64::NAN),
        }
    }

    unsafe fn is_flag(value: *mut u64, flag: &mut bool) -> bool {
        *flag = false;
        if value.is_null() || Sweeper::kind_of(*value) != Sweeper::KIND_BOX {
            return false;
        }

        let info = (*value & 0xFFFFFFFF) as u32;
        if info != ForgeCasts::tag(BytecodeTypeKind::I1) as u32 {
            return false;
        }

        *flag = *value.add(1) != 0;
        true
    }

    unsafe fn is_text(value: *mut u64) -> bool {
        !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_STRING
    }

    unsafe fn text<'a>(value: *mut u64) -> &'a [u16] {
        if Self::is_text(value) {
            ForgeStrings::span(value)
        } else {
            &[]
        }
    }

    // A value as text, for `+` with a string
    unsafe fn text_of(f: *mut u64, value: *mut u64) -> String {
        if value.is_null() {
            return "null".to_string();
        }

        let kind = Sweeper::kind_of(*value);
        if kind == Sweeper::KIND_STRING {
            ForgeStrings::text(value)
        } else if kind == Sweeper::KIND_BOX {
            ForgeStrings::text(Self::text_of_box(f, value))
        } else {
            Self::describe(value)
        }
    }
}

// Where a field is, what it holds, its type
#[derive(Clone)]
struct Found {
    place: i32,
    kind: BytecodeTypeKind,
    r#type: ASLType,

    // The class of a struct in the object's own words, 0 for anything else
    inline: i32,
}

// A cached field lookup at one site: the receiver's class and the name, what was found (None for no field)
#[derive(Default)]
struct FieldEntry {
    r#type: Option<TypeSymbol>,
    name: Box<str>,
    field: Option<Found>,
}

#[derive(Clone, Copy)]
struct FieldHit {
    address: *mut ForgeInstruction,
    receiver: u64,
    place: i32,
    tag: u32,
    kind: BytecodeTypeKind,

    // A plain number or flag, and a field that holds anything
    number: bool,
    open: bool,
}

impl FieldHit {
    const NONE: FieldHit = FieldHit {
        address: std::ptr::null_mut(),
        receiver: 0,
        place: 0,
        tag: 0,
        kind: BytecodeTypeKind::Void,
        number: false,
        open: false,
    };
}

#[derive(Default)]
struct FieldSite {
    address: usize,
    module: i32,
    next: usize,
    entries: [FieldEntry; 4],
}
