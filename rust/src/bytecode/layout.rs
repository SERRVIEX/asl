use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::rc::Rc;

use crate::semantics::owned::Owned;
use crate::semantics::r#type::{ASLType, TypeKind};
use crate::semantics::symbol::{AggregateKind, FieldSymbol, TypeSymbol};

/// Where one field sits inside an object.
///
/// * `offset`: Its byte offset from the start.
/// * `width`: How many bytes it occupies, or 0 for a nested struct whose own layout says.
/// * `is_reference`: Whether the collector must follow it.
/// * `is_float`: Whether four bytes there are a `float` rather than an `int`. The bits do not say
///   which, and reading one as the other is a number that means nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FieldPlacement {
    /// Its byte offset from the start.
    pub offset: i32,

    /// How many bytes it occupies, or 0 for a nested struct whose own layout says.
    pub width: i32,

    /// Whether the collector must follow it.
    pub is_reference: bool,

    /// Whether four bytes there are a `float` rather than an `int`.
    pub is_float: bool,
}

impl FieldPlacement {
    /// Creates a placement.
    pub fn new(offset: i32, width: i32, is_reference: bool, is_float: bool) -> FieldPlacement {
        FieldPlacement { offset, width, is_reference, is_float }
    }
}

/// Where a type's fields live.
///
/// Every field used to cost eight bytes whatever it held, so four booleans cost thirty-two where they
/// should cost four. This is what a field costs when the compiler decides the layout rather than the
/// container: a width per type, packed widest-first so nothing is left with a hole in front of it.
#[derive(Debug, Clone, Default)]
pub struct TypeLayout {
    /// Where each field sits.
    pub fields: HashMap<FieldSymbol, FieldPlacement>,

    /// The byte offsets the collector traces.
    ///
    /// Gathered once, so a scan is a walk over a short list rather than a test per field.
    pub reference_offsets: Vec<i32>,

    /// How many bytes an instance takes.
    pub size: i32,
}

/// Where one static field sits.
///
/// * `at`: A byte offset into the data block, or a slot index into the reference block.
/// * `width`: How many bytes it occupies.
/// * `is_reference`: Whether it lives in the reference block.
/// * `is_float`: Whether four bytes there are a float.
/// * `boxed`: The struct this static holds, whose box occupies its reference slot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct StaticPlacement {
    /// A byte offset into the data block, or a slot index into the reference block.
    pub at: i32,

    /// How many bytes it occupies.
    pub width: i32,

    /// Whether it lives in the reference block.
    pub is_reference: bool,

    /// Whether four bytes there are a float.
    pub is_float: bool,

    /// The struct this static holds, whose box occupies its reference slot.
    pub boxed: Option<TypeSymbol>,
}

impl StaticPlacement {
    /// Creates a placement (`boxed` is `None` by default).
    pub fn new(at: i32, width: i32, is_reference: bool, is_float: bool, boxed: Option<TypeSymbol>) -> StaticPlacement {
        StaticPlacement { at, width, is_reference, is_float, boxed }
    }
}

/// Where a type's static fields live.
///
/// Two blocks, split by whether the collector has to look at the thing at all: one holds machine
/// values and is never scanned, the other holds references and is scanned whole as a flat array with
/// no question asked per field. That split is the point — the decision "does this trace" is made once,
/// here, instead of on every field at every collection. Asking it late is how a `static bool`
/// comes to be followed as an address.
#[derive(Debug, Clone, Default)]
pub struct StaticLayout {
    /// Where each static sits.
    pub fields: HashMap<FieldSymbol, StaticPlacement>,

    /// Reference slots that hold a boxed struct, and the struct in each.
    pub boxes: Vec<(i32, TypeSymbol)>,

    /// How many bytes the data block takes.
    pub data_size: i32,

    /// How many slots the reference block takes.
    pub reference_count: i32,
}

thread_local! {
    static CACHE: RefCell<HashMap<TypeSymbol, Rc<TypeLayout>>> = RefCell::new(HashMap::new());
}

/// How types are laid out in memory.
pub struct Layout;

impl Layout {
    /// Whether the collector must follow a value of this type.
    ///
    /// Every aggregate except an enum and a struct, plus strings, arrays and `any`. Leaving one off
    /// this list leaves it out of every layout's reference offsets, so the collector never follows such a
    /// field and what it holds is freed while its owner still holds it.
    pub fn traces_as_reference(r#type: Option<&ASLType>) -> bool {
        let Some(r#type) = r#type else {
            return false;
        };

        match r#type.kind() {
            TypeKind::String | TypeKind::Any | TypeKind::Null | TypeKind::Array => return true,

            // `int?` is null or its value boxed: a reference, which `int` to `int?` boxes into and an
            // explicit `(int)` unboxes out of
            TypeKind::Nullable => return true,

            // A bare `T` reaches here only in a generic type's own layout, which nothing allocates: every
            // object is made from an instantiation, whose fields are substituted before they get here.
            TypeKind::TypeParameter => return false,
            _ => {}
        }

