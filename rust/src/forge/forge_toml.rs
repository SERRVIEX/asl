use std::collections::{HashMap, HashSet};

use crate::bytecode::bytecode_type::BytecodeTypeKind;
use crate::forge::forge_data::{ForgeData, Shape};
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::{ForgeJSONObjects, Node};
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_library_text::round_trip_invariant;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};

/// `TOML`, `TomlTable` and `TomlArray`: `TOML.parse(text)` reads a document into tables (`TomlTable`: its keys in order
/// and their values) and arrays (`TomlArray`); a string is a `string`, an integer an `int` (a `long` when it does not
/// fit), a float a `double`, a date or time its text. `TOML.stringify(table)` writes a table as a document, its plain
/// values first, then its tables as `[headers]` and its arrays of tables as `[[headers]]`. A table's members reach values
/// by a path: keys parted by `.`, bare or quoted, each followed by any `[index]`.
pub(crate) struct ForgeTOML;

const TABLE_CLASS: &str = "System.TomlTable";
const ARRAY_CLASS: &str = "System.TomlArray";

// The fields of the two classes
const NAMES: &str = "names";
const ITEMS: &str = "items";
const SIZE: &str = "size";

// A path's step (the C# `object`, a string or a long): a table's key or an array's index
enum Step {
    Key(Vec<u16>),
    Index(i64),
}

type Fault = *mut ForgeInstruction;

impl ForgeTOML {
    // ---- TOML ----------------------------------------------------------------------------------

    // TOML.parse: A the root table, B the text
    #[inline(never)]
    pub unsafe fn parse(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if text.is_null() {
            return ForgeData::no_object(ip, f, "the text");
        }

        let root = match Reader::new(ForgeStrings::span(text).to_vec()).document() {
            Ok(root) => root,
            Err(malformed) => return ForgeExceptions::raise(ip, f, "System.FormatException", &malformed.message),
        };

        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        ForgeData::answer(ip, f, Self::make(f, &root, &tables, &arrays))
    }

    // TOML.stringify: A the text, B the table
    #[inline(never)]
    pub unsafe fn stringify(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if table.is_null() {
            return ForgeData::no_object(ip, f, "the table");
        }

        let mut writer = Writer::new();
        let written = match Self::capture(f, table, 0) {
            Ok(Node::Fields(fields)) => writer.table(&fields, &[]),
            Ok(_) => Err(Malformed::new("TOML holds strings, numbers, bools, tables and arrays".to_string())),
            Err(malformed) => Err(malformed),
        };
        if let Err(malformed) = written {
            return ForgeExceptions::raise(ip, f, "System.FormatException", &malformed.message);
        }

        ForgeData::answer_text(ip, f, writer.text)
    }

    // ---- TomlTable: B the table, C the path ----------------------------------------------------

