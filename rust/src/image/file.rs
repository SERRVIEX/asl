//! The compiled file's layout and its tables as the codec reads and writes them.
//!
//! A file is a header, a directory of sections and the sections (Docs/ASLX.md): META, STRINGS, TYPEREFS, IMPORTS,
//! TYPES, CODE, EXPORTS, DYNAMIC, BUDGET and, unless stripped, DEBUG. Every number in a table is an index: a symbol
//! (the imports first, then the definitions), a type reference, a string, a function, a block. -1 is none.

/// The format's constants.
pub struct ASLXFormat;

impl ASLXFormat {
    /// The first eight bytes of every file: "ASLX", then CR LF, ^Z, LF (a file mangled as text shows).
    pub const MAGIC: [u8; 8] = [0x41, 0x53, 0x4C, 0x58, 0x0D, 0x0A, 0x1A, 0x0A];

    /// The version this runtime reads and writes.
    pub const VERSION: u16 = 2;

    /// The compiler that made a file: a file of another is not loaded.
    pub const COMPILER_VERSION: &'static str = "asl 1";

    /// The header's size: magic, version, flags, section count, source hash, content hash.
    pub const HEADER_SIZE: usize = 80;

    /// The DEBUG section is there.
    pub const FLAG_DEBUG: u16 = 1;

    /// Compiled with what only a debugger reads left out.
    pub const FLAG_STRIPPED: u16 = 2;

    /// Compiled without the standard library.
    pub const FLAG_NO_STANDARD_LIBRARY: u16 = 4;

    pub(crate) const KNOWN_FLAGS: u16 = Self::FLAG_DEBUG | Self::FLAG_STRIPPED | Self::FLAG_NO_STANDARD_LIBRARY;

    pub(crate) const SECTION_META: u32 = 1;
    pub(crate) const SECTION_STRINGS: u32 = 2;
    pub(crate) const SECTION_TYPE_REFS: u32 = 3;
    pub(crate) const SECTION_IMPORTS: u32 = 4;
    pub(crate) const SECTION_TYPES: u32 = 5;
    pub(crate) const SECTION_CODE: u32 = 6;
    pub(crate) const SECTION_EXPORTS: u32 = 7;
    pub(crate) const SECTION_DYNAMIC: u32 = 8;
    pub(crate) const SECTION_BUDGET: u32 = 9;
    pub(crate) const SECTION_DEBUG: u32 = 10;

    /// The most functions a file may hold.
    pub const MOST_FUNCTIONS: i32 = 65_536;

    /// The most instructions one function may hold.
    pub const MOST_INSTRUCTIONS: i64 = 1_000_000;

    /// The most registers one function may define.
    pub const MOST_REGISTERS: i32 = 65_536;

    /// The most operands one instruction may have.
    pub const MOST_OPERANDS: i32 = 255;

    /// The most type references, and the most symbols.
    pub const MOST_ENTRIES: i32 = 2_000_000;

    /// The most bytes the strings may take.
    pub const MOST_STRING_BYTES: i64 = 16 << 20;
}

/// A type as the file writes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ASLXTypeRef {
    pub tag: u8,
    pub symbol: i32,
    pub types: Vec<i32>,
    pub element: i32,
    pub second: i32,
    pub rank: i32,
    pub literal_kind: u8,
    pub text: String,
    pub literal_string: String,
    pub literal_integer: i64,
    pub literal_real: f64,
    pub literal_bool: bool,
}

impl ASLXTypeRef {
    pub const OBJECT: u8 = 12;
    pub const AGGREGATE: u8 = 13;
    pub const PARAMETER: u8 = 14;
    pub const ARRAY: u8 = 15;
    pub const TUPLE: u8 = 16;
    pub const NULLABLE: u8 = 17;
    pub const LITERAL: u8 = 18;
    pub const UNION: u8 = 19;
    pub const RECORD: u8 = 20;

    /// A reference with only its tag set.
    pub fn new(tag: u8) -> ASLXTypeRef {
        ASLXTypeRef { tag, symbol: -1, element: -1, second: -1, ..Default::default() }
    }
}

