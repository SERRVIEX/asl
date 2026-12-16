//! A file's tables to bytes and back, every count, index and length checked as it is
//! read (a damaged or hostile file is refused, never trusted).

use std::collections::HashMap;
use std::fmt;

use sha2::{Digest, Sha256};

use super::compact_metadata::ASLXMetadataOffsets;
use super::file::*;

/// Why a compiled file is refused: damaged, not verified, or needing what this runtime or host does not provide.
#[derive(Clone, Debug, PartialEq)]
pub struct ASLXException {
    /// Every problem found (the first twenty at most).
    pub problems: Vec<String>,
}

impl ASLXException {
    /// A refusal for these problems.
    pub fn new(problems: Vec<String>) -> ASLXException {
        ASLXException { problems }
    }

    /// A refusal for one problem.
    pub fn one(problem: impl Into<String>) -> ASLXException {
        ASLXException { problems: vec![problem.into()] }
    }

    /// The message: the first problem, and how many more there are.
    pub fn message(&self) -> String {
        match self.problems.len() {
            0 => "the file cannot be loaded".to_string(),
            1 => self.problems[0].clone(),
            n => format!("{} (and {} more)", self.problems[0], n - 1),
        }
    }
}

impl fmt::Display for ASLXException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ASLXException {}

pub type ASLXResult<T> = Result<T, ASLXException>;

/// Bytes being written: little-endian fixed widths, LEB128 numbers, zigzag signed ones.
#[derive(Default)]
pub(crate) struct WriterBuffer {
    bytes: Vec<u8>,
}

impl WriterBuffer {
    pub fn new() -> WriterBuffer {
        WriterBuffer { bytes: Vec::with_capacity(256) }
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn uvar64(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.bytes.push((value as u8) | 0x80);
            value >>= 7;
        }

        self.bytes.push(value as u8);
    }

    /// An int as the C# writes one: its 32 bits, unsigned.
    pub fn uvar(&mut self, value: i32) {
        self.uvar64(value as u32 as u64);
    }

    pub fn svar(&mut self, value: i64) {
        self.uvar64(((value << 1) ^ (value >> 63)) as u64);
    }

    pub fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    /// An index that may be none: 0 for none, the index plus one otherwise.
    pub fn r#ref(&mut self, index: i32) {
        self.uvar(if index < 0 { 0 } else { index + 1 });
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub fn written(&self) -> &[u8] {
        &self.bytes
    }
}

/// One section being read.
pub(crate) struct ReaderSpan<'a> {
    bytes: &'a [u8],
    section: &'static str,
    at: usize,
}

impl<'a> ReaderSpan<'a> {
    pub fn new(bytes: &'a [u8], section: &'static str) -> ReaderSpan<'a> {
        ReaderSpan { bytes, section, at: 0 }
    }

    /// Where it is in its section.
    pub fn position(&self) -> usize {
        self.at
    }

    pub fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn bad(&self, what: impl AsRef<str>) -> ASLXException {
        ASLXException::one(format!("{}: {} (at byte {})", self.section, what.as_ref(), self.at))
    }

    pub fn byte(&mut self) -> ASLXResult<u8> {
        if self.at >= self.bytes.len() {
            return Err(self.bad("ends early"));
        }

        let value = self.bytes[self.at];
        self.at += 1;
        Ok(value)
    }

    pub fn u16(&mut self) -> ASLXResult<u16> {
        if self.left() < 2 {
            return Err(self.bad("ends early"));
        }

        let value = u16::from_le_bytes([self.bytes[self.at], self.bytes[self.at + 1]]);
        self.at += 2;
        Ok(value)
    }

    pub fn uvar64(&mut self) -> ASLXResult<u64> {
        let mut value: u64 = 0;
        let mut shift = 0;
        loop {
            if shift >= 70 {
                return Err(self.bad("a number is too long"));
            }

            let b = self.byte()?;
            if shift == 63 && b > 1 {
                return Err(self.bad("a number does not fit 64 bits"));
            }

            value |= ((b & 0x7F) as u64) << shift;
            if b & 0x80 == 0 {
                if b == 0 && shift > 0 {
                    return Err(self.bad("a number is written overlong"));
                }

                return Ok(value);
            }

            shift += 7;
        }
    }

    pub fn uvar(&mut self) -> ASLXResult<i32> {
        let value = self.uvar64()?;
        if value > i32::MAX as u64 {
            return Err(self.bad("a number is too large"));
        }

        Ok(value as i32)
    }

    pub fn svar(&mut self) -> ASLXResult<i64> {
        let value = self.uvar64()?;
        Ok(((value >> 1) as i64) ^ -((value & 1) as i64))
    }

    pub fn f64(&mut self) -> ASLXResult<f64> {
        if self.left() < 8 {
            return Err(self.bad("ends early"));
        }

        let mut bits = [0u8; 8];
        bits.copy_from_slice(&self.bytes[self.at..self.at + 8]);
        self.at += 8;
        Ok(f64::from_bits(u64::from_le_bytes(bits)))
    }

    pub fn r#ref(&mut self) -> ASLXResult<i32> {
        Ok(self.uvar()? - 1)
    }

    /// A count of entries each at least `least` bytes long: never more than the bytes left could hold.
    pub fn count(&mut self, least: usize) -> ASLXResult<usize> {
        let count = self.uvar()? as usize;
        if (count as u64) * (least as u64) > self.left() as u64 {
            return Err(self.bad(format!("a count of {} is more than the bytes left", count)));
        }

        Ok(count)
    }

    pub fn take(&mut self, length: usize) -> ASLXResult<&'a [u8]> {
        if length > self.left() {
            return Err(self.bad("ends early"));
        }

        let taken = &self.bytes[self.at..self.at + length];
        self.at += length;
        Ok(taken)
    }

    pub fn end(&self) -> ASLXResult<()> {
        if self.at != self.bytes.len() {
            return Err(self.bad(format!("{} bytes are left over", self.left())));
        }

        Ok(())
    }
}

