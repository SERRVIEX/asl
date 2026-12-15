use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::script_object::{FieldShape, Widths};
use super::value::{Address, SlotAddress, Value};
use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::bytecode::layout::Layout;
use crate::semantics::owned::Owned;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{FieldSymbol, Symbol, TypeSymbol};

thread_local! {
    static CACHE: RefCell<HashMap<TypeSymbol, Rc<RuntimeLayout>>> = RefCell::new(HashMap::new());
}

/// Where a type's fields sit in one instance, and where its statics sit.
///
/// Indices rather than byte offsets. The packing the compiler computes exists to save memory in a
/// runtime that lays bytes out itself; here the platform does that, so what survives from the layout
/// is the part that is *observable* — the order, and the width each field narrows to.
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
    has_struct_fields: bool,
    indices: HashMap<FieldSymbol, i32>,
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

    /// Whether any of them is one.
    ///
    /// Asked before the walk rather than during it. Most types have no struct field at all, and for
    /// those the walk is a loop over every field of the type, on every allocation, to do nothing.
    pub fn has_struct_fields(&self) -> bool {
        self.has_struct_fields
    }

    /// Which index each field has.
    pub fn indices(&self) -> &HashMap<FieldSymbol, i32> {
        &self.indices
    }

    fn new(
        shapes: Rc<[FieldShape]>,
        struct_fields: Vec<Option<TypeSymbol>>,
        references: Vec<bool>,
        indices: HashMap<FieldSymbol, i32>,
    ) -> RuntimeLayout {
        RuntimeLayout { shapes, struct_fields, references, has_struct_fields: false, indices }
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
        let mut indices = HashMap::new();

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

                let resolved = RuntimeLayout::resolve(field.r#type(), &definition, &arguments);
                indices.insert(field.clone(), shapes.len() as i32);
                let bytecode = BytecodeType::of(Some(&resolved));
                let nested = Layout::struct_of(Some(&resolved));
                shapes.push(Widths::shape_of(&bytecode));
                references.push(bytecode.kind == BytecodeTypeKind::Ptr && nested.is_none());
                structs.push(nested);
            }
        }

        let has_struct_fields = structs.iter().any(Option::is_some);
        let mut layout = RuntimeLayout::new(shapes.into(), structs, references, indices);
        layout.has_struct_fields = has_struct_fields;
        let layout = Rc::new(layout);

        CACHE.with(|cache| cache.borrow_mut().insert(r#type.clone(), layout.clone()));
        layout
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
    fn resolve(declared: ASLType, definition: &TypeSymbol, arguments: &[ASLType]) -> ASLType {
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

/// Where a type's static fields live.
///
/// One block per type, made on first use. Statics are **not** inherited — they belong to the type
/// that declared them — so this is one type's fields and not a chain's.
pub struct StaticBlock {
    indices: HashMap<FieldSymbol, i32>,
    shapes: Vec<FieldShape>,
    values: Rc<RefCell<Vec<Value>>>,
    initialized: Cell<bool>,
}

impl StaticBlock {
    /// Whether the type's static initialiser has run.
    ///
    /// Set before it runs, not after: a static initialiser that reaches its own type must find the
    /// block half-filled rather than start it again and recurse forever.
    pub fn initialized(&self) -> bool {
        self.initialized.get()
    }

    /// Says whether the type's static initialiser has run.
    pub fn set_initialized(&self, value: bool) {
        self.initialized.set(value);
    }

    /// Creates the block for one type.
    pub fn new(r#type: &TypeSymbol) -> StaticBlock {
        let mut indices = HashMap::new();
        let mut shapes = Vec::new();
        let members = r#type.members_ref();
        for member in members.iter() {
            let Symbol::Field(field) = member else { continue };
            if !field.is_static() {
                continue;
            }

            indices.insert(field.clone(), shapes.len() as i32);
            shapes.push(Widths::shape_of(&BytecodeType::of(Some(&field.r#type()))));
        }

        let values = Rc::new(RefCell::new(vec![Value::default(); shapes.len()]));
        StaticBlock { indices, shapes, values, initialized: Cell::new(false) }
    }

    /// Where one static sits, or -1.
    pub fn index_of(&self, field: &FieldSymbol) -> i32 {
        self.indices.get(field).copied().unwrap_or(-1)
    }

    /// Reads one static by index.
    pub fn at(&self, index: i32) -> Value {
        self.values.borrow()[index as usize].clone()
    }

    /// Writes one static by index, narrowed to its declared width.
    pub fn put_at(&self, index: i32, value: Value) {
        self.values.borrow_mut()[index as usize] = Widths::narrow(value, self.shapes[index as usize]);
    }

    /// The location one static occupies, by index: somewhere that can be read and written.
    pub fn address_at(&self, index: i32) -> Rc<Address> {
        Rc::new(Address::Slot(SlotAddress::new(self.values.clone(), index)))
    }

    /// Reads one static.
    pub fn read(&self, field: &FieldSymbol) -> Value {
        match self.indices.get(field) {
            Some(&index) => self.values.borrow()[index as usize].clone(),
            None => Value::default(),
        }
    }

    /// Writes one static, narrowed to its declared width.
    pub fn write(&self, field: &FieldSymbol, value: Value) {
        if let Some(&index) = self.indices.get(field) {
            self.values.borrow_mut()[index as usize] = Widths::narrow(value, self.shapes[index as usize]);
        }
    }

    /// The location one static occupies, or null when the type does not declare it.
    pub fn address_of(&self, field: &FieldSymbol) -> Option<Rc<Address>> {
        self.indices
            .get(field)
            .map(|&index| Rc::new(Address::Slot(SlotAddress::new(self.values.clone(), index))))
    }
}