/// A symbol of the library (or of the language's built-ins), named so the runtime finds its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ASLXImport {
    pub kind: u8,
    pub parent: i32,
    pub module_path: String,
    pub name: String,
    pub signature: String,
    pub arity: i32,
    pub symbol_kind: u8,
    pub flags: u8,
    pub nth: i32,
}

impl ASLXImport {
    pub const MODULE: u8 = 1;
    pub const TYPE: u8 = 2;
    pub const NESTED_TYPE: u8 = 3;
    pub const FIELD: u8 = 4;
    pub const METHOD: u8 = 5;
    pub const ENUM_MEMBER: u8 = 6;
    pub const PARAMETER: u8 = 7;
    pub const TYPE_PARAMETER: u8 = 8;

    /// An import of a kind, with no parent.
    pub fn new(kind: u8) -> ASLXImport {
        ASLXImport { kind, parent: -1, ..Default::default() }
    }
}

/// A method the host implements: its symbol, qualified name and signature.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ASLXNative {
    pub symbol: i32,
    pub name: String,
    pub signature: String,
}

/// A symbol the program makes: one record, its fields by kind.
#[derive(Clone, Debug, PartialEq)]
pub struct ASLXDefinition {
    pub kind: u8,
    pub name: String,
    pub container: i32,
    pub modifiers: i32,
    pub file: i32,

    // type
    pub aggregate_kind: u8,
    pub own_arity: i32,
    pub inherited_type_parameters: i32,
    pub type_flags: u8,
    pub instantiated_from: i32,
    pub type_arguments: Vec<i32>,
    pub type_parameters: Vec<i32>,
    pub constructed_self: i32,
    pub base_type: i32,
    pub interfaces: Vec<i32>,
    pub backing_type: i32,
    pub members: Vec<i32>,
    pub attributes: Vec<String>,

    // type parameter, parameter
    pub ordinal: i32,
    pub base_constraint: i32,
    pub interface_constraints: Vec<i32>,

    // field, parameter
    pub r#type: i32,
    pub field_flags: u8,
    pub slot_index: i64,

    // enum member
    pub value: i64,

    // parameter
    pub mode: u8,
    pub parameter_flags: u8,
    pub group: u8,
    pub group_label: String,
    pub local_name: String,
    pub group_props: i32,
    pub default_kind: u8,
    pub default_literal: u8,
    pub default_text: String,

    // method
    pub symbol_kind: u8,
    pub intrinsic: i32,
    pub method_flags: u16,
    pub operator: i32,
    pub parameters: Vec<i32>,
    pub return_type: i32,
    pub method_index: i64,
}

impl ASLXDefinition {
    pub const MODULE_KIND: u8 = 1;
    pub const TYPE_KIND: u8 = 2;
    pub const TYPE_PARAMETER_KIND: u8 = 3;
    pub const FIELD_KIND: u8 = 4;
    pub const ENUM_MEMBER_KIND: u8 = 5;
    pub const PARAMETER_KIND: u8 = 6;
    pub const METHOD_KIND: u8 = 7;
}

impl Default for ASLXDefinition {
    fn default() -> ASLXDefinition {
        ASLXDefinition {
            kind: 0,
            name: String::new(),
            container: -1,
            modifiers: 0,
            file: 0,
            aggregate_kind: 0,
            own_arity: 0,
            inherited_type_parameters: 0,
            type_flags: 0,
            instantiated_from: -1,
            type_arguments: Vec::new(),
            type_parameters: Vec::new(),
            constructed_self: -1,
            base_type: -1,
            interfaces: Vec::new(),
            backing_type: -1,
            members: Vec::new(),
            attributes: Vec::new(),
            ordinal: 0,
            base_constraint: -1,
            interface_constraints: Vec::new(),
            r#type: -1,
            field_flags: 0,
            slot_index: -1,
            value: 0,
            mode: 0,
            parameter_flags: 0,
            group: 0,
            group_label: String::new(),
            local_name: String::new(),
            group_props: -1,
            default_kind: 0,
            default_literal: 0,
            default_text: String::new(),
            symbol_kind: 0,
            intrinsic: 0,
            method_flags: 0,
            operator: 0,
            parameters: Vec::new(),
            return_type: -1,
            method_index: -1,
        }
    }
}

