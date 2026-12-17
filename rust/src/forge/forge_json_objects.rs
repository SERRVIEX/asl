use std::any::Any;
use std::collections::{HashMap, HashSet};

use crate::bytecode::layout::Layout;
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_structs::ForgeStructs;
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_casts::ForgeCasts;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_foreign::ForgeForeign;
use crate::forge::forge_handles::ForgeHandles;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_plans::{quote, short_real, whole, ForgeJSONPlans, JsonPlan};
use crate::forge::forge_library_text::round_trip_invariant;
use crate::forge::forge_ops::{ByteElement, IElement, IntElement, LongElement, SingleElement};
use crate::forge::forge_properties::ForgeProperties;
use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::runtime::foreign::HostObject;
use crate::runtime::integer_conversion::IntegerConversion;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::runtime::runtime_rules::RuntimeRules;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::{ASLType, TypeKind, TypeSystem};
use crate::semantics::symbol::{AggregateKind, FieldSymbol, Symbol, TypeSymbol};
use crate::syntax::node::Modifier;

// The C# class's static fields
struct JsonStatics {
    // Types for what parsing makes: their own, as no compilation is at hand when it runs
    types: TypeSystem,
    shapes: HashMap<Vec<(String, ASLType)>, TypeSymbol>,
    next_shape_collection: usize,
}

const SHAPE_BUDGET: usize = 1024;

static STATICS: ForgeGlobal<JsonStatics> = ForgeGlobal::new(|| JsonStatics {
    types: TypeSystem::new(),
    shapes: HashMap::new(),
    next_shape_collection: SHAPE_BUDGET,
});

unsafe fn types() -> &'static TypeSystem {
    &(*STATICS.get()).types
}

/// Traces generated layouts alongside live objects and arrays, including host roots.
pub(crate) struct ShapeSweep {
    dead: HashSet<TypeSymbol>,
    pending: Vec<TypeSymbol>,
}

impl ShapeSweep {
    pub unsafe fn begin() -> Option<Self> {
        let shapes = &(*STATICS.get()).shapes;
        if shapes.is_empty() { return None; }
        Some(Self { dead: shapes.values().cloned().collect(), pending: Vec::new() })
    }

    pub fn mark(&mut self, shape: TypeSymbol) {
        if shape.is_shape() && self.dead.remove(&shape) {
            self.pending.push(shape);
        }
    }

    pub fn mark_element(&mut self, mut element: ASLType) {
        while let Some(array) = element.as_array() {
            element = array.element();
        }
        if let Some(aggregate) = element.as_aggregate() {
            self.mark(aggregate.definition());
        }
    }

    pub unsafe fn finish(mut self) {
        // A field may now be null and an array empty. Their declared element layouts
        // still matter when the script writes another value or serializes the object.
        while let Some(shape) = self.pending.pop() {
            for member in shape.members_ref().iter() {
                if let Symbol::Field(field) = member {
                    self.mark_element(field.r#type());
                }
            }
        }

        let statics = STATICS.get();
        if !self.dead.is_empty() {
            (*statics).shapes.retain(|_, shape| !self.dead.contains(shape));
            let owned = Owned::new(self.dead);
            // Invalidate all type-dependent lookups before a later allocation reuses an ID.
            ForgeJSONPlans::forget_shapes();
            ForgeDynamic::forget(&owned);
            RuntimeLayout::forget(&owned);
            (*statics).types.forget(&owned);
            ForgeTypes::forget(&owned);

            // A generated class owns its fields and each field points back at its class.
            for shape in owned.types() {
                for member in shape.members_mut().drain(..) {
                    member.base().set_container(None);
                }
            }
        }

        // Large live documents should not force a full collection on every subsequent parse.
        (*statics).next_shape_collection = SHAPE_BUDGET.max((*statics).shapes.len() * 2);
    }
}

/// `JSON`: `JSON.parse(text)` makes real objects (each of the object type its keys make, as an
/// object literal's is), arrays and numbers, held as an `any`; `JSON.stringify(value, keys?, space?)` writes
/// objects by their fields, arrays, lists, numbers and strings. An object of one object type put where another is wanted
/// (`let s: Settings = JSON.parse(text);`) is made that type, field by field by name ([`ForgeJSONObjects::reshape`]).
pub(crate) struct ForgeJSONObjects;

// Up to so many keys, an object's are compared one by one; past them they are looked up
const FEW_KEYS: usize = 24;

impl ForgeJSONObjects {
    // How deep a document may nest: deeper is refused, not a stack overflow
    pub(crate) const DEEPEST: i32 = 512;

    // A layout holds host metadata even when the corresponding ASL object was tiny. Collect
    // between documents, never while the decoder holds partly constructed types outside the heap.
    pub(crate) unsafe fn collect_shapes_if_needed(frame: *mut u64) {
        let statics = STATICS.get();
        if (*statics).shapes.len() >= (*statics).next_shape_collection {
            Sweeper::collect_shapes(frame);
        }
    }

    // ---- JSON.parse ---------------------------------------------------------------------------

    // Parse: A the result, B the text
    #[inline(never)]
    pub unsafe fn parse(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = *f.offset((*ip).b as isize) as *mut u64;
        if text.is_null() {
            return ForgeExceptions::raise(ip, f, "System.FormatException", "\"null\" is not valid JSON");
        }

        Self::collect_shapes_if_needed(f);
        // Read where it lies: nothing is allocated on the script's heap until all of it is
        let source: &[u16] = ForgeStrings::span(text);
        let read = (|| -> Result<Node, Malformed> {
            let mut at = 0usize;
            let node = Self::read(source, &mut at, 0)?;
            Self::skip_space(source, &mut at);
            if at < source.len() {
                return Err(Self::unexpected(source, at));
            }

            Ok(node)
        })();
        let node = match read {
            Ok(node) => node,
            Err(malformed) => return ForgeExceptions::raise(ip, f, "System.FormatException", &malformed.message),
        };

        *f.offset((*ip).a as isize) = Self::make(f, &node, &types().any());
        ip.add(1)
    }

    // ---- JSON.stringify -----------------------------------------------------------------------

