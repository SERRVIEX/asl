//! What changed between an element's last style and its style now, worked out at once (`React.Commit.changes`): asked of
//! every element a render touches, it was most of what opening a screen cost when the library did it entry by entry.

// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;
use std::rc::Rc;

use crate::bytecode::bytecode_type::{BytecodeType, BytecodeTypeKind};
use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_properties::ForgeProperties;
use crate::forge::forge_runtime::{bridge, ForgeGlobal};
use crate::forge::forge_strings::ForgeStrings;
use crate::forge::forge_types::ForgeTypes;
use crate::forge::sweeper::Sweeper;
use crate::semantics::r#type::ASLType;

/// A field of an object type, as a style's entry is read from it.
struct Entry {
    name: Vec<u16>,
    place: i32,
    kind: BytecodeTypeKind,
    r#type: ASLType,
}

/// What an object's class is to a style.
enum Shape {
    /// An object written `{ ... }`: its entries.
    Entries(Vec<Entry>),
    /// A style that changes by itself: told apart from the render (`Commit.lives`).
    Live,
    /// Anything else: the library asks it itself.
    Other,
}

static SHAPES: ForgeGlobal<HashMap<i32, Rc<Shape>>> = ForgeGlobal::new(HashMap::new);

/// An entry's value: a reference, or a field's own word.
#[derive(Clone)]
struct Held<'a> {
    word: u64,
    field: Option<&'a Entry>,
}

struct Flat<'a> {
    entries: Vec<(&'a [u16], Held<'a>)>,
}

pub struct ForgeStyleChanges;

impl ForgeStyleChanges {
    /// Forgets what was found of a script's classes, once the script is gone.
    pub fn forget() {
        unsafe { (*SHAPES.get()).clear() };
    }

    // Changes: A the entries that changed from the style B to the style C, each its name then its value as the host reads
    // it ("" taken away), in a string[]; null when a style holds something that is no plain object
    #[inline(never)]
    pub unsafe fn changes(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let was = *f.offset((*ip).b as isize) as *mut u64;
        let now = *f.offset((*ip).c as isize) as *mut u64;
        let parts = Self::between(was, now);
        *f.offset((*ip).a as isize) = match parts {
            Some(parts) => ForgeLibrary::new_strings(f, &parts) as u64,
            None => 0,
        };
        ip.add(1)
    }

    // Nothing here allocates on the script's heap: what is read stays where it is
    unsafe fn between(was: *mut u64, now: *mut u64) -> Option<Vec<Vec<u16>>> {
        let mut shapes: Vec<Rc<Shape>> = Vec::new();
        Self::shapes_of(was, &mut shapes, 0)?;
        Self::shapes_of(now, &mut shapes, 0)?;
        let mut next = 0;
        let mut before = Flat { entries: Vec::new() };
        let mut after = Flat { entries: Vec::new() };
        Self::flatten(was, &shapes, &mut next, &mut before);
        Self::flatten(now, &shapes, &mut next, &mut after);

        let mut parts = Vec::new();
        for (name, value) in &after.entries {
            let last = before.entries.iter().find(|(n, _)| n == name).map(|(_, v)| v);
            if last.is_some_and(|last| Self::same(last, value)) {
                continue;
            }
            let shown = Self::shown(value)?;
            if let Some(last) = last {
                if Self::shown(last)? == shown {
                    continue;
                }
            }
            parts.push(name.to_vec());
            parts.push(shown);
        }
        for (name, _) in &before.entries {
            if !after.entries.iter().any(|(n, _)| n == name) {
                parts.push(name.to_vec());
                parts.push(Vec::new());
            }
        }
        Some(parts)
    }

    // The classes of a style's objects, in the order they are met; None when one is nothing a style is made of
    unsafe fn shapes_of(style: *mut u64, into: &mut Vec<Rc<Shape>>, depth: i32) -> Option<()> {
        if style.is_null() {
            return Some(());
        }
        if depth > 32 {
            return None;
        }
        match Sweeper::kind_of(*style) {
            Sweeper::KIND_ARRAY if ForgeDynamic::item_kind(style) == BytecodeTypeKind::Ptr => {
                for i in 0..*style.add(1) as usize {
                    Self::shapes_of(*style.add(2 + i) as *mut u64, into, depth + 1)?;
                }
                Some(())
            }
            Sweeper::KIND_OBJECT => {
                let shape = Self::shape((*style & 0xFFFFFFFF) as i32);
                if matches!(*shape, Shape::Other) {
                    return None;
                }
                into.push(shape);
                Some(())
            }
            _ => None,
        }
    }