/// A bytecode type: its kind, and the type symbol it is of (-1 none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ASLXBytecodeType {
    pub kind: u8,
    pub aggregate: i32,
}

impl Default for ASLXBytecodeType {
    fn default() -> ASLXBytecodeType {
        ASLXBytecodeType { kind: 0, aggregate: -1 }
    }
}

/// One operand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ASLXOperand {
    pub kind: u8,
    pub index: i32,
    pub constant: i64,
    pub width: u8,
    pub is_float: bool,
}

impl ASLXOperand {
    pub const NONE: u8 = 0;
    pub const REGISTER: u8 = 1;
    pub const PARAMETER: u8 = 2;
    pub const BLOCK: u8 = 3;
    pub const SYMBOL: u8 = 4;
    pub const SLOT: u8 = 5;
    pub const INTEGER: u8 = 6;
    pub const REAL: u8 = 7;
}

/// One instruction.
#[derive(Clone, Debug, PartialEq)]
pub struct ASLXInstruction {
    pub op: u8,
    pub flags: u8,
    pub result: i32,
    pub result_slot_width: i32,
    pub r#type: ASLXBytecodeType,
    pub declared_type: i32,
    pub symbol: i32,
    pub unwind: i32,
    pub operands: Vec<ASLXOperand>,
    pub extras: u8,
    pub integer: i64,
    pub real: f64,
    pub text: String,
    pub member: String,
    pub second_type: ASLXBytecodeType,
    pub case_values: Vec<i64>,
    pub case_blocks: Vec<i32>,
}

impl ASLXInstruction {
    pub const HAS_RESULT: u8 = 1;
    pub const RESULT_IS_SLOT: u8 = 2;
    pub const RESULT_SLOT_IS_FLOAT: u8 = 4;
    pub const DISPATCHES: u8 = 8;
    pub const HAS_UNWIND: u8 = 16;
    pub const HAS_DECLARED_TYPE: u8 = 32;
    pub const HAS_SYMBOL: u8 = 64;
    pub const HAS_EXTRAS: u8 = 128;

    pub const EXTRA_INTEGER: u8 = 1;
    pub const EXTRA_REAL: u8 = 2;
    pub const EXTRA_TEXT: u8 = 4;
    pub const EXTRA_SECOND_TYPE: u8 = 8;
    pub const EXTRA_CASES: u8 = 16;
    pub const EXTRA_MEMBER: u8 = 32;
}

impl Default for ASLXInstruction {
    fn default() -> ASLXInstruction {
        ASLXInstruction {
            op: 0,
            flags: 0,
            result: -1,
            result_slot_width: 0,
            r#type: ASLXBytecodeType::default(),
            declared_type: -1,
            symbol: -1,
            unwind: -1,
            operands: Vec::new(),
            extras: 0,
            integer: 0,
            real: 0.0,
            text: String::new(),
            member: String::new(),
            second_type: ASLXBytecodeType::default(),
            case_values: Vec::new(),
            case_blocks: Vec::new(),
        }
    }
}

/// One function: its method, name, signature, register count and blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct ASLXFunction {
    pub symbol: i32,
    pub name: String,
    pub return_type: ASLXBytecodeType,
    pub parameter_types: Vec<ASLXBytecodeType>,
    pub register_count: i32,
    pub blocks: Vec<Vec<ASLXInstruction>>,
}

impl Default for ASLXFunction {
    fn default() -> ASLXFunction {
        ASLXFunction {
            symbol: -1,
            name: String::new(),
            return_type: ASLXBytecodeType::default(),
            parameter_types: Vec::new(),
            register_count: 0,
            blocks: Vec::new(),
        }
    }
}

/// A function a host may call by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ASLXExport {
    pub function: i32,
    pub kind: u8,
    pub name: String,
}

