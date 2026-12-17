use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::script_object::{FieldShape, Widths};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::layout::Layout;
use crate::forge::forge_cells::{ForgeCell, ForgeCells};
use crate::semantics::owned::Owned;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{AggregateKind, FieldSymbol, Symbol, TypeSymbol};

thread_local! {
    static CACHE: RefCell<HashMap<TypeSymbol, Rc<RuntimeLayout>>> = RefCell::new(HashMap::new());

    // The types being laid out, each a field of the one before
    static LAYING: RefCell<HashSet<TypeSymbol>> = RefCell::new(HashSet::new());
}

/// Where a type's fields sit in one instance, and where its statics sit.
///
/// A word a field, after the object's header; except a field that is a plain struct
/// ([`RuntimeLayout::is_plain`]), which is that struct's own values, there in the object, one after
/// another: no header, and nothing that points at them.
///
/// In memory a plain struct's values take what they need, as C#'s do ([`RuntimeLayout::places`]): a
/// float four bytes, a flag one. Kept in a function's frame each is a word
/// ([`RuntimeLayout::words`]), as every local is.
///
/// Base class first, for the reason the byte layout has it that way: a base's indices must be valid
/// through a derived instance, or code compiled against the base reads the wrong field through a
/// derived one.
///
/// The cache is per thread (the symbols are `Rc`s, which stay on the thread that made them).
pub struct RuntimeLayout {
    shapes: Rc<[FieldShape]>,
    struct_fields: Vec<Option<TypeSymbol>>,
    references: Vec<bool>,
    inline: Vec<bool>,
    words: Vec<i32>,
    size: i32,
    places: Vec<i32>,
    bytes: i32,
    indices: HashMap<FieldSymbol, i32>,
    is_plain: bool,

    // What a plain struct's address is a multiple of
    alignment: i32,
}

impl RuntimeLayout {
    /// How wide each field is, in index order.
    pub fn shapes(&self) -> &Rc<[FieldShape]> {
        &self.shapes
    }

    /// The struct each field holds, in index order, or null where it holds anything else.
    ///
    /// A struct field holds a struct from the moment its object exists, the same way a declared
    /// struct local does — that is what a value type means. Without it the first field access on one
    /// is a read through nothing rather than a zero.
    pub fn struct_fields(&self) -> &[Option<TypeSymbol>] {
        &self.struct_fields
    }

    /// Which fields hold a reference (an object, an array, a string), field by field.
    ///
    /// Width alone cannot say: a `long` and a reference are both eight bytes. A collector that has
    /// to know which words to follow is told here, from the field's resolved type.
    pub fn references(&self) -> &[bool] {
        &self.references
    }

    /// Whether each field's struct is here, in the object's own words, rather than behind the word it has.
    ///
    /// A field says so itself: one declared a plain struct is. One declared a type parameter is not,
    /// whatever the parameter turned out to be, so a generic class's fields are at the same words in all
    /// that are made from it; nor is a generic struct, whose arguments its field may leave open.
    pub fn inline(&self) -> &[bool] {
        &self.inline
    }

    /// The word each field starts at, the object's header being word 0; a plain struct's in a frame.
    pub fn words(&self) -> &[i32] {
        &self.words
    }

    /// How many words an object takes, its header among them; a plain struct in a frame.
    pub fn size(&self) -> i32 {
        self.size
    }

    /// Where each field is in memory, from the header or the word before a plain struct's first value, and what it takes
    /// there ([`ForgeCells`]).
    pub fn places(&self) -> &[i32] {
        &self.places
    }

    /// The bytes the fields take in memory.
    pub fn bytes(&self) -> i32 {
        self.bytes
    }

    /// Which index each field has.
    pub fn indices(&self) -> &HashMap<FieldSymbol, i32> {
        &self.indices
    }

    /// The most words a plain struct has: one is copied wherever it goes.
    pub const LARGEST_PLAIN: i32 = 255;

