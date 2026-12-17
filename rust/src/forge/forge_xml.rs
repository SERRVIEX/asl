use crate::bytecode::bytecode_type::BytecodeTypeKind;
use crate::forge::forge_data::{ForgeData, Shape};
use crate::forge::forge_dynamic::ForgeDynamic;
use crate::forge::forge_exceptions::ForgeExceptions;
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_json_objects::ForgeJSONObjects;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};

/// `XML` and `XmlElement`: `XML.parse(text)` reads a document into elements, each its name, its attributes in their
/// order, its child elements and its own text (entities read, CDATA kept; in an element that holds elements too, each
/// run of text is trimmed and the runs are joined by a space). The declaration, comments, processing instructions and
/// the DOCTYPE are passed over. `XML.stringify(element, indent)` writes one back.
pub(crate) struct ForgeXML;

const ELEMENT_CLASS: &str = "System.XmlElement";

// XmlElement's fields
const TAG: &str = "tag";
const NAMES: &str = "names";
const VALUES: &str = "values";
const ATTRIBUTES: &str = "attributeCount";
const ITEMS: &str = "items";
const SIZE: &str = "size";
const CONTENT: &str = "content";

type Fault = *mut ForgeInstruction;

impl ForgeXML {
    // ---- XML -----------------------------------------------------------------------------------