// The strings, numbered in the order they are first named
#[derive(Default)]
struct Strings {
    order: Vec<String>,
    index: HashMap<String, i32>,
}

impl Strings {
    fn of(&mut self, text: &str) -> i32 {
        if let Some(index) = self.index.get(text) {
            return *index;
        }

        let index = self.order.len() as i32;
        self.order.push(text.to_string());
        self.index.insert(text.to_string(), index);
        index
    }
}

/// Writes and reads files.
pub struct ASLXCodec;

impl ASLXCodec {
    /// The file's bytes (its budget's string bytes set to what the strings take).
    pub fn write(file: &mut ASLXFile) -> Vec<u8> {
        let mut strings = Strings::default();
        let mut sections: Vec<(u32, WriterBuffer)> = Vec::new();

        fn str_(strings: &mut Strings, w: &mut WriterBuffer, text: &str) {
            w.uvar(strings.of(text));
        }

        fn strs(strings: &mut Strings, w: &mut WriterBuffer, texts: &[String]) {
            w.uvar(texts.len() as i32);
            for text in texts {
                str_(strings, w, text);
            }
        }

        fn ints(w: &mut WriterBuffer, values: &[i32]) {
            w.uvar(values.len() as i32);
            for value in values {
                w.uvar(*value);
            }
        }

        fn bc_type(w: &mut WriterBuffer, r#type: &ASLXBytecodeType) {
            w.byte(r#type.kind);
            if r#type.kind == 7 || r#type.kind == 8 {
                w.r#ref(r#type.aggregate);
            }
        }

        // META
        let mut meta = WriterBuffer::new();
        str_(&mut strings, &mut meta, &file.compiler_version);
        str_(&mut strings, &mut meta, &file.module_name);
        strs(&mut strings, &mut meta, &file.files);
        strs(&mut strings, &mut meta, &file.api_files);
        strs(&mut strings, &mut meta, &file.library_files);
        sections.push((ASLXFormat::SECTION_META, meta));

        // STRINGS: filled last, once every other section has named its strings
        sections.push((ASLXFormat::SECTION_STRINGS, WriterBuffer::new()));

        // TYPEREFS
        let mut types = WriterBuffer::new();
        types.uvar(file.types.len() as i32);
        for t in &file.types {
            types.byte(t.tag);
            match t.tag {
                ASLXTypeRef::AGGREGATE => {
                    types.uvar(t.symbol);
                    ints(&mut types, &t.types);
                }
                ASLXTypeRef::PARAMETER => types.uvar(t.symbol),
                ASLXTypeRef::ARRAY => {
                    types.uvar(t.element);
                    types.uvar(t.rank);
                }
                ASLXTypeRef::TUPLE | ASLXTypeRef::UNION => ints(&mut types, &t.types),
                ASLXTypeRef::NULLABLE => types.uvar(t.element),
                ASLXTypeRef::RECORD => {
                    types.uvar(t.element);
                    types.uvar(t.second);
                }
                ASLXTypeRef::LITERAL => {
                    types.uvar(t.element);
                    types.byte(t.literal_kind);
                    match t.literal_kind {
                        0 => str_(&mut strings, &mut types, &t.literal_string),
                        1 => types.svar(t.literal_integer),
                        2 => types.f64(t.literal_real),
                        _ => types.byte(if t.literal_bool { 1 } else { 0 }),
                    }

                    str_(&mut strings, &mut types, &t.text);
                }
                _ => {}
            }
        }

        sections.push((ASLXFormat::SECTION_TYPE_REFS, types));

        // IMPORTS
        let mut imports = WriterBuffer::new();
        imports.uvar(file.imports.len() as i32);
        for import in &file.imports {
            imports.byte(import.kind);
            match import.kind {
                ASLXImport::MODULE => str_(&mut strings, &mut imports, &import.name),
                ASLXImport::TYPE => {
                    str_(&mut strings, &mut imports, &import.module_path);
                    str_(&mut strings, &mut imports, &import.name);
                    imports.uvar(import.arity);
                }
                ASLXImport::NESTED_TYPE => {
                    imports.uvar(import.parent);
                    str_(&mut strings, &mut imports, &import.name);
                    imports.uvar(import.arity);
                }
                ASLXImport::FIELD | ASLXImport::ENUM_MEMBER => {
                    imports.uvar(import.parent);
                    str_(&mut strings, &mut imports, &import.name);
                }
                ASLXImport::METHOD => {
                    imports.uvar(import.parent);
                    imports.byte(import.symbol_kind);
                    str_(&mut strings, &mut imports, &import.name);
                    str_(&mut strings, &mut imports, &import.signature);
                    imports.byte(import.flags);
                    imports.uvar(import.nth);
                }
                _ => {
                    imports.uvar(import.parent);
                    imports.uvar(import.arity);
                }
            }
        }

        imports.uvar(file.natives.len() as i32);
        for native in &file.natives {
            imports.uvar(native.symbol);
            str_(&mut strings, &mut imports, &native.name);
            str_(&mut strings, &mut imports, &native.signature);
        }

        sections.push((ASLXFormat::SECTION_IMPORTS, imports));

        // TYPES (the definitions)
        let mut defs = WriterBuffer::new();
        defs.uvar(file.definitions.len() as i32);
        for d in &file.definitions {
            defs.byte(d.kind);
            str_(&mut strings, &mut defs, &d.name);
            defs.r#ref(d.container);
            defs.uvar(d.modifiers);
            defs.uvar(d.file);
            match d.kind {
                ASLXDefinition::TYPE_KIND => {
                    defs.byte(d.aggregate_kind);
                    defs.uvar(d.own_arity);
                    defs.uvar(d.inherited_type_parameters);
                    defs.byte(d.type_flags);
                    defs.r#ref(d.instantiated_from);
                    ints(&mut defs, &d.type_arguments);
                    ints(&mut defs, &d.type_parameters);
                    defs.r#ref(d.constructed_self);
                    defs.r#ref(d.base_type);
                    ints(&mut defs, &d.interfaces);
                    defs.r#ref(d.backing_type);
                    ints(&mut defs, &d.members);
                    strs(&mut strings, &mut defs, &d.attributes);
                }
                ASLXDefinition::TYPE_PARAMETER_KIND => {
                    defs.uvar(d.ordinal);
                    defs.r#ref(d.base_constraint);
                    ints(&mut defs, &d.interface_constraints);
                }
                ASLXDefinition::FIELD_KIND => {
                    defs.uvar(d.r#type);
                    defs.byte(d.field_flags);
                    defs.svar(d.slot_index);
                }
                ASLXDefinition::ENUM_MEMBER_KIND => defs.svar(d.value),
                ASLXDefinition::PARAMETER_KIND => {
                    defs.uvar(d.r#type);
                    defs.uvar(d.ordinal);
                    defs.byte(d.mode);
                    defs.byte(d.parameter_flags);
                    defs.byte(d.group);
                    str_(&mut strings, &mut defs, &d.group_label);
                    str_(&mut strings, &mut defs, &d.local_name);
                    defs.r#ref(d.group_props);
                    defs.byte(d.default_kind);
                    if d.default_kind == 1 || d.default_kind == 2 {
                        defs.byte(d.default_literal);
                        str_(&mut strings, &mut defs, &d.default_text);
                    }
                }
                ASLXDefinition::METHOD_KIND => {
                    defs.byte(d.symbol_kind);
                    defs.uvar(d.intrinsic);
                    defs.u16(d.method_flags);
                    defs.r#ref(d.instantiated_from);
                    ints(&mut defs, &d.type_arguments);
                    defs.uvar(d.operator);
                    ints(&mut defs, &d.type_parameters);
                    ints(&mut defs, &d.parameters);
                    defs.uvar(d.return_type);
                    defs.svar(d.method_index);
                }
                _ => {}
            }
        }

        sections.push((ASLXFormat::SECTION_TYPES, defs));

        // CODE
        let mut code = WriterBuffer::new();
        code.uvar(file.functions.len() as i32);
        for function in &file.functions {
            code.r#ref(function.symbol);
            str_(&mut strings, &mut code, &function.name);
            bc_type(&mut code, &function.return_type);
            code.uvar(function.parameter_types.len() as i32);
            for parameter in &function.parameter_types {
                bc_type(&mut code, parameter);
            }

            code.uvar(function.register_count);
            code.uvar(function.blocks.len() as i32);
            for block in &function.blocks {
                code.uvar(block.len() as i32);
                for ip in block {
                    code.byte(ip.op);
                    code.byte(ip.flags);
                    if ip.flags & ASLXInstruction::HAS_RESULT != 0 {
                        code.uvar(ip.result);
                    }

                    if ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0 {
                        code.uvar(ip.result_slot_width);
                    }

                    bc_type(&mut code, &ip.r#type);
                    if ip.flags & ASLXInstruction::HAS_DECLARED_TYPE != 0 {
                        code.uvar(ip.declared_type);
                    }

                    if ip.flags & ASLXInstruction::HAS_SYMBOL != 0 {
                        code.uvar(ip.symbol);
                    }

                    if ip.flags & ASLXInstruction::HAS_UNWIND != 0 {
                        code.uvar(ip.unwind);
                    }

                    code.uvar(ip.operands.len() as i32);
                    for operand in &ip.operands {
                        code.byte(operand.kind);
                        match operand.kind {
                            ASLXOperand::INTEGER => code.svar(operand.constant),
                            ASLXOperand::REAL => code.f64(f64::from_bits(operand.constant as u64)),
                            ASLXOperand::SLOT => {
                                code.uvar(operand.index);
                                code.byte(operand.width);
                                code.byte(if operand.is_float { 1 } else { 0 });
                            }
                            ASLXOperand::NONE => {}
                            _ => code.uvar(operand.index),
                        }
                    }

                    if ip.flags & ASLXInstruction::HAS_EXTRAS != 0 {
                        code.byte(ip.extras);
                        if ip.extras & ASLXInstruction::EXTRA_INTEGER != 0 {
                            code.svar(ip.integer);
                        }

                        if ip.extras & ASLXInstruction::EXTRA_REAL != 0 {
                            code.f64(ip.real);
                        }

                        if ip.extras & ASLXInstruction::EXTRA_TEXT != 0 {
                            str_(&mut strings, &mut code, &ip.text);
                        }

                        if ip.extras & ASLXInstruction::EXTRA_SECOND_TYPE != 0 {
                            bc_type(&mut code, &ip.second_type);
                        }

                        if ip.extras & ASLXInstruction::EXTRA_CASES != 0 {
                            code.uvar(ip.case_values.len() as i32);
                            for (value, block) in ip.case_values.iter().zip(&ip.case_blocks) {
                                code.svar(*value);
                                code.uvar(*block);
                            }
                        }

                        if ip.extras & ASLXInstruction::EXTRA_MEMBER != 0 {
                            str_(&mut strings, &mut code, &ip.member);
                        }
                    }
                }
            }
        }

        sections.push((ASLXFormat::SECTION_CODE, code));

        // EXPORTS
        let mut exports = WriterBuffer::new();
        exports.uvar(file.exports.len() as i32);
        for export in &file.exports {
            exports.uvar(export.function);
            exports.byte(export.kind);
            str_(&mut strings, &mut exports, &export.name);
        }

        ints(&mut exports, &file.static_initializers);
        ints(&mut exports, &file.generic_static_initializers);
        sections.push((ASLXFormat::SECTION_EXPORTS, exports));

        // DYNAMIC
        let mut dynamic = WriterBuffer::new();
        ints(&mut dynamic, &file.constructed_bases);
        ints(&mut dynamic, &file.dynamic_delegates);
        dynamic.uvar(file.dynamic_parameters.len() as i32);
        for (method, parameters) in &file.dynamic_parameters {
            dynamic.uvar(*method);
            ints(&mut dynamic, parameters);
        }

        dynamic.uvar(file.dynamic_functions.len() as i32);
        for (method, overloads) in &file.dynamic_functions {
            dynamic.uvar(*method);
            ints(&mut dynamic, overloads);
        }

        dynamic.uvar(file.dynamic_methods.len() as i32);
        for (r#type, name, overloads) in &file.dynamic_methods {
            dynamic.uvar(*r#type);
            str_(&mut strings, &mut dynamic, name);
            ints(&mut dynamic, overloads);
        }

        dynamic.uvar(file.dynamic_array_methods.len() as i32);
        for (name, overloads) in &file.dynamic_array_methods {
            str_(&mut strings, &mut dynamic, name);
            ints(&mut dynamic, overloads);
        }

        dynamic.uvar(file.dynamic_type_methods.len() as i32);
        for (name, overloads) in &file.dynamic_type_methods {
            str_(&mut strings, &mut dynamic, name);
            ints(&mut dynamic, overloads);
        }

        dynamic.uvar(file.static_sites);
        sections.push((ASLXFormat::SECTION_DYNAMIC, dynamic));

        // DEBUG (its strings named before the table is written, the budget counts the table)
        let mut debug: Option<WriterBuffer> = None;
        if let Some(lines) = &file.debug {
            let mut w = WriterBuffer::new();
            for function in lines {
                w.uvar(function.file);
                w.uvar(function.instructions.len() as i32);
                let mut last = 0;
                for i in 0..function.instructions.len() {
                    w.uvar(function.instructions[i] - last);
                    last = function.instructions[i];
                    w.uvar(function.lines[i]);
                    w.uvar(function.columns[i]);
                }

                strs(&mut strings, &mut w, &function.parameter_names);
                strs(&mut strings, &mut w, &function.block_names);
            }

            debug = Some(w);
        }

        // BUDGET (its string bytes are the table's, every string now named)
        file.budget.string_bytes = strings.order.iter().map(|s| WTF8::encode(s).len() as i64).sum();
        let mut budget = WriterBuffer::new();
        budget.uvar64(file.budget.functions as u64);
        budget.uvar64(file.budget.instructions as u64);
        budget.uvar64(file.budget.most_registers as u64);
        budget.uvar64(file.budget.most_slots as u64);
        budget.uvar64(file.budget.static_words as u64);
        budget.uvar64(file.budget.string_bytes as u64);
        sections.push((ASLXFormat::SECTION_BUDGET, budget));
        if let Some(debug) = debug {
            sections.push((ASLXFormat::SECTION_DEBUG, debug));
        }

        // STRINGS, now that every one is named
        {
            let section = &mut sections[1].1;
            section.uvar(strings.order.len() as i32);
            for text in &strings.order {
                let bytes = WTF8::encode(text);
                section.uvar(bytes.len() as i32);
                section.bytes(&bytes);
            }
        }

        let mut whole: Vec<u8> = Vec::with_capacity(
            ASLXFormat::HEADER_SIZE + sections.len() * 12 + sections.iter().map(|(_, b)| b.len()).sum::<usize>(),
        );
        whole.extend_from_slice(&ASLXFormat::MAGIC);
        whole.extend_from_slice(&file.version.to_le_bytes());
        whole.extend_from_slice(&file.flags.to_le_bytes());
        whole.extend_from_slice(&(sections.len() as u32).to_le_bytes());
        whole.extend_from_slice(&file.source_hash);
        whole.extend_from_slice(&[0u8; 32]);
        let mut offset = ASLXFormat::HEADER_SIZE + sections.len() * 12;
        for (id, bytes) in &sections {
            whole.extend_from_slice(&id.to_le_bytes());
            whole.extend_from_slice(&(offset as u32).to_le_bytes());
            whole.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            offset += bytes.len();
        }

        for (_, bytes) in &sections {
            whole.extend_from_slice(bytes.written());
        }

        let hash = Self::content_hash(&whole);
        whole[48..80].copy_from_slice(&hash);
        whole
    }

    /// SHA-256 over the header before the content hash and everything after the header.
    pub fn content_hash(bytes: &[u8]) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(&bytes[..48]);
        hash.update(&bytes[ASLXFormat::HEADER_SIZE..]);
        hash.finalize().into()
    }

    /// Decodes one type record: shared by the complete reader and the compact runtime catalog.
    pub(crate) fn read_type(r: &mut ReaderSpan, table: &[String]) -> ASLXResult<ASLXTypeRef> {
        let mut t = ASLXTypeRef::new(r.byte()?);
        match t.tag {
            0..=ASLXTypeRef::OBJECT => {}
            ASLXTypeRef::AGGREGATE => {
                t.symbol = r.uvar()?;
                t.types = read_ints(r)?;
            }
            ASLXTypeRef::PARAMETER => t.symbol = r.uvar()?,
            ASLXTypeRef::ARRAY => {
                t.element = r.uvar()?;
                t.rank = r.uvar()?;
            }
            ASLXTypeRef::TUPLE | ASLXTypeRef::UNION => t.types = read_ints(r)?,
            ASLXTypeRef::NULLABLE => t.element = r.uvar()?,
            ASLXTypeRef::RECORD => {
                t.element = r.uvar()?;
                t.second = r.uvar()?;
            }
            ASLXTypeRef::LITERAL => {
                t.element = r.uvar()?;
                t.literal_kind = r.byte()?;
                match t.literal_kind {
                    0 => t.literal_string = read_string(r, table)?,
                    1 => t.literal_integer = r.svar()?,
                    2 => t.literal_real = r.f64()?,
                    3 => {
                        let b = r.byte()?;
                        if b > 1 {
                            return Err(r.bad("a bool literal is neither 0 nor 1"));
                        }

                        t.literal_bool = b == 1;
                    }
                    kind => return Err(r.bad(format!("literal kind {} does not exist", kind))),
                }

                t.text = read_string(r, table)?;
            }
            tag => return Err(r.bad(format!("type tag {} does not exist", tag))),
        }

        Ok(t)
    }

    /// Decodes one definition, keeping none of the others.
    pub(crate) fn read_definition(r: &mut ReaderSpan, table: &[String]) -> ASLXResult<ASLXDefinition> {
        let mut d = ASLXDefinition { kind: r.byte()?, ..Default::default() };
        d.name = read_string(r, table)?;
        d.container = r.r#ref()?;
        d.modifiers = r.uvar()?;
        d.file = r.uvar()?;
        match d.kind {
            ASLXDefinition::MODULE_KIND => {}
            ASLXDefinition::TYPE_KIND => {
                d.aggregate_kind = r.byte()?;
                d.own_arity = r.uvar()?;
                d.inherited_type_parameters = r.uvar()?;
                d.type_flags = r.byte()?;
                d.instantiated_from = r.r#ref()?;
                d.type_arguments = read_ints(r)?;
                d.type_parameters = read_ints(r)?;
                d.constructed_self = r.r#ref()?;
                d.base_type = r.r#ref()?;
                d.interfaces = read_ints(r)?;
                d.backing_type = r.r#ref()?;
                d.members = read_ints(r)?;
                d.attributes = read_strings(r, table)?;
            }
            ASLXDefinition::TYPE_PARAMETER_KIND => {
                d.ordinal = r.uvar()?;
                d.base_constraint = r.r#ref()?;
                d.interface_constraints = read_ints(r)?;
            }
            ASLXDefinition::FIELD_KIND => {
                d.r#type = r.uvar()?;
                d.field_flags = r.byte()?;
                d.slot_index = r.svar()?;
            }
            ASLXDefinition::ENUM_MEMBER_KIND => d.value = r.svar()?,
            ASLXDefinition::PARAMETER_KIND => {
                d.r#type = r.uvar()?;
                d.ordinal = r.uvar()?;
                d.mode = r.byte()?;
                d.parameter_flags = r.byte()?;
                d.group = r.byte()?;
                d.group_label = read_string(r, table)?;
                d.local_name = read_string(r, table)?;
                d.group_props = r.r#ref()?;
                d.default_kind = r.byte()?;
                if d.default_kind > 3 {
                    return Err(r.bad(format!("default kind {} does not exist", d.default_kind)));
                }

                if d.default_kind == 1 || d.default_kind == 2 {
                    d.default_literal = r.byte()?;
                    d.default_text = read_string(r, table)?;
                }
            }
            ASLXDefinition::METHOD_KIND => {
                d.symbol_kind = r.byte()?;
                d.intrinsic = r.uvar()?;
                d.method_flags = r.u16()?;
                d.instantiated_from = r.r#ref()?;
                d.type_arguments = read_ints(r)?;
                d.operator = r.uvar()?;
                d.type_parameters = read_ints(r)?;
                d.parameters = read_ints(r)?;
                d.return_type = r.uvar()?;
                d.method_index = r.svar()?;
            }
            kind => return Err(r.bad(format!("definition kind {} does not exist", kind))),
        }

        Ok(d)
    }

    /// A file's tables, read and bounds-checked (the content hash checked unless `verify_hash` is false).
    pub fn read(bytes: &[u8], verify_hash: bool) -> ASLXResult<ASLXFile> {
        Self::read_with_offsets(bytes, verify_hash, None)
    }

    /// [`ASLXCodec::read`], noting where each type and definition record starts in the bytes (what the compact
    /// runtime catalog decodes again on demand).
    pub(crate) fn read_with_offsets(bytes: &[u8], verify_hash: bool, mut metadata_offsets: Option<&mut ASLXMetadataOffsets>) -> ASLXResult<ASLXFile> {
        if bytes.len() < ASLXFormat::HEADER_SIZE {
            return Err(ASLXException::one(format!("not an ASLX file: {} bytes is shorter than the header", bytes.len())));
        }

        if bytes[..8] != ASLXFormat::MAGIC {
            return Err(ASLXException::one("not an ASLX file: the magic is wrong"));
        }

        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let mut file = ASLXFile { version: u16_at(8), flags: u16_at(10), ..Default::default() };
        file.source_hash.copy_from_slice(&bytes[16..48]);
        if file.version != ASLXFormat::VERSION {
            return Err(ASLXException::one(format!(
                "format version {}: this runtime reads version {}",
                file.version,
                ASLXFormat::VERSION
            )));
        }

        if file.flags & !ASLXFormat::KNOWN_FLAGS != 0 {
            return Err(ASLXException::one(format!("unknown flags 0x{:04x}", file.flags)));
        }

        if verify_hash && Self::content_hash(bytes)[..] != bytes[48..80] {
            return Err(ASLXException::one("the content hash does not match: the file is damaged"));
        }

        let section_count = u32_at(12);
        if section_count > 16 || ASLXFormat::HEADER_SIZE as u64 + section_count as u64 * 12 > bytes.len() as u64 {
            return Err(ASLXException::one(format!("a directory of {} sections does not fit the file", section_count)));
        }

        let mut found: HashMap<u32, (usize, usize)> = HashMap::new();
        let mut expected: u64 = ASLXFormat::HEADER_SIZE as u64 + section_count as u64 * 12;
        let mut last_id = 0u32;
        for i in 0..section_count as usize {
            let at = ASLXFormat::HEADER_SIZE + i * 12;
            let id = u32_at(at);
            let offset = u32_at(at + 4) as u64;
            let length = u32_at(at + 8) as u64;
            if !(ASLXFormat::SECTION_META..=ASLXFormat::SECTION_DEBUG).contains(&id) {
                return Err(ASLXException::one(format!("unknown section {}", id)));
            }

            if id <= last_id {
                return Err(ASLXException::one(format!("section {} is out of order or repeated", id)));
            }

            if offset != expected || offset + length > bytes.len() as u64 {
                return Err(ASLXException::one(format!("section {} is not where the directory says", id)));
            }

            last_id = id;
            found.insert(id, (offset as usize, length as usize));
            expected = offset + length;
        }

        if expected != bytes.len() as u64 {
            return Err(ASLXException::one(format!("{} bytes after the last section", bytes.len() as i64 - expected as i64)));
        }

        for id in ASLXFormat::SECTION_META..=ASLXFormat::SECTION_BUDGET {
            if !found.contains_key(&id) {
                return Err(ASLXException::one(format!("section {} is missing", id)));
            }
        }

        let has_debug = file.flags & ASLXFormat::FLAG_DEBUG != 0;
        if found.contains_key(&ASLXFormat::SECTION_DEBUG) != has_debug {
            return Err(ASLXException::one("the DEBUG section and the DEBUG flag disagree"));
        }

        let section = |id: u32, name: &'static str| {
            let (offset, length) = found[&id];
            ReaderSpan::new(&bytes[offset..offset + length], name)
        };

        // STRINGS first: every other section names them
        {
            let mut r = section(ASLXFormat::SECTION_STRINGS, "STRINGS");
            let count = r.count(1)?;
            if count > ASLXFormat::MOST_ENTRIES as usize {
                return Err(r.bad("too many strings"));
            }
            let mut strings = Vec::with_capacity(count);
            let mut total: i64 = 0;
            for i in 0..count {
                let length = r.uvar()? as usize;
                total += length as i64;
                if total > ASLXFormat::MOST_STRING_BYTES {
                    return Err(r.bad("the strings are larger than allowed"));
                }

                let text = r.take(length)?;
                match WTF8::decode(text) {
                    Some(decoded) => strings.push(decoded),
                    None => return Err(r.bad(format!("string {} is not WTF-8", i))),
                }
            }

            r.end()?;
            file.strings = strings;
        }

        let table = std::mem::take(&mut file.strings);
        let str_ = |r: &mut ReaderSpan| -> ASLXResult<String> {
            let index = r.uvar()? as usize;
            match table.get(index) {
                Some(text) => Ok(text.clone()),
                None => Err(r.bad(format!("string {} does not exist", index))),
            }
        };

        let strs = |r: &mut ReaderSpan| -> ASLXResult<Vec<String>> {
            let count = r.count(1)?;
            let mut texts = Vec::with_capacity(count);
            for _ in 0..count {
                texts.push(str_(r)?);
            }

            Ok(texts)
        };

        let ints = |r: &mut ReaderSpan| -> ASLXResult<Vec<i32>> {
            let count = r.count(1)?;
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(r.uvar()?);
            }

            Ok(values)
        };

        let bc_type = |r: &mut ReaderSpan| -> ASLXResult<ASLXBytecodeType> {
            let kind = r.byte()?;
            if kind > 8 {
                return Err(r.bad(format!("bytecode type kind {} does not exist", kind)));
            }

            let aggregate = if kind == 7 || kind == 8 { r.r#ref()? } else { -1 };
            Ok(ASLXBytecodeType { kind, aggregate })
        };

        {
            let mut r = section(ASLXFormat::SECTION_META, "META");
            file.compiler_version = str_(&mut r)?;
            file.module_name = str_(&mut r)?;
            file.files = strs(&mut r)?;
            file.api_files = strs(&mut r)?;
            file.library_files = strs(&mut r)?;
            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_TYPE_REFS, "TYPEREFS");
            let count = r.count(1)?;
            if count > ASLXFormat::MOST_ENTRIES as usize {
                return Err(r.bad("too many types"));
            }

            file.types.reserve(count);
            if let Some(offsets) = metadata_offsets.as_deref_mut() {
                offsets.types = Vec::with_capacity(count);
            }

            let base = found[&ASLXFormat::SECTION_TYPE_REFS].0;
            for _ in 0..count {
                if let Some(offsets) = metadata_offsets.as_deref_mut() {
                    offsets.types.push(base + r.position());
                }

                file.types.push(Self::read_type(&mut r, &table)?);
            }

            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_IMPORTS, "IMPORTS");
            let count = r.count(2)?;
            if count > ASLXFormat::MOST_ENTRIES as usize {
                return Err(r.bad("too many imports"));
            }
            file.imports.reserve(count);
            for _ in 0..count {
                let mut import = ASLXImport::new(r.byte()?);
                match import.kind {
                    ASLXImport::MODULE => import.name = str_(&mut r)?,
                    ASLXImport::TYPE => {
                        import.module_path = str_(&mut r)?;
                        import.name = str_(&mut r)?;
                        import.arity = r.uvar()?;
                    }
                    ASLXImport::NESTED_TYPE => {
                        import.parent = r.uvar()?;
                        import.name = str_(&mut r)?;
                        import.arity = r.uvar()?;
                    }
                    ASLXImport::FIELD | ASLXImport::ENUM_MEMBER => {
                        import.parent = r.uvar()?;
                        import.name = str_(&mut r)?;
                    }
                    ASLXImport::METHOD => {
                        import.parent = r.uvar()?;
                        import.symbol_kind = r.byte()?;
                        import.name = str_(&mut r)?;
                        import.signature = str_(&mut r)?;
                        import.flags = r.byte()?;
                        import.nth = r.uvar()?;
                    }
                    ASLXImport::PARAMETER | ASLXImport::TYPE_PARAMETER => {
                        import.parent = r.uvar()?;
                        import.arity = r.uvar()?;
                    }
                    kind => return Err(r.bad(format!("import kind {} does not exist", kind))),
                }

                file.imports.push(import);
            }

            let natives = r.count(3)?;
            if natives > ASLXFormat::MOST_ENTRIES as usize {
                return Err(r.bad("too many natives"));
            }
            for _ in 0..natives {
                let symbol = r.uvar()?;
                let name = str_(&mut r)?;
                let signature = str_(&mut r)?;
                file.natives.push(ASLXNative { symbol, name, signature });
            }

            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_TYPES, "TYPES");
            let count = r.count(5)?;
            if count + file.imports.len() > ASLXFormat::MOST_ENTRIES as usize {
                return Err(r.bad("too many symbols"));
            }

            file.definitions.reserve(count);
            if let Some(offsets) = metadata_offsets.as_deref_mut() {
                offsets.definitions = Vec::with_capacity(count);
            }

            let base = found[&ASLXFormat::SECTION_TYPES].0;
            for _ in 0..count {
                if let Some(offsets) = metadata_offsets.as_deref_mut() {
                    offsets.definitions.push(base + r.position());
                }

                file.definitions.push(Self::read_definition(&mut r, &table)?);
            }

            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_CODE, "CODE");
            let count = r.count(6)?;
            if count > ASLXFormat::MOST_FUNCTIONS as usize {
                return Err(r.bad("too many functions"));
            }