impl ASLXExport {
    pub const SCRIPT_BODY: u8 = 1;
    pub const PUBLIC: u8 = 2;
}

/// One function's positions and names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ASLXFunctionDebug {
    pub file: i32,
    pub instructions: Vec<i32>,
    pub lines: Vec<i32>,
    pub columns: Vec<i32>,
    pub parameter_names: Vec<String>,
    pub block_names: Vec<String>,
}

/// What running the file takes at most, checked against its code when it is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ASLXBudget {
    pub functions: i64,
    pub instructions: i64,
    pub most_registers: i64,
    pub most_slots: i64,
    pub static_words: i64,
    pub string_bytes: i64,
}

/// A whole file, as tables.
#[derive(Clone, Debug, PartialEq)]
pub struct ASLXFile {
    pub version: u16,
    pub flags: u16,
    pub source_hash: [u8; 32],

    pub compiler_version: String,
    pub module_name: String,
    pub files: Vec<String>,
    pub api_files: Vec<String>,
    pub library_files: Vec<String>,

    pub strings: Vec<String>,

    pub types: Vec<ASLXTypeRef>,
    pub imports: Vec<ASLXImport>,
    pub natives: Vec<ASLXNative>,
    pub definitions: Vec<ASLXDefinition>,
    pub functions: Vec<ASLXFunction>,

    pub exports: Vec<ASLXExport>,
    pub static_initializers: Vec<i32>,
    pub generic_static_initializers: Vec<i32>,

    pub constructed_bases: Vec<i32>,
    pub dynamic_delegates: Vec<i32>,
    pub dynamic_parameters: Vec<(i32, Vec<i32>)>,
    pub dynamic_functions: Vec<(i32, Vec<i32>)>,
    pub dynamic_methods: Vec<(i32, String, Vec<i32>)>,
    pub dynamic_array_methods: Vec<(String, Vec<i32>)>,
    pub dynamic_type_methods: Vec<(String, Vec<i32>)>,
    pub static_sites: i32,

    pub budget: ASLXBudget,

    pub debug: Option<Vec<ASLXFunctionDebug>>,
}

impl Default for ASLXFile {
    fn default() -> ASLXFile {
        ASLXFile {
            version: ASLXFormat::VERSION,
            flags: 0,
            source_hash: [0; 32],
            compiler_version: ASLXFormat::COMPILER_VERSION.to_string(),
            module_name: String::new(),
            files: Vec::new(),
            api_files: Vec::new(),
            library_files: Vec::new(),
            strings: Vec::new(),
            types: Vec::new(),
            imports: Vec::new(),
            natives: Vec::new(),
            definitions: Vec::new(),
            functions: Vec::new(),
            exports: Vec::new(),
            static_initializers: Vec::new(),
            generic_static_initializers: Vec::new(),
            constructed_bases: Vec::new(),
            dynamic_delegates: Vec::new(),
            dynamic_parameters: Vec::new(),
            dynamic_functions: Vec::new(),
            dynamic_methods: Vec::new(),
            dynamic_array_methods: Vec::new(),
            dynamic_type_methods: Vec::new(),
            static_sites: 0,
            budget: ASLXBudget::default(),
            debug: None,
        }
    }
}

impl ASLXFile {
    /// How many symbols there are: the imports, then the definitions.
    pub fn symbol_count(&self) -> usize {
        self.imports.len() + self.definitions.len()
    }

    /// A file number's name (1-based: the program's files, then the API's, then the library's); none for 0.
    pub fn file_name(&self, file: i32) -> Option<&str> {
        if file <= 0 {
            return None;
        }

        let mut at = (file - 1) as usize;
        if at < self.files.len() {
            return Some(&self.files[at]);
        }

        at -= self.files.len();
        if at < self.api_files.len() {
            return Some(&self.api_files[at]);
        }

        at -= self.api_files.len();
        self.library_files.get(at).map(|s| s.as_str())
    }

    /// How many files it names.
    pub fn file_count(&self) -> usize {
        self.files.len() + self.api_files.len() + self.library_files.len()
    }
}
