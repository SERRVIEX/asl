//! What JSON keeps of a class, worked out once for each instead of for every object written or read: its fields in
//! their order with their names as JSON writes them, and the object type each set of keys makes.

// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::forge_types::ForgeTypes;
use crate::runtime::runtime_layout::RuntimeLayout;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::TypeSymbol;

/// A field of a class, as JSON sees it.
pub(crate) struct JsonField {
    pub name: String,
    pub units: Vec<u16>,

    /// Its name quoted, as it is written before its value.
    pub quoted: Vec<u16>,

    /// The word of the object it is at.
    pub place: i32,

    /// What its word is held as; a struct, when it is one in the object's own words.
    pub kind: BytecodeTypeKind,
    pub r#type: ASLType,

    /// The type as it was declared: what a parsed value is made for.
    pub declared: ASLType,
    pub optional: bool,
}

/// A class, as JSON sees it.
pub(crate) struct JsonPlan {
    pub fields: Vec<JsonField>,
    pub words: usize,

    /// The words of a List's fields that hold its items and how many there are: it is written as an array.
    pub list: Option<(usize, usize)>,
}

type Keys = Vec<(Vec<u16>, ASLType)>;

struct Statics {
    plans: HashMap<i32, Rc<JsonPlan>>,
    shapes: HashMap<u64, Vec<(Keys, ASLType)>>,
    count: usize,
}

static STATICS: ForgeGlobal<Statics> = ForgeGlobal::new(|| Statics { plans: HashMap::new(), shapes: HashMap::new(), count: 0 });

// How many sets of keys are remembered before they are let go of and met anew
const MOST_SHAPES: usize = 4096;

/// The plans, and the object types parsing made.
pub(crate) struct ForgeJSONPlans;

impl ForgeJSONPlans {
    /// Forgets the classes' plans: a script is gone, and its classes' numbers are free for others.
    pub fn forget() {
        unsafe { (*STATICS.get()).plans.clear() }
    }

    /// Drops the key lookup when a generated type has been reclaimed.
    pub unsafe fn forget_shapes() {
        (*STATICS.get()).shapes.clear();
        (*STATICS.get()).count = 0;
    }

    /// A class's plan, by its number.
    pub unsafe fn of(id: i32) -> Rc<JsonPlan> {
        if let Some(plan) = (*STATICS.get()).plans.get(&id) {
            return plan.clone();
        }
        let plan = Rc::new(Self::plan(&ForgeTypes::type_of(id)));
        (*STATICS.get()).plans.insert(id, plan.clone());
        plan
    }

    fn plan(r#type: &TypeSymbol) -> JsonPlan {
        let layout = RuntimeLayout::of(r#type);
        let mut all: Vec<_> = layout.indices().iter().map(|(field, &index)| (field.clone(), index as usize)).collect();
        all.sort_by_key(|p| p.1);
        let fields: Vec<JsonField> = all
            .into_iter()
            .map(|(field, index)| {
                let held = ForgeDynamic::resolved(&field.r#type(), r#type);
                let kind = if layout.inline()[index] {
                    BytecodeTypeKind::Struct
                } else if layout.references()[index] || layout.struct_fields()[index].is_some() {
                    BytecodeTypeKind::Ptr
                } else {
                    BytecodeType::of(Some(&held)).kind
                };
                let units: Vec<u16> = field.name().encode_utf16().collect();
                let mut quoted = Vec::new();
                quote(&mut quoted, &units);
                JsonField {
                    name: field.name().to_string(),
                    units,
                    quoted,
                    place: layout.places()[index],
                    kind,
                    r#type: held,
                    declared: field.r#type(),
                    optional: field.is_optional(),
                }
            })
            .collect();

        let is_list = r#type.instantiated_from().unwrap_or_else(|| r#type.clone()).qualified_name() == "System.Collections.List";
        let at = |name: &str| fields.iter().find(|f| f.name == name).map(|f| ForgeCells::offset_of(f.place) as usize / 8);
        let list = if is_list { at("items").zip(at("_count")) } else { None };
        JsonPlan { fields, words: ForgeCells::words_of(layout.bytes()) as usize, list }
    }

    /// The object type with these keys in this order, if it was made before.
    pub unsafe fn known_shape(keys: &[(&[u16], ASLType)]) -> Option<ASLType> {
        let alike = (*STATICS.get()).shapes.get(&Self::hash(keys))?;
        alike.iter().find(|(known, _)| {
            known.len() == keys.len() && known.iter().zip(keys).all(|((n, t), (name, ty))| n.as_slice() == *name && t == ty)
        }).map(|(_, shape)| shape.clone())
    }

    /// Remembers the object type these keys make.
    pub unsafe fn keep_shape(keys: &[(&[u16], ASLType)], shape: ASLType) {
        let statics = &mut *STATICS.get();
        if statics.count >= MOST_SHAPES {
            statics.shapes.clear();
            statics.count = 0;
        }
        statics.count += 1;
        let owned = keys.iter().map(|(name, ty)| (name.to_vec(), ty.clone())).collect();
        statics.shapes.entry(Self::hash(keys)).or_default().push((owned, shape));
    }

    fn hash(keys: &[(&[u16], ASLType)]) -> u64 {
        let mut hasher = DefaultHasher::new();
        keys.hash(&mut hasher);
        hasher.finish()
    }
}

/// Text as JSON writes it, in its quotes.
pub(crate) fn quote(into: &mut Vec<u16>, value: &[u16]) {
    into.push(b'"' as u16);
    let mut rest = value;
    while let Some(at) = rest.iter().position(|&c| c < 0x20 || c == 0x22 || c == 0x5C) {
        into.extend_from_slice(&rest[..at]);
        let escape = match rest[at] {
            0x22 => "\\\"",
            0x5C => "\\\\",
            0x0A => "\\n",
            0x0D => "\\r",
            0x09 => "\\t",
            0x08 => "\\b",
            0x0C => "\\f",
            c => &format!("\\u{c:04x}"),
        };
        into.extend(escape.bytes().map(|b| b as u16));
        rest = &rest[at + 1..];
    }
    into.extend_from_slice(rest);
    into.push(b'"' as u16);
}

/// A whole number's digits.
pub(crate) fn whole(into: &mut Vec<u16>, value: i64) {
    let mut digits = [0u16; 20];
    let mut at = digits.len();
    let mut left = value.unsigned_abs();
    loop {
        at -= 1;
        digits[at] = b'0' as u16 + (left % 10) as u16;
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if value < 0 {
        into.push(b'-' as u16);
    }
    into.extend_from_slice(&digits[at..]);
}

/// A real with at most three decimals, as most are; false, and nothing written, for any other.
///
/// Fifteen digits or fewer name one double each, so the digits that give it back are the shortest there are.
pub(crate) fn short_real(into: &mut Vec<u16>, value: f64) -> bool {
    let thousandths = value * 1000.0;
    if !(thousandths.abs() < 1e15) || thousandths != thousandths.trunc() || thousandths / 1000.0 != value {
        return false;
    }
    let thousandths = thousandths as i64;
    if thousandths < 0 {
        into.push(b'-' as u16);
    }
    let thousandths = thousandths.abs();
    whole(into, thousandths / 1000);
    let part = thousandths % 1000;
    if part != 0 {
        let digits = [part / 100, part / 10 % 10, part % 10];
        let count = if digits[2] != 0 { 3 } else if digits[1] != 0 { 2 } else { 1 };
        into.push(b'.' as u16);
        into.extend(digits[..count].iter().map(|&d| b'0' as u16 + d as u16));
    }
    true
}