    // get(path): A the value, null when the path leads nowhere
    #[inline(never)]
    pub unsafe fn get(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(value) => ForgeData::answer(ip, f, value),
            Err(fault) => fault,
        }
    }

    // getString(path, otherwise): D what is answered when there is nothing there
    #[inline(never)]
    pub unsafe fn get_string(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = match Self::found(ip, f) {
            Ok(value) => value,
            Err(fault) => return fault,
        };
        if value == 0 {
            return ForgeData::answer(ip, f, ForgeLibrary::word(f, (*ip).d));
        }

        if ForgeStrings::is_string(value as *mut u64) { ForgeData::answer(ip, f, value) } else { Self::not_a(ip, f, value, "a string", true) }
    }

    // getInt(path, otherwise)
    #[inline(never)]
    pub unsafe fn get_int(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(0) => ForgeData::answer(ip, f, ForgeLibrary::word(f, (*ip).d)),
            Ok(value) => Self::as_int(ip, f, value, true),
            Err(fault) => fault,
        }
    }

    // getLong(path, otherwise)
    #[inline(never)]
    pub unsafe fn get_long(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(0) => ForgeData::answer(ip, f, ForgeLibrary::word(f, (*ip).d)),
            Ok(value) => Self::as_long(ip, f, value, true),
            Err(fault) => fault,
        }
    }

    // getDouble(path, otherwise)
    #[inline(never)]
    pub unsafe fn get_double(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(0) => ForgeData::answer(ip, f, ForgeLibrary::word(f, (*ip).d)),
            Ok(value) => Self::as_double(ip, f, value, true),
            Err(fault) => fault,
        }
    }

    // getBool(path, otherwise)
    #[inline(never)]
    pub unsafe fn get_bool(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(0) => ForgeData::answer(ip, f, ForgeLibrary::word(f, (*ip).d)),
            Ok(value) => Self::as_bool(ip, f, value, true),
            Err(fault) => fault,
        }
    }

    // getTable(path): null when there is nothing there
    #[inline(never)]
    pub unsafe fn get_table(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = match Self::found(ip, f) {
            Ok(value) => value,
            Err(fault) => return fault,
        };
        if value == 0 || ForgeData::shape_of(f, TABLE_CLASS).holds(value as *mut u64) {
            ForgeData::answer(ip, f, value)
        } else {
            Self::not_a(ip, f, value, "a table", true)
        }
    }

    // getArray(path): null when there is nothing there
    #[inline(never)]
    pub unsafe fn get_array(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = match Self::found(ip, f) {
            Ok(value) => value,
            Err(fault) => return fault,
        };
        if value == 0 || ForgeData::shape_of(f, ARRAY_CLASS).holds(value as *mut u64) {
            ForgeData::answer(ip, f, value)
        } else {
            Self::not_a(ip, f, value, "an array", true)
        }
    }

    // has(path)
    #[inline(never)]
    pub unsafe fn has(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::found(ip, f) {
            Ok(value) => ForgeData::answer(ip, f, if value != 0 { 1 } else { 0 }),
            Err(fault) => fault,
        }
    }

    // set(path, value): A the table, D the value (null takes the key away). The tables missing on the way are made
    #[inline(never)]
    pub unsafe fn set(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if table.is_null() {
            return ForgeData::no_object(ip, f, "the table");
        }

        let steps = match Self::steps(ip, f) {
            Ok(steps) => steps,
            Err(fault) => return fault,
        };
        if steps.is_empty() {
            return ForgeExceptions::raise(ip, f, "System.ArgumentException", "an empty path names the table itself");
        }

        let value = ForgeLibrary::word(f, (*ip).d) as *mut u64;
        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        if !value.is_null() && !Self::fits(value, &tables, &arrays) {
            return ForgeExceptions::raise(ip, f, "System.ArgumentException", "TOML holds strings, numbers, bools, tables and arrays");
        }

        ForgeTemporaries::hold(value);
        let done = Self::set_along(ip, f, table, value, &steps, &tables, &arrays);
        ForgeTemporaries::release(1);
        match done {
            Ok(()) => ForgeData::answer(ip, f, table as u64),
            Err(fault) => fault,
        }
    }

    // remove(path): A whether there was a value; a key taken out of its table, an item out of its array
    #[inline(never)]
    pub unsafe fn remove(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if table.is_null() {
            return ForgeData::no_object(ip, f, "the table");
        }

        let steps = match Self::steps(ip, f) {
            Ok(steps) => steps,
            Err(fault) => return fault,
        };
        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        let mut at = table as u64;
        let mut i = 0;
        while i + 1 < steps.len() && at != 0 {
            let (next, wrong) = Self::step(at as *mut u64, &steps[i], &tables, &arrays);
            if let Some(wrong) = wrong {
                return Self::wrong(ip, f, &steps, i, wrong);
            }

            at = next;
            i += 1;
        }

        if at == 0 || steps.is_empty() {
            return ForgeData::answer(ip, f, 0);
        }

        let parent = at as *mut u64;
        match &steps[steps.len() - 1] {
            Step::Key(last) => {
                if !tables.holds(parent) {
                    return Self::wrong(ip, f, &steps, steps.len() - 1, "a table");
                }

                let index = Self::index_of(parent, &tables, last);
                Self::take(parent, &tables, index);
                ForgeData::answer(ip, f, if index >= 0 { 1 } else { 0 })
            }
            Step::Index(item) => {
                if !arrays.holds(parent) {
                    return Self::wrong(ip, f, &steps, steps.len() - 1, "an array");
                }

                if *item >= arrays.count(parent, SIZE) {
                    return ForgeData::answer(ip, f, 0);
                }

                ForgeData::cut(parent, &arrays, ITEMS, SIZE, *item);
                ForgeData::answer(ip, f, 1)
            }
        }
    }

    // keys(): A its keys, in order
    #[inline(never)]
    pub unsafe fn keys(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let table = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if table.is_null() {
            return ForgeData::no_object(ip, f, "the table");
        }

        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let count = tables.count(table, SIZE);
        let keys = ForgeData::new_array(f, &tables, NAMES, count);
        let names = tables.get(table, NAMES) as *mut u64;
        for i in 0..count {
            ForgeData::set_item(keys, i, ForgeData::item(names, i));
        }

        ForgeData::answer(ip, f, keys as u64)
    }

    // ---- TomlArray: B the array, C the index ---------------------------------------------------

    // get(index)
    #[inline(never)]
    pub unsafe fn item_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) => ForgeData::answer(ip, f, value),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn string_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) if ForgeStrings::is_string(value as *mut u64) => ForgeData::answer(ip, f, value),
            Ok(value) => Self::not_a(ip, f, value, "a string", false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn int_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) => Self::as_int(ip, f, value, false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn long_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) => Self::as_long(ip, f, value, false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn double_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) => Self::as_double(ip, f, value, false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn bool_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) => Self::as_bool(ip, f, value, false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn table_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) if ForgeData::shape_of(f, TABLE_CLASS).holds(value as *mut u64) => ForgeData::answer(ip, f, value),
            Ok(value) => Self::not_a(ip, f, value, "a table", false),
            Err(fault) => fault,
        }
    }

    #[inline(never)]
    pub unsafe fn array_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        match Self::at(ip, f) {
            Ok(value) if ForgeData::shape_of(f, ARRAY_CLASS).holds(value as *mut u64) => ForgeData::answer(ip, f, value),
            Ok(value) => Self::not_a(ip, f, value, "an array", false),
            Err(fault) => fault,
        }
    }

    // set(index, value): A the array, D the value
    #[inline(never)]
    pub unsafe fn set_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if let Err(fault) = Self::at(ip, f) {
            return fault;
        }

        let array = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if let Some(fault) = Self::unfit(ip, f, ForgeLibrary::word(f, (*ip).d) as *mut u64) {
            return fault;
        }

        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        ForgeData::set_item(arrays.get(array, ITEMS) as *mut u64, ForgeLibrary::word(f, (*ip).c) as i32 as i64, ForgeLibrary::word(f, (*ip).d));
        ForgeData::answer(ip, f, array as u64)
    }

    // add(value): A the array, C the value
    #[inline(never)]
    pub unsafe fn add(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeData::no_object(ip, f, "the array");
        }

        let value = ForgeLibrary::word(f, (*ip).c) as *mut u64;
        if let Some(fault) = Self::unfit(ip, f, value) {
            return fault;
        }

        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        ForgeTemporaries::hold(array);
        ForgeTemporaries::hold(value);
        Self::append(f, array, &arrays, value as u64);
        ForgeTemporaries::release(2);
        ForgeData::answer(ip, f, array as u64)
    }

    // removeAt(index)
    #[inline(never)]
    pub unsafe fn remove_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if let Err(fault) = Self::at(ip, f) {
            return fault;
        }

        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        ForgeData::cut(ForgeLibrary::word(f, (*ip).b) as *mut u64, &arrays, ITEMS, SIZE, ForgeLibrary::word(f, (*ip).c) as i32 as i64);
        ip.add(1)
    }

    // values(): A its items, a new array
    #[inline(never)]
    pub unsafe fn values(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeData::no_object(ip, f, "the array");
        }

        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        let count = arrays.count(array, SIZE);
        let made = ForgeData::new_array(f, &arrays, ITEMS, count);
        let items = arrays.get(array, ITEMS) as *mut u64;
        for i in 0..count {
            ForgeData::set_item(made, i, ForgeData::item(items, i));
        }

        ForgeData::answer(ip, f, made as u64)
    }

    // inline(): A the array as TOML writes it in a line
    #[inline(never)]
    pub unsafe fn inline(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if array.is_null() {
            return ForgeData::no_object(ip, f, "the array");
        }

        let mut writer = Writer::new();
        let written = match Self::capture(f, array, 0) {
            Ok(node) => writer.inline(&node),
            Err(malformed) => Err(malformed),
        };
        if let Err(malformed) = written {
            return ForgeExceptions::raise(ip, f, "System.FormatException", &malformed.message);
        }

        ForgeData::answer_text(ip, f, writer.text)
    }

    // ---- the objects -----------------------------------------------------------------------------

    // A document read made into tables and arrays
    unsafe fn make(f: *mut u64, node: &Node, tables: &Shape, arrays: &Shape) -> u64 {
        match node {
            Node::Text(text) => ForgeStrings::make(f, text) as u64,
            Node::Integer(integer) => {
                let kind = if *integer >= i32::MIN as i64 && *integer <= i32::MAX as i64 { BytecodeTypeKind::I32 } else { BytecodeTypeKind::I64 };
                ForgeJSONObjects::r#box(f, *integer as u64, kind)
            }
            Node::Number { value, .. } => ForgeJSONObjects::r#box(f, value.to_bits(), BytecodeTypeKind::F64),
            Node::Flag(flag) => ForgeJSONObjects::r#box(f, if *flag { 1 } else { 0 }, BytecodeTypeKind::I1),
            Node::Fields(fields) => {
                let table = Self::new_table(f, tables, fields.len() as i64);
                ForgeTemporaries::hold(table);
                let names = tables.get(table, NAMES) as *mut u64;
                for (i, (key, value)) in fields.iter().enumerate() {
                    ForgeData::set_item(names, i as i64, ForgeStrings::make(f, key) as u64);
                    ForgeData::set_int(table, tables.at(SIZE), i as i64 + 1);
                    let made = Self::make(f, value, tables, arrays);
                    ForgeData::set_item(tables.get(table, ITEMS) as *mut u64, i as i64, made);
                }

                ForgeTemporaries::release(1);
                table as u64
            }
            Node::Items(list) => {
                let array = arrays.new_object(f);
                ForgeTemporaries::hold(array);
                let items = ForgeData::new_array(f, arrays, ITEMS, list.len() as i64);
                arrays.set(array, ITEMS, items as u64);
                for (i, value) in list.iter().enumerate() {
                    ForgeData::set_int(array, arrays.at(SIZE), i as i64 + 1);
                    let made = Self::make(f, value, tables, arrays);
                    ForgeData::set_item(arrays.get(array, ITEMS) as *mut u64, i as i64, made);
                }

                ForgeTemporaries::release(1);
                array as u64
            }
            Node::Nothing => 0,
        }
    }

    // A table with room for this many keys, none in it yet
    unsafe fn new_table(f: *mut u64, tables: &Shape, room: i64) -> *mut u64 {
        let table = tables.new_object(f);
        ForgeTemporaries::hold(table);
        let names = ForgeData::new_array(f, tables, NAMES, room);
        tables.set(table, NAMES, names as u64);
        let items = ForgeData::new_array(f, tables, ITEMS, room);
        tables.set(table, ITEMS, items as u64);
        ForgeTemporaries::release(1);
        table
    }

    // A table or an array as a document, for the writer
    unsafe fn capture(f: *mut u64, value: *mut u64, depth: i32) -> Result<Node, Malformed> {
        if depth > ForgeJSONObjects::DEEPEST {
            return Err(Malformed::new(format!("TOML.stringify went deeper than {} (a table holding itself?)", ForgeJSONObjects::DEEPEST)));
        }

        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        if tables.holds(value) {
            let count = tables.count(value, SIZE);
            let names = tables.get(value, NAMES) as *mut u64;
            let items = tables.get(value, ITEMS) as *mut u64;
            let mut fields = Vec::with_capacity(count.max(0) as usize);
            for i in 0..count {
                let key = ForgeStrings::span(ForgeData::item(names, i) as *mut u64).to_vec();
                fields.push((key, Self::capture(f, ForgeData::item(items, i) as *mut u64, depth + 1)?));
            }

            return Ok(Node::Fields(fields));
        }

        if arrays.holds(value) {
            let count = arrays.count(value, SIZE);
            let items = arrays.get(value, ITEMS) as *mut u64;
            let mut list = Vec::with_capacity(count.max(0) as usize);
            for i in 0..count {
                list.push(Self::capture(f, ForgeData::item(items, i) as *mut u64, depth + 1)?);
            }

            return Ok(Node::Items(list));
        }

        if ForgeStrings::is_string(value) {
            return Ok(Node::Text(ForgeStrings::span(value).to_vec()));
        }

        let kind = ForgeData::boxed(value);
        if kind == BytecodeTypeKind::I1 {
            return Ok(Node::Flag(*value.add(1) != 0));
        }

        if ForgeData::whole(kind) {
            return Ok(Node::Integer(ForgeData::integer(value, kind)));
        }

        if matches!(kind, BytecodeTypeKind::F64 | BytecodeTypeKind::F32) {
            return Ok(Node::Number { value: ForgeData::real(value, kind), whole: false });
        }

        Err(Malformed::new("TOML holds strings, numbers, bools, tables and arrays".to_string()))
    }

    // A key's value put in a table: replaced where it has the key, added last where not. The table must be held
    unsafe fn put(f: *mut u64, table: *mut u64, tables: &Shape, key: &[u16], value: u64) {
        let index = Self::index_of(table, tables, key);
        if index >= 0 {
            ForgeData::set_item(tables.get(table, ITEMS) as *mut u64, index as i64, value);
            return;
        }

        ForgeTemporaries::hold(value as *mut u64);
        let name = ForgeStrings::make(f, key);
        ForgeTemporaries::hold(name);
        let count = tables.count(table, SIZE);
        ForgeData::set_item(ForgeData::room(f, table, tables, NAMES, SIZE), count, name as u64);
        ForgeData::set_item(ForgeData::room(f, table, tables, ITEMS, SIZE), count, value);
        ForgeData::set_int(table, tables.at(SIZE), count + 1);
        ForgeTemporaries::release(2);
    }

    // A key taken out of a table (nothing done for -1)
    unsafe fn take(table: *mut u64, tables: &Shape, index: i32) {
        if index < 0 {
            return;
        }

        let count = tables.count(table, SIZE);
        ForgeData::cut(table, tables, NAMES, SIZE, index as i64);
        ForgeData::set_int(table, tables.at(SIZE), count);
        ForgeData::cut(table, tables, ITEMS, SIZE, index as i64);
    }

    // An item put last in an array. The array must be held
    unsafe fn append(f: *mut u64, array: *mut u64, arrays: &Shape, value: u64) {
        let count = arrays.count(array, SIZE);
        ForgeData::set_item(ForgeData::room(f, array, arrays, ITEMS, SIZE), count, value);
        ForgeData::set_int(array, arrays.at(SIZE), count + 1);
    }

    unsafe fn index_of(table: *mut u64, tables: &Shape, key: &[u16]) -> i32 {
        let count = tables.count(table, SIZE);
        let names = tables.get(table, NAMES) as *mut u64;
        for i in 0..count {
            if ForgeData::same(ForgeData::item(names, i) as *mut u64, key) {
                return i as i32;
            }
        }

        -1
    }

    // One step down: a key of a table, an item of an array. 0 when it is not there; the second what the step needed
    unsafe fn step(at: *mut u64, step: &Step, tables: &Shape, arrays: &Shape) -> (u64, Option<&'static str>) {
        match step {
            Step::Key(key) => {
                if !tables.holds(at) {
                    return (0, Some("a table"));
                }

                let index = Self::index_of(at, tables, key);
                (if index < 0 { 0 } else { ForgeData::item(tables.get(at, ITEMS) as *mut u64, index as i64) }, None)
            }
            Step::Index(item) => {
                if !arrays.holds(at) {
                    return (0, Some("an array"));
                }

                (if *item < arrays.count(at, SIZE) { ForgeData::item(arrays.get(at, ITEMS) as *mut u64, *item) } else { 0 }, None)
            }
        }
    }

    // TomlTable.set's walk down the path from the table, the value held
    unsafe fn set_along(
        ip: *mut ForgeInstruction,
        f: *mut u64,
        table: *mut u64,
        value: *mut u64,
        steps: &[Step],
        tables: &Shape,
        arrays: &Shape,
    ) -> Result<(), Fault> {
        let mut at = table;
        for i in 0..steps.len() - 1 {
            let (mut next, wrong) = Self::step(at, &steps[i], tables, arrays);
            if let Some(wrong) = wrong {
                return Err(Self::wrong(ip, f, steps, i, wrong));
            }

            if next == 0 {
                let key = match (&steps[i], &steps[i + 1]) {
                    (Step::Key(key), Step::Key(_)) => key,
                    _ => {
                        let message = format!("{} is not there, and a path makes tables, not arrays", Self::path(steps, i + 1));
                        return Err(ForgeExceptions::raise(ip, f, "System.InvalidOperationException", &message));
                    }
                };

                ForgeTemporaries::hold(at);
                let made = Self::new_table(f, tables, 0);
                ForgeTemporaries::hold(made);
                Self::put(f, at, tables, key, made as u64);
                ForgeTemporaries::release(2);
                next = made as u64;
            }

            at = next as *mut u64;
        }

        match &steps[steps.len() - 1] {
            Step::Key(last) => {
                if !tables.holds(at) {
                    return Err(Self::wrong(ip, f, steps, steps.len() - 1, "a table"));
                }

                if value.is_null() {
                    Self::take(at, tables, Self::index_of(at, tables, last));
                } else {
                    Self::put(f, at, tables, last, value as u64);
                }
            }
            Step::Index(index) => {
                if !arrays.holds(at) {
                    return Err(Self::wrong(ip, f, steps, steps.len() - 1, "an array"));
                }

                if *index >= arrays.count(at, SIZE) {
                    let message = format!("{} is past the array's end", Self::path(steps, steps.len()));
                    return Err(ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &message));
                }

                if value.is_null() {
                    return Err(ForgeExceptions::raise(ip, f, "System.ArgumentException", "an array's item cannot be null (TOML has no null): remove it"));
                }

                ForgeData::set_item(arrays.get(at, ITEMS) as *mut u64, *index, value as u64);
            }
        }

        Ok(())
    }

    // The value at the path in C from the table in B: 0 when the path leads nowhere
    unsafe fn found(ip: *mut ForgeInstruction, f: *mut u64) -> Result<u64, Fault> {
        let table = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if table.is_null() {
            return Err(ForgeData::no_object(ip, f, "the table"));
        }

        let steps = Self::steps(ip, f)?;
        let tables = ForgeData::shape_of(f, TABLE_CLASS);
        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        let mut value = table as u64;
        let mut i = 0;
        while i < steps.len() && value != 0 {
            let (next, wrong) = Self::step(value as *mut u64, &steps[i], &tables, &arrays);
            if let Some(wrong) = wrong {
                return Err(Self::wrong(ip, f, &steps, i, wrong));
            }

            value = next;
            i += 1;
        }

        Ok(value)
    }

    // The item at the index in C of the array in B
    unsafe fn at(ip: *mut ForgeInstruction, f: *mut u64) -> Result<u64, Fault> {
        let array = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if array.is_null() {
            return Err(ForgeData::no_object(ip, f, "the array"));
        }

        let arrays = ForgeData::shape_of(f, ARRAY_CLASS);
        let index = ForgeLibrary::word(f, (*ip).c) as i32;
        let count = arrays.count(array, SIZE) as i32;
        if index < 0 || index >= count {
            let message = format!("index {index} is outside the array (its length {count})");
            return Err(ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &message));
        }

        Ok(ForgeData::item(arrays.get(array, ITEMS) as *mut u64, index as i64))
    }

    unsafe fn fits(value: *mut u64, tables: &Shape, arrays: &Shape) -> bool {
        ForgeStrings::is_string(value) || tables.holds(value) || arrays.holds(value) || ForgeData::boxed(value) != BytecodeTypeKind::Void
    }

    // An array's item: not null, and one of TOML's values
    unsafe fn unfit(ip: *mut ForgeInstruction, f: *mut u64, value: *mut u64) -> Option<Fault> {
        if value.is_null() {
            return Some(ForgeExceptions::raise(ip, f, "System.ArgumentException", "an array's item cannot be null (TOML has no null)"));
        }

        if !Self::fits(value, &ForgeData::shape_of(f, TABLE_CLASS), &ForgeData::shape_of(f, ARRAY_CLASS)) {
            return Some(ForgeExceptions::raise(ip, f, "System.ArgumentException", "TOML holds strings, numbers, bools, tables and arrays"));
        }

        None
    }

    unsafe fn as_int(ip: *mut ForgeInstruction, f: *mut u64, value: u64, path: bool) -> *mut ForgeInstruction {
        let kind = ForgeData::boxed(value as *mut u64);
        if !ForgeData::whole(kind) {
            return Self::not_a(ip, f, value, "an int", path);
        }

        let whole = ForgeData::integer(value as *mut u64, kind);
        if whole < i32::MIN as i64 || whole > i32::MAX as i64 {
            return Self::not_a(ip, f, value, "an int", path);
        }

        ForgeData::answer(ip, f, whole as u64)
    }

    unsafe fn as_long(ip: *mut ForgeInstruction, f: *mut u64, value: u64, path: bool) -> *mut ForgeInstruction {
        let kind = ForgeData::boxed(value as *mut u64);
        if ForgeData::whole(kind) {
            ForgeData::answer(ip, f, ForgeData::integer(value as *mut u64, kind) as u64)
        } else {
            Self::not_a(ip, f, value, "a long", path)
        }
    }

    unsafe fn as_double(ip: *mut ForgeInstruction, f: *mut u64, value: u64, path: bool) -> *mut ForgeInstruction {
        let kind = ForgeData::boxed(value as *mut u64);
        if matches!(kind, BytecodeTypeKind::Void | BytecodeTypeKind::I1) {
            Self::not_a(ip, f, value, "a number", path)
        } else {
            ForgeData::answer(ip, f, ForgeData::real(value as *mut u64, kind).to_bits())
        }
    }

    unsafe fn as_bool(ip: *mut ForgeInstruction, f: *mut u64, value: u64, path: bool) -> *mut ForgeInstruction {
        if ForgeData::boxed(value as *mut u64) == BytecodeTypeKind::I1 {
            ForgeData::answer(ip, f, if *(value as *mut u64).add(1) != 0 { 1 } else { 0 })
        } else {
            Self::not_a(ip, f, value, "a bool", path)
        }
    }

    // The value at C (a path, or an array's index) is not what was asked for. The C# asks whether C is a string; an
    // index is not a reference to ask that of, so the caller says which it is
    unsafe fn not_a(ip: *mut ForgeInstruction, f: *mut u64, value: u64, wanted: &str, path: bool) -> *mut ForgeInstruction {
        let word = ForgeLibrary::word(f, (*ip).c);
        let place = if path && ForgeStrings::is_string(word as *mut u64) {
            format!("'{}'", ForgeStrings::text(word as *mut u64))
        } else {
            format!("item [{}]", word as i32)
        };
        let message = format!("TOML: {place} is {}, not {wanted}", Self::kind_of(f, value));
        ForgeExceptions::raise(ip, f, "System.InvalidCastException", &message)
    }

    unsafe fn wrong(ip: *mut ForgeInstruction, f: *mut u64, steps: &[Step], at: usize, wanted: &str) -> *mut ForgeInstruction {
        let message = format!("{} is not {wanted}", Self::path(steps, at));
        ForgeExceptions::raise(ip, f, "System.InvalidOperationException", &message)
    }

    // What a value is, for a message
    unsafe fn kind_of(f: *mut u64, value: u64) -> &'static str {
        let block = value as *mut u64;
        if block.is_null() {
            return "null";
        }

        if ForgeStrings::is_string(block) {
            return "a string";
        }

        if ForgeData::shape_of(f, TABLE_CLASS).holds(block) {
            return "a table";
        }

        if ForgeData::shape_of(f, ARRAY_CLASS).holds(block) {
            return "an array";
        }

        match ForgeData::boxed(block) {
            BytecodeTypeKind::I1 => "a bool",
            BytecodeTypeKind::I32 | BytecodeTypeKind::I8 => "an int",
            BytecodeTypeKind::I64 => "a long",
            BytecodeTypeKind::F64 | BytecodeTypeKind::F32 => "a double",
            _ => "not a TOML value",
        }
    }

    // The path's first steps, as written
    fn path(steps: &[Step], count: usize) -> String {
        let mut path: Vec<u16> = Vec::new();
        for step in steps.iter().take(count) {
            match step {
                Step::Key(key) => {
                    if !path.is_empty() {
                        path.push(b'.' as u16);
                    }

                    path.extend(Writer::key(key));
                }
                Step::Index(index) => path.extend(format!("[{index}]").encode_utf16()),
            }
        }

        if path.is_empty() { "the table".to_string() } else { format!("'{}'", String::from_utf16_lossy(&path)) }
    }

    // The path in C: keys parted by '.', each bare or quoted ("a.b" or 'a.b'), each followed by any [index]
    unsafe fn steps(ip: *mut ForgeInstruction, f: *mut u64) -> Result<Vec<Step>, Fault> {
        let text = ForgeLibrary::word(f, (*ip).c) as *mut u64;
        if text.is_null() {
            return Err(ForgeData::no_object(ip, f, "the path"));
        }

        let path = ForgeStrings::span(text);
        let mut steps = Vec::new();
        let mut at = 0usize;
        while at < path.len() {
            if path[at] != b'[' as u16 {
                if path[at] == b'"' as u16 || path[at] == b'\'' as u16 {
                    let quote = path[at];
                    at += 1;
                    let mut key = Vec::new();
                    while at < path.len() && path[at] != quote {
                        if quote == b'"' as u16 && path[at] == b'\\' as u16 && at + 1 < path.len() {
                            at += 1;
                        }

                        key.push(path[at]);
                        at += 1;
                    }

                    if at >= path.len() {
                        return Err(Self::bad(ip, f, path, "a quoted key is not closed"));
                    }

                    at += 1;
                    steps.push(Step::Key(key));
                } else {
                    let start = at;
                    while at < path.len() && !matches!(path[at], 0x2E | 0x5B | 0x5D) {
                        at += 1;
                    }

                    if at == start {
                        return Err(Self::bad(ip, f, path, "a key is empty"));
                    }

                    steps.push(Step::Key(path[start..at].to_vec()));
                }
            }

            while at < path.len() && path[at] == b'[' as u16 {
                at += 1;
                let start = at;
                while at < path.len() && is_ascii_digit(path[at]) {
                    at += 1;
                }

                let index = if at == start || at >= path.len() || path[at] != b']' as u16 {
                    None
                } else {
                    String::from_utf16_lossy(&path[start..at]).parse::<i64>().ok()
                };
                let Some(index) = index else {
                    return Err(Self::bad(ip, f, path, "an index is not [digits]"));
                };

                at += 1;
                steps.push(Step::Index(index));
            }

            if at < path.len() {
                if path[at] != b'.' as u16 || at + 1 >= path.len() {
                    return Err(Self::bad(ip, f, path, "expected '.' and a key"));
                }

                at += 1;
            }
        }

        Ok(steps)
    }

    unsafe fn bad(ip: *mut ForgeInstruction, f: *mut u64, path: &[u16], why: &str) -> Fault {
        let message = format!("the path '{}': {why}", String::from_utf16_lossy(path));
        ForgeExceptions::raise(ip, f, "System.FormatException", &message)
    }
}