            file.functions.reserve(count);
            for _ in 0..count {
                let mut function = ASLXFunction { symbol: r.r#ref()?, ..Default::default() };
                function.name = str_(&mut r)?;
                function.return_type = bc_type(&mut r)?;
                let parameters = r.count(1)?;
                for _ in 0..parameters {
                    function.parameter_types.push(bc_type(&mut r)?);
                }

                function.register_count = r.uvar()?;
                if function.register_count > ASLXFormat::MOST_REGISTERS {
                    return Err(r.bad(format!("{} uses too many registers", function.name)));
                }

                // Every block needs a length and at least one four-byte instruction.
                let blocks = r.count(5)?;
                if blocks > ASLXFormat::MOST_INSTRUCTIONS as usize {
                    return Err(r.bad("too many blocks"));
                }
                let mut instructions: i64 = 0;
                function.blocks.reserve(blocks);
                for _ in 0..blocks {
                    let length = r.count(4)?;
                    instructions += length as i64;
                    if instructions > ASLXFormat::MOST_INSTRUCTIONS {
                        return Err(r.bad(format!("{} has too many instructions", function.name)));
                    }

                    let mut block = Vec::with_capacity(length);
                    for _ in 0..length {
                        let mut ip = ASLXInstruction { op: r.byte()?, flags: r.byte()?, ..Default::default() };
                        if ip.flags & ASLXInstruction::HAS_RESULT != 0 {
                            ip.result = r.uvar()?;
                        }

                        if ip.flags & ASLXInstruction::RESULT_IS_SLOT != 0 {
                            ip.result_slot_width = r.uvar()?;
                        }

                        ip.r#type = bc_type(&mut r)?;
                        if ip.flags & ASLXInstruction::HAS_DECLARED_TYPE != 0 {
                            ip.declared_type = r.uvar()?;
                        }

                        if ip.flags & ASLXInstruction::HAS_SYMBOL != 0 {
                            ip.symbol = r.uvar()?;
                        }

                        if ip.flags & ASLXInstruction::HAS_UNWIND != 0 {
                            ip.unwind = r.uvar()?;
                        }

                        let operands = r.count(2)?;
                        if operands > ASLXFormat::MOST_OPERANDS as usize {
                            return Err(r.bad("an instruction has too many operands"));
                        }

                        ip.operands.reserve(operands);
                        for _ in 0..operands {
                            let mut operand = ASLXOperand { kind: r.byte()?, ..Default::default() };
                            match operand.kind {
                                ASLXOperand::INTEGER => operand.constant = r.svar()?,
                                ASLXOperand::REAL => operand.constant = r.f64()?.to_bits() as i64,
                                ASLXOperand::SLOT => {
                                    operand.index = r.uvar()?;
                                    operand.width = r.byte()?;
                                    let is_float = r.byte()?;
                                    if is_float > 1 {
                                        return Err(r.bad("a slot's float flag is neither 0 nor 1"));
                                    }

                                    operand.is_float = is_float == 1;
                                }
                                ASLXOperand::REGISTER | ASLXOperand::PARAMETER | ASLXOperand::BLOCK | ASLXOperand::SYMBOL => {
                                    operand.index = r.uvar()?
                                }
                                ASLXOperand::NONE => {}
                                kind => return Err(r.bad(format!("operand kind {} does not exist", kind))),
                            }

                            ip.operands.push(operand);
                        }

                        if ip.flags & ASLXInstruction::HAS_EXTRAS != 0 {
                            ip.extras = r.byte()?;
                            if ip.extras & !63 != 0 {
                                return Err(r.bad(format!("unknown extras 0x{:02x}", ip.extras)));
                            }

                            if ip.extras & ASLXInstruction::EXTRA_INTEGER != 0 {
                                ip.integer = r.svar()?;
                            }

                            if ip.extras & ASLXInstruction::EXTRA_REAL != 0 {
                                ip.real = r.f64()?;
                            }

                            if ip.extras & ASLXInstruction::EXTRA_TEXT != 0 {
                                ip.text = str_(&mut r)?;
                            }

                            if ip.extras & ASLXInstruction::EXTRA_SECOND_TYPE != 0 {
                                ip.second_type = bc_type(&mut r)?;
                            }

                            if ip.extras & ASLXInstruction::EXTRA_CASES != 0 {
                                let cases = r.count(2)?;
                                for _ in 0..cases {
                                    ip.case_values.push(r.svar()?);
                                    ip.case_blocks.push(r.uvar()?);
                                }
                            }

                            if ip.extras & ASLXInstruction::EXTRA_MEMBER != 0 {
                                ip.member = str_(&mut r)?;
                            }
                        }

                        block.push(ip);
                    }

                    function.blocks.push(block);
                }

                file.functions.push(function);
            }

            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_EXPORTS, "EXPORTS");
            let count = r.count(3)?;
            for _ in 0..count {
                let function = r.uvar()?;
                let kind = r.byte()?;
                let name = str_(&mut r)?;
                file.exports.push(ASLXExport { function, kind, name });
            }