        // A class, an interface and a delegate are references. An enum is its backing value, and a
        // STRUCT is its fields stored where it sits — there is no object to follow, and what it holds
        // is traced through the layout of whatever contains it.
        match r#type.as_aggregate() {
            Some(aggregate) => {
                !matches!(aggregate.definition().aggregate_kind(), AggregateKind::Enum | AggregateKind::Struct)
            }
            None => false,
        }
    }

    /// How many bytes a value of this type occupies inside an object.
    ///
    /// A struct occupies its own layout, **inline** — that is what makes it a value type. A
    /// million three-component vectors in an array are twelve megabytes of triples rather than a
    /// million separate objects with a million headers. And a `float` IS four bytes: a float
    /// that computes at double precision is not a float, and the cost of pretending otherwise is a
    /// quarter of every mesh, particle system and transform buffer thrown away.
    pub fn width_of(r#type: Option<&ASLType>) -> i32 {
        if let Some(nested) = Self::struct_of(r#type) {
            return Self::of(&nested).size;
        }

        match r#type.map(|t| t.kind()) {
            None => 8,
            Some(TypeKind::Bool) | Some(TypeKind::Byte) => 1,
            Some(TypeKind::Char) | Some(TypeKind::Int) | Some(TypeKind::Float) => 4,
            _ => 8,
        }
    }

    /// The struct a type names, or nothing: the struct's declaration.
    pub fn struct_of(r#type: Option<&ASLType>) -> Option<TypeSymbol> {
        let aggregate = r#type?.as_aggregate()?;
        let definition = aggregate.definition();
        (definition.aggregate_kind() == AggregateKind::Struct).then_some(definition)
    }

    /// Whether a struct can live directly in an eight-byte value, with no heap object behind it:
    /// whether its bits ARE the value.
    ///
    /// Two conditions, and both are what make it safe rather than merely small: it fits in eight
    /// bytes, so the bits are the value; and it holds no references, so the collector never has to
    /// look inside one.
    pub fn is_scalar_struct(r#type: Option<&TypeSymbol>) -> bool {
        let Some(r#type) = r#type.filter(|t| t.aggregate_kind() == AggregateKind::Struct) else {
            return false;
        };

        // Walked directly rather than through the layout, because the layout asks this question when
        // it sizes a field and the two would call each other forever.
        let mut bytes = 0;
        let fields: Vec<FieldSymbol> = r#type.members_ref().iter().filter_map(|m| m.as_field().cloned()).collect();
        for field in fields {
            if field.is_static() {
                continue;
            }

            // A reference inside would have to be traced, and a value with no object has nothing to
            // trace it through.
            let field_type = field.r#type();
            if Self::traces_as_reference(Some(&field_type)) {
                return false;
            }

            bytes += Self::width_of(Some(&field_type));
            if bytes > 8 {
                return false;
            }
        }

        bytes > 0 && bytes <= 8
    }

    /// Lays out one type's instance fields.
    ///
    /// Base class first, so a base's offsets are valid through a derived instance — code compiled
    /// against the base would otherwise read the wrong bytes through a derived one. Within one class,
    /// widest first: place the eight-byte fields, then the four-byte ones, then the single bytes.
    /// Declaration order is not preserved and does not need to be, because nothing outside the
    /// runtime can observe where a field sits.
    pub fn of(r#type: &TypeSymbol) -> Rc<TypeLayout> {
        if let Some(cached) = CACHE.with(|cache| cache.borrow().get(r#type).cloned()) {
            return cached;
        }

        // Taken before it is worked out, as the C# caches the layout it is still filling: a type that
        // reached itself again would find this and stop
        CACHE.with(|cache| cache.borrow_mut().insert(r#type.clone(), Rc::new(TypeLayout::default())));
        let mut layout = TypeLayout::default();

        let mut chain: Vec<TypeSymbol> = Vec::new();
        let mut current = Some(r#type.clone());
        while let Some(at) = current {
            current = at.base_symbol();
            chain.push(at);
        }

        let mut next = 0;
        for link in chain.iter().rev() {
            next = Self::place(link, &mut layout, next);
        }

        // Rounded up to what the WIDEST member needs, so an array of these keeps every element
        // aligned — and no further. Rounding every struct to eight costs a three-float vector sixteen
        // bytes to hold twelve. a struct is aligned to its widest member.
        let mut alignment = 1;
        for placement in layout.fields.values() {
            let need = if placement.width == 0 { 8 } else { placement.width };
            alignment = alignment.max(need);
        }

        layout.size = (next + alignment - 1) / alignment * alignment;
        let layout = Rc::new(layout);
        CACHE.with(|cache| cache.borrow_mut().insert(r#type.clone(), layout.clone()));
        layout
    }

    /// Lays out one type's static fields.
    ///
    /// Statics are **not** inherited: they belong to the type that declared them, so this walks
    /// one type rather than a base chain. A struct static is boxed and its box goes in the reference
    /// block, so what it holds is traced by its own layout — the same code that traces every other
    /// object — rather than by a rule that exists only for statics.
    pub fn statics_of(r#type: &TypeSymbol) -> StaticLayout {
        let mut layout = StaticLayout::default();
        let declared: Vec<FieldSymbol> =
            r#type.members_ref().iter().filter_map(|m| m.as_field().cloned()).filter(|f| f.is_static()).collect();

        // References first, so the two blocks are filled in one pass and the widest-first packing
        // below has only machine values left to sort.
        for field in &declared {
            let field_type = field.r#type();
            let nested = Self::struct_of(Some(&field_type));
            if nested.is_none() && !Self::traces_as_reference(Some(&field_type)) {
                continue;
            }

            let slot = layout.reference_count;
            layout.reference_count += 1;
            layout.fields.insert(field.clone(), StaticPlacement::new(slot, 8, true, false, nested.clone()));
            if let Some(nested) = nested {
                layout.boxes.push((slot, nested));
            }
        }

        let mut plain: Vec<FieldSymbol> = declared.iter().filter(|f| !layout.fields.contains_key(f)).cloned().collect();
        plain.sort_by_key(|f| Reverse(Self::width_of_field(f)));

        let mut next = 0;
        for field in plain {
            let field_type = field.r#type();
            let width = Self::width_of(Some(&field_type));
            let align = if width > 8 { 8 } else { width.max(1) };
            next = (next + align - 1) / align * align;

            let is_float = field_type.kind() == TypeKind::Float;
            layout.fields.insert(field, StaticPlacement::new(next, width.min(8), false, is_float, None));
            next += width;
        }

        layout.data_size = next;
        layout
    }

    /// Forgets every cached layout.
    ///
    /// For a second compilation in one process, whose symbols are different objects.
    pub fn clear() {
        CACHE.with(|cache| cache.borrow_mut().clear());
    }

    /// Forgets the layouts of a script's classes, once the script is gone.
    pub fn forget(owned: &Owned) {
        CACHE.with(|cache| cache.borrow_mut().retain(|r#type, _| !owned.owns(r#type)));
    }

    fn width_of_field(field: &FieldSymbol) -> i32 {
        Self::width_of(Some(&field.r#type()))
    }

    fn place(declaring: &TypeSymbol, layout: &mut TypeLayout, mut next: i32) -> i32 {
        let mut declared: Vec<FieldSymbol> =
            declaring.members_ref().iter().filter_map(|m| m.as_field().cloned()).filter(|f| !f.is_static()).collect();

        // Packing by width is strictly better, so it stays the default. `Sequential` keeps the order
        // they were WRITTEN, which nothing inside the runtime can tell the difference about but
        // something outside can: a struct handed to native code is two sides agreeing on a layout, and
        // "declaration order" is the only rule both of them can state.
        if !declaring.has_attribute("Sequential") {
            declared.sort_by_key(|f| Reverse(Self::width_of_field(f)));
        }

        for field in declared {
            let field_type = field.r#type();
            let width = Self::width_of(Some(&field_type));

            // Aligned to eight for anything struct-sized, and to its own width below that — which for
            // one, four and eight is what removes every hole.
            let align = if width > 8 { 8 } else { width };
            if align > 0 {
                next = (next + align - 1) / align * align;
            }

            let nested = Self::struct_of(Some(&field_type));
            if let Some(nested) = nested {
                // Not a reference and not a machine value: the struct's own bytes live here. What the
                // collector must follow is whatever the NESTED layout says, moved to where it sits.
                layout.fields.insert(field.clone(), FieldPlacement::new(next, 0, false, false));
                for inner in &Self::of(&nested).reference_offsets {
                    layout.reference_offsets.push(next + inner);
                }
            } else {
                let is_reference = Self::traces_as_reference(Some(&field_type));
                layout.fields.insert(
                    field.clone(),
                    FieldPlacement::new(next, width.min(8), is_reference, field_type.kind() == TypeKind::Float),
                );

                if is_reference {
                    layout.reference_offsets.push(next);
                }
            }

            next += width;
        }

        next
    }
}
