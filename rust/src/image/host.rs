//! What a host offers programs, and what it refuses them.
//!
//! The declaration files compiled with every program (its API), the natives it provides (by qualified name, with
//! their signatures), and the names a program may not use. A program compiled against it and loaded by it can reach
//! only what its import table names and this profile allows: the sandbox. The same description is a file
//! (`api.json`), so programs compile without the host running.

use std::rc::Rc;

use serde_json::Value;

use crate::scripting::asl_exception::ASLCompileException;
use crate::scripting::asl_script::ASLScript;
use crate::source::SourceFile;

/// A host's profile.
#[derive(Clone)]
pub struct ASLXHost {
    /// What to call the host in errors.
    pub name: String,

    /// The declaration files compiled with every program (the host's API in ASL: its types and externs).
    pub sources: Vec<Rc<SourceFile>>,

    /// The natives the host provides: each one's qualified name and signature (`Game.Players.setGlow(int, int): void`;
    /// overloads are entries of their own); `None` when the host does not say, and any extern its declarations make
    /// is taken as provided.
    pub natives: Option<Vec<(String, String)>>,

    /// Refused names (a module, a type, a function, or anything under it) and why.
    pub refused: Vec<(String, String)>,
}

impl Default for ASLXHost {
    fn default() -> ASLXHost {
        ASLXHost { name: "this host".to_string(), sources: Vec::new(), natives: None, refused: Vec::new() }
    }
}

impl ASLXHost {
    /// The format of the description file.
    pub const FILE_FORMAT: &'static str = "asl-host-api/1";

    /// A host's profile made from its declaration files: the natives are every extern they declare.
    pub fn describe(name: &str, sources: Vec<Rc<SourceFile>>, refused: Vec<(String, String)>) -> Result<ASLXHost, ASLCompileException> {
        let natives = <dyn ASLScript>::natives_of(&sources)?;
        Ok(ASLXHost { name: name.to_string(), sources, natives: Some(natives), refused })
    }

    /// Why a qualified name is refused, or `None` when programs may use it.
    pub fn why(&self, qualified_name: &str) -> Option<&str> {
        let name = without_holders(qualified_name);
        for (refused, why) in &self.refused {
            if name == *refused || (name.starts_with(refused.as_str()) && name[refused.len()..].starts_with('.')) {
                return Some(why);
            }
        }

        None
    }

    /// The description as JSON: what `aslc --host-api` reads (written as the C# runtime writes it).
    pub fn to_json(&self) -> String {
        let mut text = String::new();
        text.push_str("{\n");
        text.push_str(&format!("  \"format\": {},\n", quote(Self::FILE_FORMAT)));
        text.push_str(&format!("  \"name\": {},\n", quote(&self.name)));
        text.push_str("  \"sources\": ");
        let sources: Vec<Vec<(&str, &str)>> = self.sources.iter().map(|s| vec![("name", s.name()), ("text", &**s.text())]).collect();
        array_of(&mut text, &sources);
        text.push_str(",\n  \"natives\": ");
        match &self.natives {
            None => text.push_str("null"),
            Some(natives) => {
                let mut sorted: Vec<&(String, String)> = natives.iter().collect();
                sorted.sort_by(|a, b| super::ordinal(&a.1, &b.1));
                let entries: Vec<Vec<(&str, &str)>> = sorted.iter().map(|n| vec![("name", n.0.as_str()), ("signature", n.1.as_str())]).collect();
                array_of(&mut text, &entries);
            }
        }

        text.push_str(",\n  \"refused\": ");
        let refused: Vec<Vec<(&str, &str)>> = self.refused.iter().map(|r| vec![("name", r.0.as_str()), ("why", r.1.as_str())]).collect();
        array_of(&mut text, &refused);
        text.push_str("\n}\n");
        text
    }