            file.static_initializers = ints(&mut r)?;
            file.generic_static_initializers = ints(&mut r)?;
            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_DYNAMIC, "DYNAMIC");
            file.constructed_bases = ints(&mut r)?;
            file.dynamic_delegates = ints(&mut r)?;
            let count = r.count(2)?;
            for _ in 0..count {
                let method = r.uvar()?;
                file.dynamic_parameters.push((method, ints(&mut r)?));
            }

            let count = r.count(2)?;
            for _ in 0..count {
                let method = r.uvar()?;
                file.dynamic_functions.push((method, ints(&mut r)?));
            }

            let count = r.count(3)?;
            for _ in 0..count {
                let r#type = r.uvar()?;
                let name = str_(&mut r)?;
                file.dynamic_methods.push((r#type, name, ints(&mut r)?));
            }

            let count = r.count(2)?;
            for _ in 0..count {
                let name = str_(&mut r)?;
                file.dynamic_array_methods.push((name, ints(&mut r)?));
            }

            let count = r.count(2)?;
            for _ in 0..count {
                let name = str_(&mut r)?;
                file.dynamic_type_methods.push((name, ints(&mut r)?));
            }

            file.static_sites = r.uvar()?;
            r.end()?;
        }

        {
            let mut r = section(ASLXFormat::SECTION_BUDGET, "BUDGET");
            file.budget.functions = r.uvar64()? as i64;
            file.budget.instructions = r.uvar64()? as i64;
            file.budget.most_registers = r.uvar64()? as i64;
            file.budget.most_slots = r.uvar64()? as i64;
            file.budget.static_words = r.uvar64()? as i64;
            file.budget.string_bytes = r.uvar64()? as i64;
            r.end()?;
        }

        if has_debug {
            let mut r = section(ASLXFormat::SECTION_DEBUG, "DEBUG");
            let mut debug = Vec::with_capacity(file.functions.len());
            for _ in 0..file.functions.len() {
                let mut function = ASLXFunctionDebug { file: r.uvar()?, ..Default::default() };
                let count = r.count(3)?;
                let mut at: i64 = 0;
                for _ in 0..count {
                    at += r.uvar()? as i64;
                    if at > ASLXFormat::MOST_INSTRUCTIONS {
                        return Err(r.bad("a position is past every instruction"));
                    }

                    function.instructions.push(at as i32);
                    function.lines.push(r.uvar()?);
                    function.columns.push(r.uvar()?);
                }

                function.parameter_names = strs(&mut r)?;
                function.block_names = strs(&mut r)?;
                debug.push(function);
            }

            r.end()?;
            file.debug = Some(debug);
        }

        file.strings = table;
        Ok(file)
    }
}