    // XML.parse: A the root element, B the text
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

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        ForgeData::answer(ip, f, Self::make(f, &root, &shape) as u64)
    }

    // XML.stringify: A the XML, B the element, C the indent
    #[inline(never)]
    pub unsafe fn stringify(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let mut text = Vec::new();
        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let indent = ForgeData::text(ForgeLibrary::word(f, (*ip).c) as *mut u64).unwrap_or_default();
        if let Err(malformed) = Self::write(&mut text, element, &shape, &indent, 0) {
            return ForgeExceptions::raise(ip, f, "System.FormatException", &malformed.message);
        }

        ForgeData::answer_text(ip, f, text)
    }

    // XML.escape: A the text escaped, B the text
    #[inline(never)]
    pub unsafe fn escape(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        let mut made = Vec::new();
        if !text.is_null() {
            Self::escaped(&mut made, ForgeStrings::span(text));
        }

        ForgeData::answer_text(ip, f, made)
    }

    // ---- XmlElement: B the element -------------------------------------------------------------

    // childAt(index): C the index
    #[inline(never)]
    pub unsafe fn child_at(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let index = ForgeLibrary::word(f, (*ip).c) as i32;
        let count = shape.count(element, SIZE) as i32;
        if index < 0 || index >= count {
            let tag = String::from_utf16_lossy(&ForgeData::text(shape.get(element, TAG) as *mut u64).unwrap_or_default());
            let message = format!("<{tag}> has no child [{index}] (it has {count})");
            return ForgeExceptions::raise(ip, f, "System.OutOfRangeException", &message);
        }

        ForgeData::answer(ip, f, ForgeData::item(shape.get(element, ITEMS) as *mut u64, index as i64))
    }

    // attribute(name): A its value, null when it has none; C the name
    #[inline(never)]
    pub unsafe fn attribute(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (element, name, shape) = match Self::named(ip, f) {
            Ok(named) => named,
            Err(fault) => return fault,
        };
        let index = Self::attribute_index(element, &shape, &name);
        ForgeData::answer(ip, f, if index < 0 { 0 } else { ForgeData::item(shape.get(element, VALUES) as *mut u64, index as i64) })
    }

    // the indexer's set: C the name, D the value (a string; null takes it away)
    #[inline(never)]
    pub unsafe fn set_attribute(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (element, name, shape) = match Self::named(ip, f) {
            Ok(named) => named,
            Err(fault) => return fault,
        };
        let value = ForgeLibrary::word(f, (*ip).d) as *mut u64;
        if value.is_null() {
            Self::take_attribute(element, &shape, Self::attribute_index(element, &shape, &name));
        } else {
            Self::put_attribute(f, element, &shape, &name, value);
        }

        ip.add(1)
    }

    // set(name, value): A the element, C the name, D the value (a string, a number or a bool, written as text)
    #[inline(never)]
    pub unsafe fn set(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (element, name, shape) = match Self::named(ip, f) {
            Ok(named) => named,
            Err(fault) => return fault,
        };
        let mut value = ForgeLibrary::word(f, (*ip).d) as *mut u64;
        if value.is_null() {
            return ForgeData::no_object(ip, f, "the value");
        }

        if !ForgeStrings::is_string(value) {
            if ForgeData::boxed(value) == BytecodeTypeKind::Void {
                return ForgeExceptions::raise(ip, f, "System.ArgumentException", "an attribute is a string, a number or a bool");
            }

            ForgeTemporaries::hold(element);
            value = ForgeDynamic::text_of_box(f, value);
            ForgeTemporaries::release(1);
        }

        Self::put_attribute(f, element, &shape, &name, value);
        ForgeData::answer(ip, f, element as u64)
    }

    // removeAttribute(name): A whether it had it
    #[inline(never)]
    pub unsafe fn remove_attribute(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (element, name, shape) = match Self::named(ip, f) {
            Ok(named) => named,
            Err(fault) => return fault,
        };
        let index = Self::attribute_index(element, &shape, &name);
        Self::take_attribute(element, &shape, index);
        ForgeData::answer(ip, f, if index >= 0 { 1 } else { 0 })
    }

    // attributes(): A its attributes' names, in order
    #[inline(never)]
    pub unsafe fn attribute_names(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let count = shape.count(element, ATTRIBUTES);
        let made = ForgeData::new_array(f, &shape, NAMES, count);
        let names = shape.get(element, NAMES) as *mut u64;
        for i in 0..count {
            ForgeData::set_item(made, i, ForgeData::item(names, i));
        }

        ForgeData::answer(ip, f, made as u64)
    }

    // children(name): A its children of that name ("*" all), C the name
    #[inline(never)]
    pub unsafe fn children(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let mut found = Vec::new();
        let name = ForgeData::text(ForgeLibrary::word(f, (*ip).c) as *mut u64).unwrap_or_else(|| vec![b'*' as u16]);
        Self::named_children(element, &shape, &name, &mut found);
        ForgeData::answer(ip, f, Self::array(f, &shape, &found) as u64)
    }

    // find(path): A the first element down the path, null when there is none; C the path
    #[inline(never)]
    pub unsafe fn find(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let found = Self::down(element, &shape, ForgeData::text(ForgeLibrary::word(f, (*ip).c) as *mut u64));
        ForgeData::answer(ip, f, found.first().copied().unwrap_or(0))
    }

    // findAll(path): A every element down the path, in document order
    #[inline(never)]
    pub unsafe fn find_all(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let found = Self::down(element, &shape, ForgeData::text(ForgeLibrary::word(f, (*ip).c) as *mut u64));
        ForgeData::answer(ip, f, Self::array(f, &shape, &found) as u64)
    }

    // add(child): A the element, C the child, put last
    #[inline(never)]
    pub unsafe fn add(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        let child = ForgeLibrary::word(f, (*ip).c) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        if child.is_null() {
            return ForgeData::no_object(ip, f, "the child");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        if child == element || Self::within(child, element, &shape, 0) {
            return ForgeExceptions::raise(ip, f, "System.InvalidOperationException", "an element cannot hold itself or one it is inside");
        }

        ForgeTemporaries::hold(element);
        ForgeTemporaries::hold(child);
        let count = shape.count(element, SIZE);
        ForgeData::set_item(ForgeData::room(f, element, &shape, ITEMS, SIZE), count, child as u64);
        ForgeData::set_int(element, shape.at(SIZE), count + 1);
        ForgeTemporaries::release(2);
        ForgeData::answer(ip, f, element as u64)
    }

    // remove(child): A whether it was one of its children, C the child
    #[inline(never)]
    pub unsafe fn remove(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        let count = shape.count(element, SIZE);
        let items = shape.get(element, ITEMS) as *mut u64;
        for i in 0..count {
            if ForgeData::item(items, i) != ForgeLibrary::word(f, (*ip).c) {
                continue;
            }

            ForgeData::cut(element, &shape, ITEMS, SIZE, i);
            return ForgeData::answer(ip, f, 1);
        }

        ForgeData::answer(ip, f, 0)
    }

    // innerText(): A all the text in it, its own then its children's, deep
    #[inline(never)]
    pub unsafe fn inner_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        if element.is_null() {
            return ForgeData::no_object(ip, f, "the element");
        }

        let mut text = Vec::new();
        Self::collect(element, &ForgeData::shape_of(f, ELEMENT_CLASS), &mut text, 0);
        ForgeData::answer_text(ip, f, text)
    }

    // ---- the objects -----------------------------------------------------------------------------

    // An element read made into an XmlElement
    unsafe fn make(f: *mut u64, read: &Read, shape: &Shape) -> *mut u64 {
        let element = shape.new_object(f);
        ForgeTemporaries::hold(element);
        shape.set(element, TAG, ForgeStrings::make(f, &read.name) as u64);
        shape.set(element, CONTENT, ForgeStrings::make(f, &read.text) as u64);
        shape.set(element, NAMES, ForgeData::new_array(f, shape, NAMES, read.attributes.len() as i64) as u64);
        shape.set(element, VALUES, ForgeData::new_array(f, shape, VALUES, read.attributes.len() as i64) as u64);
        for (i, (name, value)) in read.attributes.iter().enumerate() {
            let name = ForgeStrings::make(f, name);
            ForgeData::set_item(shape.get(element, NAMES) as *mut u64, i as i64, name as u64);
            let value = ForgeStrings::make(f, value);
            ForgeData::set_item(shape.get(element, VALUES) as *mut u64, i as i64, value as u64);
            ForgeData::set_int(element, shape.at(ATTRIBUTES), i as i64 + 1);
        }

        shape.set(element, ITEMS, ForgeData::new_array(f, shape, ITEMS, read.children.len() as i64) as u64);
        for (i, child) in read.children.iter().enumerate() {
            let child = Self::make(f, child, shape);
            ForgeData::set_item(shape.get(element, ITEMS) as *mut u64, i as i64, child as u64);
            ForgeData::set_int(element, shape.at(SIZE), i as i64 + 1);
        }

        ForgeTemporaries::release(1);
        element
    }

    // The element in B and the attribute's name in C
    unsafe fn named(ip: *mut ForgeInstruction, f: *mut u64) -> Result<(*mut u64, Vec<u16>, std::rc::Rc<Shape>), Fault> {
        let element = ForgeLibrary::word(f, (*ip).b) as *mut u64;
        let name = ForgeData::text(ForgeLibrary::word(f, (*ip).c) as *mut u64).unwrap_or_default();
        let shape = ForgeData::shape_of(f, ELEMENT_CLASS);
        if element.is_null() {
            return Err(ForgeData::no_object(ip, f, "the element"));
        }

        if ForgeLibrary::word(f, (*ip).c) == 0 {
            return Err(ForgeData::no_object(ip, f, "the attribute's name"));
        }

        Ok((element, name, shape))
    }

    unsafe fn attribute_index(element: *mut u64, shape: &Shape, name: &[u16]) -> i32 {
        let count = shape.count(element, ATTRIBUTES);
        let names = shape.get(element, NAMES) as *mut u64;
        for i in 0..count {
            if ForgeData::same(ForgeData::item(names, i) as *mut u64, name) {
                return i as i32;
            }
        }

        -1
    }

    // An attribute set: replaced where it has it, added last where not
    unsafe fn put_attribute(f: *mut u64, element: *mut u64, shape: &Shape, name: &[u16], value: *mut u64) {
        let index = Self::attribute_index(element, shape, name);
        if index >= 0 {
            ForgeData::set_item(shape.get(element, VALUES) as *mut u64, index as i64, value as u64);
            return;
        }

        ForgeTemporaries::hold(element);
        ForgeTemporaries::hold(value);
        let key = ForgeStrings::make(f, name);
        ForgeTemporaries::hold(key);
        let count = shape.count(element, ATTRIBUTES);
        ForgeData::set_item(ForgeData::room(f, element, shape, NAMES, ATTRIBUTES), count, key as u64);
        ForgeData::set_item(ForgeData::room(f, element, shape, VALUES, ATTRIBUTES), count, value as u64);
        ForgeData::set_int(element, shape.at(ATTRIBUTES), count + 1);
        ForgeTemporaries::release(3);
    }

    unsafe fn take_attribute(element: *mut u64, shape: &Shape, index: i32) {
        if index < 0 {
            return;
        }

        let count = shape.count(element, ATTRIBUTES);
        ForgeData::cut(element, shape, NAMES, ATTRIBUTES, index as i64);
        ForgeData::set_int(element, shape.at(ATTRIBUTES), count);
        ForgeData::cut(element, shape, VALUES, ATTRIBUTES, index as i64);
    }

    // The children of an element that have a name ("*" any)
    unsafe fn named_children(element: *mut u64, shape: &Shape, name: &[u16], into: &mut Vec<u64>) {
        let count = shape.count(element, SIZE);
        let items = shape.get(element, ITEMS) as *mut u64;
        let any = name == [b'*' as u16];
        for i in 0..count {
            let child = ForgeData::item(items, i) as *mut u64;
            if !child.is_null() && (any || ForgeData::same(shape.get(child, TAG) as *mut u64, name)) {
                into.push(child as u64);
            }
        }
    }

    // Down a path of names parted by '/'
    unsafe fn down(element: *mut u64, shape: &Shape, path: Option<Vec<u16>>) -> Vec<u64> {
        let mut at = vec![element as u64];
        let Some(path) = path else {
            return at;
        };

        for step in path.split(|&c| c == b'/' as u16).filter(|step| !step.is_empty()) {
            let mut next = Vec::new();
            for from in &at {
                Self::named_children(*from as *mut u64, shape, step, &mut next);
            }

            at = next;
        }

        at
    }

    // Whether an element is somewhere inside another
    unsafe fn within(element: *mut u64, inside: *mut u64, shape: &Shape, depth: i32) -> bool {
        if depth > ForgeJSONObjects::DEEPEST {
            return true;
        }

        let count = shape.count(element, SIZE);
        let items = shape.get(element, ITEMS) as *mut u64;
        for i in 0..count {
            let child = ForgeData::item(items, i) as *mut u64;
            if child == inside || (!child.is_null() && Self::within(child, inside, shape, depth + 1)) {
                return true;
            }
        }

        false
    }

    // An XmlElement[] of these
    unsafe fn array(f: *mut u64, shape: &Shape, items: &[u64]) -> *mut u64 {
        let array = ForgeData::new_array(f, shape, ITEMS, items.len() as i64);
        for (i, item) in items.iter().enumerate() {
            ForgeData::set_item(array, i as i64, *item);
        }

        array
    }

    unsafe fn collect(element: *mut u64, shape: &Shape, text: &mut Vec<u16>, depth: i32) {
        if element.is_null() || depth > ForgeJSONObjects::DEEPEST {
            return;
        }

        if let Some(own) = ForgeData::text(shape.get(element, CONTENT) as *mut u64) {
            text.extend(own);
        }

        let count = shape.count(element, SIZE);
        let items = shape.get(element, ITEMS) as *mut u64;
        for i in 0..count {
            Self::collect(ForgeData::item(items, i) as *mut u64, shape, text, depth + 1);
        }
    }

    fn escaped(out: &mut Vec<u16>, text: &[u16]) {
        for &c in text {
            match c {
                0x26 => out.extend("&amp;".encode_utf16()),
                0x3C => out.extend("&lt;".encode_utf16()),
                0x3E => out.extend("&gt;".encode_utf16()),
                0x22 => out.extend("&quot;".encode_utf16()),
                0x27 => out.extend("&apos;".encode_utf16()),
                _ => out.push(c),
            }
        }
    }

    unsafe fn write(out: &mut Vec<u16>, element: *mut u64, shape: &Shape, indent: &[u16], depth: i32) -> Result<(), Malformed> {
        if depth > ForgeJSONObjects::DEEPEST {
            return Err(Malformed::new(format!("XML.stringify went deeper than {}", ForgeJSONObjects::DEEPEST)));
        }

        let name = ForgeData::text(shape.get(element, TAG) as *mut u64).unwrap_or_default();
        if name.is_empty() {
            return Err(Malformed::new("an element without a name cannot be written".to_string()));
        }

        let lines = !indent.is_empty();
        if lines && depth > 0 {
            out.push(b'\n' as u16);
        }

        for _ in 0..depth {
            out.extend_from_slice(indent);
        }

        out.push(b'<' as u16);
        out.extend_from_slice(&name);
        let attributes = shape.count(element, ATTRIBUTES);
        for i in 0..attributes {
            out.push(b' ' as u16);
            out.extend(ForgeData::text(ForgeData::item(shape.get(element, NAMES) as *mut u64, i) as *mut u64).unwrap_or_default());
            out.extend("=\"".encode_utf16());
            Self::escaped(out, &ForgeData::text(ForgeData::item(shape.get(element, VALUES) as *mut u64, i) as *mut u64).unwrap_or_default());
            out.push(b'"' as u16);
        }

        let count = shape.count(element, SIZE);
        let items = shape.get(element, ITEMS) as *mut u64;
        let own = ForgeData::text(shape.get(element, CONTENT) as *mut u64).unwrap_or_default();
        if count == 0 {
            if own.is_empty() {
                out.extend("/>".encode_utf16());
                return Ok(());
            }

            out.push(b'>' as u16);
            Self::escaped(out, &own);
            out.extend("</".encode_utf16());
            out.extend_from_slice(&name);
            out.push(b'>' as u16);
            return Ok(());
        }

        out.push(b'>' as u16);
        if !own.is_empty() {
            if lines {
                out.push(b'\n' as u16);
                for _ in 0..=depth {
                    out.extend_from_slice(indent);
                }
            }

            Self::escaped(out, &own);
        }

        for i in 0..count {
            Self::write(out, ForgeData::item(items, i) as *mut u64, shape, indent, depth + 1)?;
        }

        if lines {
            out.push(b'\n' as u16);
            for _ in 0..depth {
                out.extend_from_slice(indent);
            }
        }

        out.extend("</".encode_utf16());
        out.extend_from_slice(&name);
        out.push(b'>' as u16);
        Ok(())
    }
}