    /// Whether a struct is only its values wherever it is kept: not generic, every struct in it plain
    /// too, and not a very large one.
    pub fn is_plain(r#type: &TypeSymbol) -> bool {
        Self::may_be_plain(r#type) && RuntimeLayout::of(r#type).is_plain
    }

    fn may_be_plain(r#type: &TypeSymbol) -> bool {
        r#type.aggregate_kind() == AggregateKind::Struct && r#type.type_parameters().is_empty() && r#type.instantiated_from().is_none()
    }

    /// The plain struct a value of a type is, or None.
    pub fn plain_struct(r#type: Option<&ASLType>) -> Option<TypeSymbol> {
        Layout::struct_of(r#type).filter(RuntimeLayout::is_plain)
    }

    /// The word a field of a type starts at, or -1 when the type does not have it.
    pub fn word_of(r#type: Option<&TypeSymbol>, field: &FieldSymbol) -> i32 {
        let Some(r#type) = r#type else { return -1 };
        let layout = RuntimeLayout::of(r#type);
        layout.indices.get(field).map_or(-1, |&index| layout.words[index as usize])
    }

    /// Where a field of a type is in memory ([`ForgeCells`]), or -1 when the type does not have it.
    pub fn place_of(r#type: Option<&TypeSymbol>, field: &FieldSymbol) -> i32 {
        let Some(r#type) = r#type else { return -1 };
        let layout = RuntimeLayout::of(r#type);
        layout.indices.get(field).map_or(-1, |&index| layout.places[index as usize])
    }

    /// Forgets the layouts of a script's classes, once the script is gone.
    pub fn forget(owned: &Owned) {
        CACHE.with(|cache| cache.borrow_mut().retain(|r#type, _| !owned.owns(r#type)));
    }

    /// Lays out one type.
    pub fn of(r#type: &TypeSymbol) -> Rc<RuntimeLayout> {
        if let Some(cached) = CACHE.with(|cache| cache.borrow().get(r#type).cloned()) {
            return cached;
        }

        let mut shapes = Vec::new();
        let mut structs = Vec::new();
        let mut references = Vec::new();
        let mut inline = Vec::new();
        let mut words = Vec::new();
        let mut size = 1;
        let mut indices = HashMap::new();
        if !LAYING.with(|laying| laying.borrow_mut().insert(r#type.clone())) {
            panic!("struct '{}' contains itself by value", r#type.qualified_name());
        }

        // Base first, so a base's indices are valid through a derived instance — code compiled
        // against the base would otherwise read the wrong field through a derived one. Each level
        // carries the arguments IT was given: a generic base reached through a derived instantiation
        // still has its own parameters, and reading its fields against the derived type's list lays
        // them out as whatever that type happened to put first.
        for (definition, arguments) in RuntimeLayout::chain(r#type).into_iter().rev() {
            let members = definition.members_ref();
            for member in members.iter() {
                let Symbol::Field(field) = member else { continue };
                if field.is_static() || indices.contains_key(field) {
                    continue;
                }

                let declared = field.r#type();
                let resolved = RuntimeLayout::resolve(declared.clone(), &definition, &arguments);
                indices.insert(field.clone(), shapes.len() as i32);
                let bytecode = BytecodeType::of(Some(&resolved));
                let mut nested = Layout::struct_of(Some(&resolved));
                shapes.push(Widths::shape_of(&bytecode));
                references.push(bytecode.kind == BytecodeTypeKind::Ptr && nested.is_none());

                // A type parameter given a generic struct (`Two<int, Two<Vec, int>>`): that struct, its own arguments
                // known, so the structs in it are there from the start
                if nested.is_some() && declared.as_type_parameter().is_some() {
                    nested = resolved.as_aggregate().and_then(|given| given.constructed()).or(nested);
                }

                structs.push(nested);
                let plain = RuntimeLayout::plain_struct(Some(&declared));
                inline.push(plain.is_some());
                words.push(size);
                size += plain.map_or(1, |held| RuntimeLayout::of(&held).size - 1);
            }
        }

        LAYING.with(|laying| laying.borrow_mut().remove(r#type));

        // Anything else holds its plain structs as memory does, in whole words
        let is_plain =
            Self::may_be_plain(r#type) && size - 1 <= Self::LARGEST_PLAIN && structs.iter().zip(&inline).all(|(held, &inline)| held.is_none() || inline);
        if !is_plain {
            size = 1;
            for (i, word) in words.iter_mut().enumerate() {
                *word = size;
                size += match &structs[i] {
                    Some(held) if inline[i] => ForgeCells::words_of(RuntimeLayout::of(held).bytes),
                    _ => 1,
                };
            }
        }

        let mut layout = RuntimeLayout {
            shapes: shapes.into(),
            struct_fields: structs,
            references,
            inline,
            places: words.iter().map(|word| ForgeCells::place(word * 8, ForgeCell::Word)).collect(),
            bytes: (size - 1) * 8,
            words,
            size,
            indices,
            is_plain,
            alignment: 8,
        };
        if is_plain {
            layout.pack();
        }

        let layout = Rc::new(layout);

        CACHE.with(|cache| cache.borrow_mut().insert(r#type.clone(), layout.clone()));
        layout
    }

    // Places a plain struct's fields as C# does: in order, each at a multiple of what it takes
    fn pack(&mut self) {
        let aligned = |at: i32, alignment: i32| (at + alignment - 1) / alignment * alignment;
        let mut end = 0;
        self.alignment = 1;
        for i in 0..self.places.len() {
            let held = self.struct_fields[i].as_ref().map(RuntimeLayout::of);
            let cell = if self.references[i] || held.is_some() { ForgeCell::Word } else { Self::cell_of(self.shapes[i]) };
            let (alignment, bytes) = held.map_or((ForgeCells::size_of(cell), ForgeCells::size_of(cell)), |held| (held.alignment, held.bytes));
            end = aligned(end, alignment);
            self.places[i] = ForgeCells::place(8 + end, cell);
            end += bytes;
            self.alignment = self.alignment.max(alignment);
        }

        self.bytes = aligned(end, self.alignment);
    }

    fn cell_of(shape: FieldShape) -> ForgeCell {
        match shape.width {
            1 => ForgeCell::Byte,
            4 if shape.is_float => ForgeCell::Single,
            4 => ForgeCell::Int,
            _ => ForgeCell::Word,
        }
    }

    /// Every value of a plain struct, those of the structs in it among them, in the order a frame has them: the place each
    /// is at in memory.
    pub(crate) fn values(&self) -> Vec<i32> {
        let mut values = Vec::new();
        for (i, &place) in self.places.iter().enumerate() {
            match &self.struct_fields[i] {
                Some(held) if self.inline[i] => {
                    let inside = ForgeCells::offset_of(place) - 8;
                    let held = RuntimeLayout::of(held).values().into_iter();
                    values.extend(held.map(|value| ForgeCells::place(inside + ForgeCells::offset_of(value), ForgeCells::cell_of(value))));
                }
                _ => values.push(place),
            }
        }

        values
    }

    /// Where one field sits, wherever in the chain it was declared: its index, or -1 when the type does not have it.
    pub fn index_of(r#type: Option<&TypeSymbol>, field: &FieldSymbol) -> i32 {
        match r#type {
            Some(r#type) => RuntimeLayout::of(r#type).indices.get(field).copied().unwrap_or(-1),
            None => -1,
        }
    }

    /// Forgets every cached layout.
    ///
    /// For a second compilation in one process, whose symbols are different objects.
    pub fn clear() {
        CACHE.with(|cache| cache.borrow_mut().clear());
    }

    /// Each type in the chain, with what its own parameters were given.
    fn chain(r#type: &TypeSymbol) -> Vec<(TypeSymbol, Vec<ASLType>)> {
        let mut chain = Vec::new();
        let mut definition = Some(r#type.instantiated_from().unwrap_or_else(|| r#type.clone()));
        let mut arguments: Vec<ASLType> = r#type.type_arguments();

        while let Some(current) = definition {
            chain.push((current.clone(), arguments.clone()));

            let Some(base_type) = current.base_type().and_then(|base| base.as_aggregate()) else { break };
            arguments = base_type.type_arguments().to_vec();
            definition = Some(base_type.definition());
        }

        chain
    }

    /// A field's type as this level has it, to the depth a width depends on.
    ///
    /// Only the top level is resolved, and that is enough: a field declared as a bare parameter is
    /// whatever that parameter turned out to be, and everything else — an array of it, a nullable of
    /// it, an aggregate over it — is a reference however the arguments came out. Going deeper would
    /// mean interning types from a runtime that has no compilation to intern them into.
    pub(crate) fn resolve(declared: ASLType, definition: &TypeSymbol, arguments: &[ASLType]) -> ASLType {
        let Some(parameter) = declared.as_type_parameter() else { return declared };
        if arguments.is_empty() {
            return declared;
        }

        let parameters = definition.type_parameters.borrow();
        let symbol = parameter.symbol();
        let mut index = 0;
        while index < parameters.len() && parameters[index] != symbol {
            index += 1;
        }

        if index < arguments.len() {
            arguments[index].clone()
        } else {
            declared.clone()
        }
    }
}