fn read_string(r: &mut ReaderSpan, table: &[String]) -> ASLXResult<String> {
    let index = r.uvar()? as usize;
    match table.get(index) {
        Some(text) => Ok(text.clone()),
        None => Err(r.bad(format!("string {} does not exist", index))),
    }
}

fn read_strings(r: &mut ReaderSpan, table: &[String]) -> ASLXResult<Vec<String>> {
    let count = r.count(1)?;
    let mut texts = Vec::with_capacity(count);
    for _ in 0..count {
        texts.push(read_string(r, table)?);
    }

    Ok(texts)
}

fn read_ints(r: &mut ReaderSpan) -> ASLXResult<Vec<i32>> {
    let count = r.count(1)?;
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        values.push(r.uvar()?);
    }

    Ok(values)
}

/// WTF-8: UTF-8 that may also hold a lone surrogate (a .NET string may; a three-byte sequence of its own). A pair is
/// always one four-byte sequence.
pub struct WTF8;

impl WTF8 {
    /// A string's bytes: its UTF-8, a lone surrogate's stand-in (`Literals::lone_surrogate`) as the surrogate's own
    /// three bytes.
    pub fn encode(text: &str) -> std::borrow::Cow<'_, [u8]> {
        use crate::semantics::literals::Literals;
        if !text.chars().any(|c| Literals::surrogate_of(c).is_some()) {
            return std::borrow::Cow::Borrowed(text.as_bytes());
        }

