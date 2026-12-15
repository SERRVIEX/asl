use std::collections::HashSet;
use std::rc::Rc;

use crate::diagnostics::{DiagCategory, DiagTable, Diagnostic, DiagnosticBag, TextEdit};
use crate::parsing::parser::Parser;
use crate::source::SourceFile;

/// The language's lint as an API (`Semantics::Linter`): a file's lint diagnostics without compiling it, and
/// the file mended by the fixes the compiler is sure of — unused imports taken out, unreachable code deleted. What
/// `asl-run --fix`, the editor's quick fixes and "organize imports" use.
pub struct ASLLint;

impl ASLLint {
    /// The rules that mend themselves.
    pub fn fixable() -> &'static [&'static str] {
        &["unused-import", "unreachable"]
    }

    /// A file's lint: what the linter says of it, each with its fix when it has one. `name` the file's
    /// name (as diagnostics show it), `text` its text.
    pub fn check(name: &str, text: &str) -> Vec<Diagnostic> {
        let mut bag = DiagnosticBag::new();
        Parser::parse_lint(&Rc::new(SourceFile::new(name, text)), &mut bag, true);
        bag.items().iter().filter(|d| DiagTable::of(d.id).category == DiagCategory::Lint).cloned().collect()
    }

    /// A file mended: every fix of its lint (or only those of `rules`: "unused-import",
    /// "lint/unreachable"...; none: all of them) made. The text mended (the same text when there was nothing to mend).
    pub fn fix(name: &str, text: &str, rules: &[&str]) -> String {
        let wanted: HashSet<&str> = rules.iter().map(|r| r.strip_prefix("lint/").unwrap_or(r)).collect();
        let mut text = text.to_string();
        // Again while it changes: unreachable code taken out may leave an import unused
        for _pass in 0..4 {
            let edits: Vec<TextEdit> = ASLLint::check(name, &text)
                .into_iter()
                .filter(|d| !d.fix.is_empty() && (wanted.is_empty() || wanted.contains(DiagTable::of(d.id).name)))
                .flat_map(|d| d.fix)
                .collect();
            if edits.is_empty() {
                break;
            }

            text = TextEdit::apply(&text, edits);
        }

        text
    }
}