    // Stringify: A the text, B the value, C the keys to keep (null: all), D the space (a number of spaces or a string)
    #[inline(never)]
    pub unsafe fn stringify(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = *f.offset((*ip).b as isize) as *mut u64;
        let keys = *f.offset((*ip).c as isize) as *mut u64;
        let space = *f.offset((*ip).d as isize) as *mut u64;
        // Keep one small output buffer per thread. Take ownership before any nested call.
        thread_local! {
            static SPARE: std::cell::Cell<Option<Writer>> = const { std::cell::Cell::new(None) };
        }
        let mut writer = SPARE.take().unwrap_or_else(|| Writer::new(String::new()));
        writer.indent = Self::indent_of(space);
        if !keys.is_null() && Sweeper::kind_of(*keys) == Sweeper::KIND_ARRAY && ForgeDynamic::item_kind(keys) == BytecodeTypeKind::Ptr {
            let mut kept = HashSet::new();
            for i in 0..(*keys.add(1) as i64) {
                let key = *keys.add(2 + i as usize) as *mut u64;
                if !key.is_null() && Sweeper::kind_of(*key) == Sweeper::KIND_STRING {
                    kept.insert(String::from_utf16_lossy(ForgeStrings::span(key)));
                }
            }
            writer.set_keys(Some(kept));
        }

        let said = writer.value(value, 0);
        if let Some(fault) = writer.fault() {
            return ForgeExceptions::raise(ip, f, "System.InvalidOperationException", fault);
        }

        // Nothing JSON can say (a function): no text
        *f.offset((*ip).a as isize) = if said { ForgeStrings::copy_host_units(f, &writer.text) as u64 } else { 0 };
        if writer.text.capacity() <= 2048 && writer._open.is_empty() {
            writer.text.clear();
            writer.keys = None;
            writer.indent.clear();
            SPARE.set(Some(writer));
        }
        ip.add(1)
    }

    // ---- a value as text -----------------------------------------------------------------------

    // Describe: A the text of B, a reference no ToString of its own answered: a string itself, null "null", a number
    // as its type writes it, an object's fields and an array's items as JSON
    #[inline(never)]
    pub unsafe fn describe(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = *f.offset((*ip).b as isize) as *mut u64;
        *f.offset((*ip).a as isize) = if !value.is_null() && Sweeper::kind_of(*value) == Sweeper::KIND_STRING {
            value as u64
        } else {
            ForgeStrings::make(f, Self::text_of(f, value)) as u64
        };
        ip.add(1)
    }

    /// What a value is as text when nothing of its own says.
    pub unsafe fn text_of(f: *mut u64, value: *mut u64) -> String {
        if value.is_null() {
            return "null".to_string();
        }
        if let Some(name) = ForgeHandles::name_of(value) {
            return name;
        }
        match Sweeper::kind_of(*value) {
            Sweeper::KIND_STRING => String::from_utf16_lossy(ForgeStrings::span(value)),
            Sweeper::KIND_BOX => String::from_utf16_lossy(ForgeStrings::span(ForgeDynamic::text_of_box(f, value))),
            Sweeper::KIND_FOREIGN => match ForgeForeign::target(value) {
                Some(target) => host_text(&target),
                None => "foreign".to_string(),
            },
            Sweeper::KIND_DELEGATE => "function".to_string(),
            _ => {
                let mut writer = Writer::new(String::new());
                writer.value(value, 0);
                if writer.fault().is_none() {
                    return String::from_utf16_lossy(writer.text());
                }
                let id = (*value & 0xFFFFFFFF) as i32;
                if Sweeper::kind_of(*value) == Sweeper::KIND_OBJECT && id > 0 {
                    ForgeTypes::type_of(id).name().to_string()
                } else {
                    "object".to_string()
                }
            }
        }
    }

    // ---- two values the same ------------------------------------------------------------------

    // Same: A whether B and C are the same value: numbers and text by value, objects and arrays entry by entry
    // (what a style or a list of dependencies is compared by), anything else by being the same object
    #[inline(never)]
    pub unsafe fn same(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let a = *f.offset((*ip).b as isize) as *mut u64;
        let b = *f.offset((*ip).c as isize) as *mut u64;
        *f.offset((*ip).a as isize) = if Self::same_values(a, b, 0) { 1 } else { 0 };
        ip.add(1)
    }

    // ---- an object made another object type ---------------------------------------------------