    unsafe fn shape(id: i32) -> Rc<Shape> {
        if let Some(known) = (*SHAPES.get()).get(&id) {
            return known.clone();
        }
        let made = Rc::new(Self::read(id));
        (*SHAPES.get()).insert(id, made.clone());
        made
    }

    unsafe fn read(id: i32) -> Shape {
        // (`{}`: an object of no class)
        if id <= 0 {
            return Shape::Entries(Vec::new());
        }
        let r#type = ForgeTypes::type_of(id);
        if !r#type.is_shape() {
            let mut at = Some(r#type);
            while let Some(t) = at {
                if t.qualified_name() == "React.LiveStyle" {
                    return Shape::Live;
                }
                at = t.base_symbol();
            }
            return Shape::Other;
        }
        let layout = bridge::layout(&r#type);
        let mut entries = Vec::new();
        for (field, index) in bridge::indexed_fields(&r#type) {
            let index = index as usize;
            if layout.struct_fields()[index].is_some() {
                return Shape::Other;
            }
            let held = ForgeDynamic::resolved(&field.r#type(), &r#type);
            let kind = if layout.references()[index] { BytecodeTypeKind::Ptr } else { BytecodeType::of(Some(&held)).kind };
            entries.push(Entry { name: field.name().encode_utf16().collect(), place: layout.places()[index], kind, r#type: held });
        }
        Shape::Entries(entries)
    }

    // Its entries in the order first met, each the last object's that gives it something
    unsafe fn flatten<'a>(style: *mut u64, shapes: &'a [Rc<Shape>], next: &mut usize, into: &mut Flat<'a>) {
        if style.is_null() {
            return;
        }
        if Sweeper::kind_of(*style) == Sweeper::KIND_ARRAY {
            for i in 0..*style.add(1) as usize {
                Self::flatten(*style.add(2 + i) as *mut u64, shapes, next, into);
            }
            return;
        }
        let shape = &shapes[*next];
        *next += 1;
        let Shape::Entries(entries) = &**shape else { return };
        for entry in entries {
            let word = ForgeCells::read(style, entry.place);
            if entry.kind != BytecodeTypeKind::Ptr || word != 0 {
                into.put(&entry.name, Held { word, field: Some(entry) });
            }
        }
        let pairs = ForgeProperties::pairs(style);
        let mut i = 0;
        while i + 1 < pairs.len() && pairs[i] != 0 {
            if pairs[i + 1] != 0 {
                into.put(ForgeStrings::span(pairs[i] as *mut u64), Held { word: pairs[i + 1], field: None });
            }
            i += 2;
        }
    }

    // The same for certain, without writing either out
    unsafe fn same(a: &Held, b: &Held) -> bool {
        match (a.field, b.field) {
            (Some(x), Some(y)) if x.kind != BytecodeTypeKind::Ptr || y.kind != BytecodeTypeKind::Ptr => x.kind == y.kind && x.r#type == y.r#type && a.word == b.word,
            (Some(x), None) if x.kind != BytecodeTypeKind::Ptr => false,
            (None, Some(y)) if y.kind != BytecodeTypeKind::Ptr => false,
            _ => ForgeJSONObjects::same_values(a.word as *mut u64, b.word as *mut u64, 0),
        }
    }

    // As `Commit.shown`: text as it is, anything else as JSON; None when it can't be written
    unsafe fn shown(value: &Held) -> Option<Vec<u16>> {
        let reference = value.field.is_none_or(|e| e.kind == BytecodeTypeKind::Ptr);
        if reference && Sweeper::kind_of(*(value.word as *mut u64)) == Sweeper::KIND_STRING {
            return Some(ForgeStrings::span(value.word as *mut u64).to_vec());
        }
        let (kind, r#type) = value.field.map_or((BytecodeTypeKind::Ptr, None), |e| (e.kind, Some(&e.r#type)));
        ForgeJSONObjects::written(value.word, kind, r#type)
    }
}

impl<'a> Flat<'a> {
    fn put(&mut self, name: &'a [u16], value: Held<'a>) {
        match self.entries.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((name, value)),
        }
    }
}