fn is_ascii_digit(c: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&c)
}

fn is_ascii_letter_or_digit(c: u16) -> bool {
    c < 0x80 && (c as u8).is_ascii_alphanumeric()
}

// A bare key's character
fn bare(c: u16) -> bool {
    is_ascii_letter_or_digit(c) || c == b'_' as u16 || c == b'-' as u16
}

fn hex_digit(c: u16) -> i32 {
    match c {
        0x30..=0x39 => c as i32 - 0x30,
        0x61..=0x66 => c as i32 - 0x61 + 10,
        0x41..=0x46 => c as i32 - 0x41 + 10,
        _ => -1,
    }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

// The C# `Malformed` exception: why a text is not TOML, or a value cannot be written as it
struct Malformed {
    message: String,
}

impl Malformed {
    fn new(message: String) -> Malformed {
        Malformed { message }
    }
}

// The reader's tables and arrays, by number: the C# keeps them by reference (which table a [header] made, which array
// [[headers]] grow), and a document's later lines reach back into them
enum Value {
    Leaf(Node),
    Table(usize),
    Array(usize),
}

struct Table {
    values: Vec<(Vec<u16>, Value)>,

    // Its keys, for finding one without walking them all
    keys: HashMap<Vec<u16>, usize>,
}

struct Reader {
    text: Vec<u16>,
    at: usize,
    line: i32,
    tables: Vec<Table>,
    arrays: Vec<Vec<Value>>,
    current: usize,

    // Tables a [header] made, which no second header may name; arrays [[headers]] made, which only they grow
    headers: HashSet<usize>,
    table_arrays: HashSet<usize>,
}

const ROOT: usize = 0;

impl Reader {
    fn new(text: Vec<u16>) -> Reader {
        Reader {
            text,
            at: 0,
            line: 1,
            tables: vec![Table { values: Vec::new(), keys: HashMap::new() }],
            arrays: Vec::new(),
            current: ROOT,
            headers: HashSet::new(),
            table_arrays: HashSet::new(),
        }
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    fn document(mut self) -> Result<Node, Malformed> {
        self.current = ROOT;
        if self.peek(0) == 0xFEFF {
            self.at += 1;
        }

        loop {
            self.skip_blank();
            if self.done() {
                break;
            }

            if self.peek(0) == b'[' as u16 {
                self.header()?;
            } else {
                self.key_value(self.current)?;
            }

            self.end_line()?;
        }

        Ok(self.node_of(&Value::Table(ROOT)))
    }

    // A value read as the document's node
    fn node_of(&self, value: &Value) -> Node {
        match value {
            Value::Leaf(node) => match node {
                Node::Text(text) => Node::Text(text.clone()),
                Node::Flag(flag) => Node::Flag(*flag),
                Node::Integer(integer) => Node::Integer(*integer),
                Node::Number { value, whole } => Node::Number { value: *value, whole: *whole },
                _ => Node::Nothing,
            },
            Value::Table(table) => Node::Fields(self.tables[*table].values.iter().map(|(key, value)| (key.clone(), self.node_of(value))).collect()),
            Value::Array(array) => Node::Items(self.arrays[*array].iter().map(|value| self.node_of(value)).collect()),
        }
    }

    fn new_table(&mut self) -> usize {
        self.tables.push(Table { values: Vec::new(), keys: HashMap::new() });
        self.tables.len() - 1
    }

    fn peek(&self, offset: usize) -> u16 {
        if self.at + offset < self.text.len() { self.text[self.at + offset] } else { 0 }
    }

    fn next(&mut self) -> u16 {
        let c = self.text[self.at];
        self.at += 1;
        if c == b'\n' as u16 {
            self.line += 1;
        }

        c
    }

    fn fail(&self, message: &str) -> Malformed {
        Malformed::new(format!("TOML line {}: {message}", self.line))
    }

    fn found(&self) -> String {
        if self.done() {
            return " at the end".to_string();
        }

        let c = self.peek(0);
        if c == b'\n' as u16 || c == b'\r' as u16 {
            return " at the line's end".to_string();
        }

        let length = if (0xD800..=0xDBFF).contains(&c) && self.at + 1 < self.text.len() { 2 } else { 1 };
        format!(", found '{}'", String::from_utf16_lossy(&self.text[self.at..self.at + length]))
    }

    fn expect(&mut self, c: u8) -> Result<(), Malformed> {
        if self.peek(0) != c as u16 || self.done() {
            return Err(self.fail(&format!("expected '{}'{}", c as char, self.found())));
        }

        self.next();
        Ok(())
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(0), 0x20 | 0x09) && !self.done() {
            self.at += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek(0) != b'#' as u16 || self.done() {
            return;
        }

        while !self.done() && self.peek(0) != b'\n' as u16 {
            self.at += 1;
        }
    }

    // Spaces, line ends and comments: between lines and inside arrays
    fn skip_blank(&mut self) {
        while !self.done() {
            let c = self.peek(0);
            if matches!(c, 0x20 | 0x09 | 0x0D | 0x0A) {
                self.next();
            } else if c == b'#' as u16 {
                self.skip_comment();
            } else {
                break;
            }
        }
    }

    fn end_line(&mut self) -> Result<(), Malformed> {
        self.skip_spaces();
        self.skip_comment();
        if self.done() {
            return Ok(());
        }

        if self.peek(0) == b'\r' as u16 && self.peek(1) == b'\n' as u16 {
            self.at += 1;
        }

        if self.peek(0) != b'\n' as u16 {
            return Err(self.fail(&format!("expected the line to end{}", self.found())));
        }

        self.next();
        Ok(())
    }

    fn get(&self, table: usize, key: &[u16]) -> Option<&Value> {
        self.tables[table].keys.get(key).map(|at| &self.tables[table].values[*at].1)
    }

    fn put(&mut self, table: usize, key: Vec<u16>, value: Value) {
        let table = &mut self.tables[table];
        if let Some(at) = table.keys.get(&key) {
            table.values[*at] = (key, value);
            return;
        }

        table.keys.insert(key.clone(), table.values.len());
        table.values.push((key, value));
    }

    // [a.b] or [[a.b]]
    fn header(&mut self) -> Result<(), Malformed> {
        self.expect(b'[')?;
        let many = self.peek(0) == b'[' as u16;
        if many {
            self.next();
        }

        self.skip_spaces();
        let mut keys = self.keys()?;
        self.skip_spaces();
        self.expect(b']')?;
        if many {
            self.expect(b']')?;
        }

        let last = keys.pop().expect("a key");
        let mut table = ROOT;
        for key in &keys {
            table = self.descend(table, key)?;
        }

        let existing = match self.get(table, &last) {
            None => None,
            Some(Value::Table(open)) => Some(Value::Table(*open)),
            Some(Value::Array(items)) => Some(Value::Array(*items)),
            Some(Value::Leaf(_)) => Some(Value::Leaf(Node::Nothing)),
        };
        if many {
            let made = self.new_table();
            match existing {
                None => {
                    self.arrays.push(vec![Value::Table(made)]);
                    let items = self.arrays.len() - 1;
                    self.table_arrays.insert(items);
                    self.put(table, last, Value::Array(items));
                }
                Some(Value::Array(items)) if self.table_arrays.contains(&items) => self.arrays[items].push(Value::Table(made)),
                _ => return Err(self.fail(&format!("'{}' is already defined", String::from_utf16_lossy(&last)))),
            }

            self.current = made;
            return Ok(());
        }

        if let Some(existing) = existing {
            match existing {
                Value::Table(open) if self.headers.insert(open) => {
                    self.current = open;
                    return Ok(());
                }
                _ => return Err(self.fail(&format!("table '{}' is already defined", String::from_utf16_lossy(&last)))),
            }
        }

        let table2 = self.new_table();
        self.put(table, last, Value::Table(table2));
        self.headers.insert(table2);
        self.current = table2;
        Ok(())
    }

    // Into a table's key, made when missing; through an array of tables, its last table
    fn descend(&mut self, table: usize, key: &[u16]) -> Result<usize, Malformed> {
        match self.get(table, key) {
            None => {
                let made = self.new_table();
                self.put(table, key.to_vec(), Value::Table(made));
                Ok(made)
            }
            Some(Value::Table(fields)) => Ok(*fields),
            Some(Value::Array(items)) if matches!(self.arrays[*items].last(), Some(Value::Table(_))) => match self.arrays[*items].last() {
                Some(Value::Table(last)) => Ok(*last),
                _ => unreachable!(),
            },
            _ => Err(self.fail(&format!("'{}' is not a table", String::from_utf16_lossy(key)))),
        }
    }

    fn key_value(&mut self, table: usize) -> Result<(), Malformed> {
        let mut keys = self.keys()?;
        self.skip_spaces();
        self.expect(b'=')?;
        self.skip_spaces();
        let value = self.value(0)?;
        let last = keys.pop().expect("a key");
        let mut target = table;
        for key in &keys {
            target = self.descend(target, key)?;
        }

        if self.get(target, &last).is_some() {
            return Err(self.fail(&format!("'{}' is already defined", String::from_utf16_lossy(&last))));
        }

        self.put(target, last, value);
        Ok(())
    }

    // a, "a b", 'a', a.b.c
    fn keys(&mut self) -> Result<Vec<Vec<u16>>, Malformed> {
        let mut made = Vec::new();
        loop {
            let c = self.peek(0);
            if c == b'"' as u16 && !self.done() {
                made.push(self.basic_string()?);
            } else if c == b'\'' as u16 && !self.done() {
                made.push(self.literal_string()?);
            } else {
                let start = self.at;
                while !self.done() && bare(self.peek(0)) {
                    self.at += 1;
                }

                if self.at == start {
                    return Err(self.fail(&format!("expected a key{}", self.found())));
                }

                made.push(self.text[start..self.at].to_vec());
            }

            self.skip_spaces();
            if self.peek(0) != b'.' as u16 || self.done() {
                break;
            }

            self.next();
            self.skip_spaces();
        }

        Ok(made)
    }

    fn value(&mut self, depth: i32) -> Result<Value, Malformed> {
        if depth > ForgeJSONObjects::DEEPEST {
            return Err(self.fail(&format!("values nest deeper than {}", ForgeJSONObjects::DEEPEST)));
        }

        if self.done() {
            return Err(self.fail(&format!("expected a value{}", self.found())));
        }

        match self.peek(0) {
            0x22 => Ok(Value::Leaf(Node::Text(self.basic_string()?))),
            0x27 => Ok(Value::Leaf(Node::Text(self.literal_string()?))),
            0x5B => self.array(depth),
            0x7B => self.inline_table(depth),
            _ => Ok(Value::Leaf(self.scalar()?)),
        }
    }

    fn array(&mut self, depth: i32) -> Result<Value, Malformed> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        loop {
            self.skip_blank();
            if self.peek(0) == b']' as u16 && !self.done() {
                break;
            }

            items.push(self.value(depth + 1)?);
            self.skip_blank();
            if self.peek(0) == b',' as u16 && !self.done() {
                self.next();
                continue;
            }

            if self.peek(0) != b']' as u16 || self.done() {
                return Err(self.fail(&format!("expected ',' or ']' in an array{}", self.found())));
            }
        }

        self.next();
        self.arrays.push(items);
        Ok(Value::Array(self.arrays.len() - 1))
    }

    fn inline_table(&mut self, depth: i32) -> Result<Value, Malformed> {
        self.expect(b'{')?;
        let made = self.new_table();
        self.skip_blank();
        let mut open = self.peek(0) != b'}' as u16;
        while open {
            self.skip_blank();
            let mut keys = self.keys()?;
            self.skip_spaces();
            self.expect(b'=')?;
            self.skip_spaces();
            let value = self.value(depth + 1)?;
            let last = keys.pop().expect("a key");
            let mut target = made;
            for key in &keys {
                target = self.descend(target, key)?;
            }

            if self.get(target, &last).is_some() {
                return Err(self.fail(&format!("'{}' is already defined", String::from_utf16_lossy(&last))));
            }

            self.put(target, last, value);
            self.skip_blank();
            if self.peek(0) == b',' as u16 && !self.done() {
                self.next();
            } else if self.peek(0) == b'}' as u16 && !self.done() {
                open = false;
            } else {
                return Err(self.fail(&format!("expected ',' or '}}' in an inline table{}", self.found())));
            }
        }

        self.expect(b'}')?;
        Ok(Value::Table(made))
    }

    // A line end just after the opening quotes is not the text's
    fn skip_first_newline(&mut self) {
        if self.peek(0) == b'\r' as u16 && self.peek(1) == b'\n' as u16 {
            self.at += 1;
        }

        if self.peek(0) == b'\n' as u16 {
            self.next();
        }
    }

    fn basic_string(&mut self) -> Result<Vec<u16>, Malformed> {
        self.expect(b'"')?;
        let multi = self.peek(0) == b'"' as u16 && self.peek(1) == b'"' as u16;
        if multi {
            self.at += 2;
            self.skip_first_newline();
        } else if self.peek(0) == b'"' as u16 {
            self.next();
            return Ok(Vec::new());
        }

        let mut b: Vec<u16> = Vec::new();
        loop {
            if self.done() {
                return Err(self.fail("a string is not closed"));
            }

            let c = self.peek(0);
            if c == b'"' as u16 {
                if !multi {
                    self.next();
                    break;
                }

                if self.peek(1) == b'"' as u16 && self.peek(2) == b'"' as u16 {
                    // Up to two quotes may stand just inside the closing three
                    let mut quotes = 3;
                    while quotes < 5 && self.peek(quotes) == b'"' as u16 {
                        quotes += 1;
                    }

                    b.extend(std::iter::repeat_n(b'"' as u16, quotes - 3));
                    self.at += quotes;
                    break;
                }

                let next = self.next();
                b.push(next);
                continue;
            }

            if c == b'\n' as u16 && !multi {
                return Err(self.fail("a string is not closed"));
            }

            if c != b'\\' as u16 {
                let next = self.next();
                b.push(next);
                continue;
            }

            self.next();
            if self.done() {
                return Err(self.fail("a string is not closed"));
            }

            let e = self.next();
            match e {
                0x6E => b.push(0x0A),
                0x74 => b.push(0x09),
                0x72 => b.push(0x0D),
                0x22 => b.push(0x22),
                0x5C => b.push(0x5C),
                0x62 => b.push(0x08),
                0x66 => b.push(0x0C),
                0x65 => b.push(0x1B),
                0x75 => b.extend(self.unicode(4)?),
                0x55 => b.extend(self.unicode(8)?),
                0x20 | 0x09 | 0x0D | 0x0A if multi => {
                    // A backslash at a line's end joins the next line, its leading blanks dropped
                    self.at -= 1;
                    if e == 0x0A {
                        self.line -= 1;
                    }

                    self.skip_spaces();
                    if self.peek(0) == b'\r' as u16 {
                        self.next();
                    }

                    if self.peek(0) != b'\n' as u16 {
                        return Err(self.fail("only blanks may follow a line-ending backslash"));
                    }

                    while !self.done() && matches!(self.peek(0), 0x20 | 0x09 | 0x0D | 0x0A) {
                        self.next();
                    }
                }
                _ => return Err(self.fail(&format!("unknown escape '\\{}'", String::from_utf16_lossy(&[e])))),
            }
        }

        Ok(b)
    }

    fn unicode(&mut self, digits: i32) -> Result<Vec<u16>, Malformed> {
        let mut code: i32 = 0;
        for _ in 0..digits {
            let d = hex_digit(self.peek(0));
            if d < 0 || self.done() {
                return Err(self.fail(&format!("expected {digits} hex digits in a \\u escape")));
            }

            self.next();
            code = (code * 16) + d;
            if code > 0x10FFFF {
                return Err(self.fail("\\u escape is not a character"));
            }
        }

        match char::from_u32(code as u32) {
            Some(c) => Ok(c.encode_utf16(&mut [0; 2]).to_vec()),
            None => Err(self.fail("\\u escape is not a character")),
        }
    }

    fn literal_string(&mut self) -> Result<Vec<u16>, Malformed> {
        self.expect(b'\'')?;
        let multi = self.peek(0) == b'\'' as u16 && self.peek(1) == b'\'' as u16;
        if multi {
            self.at += 2;
            self.skip_first_newline();
        } else if self.peek(0) == b'\'' as u16 {
            self.next();
            return Ok(Vec::new());
        }

        let mut b: Vec<u16> = Vec::new();
        loop {
            if self.done() {
                return Err(self.fail("a string is not closed"));
            }

            let c = self.peek(0);
            if c == b'\'' as u16 {
                if !multi {
                    self.next();
                    break;
                }

                if self.peek(1) == b'\'' as u16 && self.peek(2) == b'\'' as u16 {
                    let mut quotes = 3;
                    while quotes < 5 && self.peek(quotes) == b'\'' as u16 {
                        quotes += 1;
                    }

                    b.extend(std::iter::repeat_n(b'\'' as u16, quotes - 3));
                    self.at += quotes;
                    break;
                }
            }

            if c == b'\n' as u16 && !multi {
                return Err(self.fail("a string is not closed"));
            }

            let next = self.next();
            b.push(next);
        }

        Ok(b)
    }

    // true, false, numbers, dates and times
    fn scalar(&mut self) -> Result<Node, Malformed> {
        let start = self.at;
        while !self.done() {
            let c = self.peek(0);

            // 1979-05-27 07:32:00: a date, a space and a time are one value
            if c == b' ' as u16
                && self.at - start == 10
                && self.text[start + 4] == b'-' as u16
                && self.text[start + 7] == b'-' as u16
                && is_ascii_digit(self.peek(1))
            {
                self.at += 1;
                continue;
            }

            if matches!(c, 0x20 | 0x09 | 0x0D | 0x0A | 0x2C | 0x5D | 0x7D | 0x23) {
                break;
            }

            self.at += 1;
        }

        let text = self.text[start..self.at].to_vec();
        let written = String::from_utf16_lossy(&text);
        match written.as_str() {
            "" => return Err(self.fail(&format!("expected a value{}", self.found()))),
            "true" => return Ok(Node::Flag(true)),
            "false" => return Ok(Node::Flag(false)),
            "inf" | "+inf" => return Ok(Node::Number { value: f64::INFINITY, whole: false }),
            "-inf" => return Ok(Node::Number { value: f64::NEG_INFINITY, whole: false }),
            "nan" | "+nan" | "-nan" => return Ok(Node::Number { value: f64::NAN, whole: false }),
            _ => {}
        }

        if Self::date_or_time(&text) {
            return Ok(Node::Text(text));
        }

        self.number(&text, &written)
    }

    fn date_or_time(text: &[u16]) -> bool {
        (text.len() >= 10 && text[4] == b'-' as u16 && text[7] == b'-' as u16 && is_ascii_digit(text[0]))
            || (text.len() >= 8 && text[2] == b':' as u16 && text[5] == b':' as u16 && is_ascii_digit(text[0]))
    }

    fn number(&self, text: &[u16], written: &str) -> Result<Node, Malformed> {
        let mut digits: Vec<u16> = Vec::with_capacity(text.len());
        let mut previous = b' ' as u16;
        for &c in text {
            if c == b'_' as u16 {
                if !is_ascii_letter_or_digit(previous) {
                    return Err(self.not_a_number(written));
                }
            } else {
                digits.push(c);
            }

            previous = c;
        }

        if previous == b'_' as u16 {
            return Err(self.not_a_number(written));
        }

        let clean = digits;
        if clean.starts_with(&units("0x")) {
            return self.based(written, &clean[2..], 16);
        }

        if clean.starts_with(&units("0o")) {
            return self.based(written, &clean[2..], 8);
        }

        if clean.starts_with(&units("0b")) {
            return self.based(written, &clean[2..], 2);
        }

        let signed_at = matches!(clean.first(), Some(&0x2B) | Some(&0x2D));
        let unsigned = if signed_at { &clean[1..] } else { &clean[..] };
        if unsigned.is_empty() || !is_ascii_digit(unsigned[0]) {
            return Err(self.not_a_number(written));
        }

        if unsigned.len() > 1 && unsigned[0] == b'0' as u16 && is_ascii_digit(unsigned[1]) {
            return Err(self.fail(&format!("'{written}' has a leading zero")));
        }

        let signed = if clean.first() == Some(&0x2B) { unsigned } else { &clean[..] };
        if unsigned.iter().any(|&c| c == b'.' as u16 || c == b'e' as u16 || c == b'E' as u16) {
            // A point stands between digits
            if let Some(point) = unsigned.iter().position(|&c| c == b'.' as u16) {
                if point + 1 >= unsigned.len() || !is_ascii_digit(unsigned[point + 1]) {
                    return Err(self.not_a_number(written));
                }
            }

            return match parse_real(signed) {
                Some(real) => Ok(Node::Number { value: real, whole: false }),
                None => Err(self.not_a_number(written)),
            };
        }

        if !unsigned.iter().all(|&c| is_ascii_digit(c)) {
            return Err(self.not_a_number(written));
        }

        match String::from_utf16_lossy(signed).parse::<i64>() {
            Ok(whole) => Ok(Node::Integer(whole)),
            Err(_) => Err(self.fail(&format!("'{written}' does not fit in a long"))),
        }
    }

    fn based(&self, written: &str, digits: &[u16], radix: i64) -> Result<Node, Malformed> {
        if digits.is_empty() {
            return Err(self.not_a_number(written));
        }

        let mut value: i64 = 0;
        for &c in digits {
            let d = hex_digit(c) as i64;
            if d < 0 || d >= radix {
                return Err(self.not_a_number(written));
            }

            if value > (i64::MAX - d) / radix {
                return Err(self.fail(&format!("'{written}' does not fit in a long")));
            }

            value = (value * radix) + d;
        }

        Ok(Node::Integer(value))
    }

    fn not_a_number(&self, written: &str) -> Malformed {
        self.fail(&format!("'{written}' is not a number"))
    }
}

// The C# `double.TryParse(text, AllowLeadingSign | AllowDecimalPoint | AllowExponent, InvariantCulture)`: a sign, digits
// with at most one point, then an exponent of `e` or `E`, a sign and digits
fn parse_real(text: &[u16]) -> Option<f64> {
    let mut at = 0;
    if at < text.len() && (text[at] == b'-' as u16 || text[at] == b'+' as u16) {
        at += 1;
    }

    let mut digits = 0;
    let mut point = false;
    while at < text.len() {
        let c = text[at];
        if is_ascii_digit(c) {
            digits += 1;
        } else if c == b'.' as u16 && !point {
            point = true;
        } else {
            break;
        }

        at += 1;
    }

    if digits == 0 {
        return None;
    }

    if at < text.len() && (text[at] == b'e' as u16 || text[at] == b'E' as u16) {
        at += 1;
        if at < text.len() && (text[at] == b'-' as u16 || text[at] == b'+' as u16) {
            at += 1;
        }

        let start = at;
        while at < text.len() && is_ascii_digit(text[at]) {
            at += 1;
        }

        if at == start {
            return None;
        }
    }

    if at != text.len() {
        return None;
    }

    String::from_utf16_lossy(text).parse::<f64>().ok()
}

struct Writer {
    text: Vec<u16>,
}

impl Writer {
    fn new() -> Writer {
        Writer { text: Vec::new() }
    }

    fn append(&mut self, text: &str) {
        self.text.extend(text.encode_utf16());
    }

    fn is_table_array(node: &Node) -> bool {
        match node {
            Node::Items(items) if !items.is_empty() => items.iter().all(|item| matches!(item, Node::Fields(_))),
            _ => false,
        }
    }

    fn plain(node: &Node) -> bool {
        !matches!(node, Node::Nothing | Node::Fields(_)) && !Self::is_table_array(node)
    }

    fn table(&mut self, table: &[(Vec<u16>, Node)], path: &[u16]) -> Result<(), Malformed> {
        for (key, value) in table {
            if !Self::plain(value) {
                continue;
            }

            self.text.extend(Self::key(key));
            self.append(" = ");
            self.inline(value)?;
            self.append("\n");
        }

        for (key, value) in table {
            let Node::Fields(inner) = value else {
                continue;
            };
            let name = Self::name(path, key);

            // A table of only tables needs no header of its own: theirs make it
            if inner.is_empty() || inner.iter().any(|p| Self::plain(&p.1)) {
                if !self.text.is_empty() {
                    self.append("\n");
                }

                self.append("[");
                self.text.extend(&name);
                self.append("]\n");
            }

            self.table(inner, &name)?;
        }

        for (key, value) in table {
            if !Self::is_table_array(value) {
                continue;
            }

            let name = Self::name(path, key);
            let Node::Items(items) = value else {
                continue;
            };
            for item in items {
                if !self.text.is_empty() {
                    self.append("\n");
                }

                self.append("[[");
                self.text.extend(&name);
                self.append("]]\n");
                if let Node::Fields(fields) = item {
                    self.table(fields, &name)?;
                }
            }
        }

        Ok(())
    }

    // A key's dotted name below its table's
    fn name(path: &[u16], key: &[u16]) -> Vec<u16> {
        let mut name = path.to_vec();
        if !name.is_empty() {
            name.push(b'.' as u16);
        }

        name.extend(Self::key(key));
        name
    }

    fn key(key: &[u16]) -> Vec<u16> {
        if key.is_empty() {
            return units("\"\"");
        }

        if key.iter().any(|&c| !bare(c)) {
            return Self::quoted(key);
        }

        key.to_vec()
    }

    fn quoted(text: &[u16]) -> Vec<u16> {
        let mut b: Vec<u16> = Vec::with_capacity(text.len() + 2);
        b.push(b'"' as u16);
        for &c in text {
            match c {
                0x22 => b.extend(units("\\\"")),
                0x5C => b.extend(units("\\\\")),
                0x0A => b.extend(units("\\n")),
                0x0D => b.extend(units("\\r")),
                0x09 => b.extend(units("\\t")),
                _ if c < 0x20 || c == 0x7F => b.extend(units(&format!("\\u{c:04X}"))),
                _ => b.push(c),
            }
        }

        b.push(b'"' as u16);
        b
    }

    fn inline(&mut self, node: &Node) -> Result<(), Malformed> {
        match node {
            Node::Nothing => return Err(Malformed::new("TOML has no null".to_string())),
            Node::Text(text) => self.text.extend(Self::quoted(text)),
            Node::Flag(flag) => self.append(if *flag { "true" } else { "false" }),
            Node::Integer(integer) => self.append(&integer.to_string()),
            Node::Number { value, .. } => self.append(&Self::real(*value)),
            Node::Items(items) => {
                self.append("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.append(", ");
                    }

                    self.inline(item)?;
                }

                self.append("]");
            }
            Node::Fields(fields) => {
                let mut first = true;
                for (key, value) in fields {
                    if matches!(value, Node::Nothing) {
                        continue;
                    }

                    self.append(if first { "{ " } else { ", " });
                    self.text.extend(Self::key(key));
                    self.append(" = ");
                    self.inline(value)?;
                    first = false;
                }

                self.append(if first { "{}" } else { " }" });
            }
        }

        Ok(())
    }

    // Always with a point or an exponent, or it would read back as an integer
    fn real(value: f64) -> String {
        if value.is_nan() {
            return "nan".to_string();
        }

        if value == f64::INFINITY {
            return "inf".to_string();
        }

        if value == f64::NEG_INFINITY {
            return "-inf".to_string();
        }

        let text = round_trip_invariant(value);
        if text.contains(['.', 'E', 'e']) { text } else { text + ".0" }
    }
}