    /// A description read from JSON; `Err` with why when it is not one.
    pub fn from_json(json: &str) -> Result<ASLXHost, String> {
        let root: Value = serde_json::from_str(json).map_err(|e| format!("the host API is not JSON: {}", e))?;
        let top = match &root {
            Value::Object(top) if top.get("format").and_then(Value::as_str) == Some(Self::FILE_FORMAT) => top,
            _ => return Err(format!("the host API is not an '{}' description", Self::FILE_FORMAT)),
        };

        let text = |node: Option<&Value>, key: &str| node.and_then(|n| n.get(key)).and_then(Value::as_str).map(str::to_string);
        let mut sources = Vec::new();
        for source in top.get("sources").and_then(Value::as_array).into_iter().flatten() {
            sources.push(Rc::new(SourceFile::new(
                text(Some(source), "name").unwrap_or_else(|| "api.asl".to_string()),
                text(Some(source), "text").unwrap_or_default(),
            )));
        }

        // Only a missing or explicit null native list means the host makes no
        // declaration. A malformed policy must never silently lose restrictions.
        let required = |entry: &Value, key: &str, collection: &str, index: usize| {
            entry.get(key).and_then(Value::as_str)
                .filter(|s| !s.is_empty() && *s == s.trim())
                .map(str::to_owned)
                .ok_or_else(|| format!("the host API's {collection}[{index}].{key} must be a nonempty string without surrounding whitespace"))
        };

        let natives = match top.get("natives") {
            None | Some(Value::Null) => None,
            Some(Value::Array(list)) => {
                let mut natives = Vec::with_capacity(list.len());
                for (i, entry) in list.iter().enumerate() {
                    natives.push((required(entry, "name", "natives", i)?, required(entry, "signature", "natives", i)?));
                }
                Some(natives)
            }
            _ => return Err("the host API's natives must be an array or null".to_string()),
        };

        let mut refused = Vec::new();
        if let Some(restrictions) = top.get("refused") {
            let entries = restrictions.as_array().ok_or("the host API's refused must be an array")?;
            for (i, entry) in entries.iter().enumerate() {
                let name = required(entry, "name", "refused", i)?;
                let why = match entry.get("why") {
                    None => "refused by the host",
                    Some(value) => value.as_str().ok_or_else(|| format!("the host API's refused[{i}].why must be a string"))?,
                };
                refused.push((name, why.to_owned()));
            }
        }

        Ok(ASLXHost {
            name: top.get("name").and_then(Value::as_str).unwrap_or("this host").to_string(),
            sources,
            natives,
            refused,
        })
    }

    /// A description read from a file.
    pub fn load(path: &str) -> Result<ASLXHost, String> {
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        ASLXHost::from_json(&json)
    }
}

/// `System.$file$Fetch.fetch` is `System.fetch` as it is written.
pub(crate) fn without_holders(name: &str) -> String {
    let mut name = name.to_string();
    while let Some(at) = name.find("$file$") {
        name = match name[at..].find('.') {
            None => name[..at.saturating_sub(1)].to_string(),
            Some(end) => format!("{}{}", &name[..at], &name[at + end + 1..]),
        };
    }

    name
}

fn array_of(text: &mut String, entries: &[Vec<(&str, &str)>]) {
    if entries.is_empty() {
        text.push_str("[]");
        return;
    }

    text.push_str("[\n");
    for (i, entry) in entries.iter().enumerate() {
        text.push_str("    {\n");
        for (j, (key, value)) in entry.iter().enumerate() {
            text.push_str(&format!("      {}: {}{}\n", quote(key), quote(value), if j + 1 < entry.len() { "," } else { "" }));
        }

        text.push_str(if i + 1 < entries.len() { "    },\n" } else { "    }\n" });
    }

    text.push_str("  ]");
}

// A JSON string as System.Text.Json's default encoder writes it: HTML-sensitive characters and everything past
// ASCII as \uXXXX
fn quote(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + 2);
    text.push('"');
    for unit in value.encode_utf16() {
        match unit {
            0x22 => text.push_str("\\\""),
            0x5C => text.push_str("\\\\"),
            0x0A => text.push_str("\\n"),
            0x0D => text.push_str("\\r"),
            0x09 => text.push_str("\\t"),
            0x08 => text.push_str("\\b"),
            0x0C => text.push_str("\\f"),
            0x26 | 0x27 | 0x2B | 0x3C | 0x3E | 0x60 => text.push_str(&format!("\\u{:04X}", unit)),
            0x20..=0x7E => text.push(unit as u8 as char),
            _ => text.push_str(&format!("\\u{:04X}", unit)),
        }
    }

    text.push('"');
    text
}