    /// An object of one object type made the object type wanted: a new one, each
    /// field taken from the field of its name (a number made the field's kind, an object or an array of them made what the
    /// field holds). Null, with why, when it cannot be: a field it needs is not there, or holds what the field cannot.
    pub unsafe fn reshape(f: *mut u64, value: *mut u64, target: &TypeSymbol, fault: &mut Option<String>) -> *mut u64 {
        *fault = None;
        let source = ForgeTypes::type_of((*value & 0xFFFFFFFF) as i32);
        let from = RuntimeLayout::of(&source);
        let to = RuntimeLayout::of(target);
        ForgeTemporaries::hold(value);
        let made = ForgeStructs::make(f, target);
        ForgeTemporaries::hold(made);
        for (field, index) in by_index(to.indices()) {
            let index = index as usize;
            let mut given = -1i32;
            let mut r#match: Option<FieldSymbol> = None;
            for (candidate, at) in by_index(from.indices()) {
                if candidate.name() == field.name() {
                    given = at;
                    r#match = Some(candidate);
                    break;
                }
            }

            let wanted = ForgeDynamic::resolved(&field.r#type(), target);

            // A struct goes only where that same one is kept
            if let (Some(_), Some(held), Some(kept)) =
                (&r#match, given.try_into().ok().and_then(|given: usize| from.struct_fields()[given].as_ref()), &to.struct_fields()[index])
            {
                if TypeSymbol::ptr_eq(held, kept) {
                    let word = ForgeStructs::read_field(f, value, &from, given as usize);
                    ForgeStructs::write_field(f, made, &to, index, word);
                    continue;
                }
            }

            let wanted_kind = if to.references()[index] { BytecodeTypeKind::Ptr } else { BytecodeType::of(Some(&wanted)).kind };
            let mut added = 0u64;
            if r#match.is_none() && ForgeProperties::get(value, field.name(), &mut added) {
                let mut fitted = 0u64;
                if let Some(wrong_added) = Self::fit(f, added, BytecodeTypeKind::Ptr, &wanted, wanted_kind, &mut fitted) {
                    *fault = Some(format!("'{}' is a '{}' and cannot hold {}", field.name(), wanted, wrong_added));
                    break;
                }
                ForgeCells::write(made, to.places()[index], fitted);
                continue;
            }
            let Some(r#match) = r#match.filter(|_| from.struct_fields()[given as usize].is_none()) else {
                // Not there: fine for one that may be left out (or may be null)
                if field.is_optional() || wanted.as_nullable().is_some() || wanted.kind() == TypeKind::Any {
                    continue;
                }
                *fault = Some(format!("'{}' needs '{}'", target.name(), field.name()));
                break;
            };

            let given = given as usize;
            let given_kind = if from.references()[given] {
                BytecodeTypeKind::Ptr
            } else {
                BytecodeType::of(Some(&ForgeDynamic::resolved(&r#match.r#type(), &source))).kind
            };

            // A null given for one that may be left out is as if it were left out (JSON writes "nothing" as null): a
            // number or a flag not there reads as its default
            if field.is_optional() && given_kind == BytecodeTypeKind::Ptr && ForgeCells::read(value, from.places()[given]) == 0 {
                continue;
            }

            let mut word = 0u64;
            if let Some(wrong) = Self::fit(f, ForgeCells::read(value, from.places()[given]), given_kind, &wanted, wanted_kind, &mut word) {
                *fault = Some(format!("'{}' is a '{}' and cannot hold {}", field.name(), wanted, wrong));
                break;
            }

            ForgeCells::write(made, to.places()[index], word);
        }

        ForgeTemporaries::release(2);
        if fault.is_none() { made } else { std::ptr::null_mut() }
    }


    // The object type with these fields, one for each set of fields (in any order)
    pub(crate) fn shape_of(fields: &[(String, ASLType)]) -> TypeSymbol {
        // Keep names and types separate. A legal key like "a:int,b" must not alias two fields.
        let mut key: Vec<_> = fields.iter().map(|(name, ty)| (name.clone(), ForgeArrays::canonical(ty))).collect();
        key.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let shapes = unsafe { &mut (*STATICS.get()).shapes };
        if let Some(shape) = shapes.get(&key) {
            return shape.clone();
        }

        let name = if fields.is_empty() {
            "{}".to_string()
        } else {
            "{ ".to_string() + &fields.iter().map(|p| format!("{}: {}", p.0, p.1)).collect::<Vec<_>>().join(", ") + " }"
        };
        let shape = TypeSymbol::new(name, AggregateKind::Class);
        shape.set_modifiers(Modifier::Public);
        shape.set_is_shape(true);
        for (field, r#type) in fields {
            let member = FieldSymbol::new(field.clone(), r#type.clone());
            member.set_container(Some(Symbol::from(&shape)));
            member.set_modifiers(Modifier::Public);
            shape.members_mut().push(Symbol::from(member));
        }

        shapes.insert(key, shape.clone());
        shape
    }

    fn read(text: &[u16], at: &mut usize, depth: i32) -> Result<Node, Malformed> {
        if depth > Self::DEEPEST {
            return Err(Malformed::new(format!("JSON nested deeper than {} at position {}", Self::DEEPEST, at)));
        }

        Self::skip_space(text, at);
        if *at >= text.len() {
            return Err(Malformed::new("Unexpected end of JSON input".to_string()));
        }

        match text[*at] {
            c if c == b'{' as u16 => {
                *at += 1;
                let mut fields: Vec<(Vec<u16>, Node)> = Vec::new();
                let mut places: HashMap<Vec<u16>, usize> = HashMap::new();
                Self::skip_space(text, at);
                if *at < text.len() && text[*at] == b'}' as u16 {
                    *at += 1;
                    return Ok(Node::Fields(fields));
                }

                loop {
                    Self::skip_space(text, at);
                    if *at >= text.len() || text[*at] != b'"' as u16 {
                        return Err(Self::unexpected(text, *at));
                    }
                    let key = Self::read_text(text, at)?;
                    Self::skip_space(text, at);
                    if *at >= text.len() || text[*at] != b':' as u16 {
                        return Err(Self::unexpected(text, *at));
                    }
                    *at += 1;
                    let value = Self::read(text, at, depth + 1)?;

                    // A key given twice: the last one
                    let given = if fields.len() < FEW_KEYS {
                        fields.iter().position(|p| p.0 == key)
                    } else {
                        if places.is_empty() {
                            places = fields.iter().enumerate().map(|(i, p)| (p.0.clone(), i)).collect();
                        }
                        places.get(&key).copied()
                    };
                    match given {
                        Some(given) => fields[given] = (key, value),
                        None => {
                            if !places.is_empty() {
                                places.insert(key.clone(), fields.len());
                            }
                            fields.push((key, value));
                        }
                    }

                    Self::skip_space(text, at);
                    if *at < text.len() && text[*at] == b',' as u16 {
                        *at += 1;
                        continue;
                    }

                    if *at < text.len() && text[*at] == b'}' as u16 {
                        *at += 1;
                        return Ok(Node::Fields(fields));
                    }

                    return Err(Self::unexpected(text, *at));
                }
            }

            c if c == b'[' as u16 => {
                *at += 1;
                let mut items = Vec::new();
                Self::skip_space(text, at);
                if *at < text.len() && text[*at] == b']' as u16 {
                    *at += 1;
                    return Ok(Node::Items(items));
                }

                loop {
                    items.push(Self::read(text, at, depth + 1)?);
                    Self::skip_space(text, at);
                    if *at < text.len() && text[*at] == b',' as u16 {
                        *at += 1;
                        continue;
                    }

                    if *at < text.len() && text[*at] == b']' as u16 {
                        *at += 1;
                        return Ok(Node::Items(items));
                    }

                    return Err(Self::unexpected(text, *at));
                }
            }

            c if c == b'"' as u16 => Ok(Node::Text(Self::read_text(text, at)?)),
            c if c == b't' as u16 && starts_with(text, *at, "true") => {
                *at += 4;
                Ok(Node::Flag(true))
            }
            c if c == b'f' as u16 && starts_with(text, *at, "false") => {
                *at += 5;
                Ok(Node::Flag(false))
            }
            c if c == b'n' as u16 && starts_with(text, *at, "null") => {
                *at += 4;
                Ok(Node::Nothing)
            }
            c if c == b'-' as u16 || is_ascii_digit(c) => Self::read_number(text, at),
            _ => Err(Self::unexpected(text, *at)),
        }
    }

    fn read_number(text: &[u16], at: &mut usize) -> Result<Node, Malformed> {
        let start = *at;
        let mut whole = true;
        if text[*at] == b'-' as u16 {
            *at += 1;
        }
        if *at >= text.len() {
            return Err(Malformed::new("Unexpected end of JSON input".to_string()));
        }
        if text[*at] == b'0' as u16 {
            *at += 1;
        } else if (b'1' as u16..=b'9' as u16).contains(&text[*at]) {
            while *at < text.len() && is_ascii_digit(text[*at]) {
                *at += 1;
            }
        } else {
            return Err(Self::unexpected(text, *at));
        }

        if *at < text.len() && text[*at] == b'.' as u16 {
            whole = false;
            *at += 1;
            if *at >= text.len() || !is_ascii_digit(text[*at]) {
                return Err(Self::unexpected(text, *at));
            }
            while *at < text.len() && is_ascii_digit(text[*at]) {
                *at += 1;
            }
        }

        if *at < text.len() && (text[*at] == b'e' as u16 || text[*at] == b'E' as u16) {
            whole = false;
            *at += 1;
            if *at < text.len() && (text[*at] == b'+' as u16 || text[*at] == b'-' as u16) {
                *at += 1;
            }
            if *at >= text.len() || !is_ascii_digit(text[*at]) {
                return Err(Self::unexpected(text, *at));
            }
            while *at < text.len() && is_ascii_digit(text[*at]) {
                *at += 1;
            }
        }

        // Up to fifteen digits fit a double as they are
        if whole && *at - start <= 15 {
            let negative = text[start] == b'-' as u16;
            let digits = &text[if negative { start + 1 } else { start }..*at];
            let value = digits.iter().fold(0i64, |value, &c| value * 10 + (c - b'0' as u16) as i64) as f64;
            return Ok(Node::Number { value: if negative { -value } else { value }, whole });
        }

        // Only ASCII digits, signs, decimal points and exponents reach this point.
        // Most numbers fit a small buffer, including every round-trip double we emit.
        let digits = &text[start..*at];
        let mut local = [0u8; 32];
        let long;
        let ascii = if digits.len() <= local.len() {
            for (byte, &unit) in local.iter_mut().zip(digits) {
                *byte = unit as u8;
            }
            std::str::from_utf8(&local[..digits.len()]).expect("ASCII JSON number")
        } else {
            long = String::from_utf16_lossy(digits);
            long.as_str()
        };
        let value: f64 = ascii.parse().unwrap_or(f64::NAN);
        Ok(Node::Number { value, whole })
    }

    fn read_text(text: &[u16], at: &mut usize) -> Result<Vec<u16>, Malformed> {
        *at += 1;
        let plain = text[*at..].iter().position(|&c| c == b'"' as u16 || c == b'\\' as u16 || c < b' ' as u16).unwrap_or(text.len() - *at);
        let mut built: Vec<u16> = text[*at..*at + plain].to_vec();
        *at += plain;
        loop {
            if *at >= text.len() {
                return Err(Malformed::new(format!("Unterminated string in JSON at position {}", at)));
            }
            let c = text[*at];
            *at += 1;
            if c == b'"' as u16 {
                return Ok(built);
            }
            if c < b' ' as u16 {
                return Err(Malformed::new(format!("Bad control character in string literal in JSON at position {}", *at - 1)));
            }
            if c != b'\\' as u16 {
                built.push(c);
                continue;
            }

            if *at >= text.len() {
                return Err(Malformed::new(format!("Unterminated string in JSON at position {}", at)));
            }
            let escape = text[*at];
            *at += 1;
            let escaped: u16 = match char::from_u32(escape as u32).unwrap_or('\u{FFFD}') {
                '"' => b'"' as u16,
                '\\' => b'\\' as u16,
                '/' => b'/' as u16,
                'b' => 0x08,
                'f' => 0x0C,
                'n' => b'\n' as u16,
                'r' => b'\r' as u16,
                't' => b'\t' as u16,
                'u' if *at + 4 <= text.len() && hex_number(&text[*at..*at + 4]).is_some() => {
                    let code = hex_number(&text[*at..*at + 4]).unwrap();
                    *at += 4;
                    code as u16
                }
                _ => return Err(Malformed::new(format!("Bad escaped character in JSON at position {}", *at - 1))),
            };
            built.push(escaped);
        }
    }

    fn skip_space(text: &[u16], at: &mut usize) {
        while *at < text.len() && matches!(text[*at], 0x20 | 0x09 | 0x0A | 0x0D) {
            *at += 1;
        }
    }

    fn unexpected(text: &[u16], at: usize) -> Malformed {
        if at >= text.len() {
            Malformed::new("Unexpected end of JSON input".to_string())
        } else {
            let token = String::from_utf16_lossy(&text[at..at + 1]);
            Malformed::new(format!("Unexpected token '{}' in JSON at position {}", token, at))
        }
    }

    // The type a parsed value has: a whole number an int (a long past an int's reach), any other a double; an object the
    // object type of its keys; an array of what all its items are (numbers mixed a double, else any)
    fn type_of(node: &Node) -> ASLType {
        let types = unsafe { types() };
        match node {
            Node::Flag(_) => types.bool(),
            Node::Number { whole: true, value } if *value >= i32::MIN as f64 && *value <= i32::MAX as f64 => types.int(),
            Node::Number { whole: true, value } if *value >= i64::MIN as f64 && *value <= i64::MAX as f64 => types.long(),
            Node::Number { .. } => types.double(),
            Node::Text(_) => types.string(),
            Node::Items(items) => types.array_of(&Self::common(items)).into(),
            Node::Fields(fields) => {
                let keys: Vec<(&[u16], ASLType)> = fields.iter().map(|p| (p.0.as_slice(), Self::type_of(&p.1))).collect();
                if let Some(known) = unsafe { ForgeJSONPlans::known_shape(&keys) } {
                    return known;
                }
                let shape: Vec<(String, ASLType)> = keys.iter().map(|(name, r#type)| (String::from_utf16_lossy(name), r#type.clone())).collect();
                let made: ASLType = types.aggregate(&Self::shape_of(&shape), &[]).into();
                unsafe { ForgeJSONPlans::keep_shape(&keys, made.clone()) };
                made
            }
            Node::Nothing | Node::Integer(_) => types.any(),
        }
    }

    fn common(items: &[Node]) -> ASLType {
        let types = unsafe { types() };
        let mut common: Option<ASLType> = None;
        let mut nulls = false;
        for item in items {
            if matches!(item, Node::Nothing) {
                nulls = true;
                continue;
            }

            let r#type = Self::type_of(item);
            common = match common {
                None => Some(r#type),
                Some(c) if ASLType::ptr_eq(&c, &r#type) => Some(r#type),
                Some(c) if c.is_numeric() && r#type.is_numeric() => {
                    Some(if c.kind() == TypeKind::Double || r#type.kind() == TypeKind::Double { types.double() } else { types.long() })
                }
                Some(_) => return types.any(),
            };
        }

        // A null among numbers or flags: they cannot hold it
        match common {
            None => types.any(),
            Some(c) if nulls && c.is_value_type() => types.any(),
            Some(c) => c,
        }
    }

    // A parsed value as the word a place of this type holds (a number in an `any` boxed)
    unsafe fn make(f: *mut u64, node: &Node, r#type: &ASLType) -> u64 {
        let mut r#type = r#type.clone();
        if r#type.kind() == TypeKind::Any && matches!(node, Node::Items(_) | Node::Fields(_)) {
            r#type = Self::type_of(node);
        }

        match node {
            Node::Nothing | Node::Integer(_) => 0,
            Node::Flag(value) => {
                let word = if *value { 1 } else { 0 };
                if r#type.kind() == TypeKind::Any { Self::r#box(f, word, BytecodeTypeKind::I1) } else { word }
            }
            Node::Number { value, .. } => match r#type.kind() {
                TypeKind::Int | TypeKind::Long => IntegerConversion::from_real(*value) as u64,
                TypeKind::Double => value.to_bits(),
                _ => match Self::type_of(node).kind() {
                    TypeKind::Int => Self::r#box(f, IntegerConversion::from_real(*value) as u64, BytecodeTypeKind::I32),
                    TypeKind::Long => Self::r#box(f, IntegerConversion::from_real(*value) as u64, BytecodeTypeKind::I64),
                    _ => Self::r#box(f, value.to_bits(), BytecodeTypeKind::F64),
                },
            },
            Node::Text(value) => ForgeStrings::copy_host_units(f, value) as u64,
            Node::Items(items) => {
                let element = r#type.as_array().expect("an array's type").element();
                let array = Self::new_array(f, &element, items.len() as i64);
                ForgeTemporaries::hold(array);
                for (i, item) in items.iter().enumerate() {
                    Self::store_item(array, i as i64, Self::make(f, item, &element));
                }

                ForgeTemporaries::release(1);
                array as u64
            }
            Node::Fields(fields) => {
                let shape = r#type.as_aggregate().expect("an object's type").definition();
                let id = ForgeTypes::id(&shape);
                let plan = ForgeJSONPlans::of(id);
                let made = Sweeper::allocate(f, 1 + plan.words as i64, Sweeper::header(Sweeper::KIND_OBJECT, id as u64));
                ForgeTemporaries::hold(made);
                // Even large records need no lookup table when their order matches the plan.
                let mut places: Option<HashMap<&[u16], usize>> = None;
                for (at, field) in plan.fields.iter().enumerate() {
                    // Most often where the type has it: the type was made of keys in this order
                    let value = match fields.get(at) {
                        Some(given) if given.0 == field.units => &given.1,
                        _ if fields.len() < FEW_KEYS => fields.iter().find(|p| p.0 == field.units).map_or(&Node::Nothing, |p| &p.1),
                        _ => {
                            let index = places.get_or_insert_with(|| fields.iter().enumerate().map(|(i, p)| (&p.0[..], i)).collect());
                            index.get(&field.units[..]).map_or(&Node::Nothing, |&i| &fields[i].1)
                        }
                    };
                    ForgeCells::write(made, field.place, Self::make(f, value, &field.declared));
                }

                ForgeTemporaries::release(1);
                made as u64
            }
        }
    }

    pub(crate) unsafe fn r#box(f: *mut u64, word: u64, kind: BytecodeTypeKind) -> u64 {
        let r#box = Sweeper::allocate(f, 2, Sweeper::header(Sweeper::KIND_BOX, ForgeCasts::tag(kind) as u32 as u64));
        *r#box.add(1) = word;
        r#box as u64
    }

    // An array of this element type, as `new T[length]` makes it
    pub(crate) unsafe fn new_array(f: *mut u64, element: &ASLType, length: i64) -> *mut u64 {
        if let Some(held) = Layout::struct_of(Some(element)) {
            return ForgeStructs::make_array(f, length, ForgeArrays::info(element), ForgeTypes::id(&held));
        }

        let kind = BytecodeType::of(Some(element)).kind;
        let size: i64 = match kind {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => 1,
            BytecodeTypeKind::I32 | BytecodeTypeKind::F32 => 4,
            _ => 8,
        };
        let info = ForgeArrays::info(element);
        let array = Sweeper::allocate(f, 2 + ((length * size) + 7) / 8, Sweeper::header(Sweeper::KIND_ARRAY, info));
        *array.add(1) = length as u64;
        array
    }

    unsafe fn store_item(array: *mut u64, index: i64, word: u64) {
        let data = array.add(2) as *mut u8;
        match ForgeDynamic::item_kind(array) {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => ByteElement::store(data, index, word),
            BytecodeTypeKind::I32 => IntElement::store(data, index, word),
            BytecodeTypeKind::F32 => SingleElement::store(data, index, word),
            _ => LongElement::store(data, index, word),
        }
    }

    // An item's word; a struct in the array's own words (BytecodeTypeKind::Struct) as a pointer to it there
    unsafe fn load_item(array: *mut u64, index: i64, kind: BytecodeTypeKind) -> u64 {
        if kind == BytecodeTypeKind::Struct {
            return ForgeArrays::place(array, index) as u64;
        }

        let data = array.add(2) as *mut u8;
        match kind {
            BytecodeTypeKind::I1 | BytecodeTypeKind::I8 => ByteElement::load(data, index),
            BytecodeTypeKind::I32 => IntElement::load(data, index),
            BytecodeTypeKind::F32 => SingleElement::load(data, index),
            _ => LongElement::load(data, index),
        }
    }

    unsafe fn indent_of(space: *mut u64) -> String {
        if space.is_null() {
            return String::new();
        }
        if Sweeper::kind_of(*space) == Sweeper::KIND_STRING {
            let given = ForgeStrings::span(space);
            return String::from_utf16_lossy(&given[..given.len().min(10)]);
        }

        if Sweeper::kind_of(*space) != Sweeper::KIND_BOX {
            return String::new();
        }
        let value = ForgeCasts::value_of(space);
        let number = if let Some(v) = value.downcast_ref::<i32>() {
            *v as f64
        } else if let Some(v) = value.downcast_ref::<i64>() {
            *v as f64
        } else if let Some(v) = value.downcast_ref::<f64>() {
            *v
        } else if let Some(v) = value.downcast_ref::<f32>() {
            *v as f64
        } else {
            return String::new();
        };
        " ".repeat(IntegerConversion::from_real(number.clamp(0.0, 10.0)) as usize)
    }

    /// A word written as JSON: nothing for what JSON can't say (a function), None when it can't be written (a circle).
    pub(crate) unsafe fn written(word: u64, kind: BytecodeTypeKind, r#type: Option<&ASLType>) -> Option<Vec<u16>> {
        let mut writer = Writer::new(String::new());
        let said = writer.word(word, kind, r#type, 0);
        if writer.fault().is_some() {
            return None;
        }
        Some(if said { writer.text } else { Vec::new() })
    }

    // The C# `Same(a, b, depth)` (Rust has no overloads: `same` is the handler)
    pub(crate) unsafe fn same_values(a: *mut u64, b: *mut u64, depth: i32) -> bool {
        if a == b {
            return true;
        }
        if a.is_null() || b.is_null() || depth > Self::DEEPEST {
            return false;
        }
        let kind = Sweeper::kind_of(*a);
        if kind != Sweeper::kind_of(*b) {
            return false;
        }
        match kind {
            Sweeper::KIND_STRING => ForgeStrings::span(a) == ForgeStrings::span(b),
            Sweeper::KIND_BOX => {
                if (*a & 0xFFFFFFFF) == (*b & 0xFFFFFFFF) {
                    *a.add(1) == *b.add(1)
                } else {
                    host_equals(&ForgeCasts::value_of(a), &ForgeCasts::value_of(b))
                }
            }
            Sweeper::KIND_ARRAY => {
                if *a.add(1) != *b.add(1) {
                    return false;
                }
                let items = ForgeDynamic::item_kind(a);
                if items != ForgeDynamic::item_kind(b) {
                    return false;
                }
                if items == BytecodeTypeKind::Struct {
                    let held = ForgeArrays::struct_of(*a);
                    return held == ForgeArrays::struct_of(*b)
                        && (0..*a.add(1) as i64).all(|i| Self::same_words(ForgeArrays::place(a, i), ForgeArrays::place(b, i), held, depth + 1));
                }

                for i in 0..(*a.add(1) as i64) {
                    let (x, y) = (Self::load_item(a, i, items), Self::load_item(b, i, items));
                    let differ = if items == BytecodeTypeKind::Ptr {
                        !Self::same_values(x as *mut u64, y as *mut u64, depth + 1)
                    } else {
                        x != y
                    };
                    if differ {
                        return false;
                    }
                }

                true
            }
            Sweeper::KIND_OBJECT => {
                let id = (*a & 0xFFFFFFFF) as i32;
                if id == 0 || id != (*b & 0xFFFFFFFF) as i32 || !ForgeTypes::type_of(id).is_shape() {
                    return false;
                }
                Self::same_words(a, b, id, depth + 1)
            }
            _ => false,
        }
    }

    // The fields of two objects (or plain structs) of a class: references by what they hold
    unsafe fn same_words(a: *mut u64, b: *mut u64, id: i32, depth: i32) -> bool {
        let info = ForgeTypes::infos().add(id as usize);
        let mut reference = 0;
        let words = (*info).bytes as usize / 8;
        for word in 1..=words {
            let is_reference = reference < (*info).reference_count && *(*info).reference_words.add(reference as usize) == word as i32;
            let (x, y) = (a.add(word).read_unaligned(), b.add(word).read_unaligned());
            if is_reference {
                reference += 1;
                if !Self::same_values(x as *mut u64, y as *mut u64, depth) {
                    return false;
                }
            } else if x != y {
                return false;
            }
        }

        // What is left of a struct that does not end at a whole word
        (8 * (words + 1)..8 + (*info).bytes as usize).all(|at| *(a as *const u8).add(at) == *(b as *const u8).add(at))
    }

    // A word of one kind made a place of another type: null, or what it holds that does not fit
    unsafe fn fit(f: *mut u64, word: u64, kind: BytecodeTypeKind, wanted: &ASLType, wanted_kind: BytecodeTypeKind, result: &mut u64) -> Option<String> {
        let mut word = word;
        *result = word;

        // A number held as itself goes where a number of another kind is wanted, or into a box
        if kind != BytecodeTypeKind::Ptr {
            let mut unused: Option<ASLType> = None;
            if wanted_kind == BytecodeTypeKind::Ptr && wanted.kind() != TypeKind::Any && !ForgeDynamic::holds_boxed_number(wanted, &mut unused) {
                return Some("a number".to_string());
            }

            word = Self::r#box(f, word, kind);
            if wanted_kind == BytecodeTypeKind::Ptr && wanted.kind() == TypeKind::Any {
                *result = word;
                return None;
            }
        }

        let value = word as *mut u64;
        if wanted_kind != BytecodeTypeKind::Ptr {
            let Some(fitted) = ForgeDynamic::fit_number(value, wanted_kind, wanted.kind() == TypeKind::Char) else {
                return Some(ForgeDynamic::describe(value).to_string());
            };
            *result = fitted;
            return None;
        }

        if value.is_null() || wanted.kind() == TypeKind::Any {
            *result = word;
            return None;
        }

        // `level?: int` given a number: a box of an int (a JSON number is a double)
        let mut element: Option<ASLType> = None;
        if ForgeDynamic::holds_boxed_number(wanted, &mut element) {
            let element = element.expect("a nullable's element");
            let Some(boxed) = ForgeDynamic::fit_nullable(f, value, &element) else {
                return Some(ForgeDynamic::describe(value).to_string());
            };
            *result = boxed;
            return None;
        }

        let value_kind = Sweeper::kind_of(*value);
        if wanted.kind() == TypeKind::String {
            return if value_kind == Sweeper::KIND_STRING { None } else { Some(ForgeDynamic::describe(value).to_string()) };
        }
        if let Some(nullable) = wanted.as_nullable() {
            let element = nullable.element();
            return Self::fit(f, word, BytecodeTypeKind::Ptr, &element, BytecodeType::of(Some(&element)).kind, result);
        }
        if let Some(array) = wanted.as_array() {
            if value_kind != Sweeper::KIND_ARRAY {
                return Some(ForgeDynamic::describe(value).to_string());
            }
            let item_kind = ForgeDynamic::item_kind(value);
            let element = array.element();
            let wanted_item = BytecodeType::of(Some(&element)).kind;

            // Its items as they are, when they are already what is wanted
            if *value as u32 == ForgeArrays::info(&element) as u32
                || item_kind == wanted_item
                    && (!matches!(item_kind, BytecodeTypeKind::Ptr | BytecodeTypeKind::Struct) || element.kind() == TypeKind::Any)
            {
                return None;
            }

            let length = *value.add(1) as i64;
            ForgeTemporaries::hold(value);
            let made = Self::new_array(f, &element, length);
            ForgeTemporaries::hold(made);
            let mut wrong: Option<String> = None;
            let mut i = 0;
            while i < length && wrong.is_none() {
                let mut item = 0u64;
                let (given, given_kind) = if item_kind == BytecodeTypeKind::Struct {
                    (ForgeStructs::read_element(f, value, i) as u64, BytecodeTypeKind::Ptr)
                } else {
                    (Self::load_item(value, i, item_kind), item_kind)
                };
                wrong = Self::fit(f, given, given_kind, &element, wanted_item, &mut item);
                if wrong.is_none() {
                    Self::store_item(made, i, item);
                }
                i += 1;
            }

            ForgeTemporaries::release(2);
            *result = made as u64;
            return wrong.map(|wrong| "an item that is ".to_string() + &wrong);
        }
        if let Some(aggregate) = wanted.as_aggregate() {
            let mut definition = aggregate.definition();

            // `Box<int>` is its own class, its `T` an int: the one made with these arguments
            if !aggregate.type_arguments().is_empty() {
                if let Some(made) = ForgeTypes::instantiation(&definition, aggregate.type_arguments()) {
                    definition = made;
                }
            }

            let id = *value & 0xFFFFFFFF;
            if (value_kind == Sweeper::KIND_OBJECT || value_kind == Sweeper::KIND_DELEGATE) && id > 0 && id < ForgeCasts::BOX_TAG as u64 {
                let r#type = ForgeTypes::type_of(id as i32);
                if RuntimeRules::derives(Some(&r#type), &definition) {
                    return None;
                }
                if definition.is_shape() && r#type.is_shape() {
                    let mut fault: Option<String> = None;
                    let reshaped = Self::reshape(f, value, &definition, &mut fault);
                    *result = reshaped as u64;
                    return fault.map(|fault| "one where ".to_string() + &fault);
                }
            }

            return Some(ForgeDynamic::describe(value).to_string());
        }

        None
    }
}

// A layout's fields with their indices, in index order (the C# walks the Dictionary in the order it was filled: the
// fields' own, which is their index order)
fn by_index(indices: &HashMap<FieldSymbol, i32>) -> Vec<(FieldSymbol, i32)> {
    let mut all: Vec<(FieldSymbol, i32)> = indices.iter().map(|(field, &index)| (field.clone(), index)).collect();
    all.sort_by_key(|p| p.1);
    all
}

fn is_ascii_digit(c: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&c)
}

fn starts_with(text: &[u16], at: usize, word: &str) -> bool {
    let word: Vec<u16> = word.encode_utf16().collect();
    text.len() >= at + word.len() && text[at..at + word.len()] == word[..]
}

// `int.TryParse(span, NumberStyles.HexNumber, invariant)`: hex digits, white space around them allowed
fn hex_number(text: &[u16]) -> Option<u32> {
    let is_white = |c: &u16| matches!(*c, 0x09..=0x0D | 0x20);
    let start = text.iter().position(|c| !is_white(c))?;
    let end = text.iter().rposition(|c| !is_white(c))? + 1;
    let mut value: u32 = 0;
    for &c in &text[start..end] {
        let digit = char::from_u32(c as u32)?.to_digit(16)?;
        value = value * 16 + digit;
    }
    Some(value)
}

// `object.Equals` of two boxed host values: the same type and the same value (a double's NaN equals NaN, as .NET's)
fn host_equals(a: &HostObject, b: &HostObject) -> bool {
    fn same<T: PartialEq + 'static>(a: &dyn Any, b: &dyn Any) -> Option<bool> {
        Some(a.downcast_ref::<T>()? == b.downcast_ref::<T>()?)
    }
    let (a, b): (&dyn Any, &dyn Any) = (a.as_ref(), b.as_ref());
    if let (Some(x), Some(y)) = (a.downcast_ref::<f64>(), b.downcast_ref::<f64>()) {
        return x == y || (x.is_nan() && y.is_nan());
    }
    if let (Some(x), Some(y)) = (a.downcast_ref::<f32>(), b.downcast_ref::<f32>()) {
        return x == y || (x.is_nan() && y.is_nan());
    }
    same::<bool>(a, b)
        .or_else(|| same::<u8>(a, b))
        .or_else(|| same::<i32>(a, b))
        .or_else(|| same::<i64>(a, b))
        .or_else(|| same::<String>(a, b))
        .unwrap_or(false)
}

// A host object's `ToString()`: Rust's `dyn Any` has none, so the values a box or a host commonly holds are written as
// .NET writes them, anything else as "foreign"
fn host_text(target: &HostObject) -> String {
    let target: &dyn Any = target.as_ref();
    if let Some(shown) = crate::runtime::foreign::Foreign::shown(target) {
        return shown;
    }
    if let Some(v) = target.downcast_ref::<String>() {
        return v.clone();
    }
    if let Some(v) = target.downcast_ref::<bool>() {
        return if *v { "True".to_string() } else { "False".to_string() };
    }
    if let Some(v) = target.downcast_ref::<i32>() {
        return v.to_string();
    }
    if let Some(v) = target.downcast_ref::<i64>() {
        return v.to_string();
    }
    if let Some(v) = target.downcast_ref::<f64>() {
        return RuntimeRules::text_of_real(*v);
    }
    if let Some(v) = target.downcast_ref::<f32>() {
        return RuntimeRules::text_of_single(*v);
    }
    "foreign".to_string()
}

// A document as read, before it is made into objects: what JSON and TOML read into and write from (the C# abstract class
// `Node` and its subclasses `Nothing`, `Flag`, `Number`, `Integer`, `Text`, `Items` and `Fields`); text is the script's
// own UTF-16
pub(crate) enum Node {
    Nothing,
    Flag(bool),
    Number { value: f64, whole: bool },
    // A whole number held exactly: a long's every value, where a double holds only those up to 2^53
    Integer(i64),
    Text(Vec<u16>),
    Items(Vec<Node>),
    Fields(Vec<(Vec<u16>, Node)>),
}

// The C# `Malformed` exception: why a text is not JSON
struct Malformed {
    message: String,
}

impl Malformed {
    fn new(message: String) -> Malformed {
        Malformed { message }
    }
}

struct Writer {
    // What is being written now, outermost first: met again inside itself, it is a circle
    _open: Vec<usize>,
    text: Vec<u16>,
    indent: String,
    keys: Option<HashSet<String>>,
    fault: Option<String>,
}

impl Writer {
    // `Text`: what it wrote, UTF-16 as the script's text is
    fn text(&self) -> &Vec<u16> {
        &self.text
    }

    fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    fn set_keys(&mut self, keys: Option<HashSet<String>>) {
        self.keys = keys;
    }

    // `new Writer { Indent = indent }`
    fn new(indent: String) -> Writer {
        Writer { _open: Vec::new(), text: Vec::with_capacity(128), indent, keys: None, fault: None }
    }

    fn append(&mut self, text: &str) {
        if text.is_ascii() {
            self.text.extend(text.bytes().map(|b| b as u16));
        } else {
            self.text.extend(text.encode_utf16());
        }
    }

    // A reference written; false when it is nothing JSON can say (a function)
    unsafe fn value(&mut self, value: *mut u64, depth: i32) -> bool {
        if self.fault.is_some() {
            return true;
        }
        if value.is_null() {
            self.append("null");
            return true;
        }

        match Sweeper::kind_of(*value) {
            Sweeper::KIND_STRING => {
                self.quote(ForgeStrings::span(value));
                true
            }
            Sweeper::KIND_BOX => {
                let info = (*value & 0xFFFFFFFF) as u32;
                if info == ForgeCasts::CHAR_TAG as u32 {
                    let text: Vec<u16> = ForgeCasts::char_text(*value.add(1)).encode_utf16().collect();
                    self.quote(&text);
                    return true;
                }
                if (info & ForgeCasts::BOX_TAG) != ForgeCasts::BOX_TAG {
                    whole(&mut self.text, *value.add(1) as i64);
                    return true;
                }

                self.word(*value.add(1), ForgeCasts::kind_of_tag(info).unwrap_or(BytecodeTypeKind::Struct), None, depth)
            }
            Sweeper::KIND_DELEGATE => false,
            Sweeper::KIND_ARRAY => self.open(value, depth) && self.array(value, depth),
            Sweeper::KIND_OBJECT => self.open(value, depth) && self.object(value, depth),
            _ => {
                self.append("null");
                true
            }
        }
    }

    // A field's or an item's word, by the kind it is held as
    unsafe fn word(&mut self, word: u64, kind: BytecodeTypeKind, r#type: Option<&ASLType>, depth: i32) -> bool {
        match kind {
            BytecodeTypeKind::Ptr => self.value(word as *mut u64, depth),

            // In its owner's words: only its type says what it is, and nothing in it can hold it
            BytecodeTypeKind::Struct => {
                if depth >= ForgeJSONObjects::DEEPEST {
                    self.fault = Some(format!("JSON.stringify went deeper than {}", ForgeJSONObjects::DEEPEST));
                } else {
                    let held = Layout::struct_of(r#type).expect("a struct's class");
                    self.fields(word as *mut u64, &ForgeJSONPlans::of(ForgeTypes::id(&held)), depth, false);
                }

                true
            }
            BytecodeTypeKind::I1 => {
                self.append(if word != 0 { "true" } else { "false" });
                true
            }
            BytecodeTypeKind::F32 | BytecodeTypeKind::F64 => {
                let real = f64::from_bits(word);
                if short_real(&mut self.text, real) {
                    return true;
                }

                // A negative zero is 0, and what JSON has no number for is null
                let written = if real == 0.0 {
                    "0".to_string()
                } else if real.is_finite() {
                    round_trip_invariant(real).replace('E', "e")
                } else {
                    "null".to_string()
                };
                self.append(&written);
                true
            }
            _ => {
                // A char is text
                if r#type.is_some_and(|t| t.kind() == TypeKind::Char) {
                    let text: Vec<u16> = ForgeCasts::char_text(word).encode_utf16().collect();
                    self.quote(&text);
                } else {
                    whole(&mut self.text, word as i64);
                }

                true
            }
        }
    }

    fn open(&mut self, value: *mut u64, depth: i32) -> bool {
        if depth >= ForgeJSONObjects::DEEPEST {
            self.fault = Some(format!("JSON.stringify went deeper than {}", ForgeJSONObjects::DEEPEST));
            return true;
        }

        if self._open.contains(&(value as usize)) {
            self.fault = Some("Converting circular structure to JSON".to_string());
            return true;
        }

        true
    }

    unsafe fn array(&mut self, array: *mut u64, depth: i32) -> bool {
        if self.fault.is_some() {
            return true;
        }
        self._open.push(array as usize);
        self.items(array, *array.add(1) as i64, depth);
        self._open.pop();
        true
    }

    unsafe fn object(&mut self, value: *mut u64, depth: i32) -> bool {
        if self.fault.is_some() {
            return true;
        }
        let id = (*value & 0xFFFFFFFF) as i32;
        if id == 0 {
            self.append("{}");
            return true;
        }

        let plan = ForgeJSONPlans::of(id);
        self._open.push(value as usize);

        // A List is the array of what it holds
        if let Some((items, count)) = plan.list {
            let array = *value.add(items) as *mut u64;
            let length = if array.is_null() { 0 } else { *value.add(count) as i64 };
            self.items(array, length, depth);
            self._open.pop();
            return true;
        }

        self.fields(value, &plan, depth, true);
        self._open.pop();
        true
    }

    // An object's fields, then what was added to it; a struct in its owner's words has only fields
    unsafe fn fields(&mut self, value: *mut u64, plan: &JsonPlan, depth: i32, is_object: bool) {
        self.append("{");
        let mut first = true;
        for field in plan.fields.iter() {
            if self.fault.is_some() {
                break;
            }
            if self.keys.as_ref().is_some_and(|keys| !keys.contains(&field.name)) {
                continue;
            }
            let kind = field.kind;
            let word = if kind == BytecodeTypeKind::Struct { ForgeCells::inside(value, field.place) as u64 } else { ForgeCells::read(value, field.place) };

            // Left out: an optional field not given, and a function
            if kind == BytecodeTypeKind::Ptr
                && ((word == 0 && field.optional) || (word != 0 && Sweeper::kind_of(*(word as *mut u64)) == Sweeper::KIND_DELEGATE))
            {
                continue;
            }

            self.append(if first { "" } else { "," });
            first = false;
            self.line(depth + 1);
            self.text.extend_from_slice(&field.quoted);
            self.append(if !self.indent.is_empty() { ": " } else { ":" });
            self.word(word, kind, Some(&field.r#type), depth + 1);
        }

        let pairs = if is_object { ForgeProperties::pairs(value) } else { &[] };
        let mut i = 0;
        while i < pairs.len() && pairs[i] != 0 && self.fault.is_none() {
            let name = ForgeStrings::span(pairs[i] as *mut u64);
            if self.keys.as_ref().is_some_and(|keys| !keys.contains(&String::from_utf16_lossy(name))) {
                i += 2;
                continue;
            }
            let held = pairs[i + 1] as *mut u64;
            if !held.is_null() && Sweeper::kind_of(*held) == Sweeper::KIND_DELEGATE {
                i += 2;
                continue;
            }
            self.append(if first { "" } else { "," });
            first = false;
            self.line(depth + 1);
            self.quote(name);
            self.append(if !self.indent.is_empty() { ": " } else { ":" });
            self.value(held, depth + 1);
            i += 2;
        }

        if !first {
            self.line(depth);
        }
        self.append("}");
    }

    unsafe fn items(&mut self, array: *mut u64, length: i64, depth: i32) {
        self.text.push(b'[' as u16);
        if length > 0 {
            let element = ForgeArrays::element(array);
            let kind = ForgeDynamic::item_kind(array);
            for i in 0..length {
                if self.fault.is_some() {
                    break;
                }
                if i > 0 {
                    self.text.push(b',' as u16);
                }
                self.line(depth + 1);
                if !self.word(ForgeJSONObjects::load_item(array, i, kind), kind, Some(&element), depth + 1) {
                    self.append("null");
                }
            }
            self.line(depth);
        }
        self.text.push(b']' as u16);
    }

    fn line(&mut self, depth: i32) {
        if self.indent.is_empty() {
            return;
        }
        self.text.push(b'\n' as u16);
        for _ in 0..depth {
            self.text.extend(self.indent.encode_utf16());
        }
    }

    fn quote(&mut self, value: &[u16]) {
        quote(&mut self.text, value);
    }
}