// An element as read
struct Read {
    name: Vec<u16>,
    attributes: Vec<(Vec<u16>, Vec<u16>)>,
    children: Vec<Read>,
    text: Vec<u16>,
}

impl Read {
    fn new(name: Vec<u16>) -> Read {
        Read { name, attributes: Vec::new(), children: Vec::new(), text: Vec::new() }
    }
}

// The C# `Malformed` exception: why a text is not XML, or an element cannot be written
struct Malformed {
    message: String,
}

impl Malformed {
    fn new(message: String) -> Malformed {
        Malformed { message }
    }
}

fn lossy(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

// The C# `char.IsWhiteSpace`
fn white(c: u16) -> bool {
    char::from_u32(c as u32).is_some_and(char::is_whitespace)
}

fn space(c: u16) -> bool {
    matches!(c, 0x20 | 0x09 | 0x0D | 0x0A)
}

fn name_char(c: u16) -> bool {
    !space(c) && !matches!(c, 0x2F | 0x3E | 0x3D | 0x3C | 0x22 | 0x27)
}

struct Reader {
    text: Vec<u16>,
    at: usize,
    line: i32,
}

impl Reader {
    fn new(text: Vec<u16>) -> Reader {
        Reader { text, at: 0, line: 1 }
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    fn document(mut self) -> Result<Read, Malformed> {
        if self.peek() == 0xFEFF {
            self.at += 1;
        }

        self.misc()?;
        if self.peek() != b'<' as u16 || self.done() {
            return Err(self.fail(&format!("expected the root element{}", self.found())));
        }

        let root = self.element(0)?;
        self.misc()?;
        if !self.done() {
            return Err(self.fail(&format!("only one root element is allowed{}", self.found())));
        }

        Ok(root)
    }

    fn peek(&self) -> u16 {
        if self.at < self.text.len() { self.text[self.at] } else { 0 }
    }

    fn next(&mut self) -> Result<u16, Malformed> {
        if self.done() {
            return Err(self.fail("the text ends inside a tag"));
        }

        let c = self.text[self.at];
        self.at += 1;
        if c == b'\n' as u16 {
            self.line += 1;
        }

        Ok(c)
    }

    fn fail(&self, message: &str) -> Malformed {
        Malformed::new(format!("XML line {}: {message}", self.line))
    }

    fn found(&self) -> String {
        if self.done() {
            return " at the end".to_string();
        }

        let c = self.peek();
        let length = if (0xD800..=0xDBFF).contains(&c) && self.at + 1 < self.text.len() { 2 } else { 1 };
        format!(", found '{}'", lossy(&self.text[self.at..self.at + length]))
    }

    fn starts_with(&self, mark: &str) -> bool {
        let mark: Vec<u16> = mark.encode_utf16().collect();
        self.text[self.at.min(self.text.len())..].starts_with(&mark)
    }

    fn skip(&mut self, mark: &str) -> Result<(), Malformed> {
        if !self.starts_with(mark) {
            return Err(self.fail(&format!("expected '{mark}'{}", self.found())));
        }

        for _ in 0..mark.encode_utf16().count() {
            self.next()?;
        }

        Ok(())
    }

    // Where a mark is next, from a point on
    fn index_of(&self, mark: &str, from: usize) -> Option<usize> {
        let mark: Vec<u16> = mark.encode_utf16().collect();
        if from > self.text.len() || mark.len() > self.text.len() - from {
            return None;
        }

        (from..=self.text.len() - mark.len()).find(|&at| self.text[at..at + mark.len()] == mark[..])
    }

    // Up to and past an end mark
    fn skip_past(&mut self, mark: &str, what: &str) -> Result<(), Malformed> {
        let Some(end) = self.index_of(mark, self.at) else {
            return Err(self.fail(&format!("{what} is not closed")));
        };

        while self.at < end + mark.encode_utf16().count() {
            self.next()?;
        }

        Ok(())
    }

    fn skip_spaces(&mut self) -> Result<(), Malformed> {
        while !self.done() && space(self.peek()) {
            self.next()?;
        }

        Ok(())
    }

    // Spaces, comments, processing instructions and the DOCTYPE: around the root
    fn misc(&mut self) -> Result<(), Malformed> {
        loop {
            self.skip_spaces()?;
            if self.starts_with("<?") {
                self.skip_past("?>", "a processing instruction")?;
            } else if self.starts_with("<!--") {
                self.skip_past("-->", "a comment")?;
            } else if self.starts_with("<!DOCTYPE") {
                self.doctype()?;
            } else {
                break;
            }
        }

        Ok(())
    }

    fn doctype(&mut self) -> Result<(), Malformed> {
        let mut depth = 0;
        loop {
            if self.done() {
                return Err(self.fail("the DOCTYPE is not closed"));
            }

            let c = self.next()?;
            if c == b'[' as u16 {
                depth += 1;
            } else if c == b']' as u16 {
                depth -= 1;
            } else if c == b'>' as u16 && depth == 0 {
                break;
            }
        }

        Ok(())
    }

    fn name(&mut self) -> Result<Vec<u16>, Malformed> {
        let start = self.at;
        while !self.done() && name_char(self.peek()) {
            self.next()?;
        }

        if self.at == start {
            return Err(self.fail(&format!("expected a name{}", self.found())));
        }

        Ok(self.text[start..self.at].to_vec())
    }

    fn element(&mut self, depth: i32) -> Result<Read, Malformed> {
        if depth > ForgeJSONObjects::DEEPEST {
            return Err(self.fail(&format!("elements nest deeper than {}", ForgeJSONObjects::DEEPEST)));
        }

        self.skip("<")?;
        let name = self.name()?;
        let mut element = Read::new(name.clone());
        loop {
            self.skip_spaces()?;
            if self.starts_with("/>") {
                self.skip("/>")?;
                return Ok(element);
            }

            if self.peek() == b'>' as u16 && !self.done() {
                self.next()?;
                break;
            }

            let key = self.name()?;
            self.skip_spaces()?;
            self.skip("=")?;
            self.skip_spaces()?;
            let quote = self.peek();
            if !(quote == b'"' as u16 || quote == b'\'' as u16) || self.done() {
                return Err(self.fail(&format!("expected a quoted value for '{}'{}", lossy(&key), self.found())));
            }

            self.next()?;
            let mut value = Vec::new();
            while self.peek() != quote || self.done() {
                if self.done() {
                    return Err(self.fail(&format!("the value of '{}' is not closed", lossy(&key))));
                }

                if self.peek() == b'<' as u16 {
                    return Err(self.fail(&format!("'<' in the value of '{}'", lossy(&key))));
                }

                if self.peek() == b'&' as u16 {
                    self.entity(&mut value)?;
                } else {
                    let c = self.next()?;
                    value.push(c);
                }
            }

            self.next()?;
            if element.attributes.iter().any(|p| p.0 == key) {
                return Err(self.fail(&format!("'{}' is given twice", lossy(&key))));
            }

            element.attributes.push((key, value));
        }

        // Its text in runs, CDATA kept whole: between child elements a run's edges are layout
        let mut runs: Vec<(Vec<u16>, bool)> = Vec::new();
        let mut run: Vec<u16> = Vec::new();
        loop {
            if self.done() {
                return Err(self.fail(&format!("<{}> is not closed", lossy(&name))));
            }

            let c = self.peek();
            if c == b'&' as u16 {
                self.entity(&mut run)?;
                continue;
            }

            if c != b'<' as u16 {
                let c = self.next()?;
                run.push(c);
                continue;
            }

            // A run of text ends at a tag; one of only spaces and line ends is layout
            let text = std::mem::take(&mut run);
            if !text.iter().all(|&c| white(c)) {
                runs.push((text, false));
            }

            if self.starts_with("</") {
                self.skip("</")?;
                let closing = self.name()?;
                if closing != name {
                    return Err(self.fail(&format!("<{}> is closed by </{}>", lossy(&name), lossy(&closing))));
                }

                self.skip_spaces()?;
                self.skip(">")?;
                break;
            }

            if self.starts_with("<!--") {
                self.skip_past("-->", "a comment")?;
            } else if self.starts_with("<![CDATA[") {
                self.skip("<![CDATA[")?;
                let Some(end) = self.index_of("]]>", self.at) else {
                    return Err(self.fail("a CDATA section is not closed"));
                };
                let from = self.at;
                while self.at < end {
                    self.next()?;
                }

                runs.push((self.text[from..end].to_vec(), true));
                self.skip("]]>")?;
            } else if self.starts_with("<?") {
                self.skip_past("?>", "a processing instruction")?;
            } else {
                let child = self.element(depth + 1)?;
                element.children.push(child);
            }
        }

        let mut own: Vec<u16> = Vec::new();
        let mixed = !element.children.is_empty();
        for (i, (text, whole)) in runs.iter().enumerate() {
            // Runs parted by elements, their layout trimmed, are parted by a space
            if mixed && i > 0 {
                own.push(b' ' as u16);
            }

            if mixed && !*whole {
                let start = text.iter().position(|&c| !space(c)).unwrap_or(text.len());
                let end = text.iter().rposition(|&c| !space(c)).map_or(start, |end| end + 1);
                own.extend_from_slice(&text[start..end.max(start)]);
            } else {
                own.extend_from_slice(text);
            }
        }

        element.text = own;
        Ok(element)
    }

    // &lt; &gt; &amp; &quot; &apos; &#65; &#x41;
    fn entity(&mut self, into: &mut Vec<u16>) -> Result<(), Malformed> {
        self.skip("&")?;
        let end = self.text[self.at..].iter().position(|&c| c == b';' as u16).map(|at| at + self.at);
        let end = match end {
            Some(end) if end - self.at <= 10 => end,
            _ => return Err(self.fail("an entity is not closed with ';'")),
        };
        let name = self.text[self.at..end].to_vec();
        while self.at <= end {
            self.next()?;
        }

        let written = lossy(&name);
        match written.as_str() {
            "lt" => into.push(b'<' as u16),
            "gt" => into.push(b'>' as u16),
            "amp" => into.push(b'&' as u16),
            "quot" => into.push(b'"' as u16),
            "apos" => into.push(b'\'' as u16),
            _ if name.first() == Some(&(b'#' as u16)) => {
                let hex = name.len() >= 2 && (name[1] == b'x' as u16 || name[1] == b'X' as u16);
                let digits = &name[if hex { 2 } else { 1 }..];
                let radix = if hex { 16 } else { 10 };
                let all = digits.iter().all(|&c| char::from_u32(c as u32).is_some_and(|c| c.is_digit(radix)));
                let code = if !digits.is_empty() && all { u32::from_str_radix(&lossy(digits), radix).ok() } else { None };
                match code.and_then(char::from_u32) {
                    Some(c) => into.extend(c.encode_utf16(&mut [0; 2]).iter()),
                    None => return Err(self.fail(&format!("'&{written};' is not a character"))),
                }
            }
            _ => return Err(self.fail(&format!("unknown entity '&{written};'"))),
        }

        Ok(())
    }
}