        let mut bytes = Vec::with_capacity(text.len());
        for c in text.chars() {
            match Literals::surrogate_of(c) {
                Some(unit) => bytes.extend_from_slice(&[0xE0 | (unit >> 12) as u8, 0x80 | ((unit >> 6) & 0x3F) as u8, 0x80 | (unit & 0x3F) as u8]),
                None => bytes.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes()),
            }
        }
        std::borrow::Cow::Owned(bytes)
    }

    /// The text, or none when the bytes are not WTF-8. A lone surrogate (which a Rust string cannot hold) reads as
    /// its stand-in (`Literals::lone_surrogate`), as the Rust lexer makes of one written in source.
    pub fn decode(bytes: &[u8]) -> Option<String> {
        // Identifiers and paths are most of the metadata: UTF-8 (all ASCII, mostly) is WTF-8 read the same way, taken
        // whole rather than a character at a time
        if let Ok(text) = std::str::from_utf8(bytes) {
            return Some(text.to_string());
        }

        let mut text = String::with_capacity(bytes.len());
        let mut after_high = false;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i] as u32;
            let (mut c, length) = if b < 0x80 {
                (b, 1)
            } else if (0xC2..0xE0).contains(&b) {
                (b & 0x1F, 2)
            } else if (0xE0..0xF0).contains(&b) {
                (b & 0x0F, 3)
            } else if (0xF0..0xF5).contains(&b) {
                (b & 0x07, 4)
            } else {
                return None;
            };

            if i + length > bytes.len() {
                return None;
            }

            for k in 1..length {
                let next = bytes[i + k] as u32;
                if next & 0xC0 != 0x80 {
                    return None;
                }

                c = (c << 6) | (next & 0x3F);
            }

            if (length == 3 && c < 0x800) || (length == 4 && !(0x10000..=0x10FFFF).contains(&c)) {
                return None;
            }

            let high = (0xD800..0xDC00).contains(&c);
            let low = (0xDC00..0xE000).contains(&c);

            // A pair is one four-byte sequence, never two surrogates
            if low && after_high {
                return None;
            }

            after_high = high;
            text.push(if high || low {
                crate::semantics::literals::Literals::lone_surrogate(c as u16)
            } else {
                char::from_u32(c).unwrap_or('\u{FFFD}')
            });
            i += length;
        }

        Some(text)
    }
}
