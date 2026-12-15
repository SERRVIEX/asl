//! The C#'s three regular expressions are read by hand here (`words`, `directive`), matching what they
//! matched. A walk and the linter it reports through are both alive at once (the script's walk stays
//! open while the file's functions are walked), so what a walk changes on the linter is in cells and a
//! walk holds the linter shared. A variable is shared by the scopes, the list of all and a hook's reads,
//! and compared by identity, so it is an `Rc` with its changing parts in cells.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::diagnostics::{DiagId, DiagTable, DiagnosticBag, TextEdit};
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::source::{SourceFile, Span};
use crate::semantics::literals::Literals;
use crate::syntax::declarations::{CompilationUnitSyntax, ImportSyntax, MemberDeclaration, MethodDeclaration, ParameterSyntax, TypeDeclaration};
use crate::syntax::node::Modifier;
use crate::syntax::expressions::{AnonymousMethodExpression, ArgumentSyntax, ArrayLiteralExpression, Expression, InvocationExpression};
use crate::syntax::node::ArgumentPlacement;
use crate::syntax::statements::{BlockStatement, Statement};

// The standard library's modules: what implements the hooks and the rest is not judged by the lint
const LIBRARY_MODULES: [&str; 5] = ["React", "Expo", "System", "Reanimated", "Tailwind"];

const DEPENDENCY_HOOKS: [&str; 5] = ["useCallback", "useMemo", "useEffect", "useLayoutEffect", "useImperativeHandle"];

// The hooks whose result is stable (it is the same object every render), and what of it is stable ("*": all of it, a
// ref or a shared value: what changes is inside it, read when it runs)
fn stable_results(hook: &str) -> Option<&'static [&'static str]> {
    match hook {
        "useState" => Some(&["set"]),
        "useRef" => Some(&["*"]),
        "useSharedValue" => Some(&["*"]),
        "useAnimatedRef" => Some(&["*"]),
        "useReducer" => Some(&["dispatch"]),
        _ => None,
    }
}

// `[A-Za-z_][A-Za-z0-9_]*`: every match in a text
fn words(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }

            found.push(&text[start..i]);
        } else {
            i += 1;
        }
    }

    found
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

// `//\s*<keyword>(?:<suffix>)?\b(.*)$`, each match in a text, as what `(.*)` took (to the end of its line)
fn directive<'t>(text: &'t str, keyword: &str, suffix: Option<&str>) -> Vec<&'t str> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("//").map(|at| at + from) {
        let mut rest = &text[at + 2..];
        rest = rest.trim_start_matches(char::is_whitespace);
        let taken = rest.strip_prefix(keyword).and_then(|after| {
            // The suffix first, as the pattern's greedy `?` would, then without it
            let boundary = |s: &'t str| if s.chars().next().is_some_and(is_word_char) { None } else { Some(s) };
            suffix.and_then(|suffix| after.strip_prefix(suffix)).and_then(boundary).or_else(|| boundary(after))
        });

        match taken {
            Some(group) => {
                let end = group.find('\n').unwrap_or(group.len());
                let group = &group[..end];
                found.push(group);
                from = (group.as_ptr() as usize - text.as_ptr() as usize) + group.len();
            }
            None => from = at + 1,
        }
    }

    found
}

// `IndexOf(needle, start, count)` over bytes: the first match lying wholly in [start, end)
fn index_of(text: &str, needle: &str, start: usize, end: usize) -> Option<usize> {
    let end = end.min(text.len());
    if start > end || needle.len() > end - start {
        return None;
    }

    let hay = &text.as_bytes()[start..end];
    hay.windows(needle.len().max(1)).position(|w| w == needle.as_bytes()).map(|at| at + start)
}

/// The language's own lint (ESLint's and the React rules' work, done by the compiler): the code that runs but is bad, reported
/// as each file is parsed, so every build, check and editor sees it — `lint/*` in `DiagTable`.
///
/// * `nested-ternary`: a choice inside a choice — a function or an `if` says it plainly.
/// * `unused-local`, `unused-import`: a variable never read, a name imported and never used
///   (a name starting `_` is meant to be unused).
/// * `unreachable`: what follows a `return`, `throw`, `break` or `continue` in its block.
/// * `else-after-return`: an `else` after an `if` whose branch always returns — return early instead.
/// * `hook-position` (an error): a hook (`useX`) called under a condition, in a loop, in a callback or after
///   an early return — hooks are called in the same order every render, at the top of a component or a hook.
/// * `hook-outside-component` (an error): a hook in a function that is neither a component (PascalCase) nor a
///   hook (`useX`).
/// * `hook-missing-deps`, `hook-extra-deps`: `useCallback`, `useMemo`, `useEffect` whose
///   dependencies leave out what the function reads of the component (its locals and props), or name what it does not
///   read; a state's `set` and a ref are stable and need not be listed.
/// * `inline-handler`: a function written in an element's `on…` attribute (made anew every render) — a
///   `useCallback` above.
/// * `inline-style`: an element's `style` an object of constants — a `StyleSheet.create` style.
///
/// Only syntax: it needs nothing resolved, so it runs on every file at once, before binding.
///
/// Told to look away as ESLint and TypeScript are: `// asl-ignore` on the line before (or at the end of the line)
/// quiets every lint on that line (or, before a statement, in all of it), `// asl-ignore nested-ternary, unused-local` only those; `// asl-disable
/// lint/inline-style` anywhere in a file quiets that rule in all of it (`// asl-disable` alone: every lint).
pub struct Linter<'a> {
    file: &'a Rc<SourceFile>,
    diagnostics: RefCell<&'a mut DiagnosticBag>,
    // Whether the file is React code (it imports from React): only there are useX functions hooks
    react: Cell<bool>,
    lines: Vec<&'a str>,
    // The rules the file turns off (`// asl-disable ...`); every rule when it names none
    disabled: HashSet<String>,
    all_disabled: bool,
    // The statements being walked, innermost last: a comment before one covers all of its lines (a hook's deps a few
    // lines under its call)
    statements: RefCell<Vec<i32>>,
    // A script's own variables (its top-level statements' scope): its functions read them as TypeScript's do a file's
    script: RefCell<Option<HashMap<String, Local>>>,
}

impl<'a> Linter<'a> {
    fn new(file: &'a Rc<SourceFile>, diagnostics: &'a mut DiagnosticBag) -> Linter<'a> {
        let text: &'a str = file.text();
        let mut disabled = HashSet::new();
        let mut all_disabled = false;
        for disable in directive(text, "asl-disable", None) {
            let rules = Self::rules(disable);
            if rules.is_empty() {
                all_disabled = true;
            }

            disabled.extend(rules);
        }

        Linter {
            file,
            diagnostics: RefCell::new(diagnostics),
            react: Cell::new(false),
            lines: text.split('\n').collect(),
            disabled,
            all_disabled,
            statements: RefCell::new(Vec::new()),
            script: RefCell::new(None),
        }
    }

    /// Lints a parsed file.
    ///
    /// * `file` - The file.
    /// * `tokens` - Its tokens.
    /// * `unit` - What it parsed to.
    /// * `diagnostics` - Where to report.
    pub fn check(file: &Rc<SourceFile>, tokens: &[Token], unit: &CompilationUnitSyntax, diagnostics: &mut DiagnosticBag) {
        if Self::is_library(unit) {
            return;
        }

        let linter = Linter::new(file, diagnostics);
        linter
            .react
            .set(unit.imports.iter().any(|import| !import.parts.is_empty() && matches!(import.parts[0].as_str(), "React" | "Reanimated" | "Expo")));
        linter.imports(tokens, unit);
        linter.privates(tokens, unit);

        // The script's own statements first: their variables are in scope in every function of the file, and are unused
        // only when none of them reads them either
        let script: Option<Rc<MethodDeclaration>> = unit.types.iter().find_map(|m| match m {
            MemberDeclaration::MethodDeclaration(method) if method.is_script_body && method.body.is_some() => Some(method.clone()),
            _ => None,
        });
        let top = script.as_ref().map(|script| linter.script(script));
        for member in &unit.types {
            let is_script = matches!((member, &script), (MemberDeclaration::MethodDeclaration(m), Some(s)) if Rc::ptr_eq(m, s));
            if !is_script {
                linter.member(member);
            }
        }

        if let Some(top) = top {
            top.end();
        }
    }

    // The rules a comment names ("lint/nested-ternary", "nested-ternary"), by their names
    fn rules(text: &str) -> Vec<String> {
        let mut rules = Vec::new();
        for part in text.split([',', ' ', '\t', '\r']).filter(|p| !p.is_empty()) {
            if part.starts_with("--") {
                break;
            }

            rules.push(part.strip_prefix("lint/").unwrap_or(part).to_string());
        }

        rules
    }

    // Whether a comment tells this rule to look away here: the file's, the line before's, or the line's own
    fn ignored(&self, id: DiagId, span: Span) -> bool {
        let rule = DiagTable::of(id).name;
        if self.all_disabled || self.disabled.contains(rule) {
            return true;
        }

        let line = self.file.position_of(span.start).line - 1;
        let statement = match self.statements.borrow().last() {
            Some(&start) => self.file.position_of(start).line - 1,
            None => line,
        };
        for at in [line - 1, line, statement - 1] {
            if at < 0 || at as usize >= self.lines.len() {
                continue;
            }

            let Some(ignore) = directive(self.lines[at as usize], "asl-ignore", Some("-next-line")).into_iter().next() else {
                continue;
            };

            let rules = Self::rules(ignore);
            if rules.is_empty() || rules.iter().any(|r| r == rule) {
                return true;
            }
        }

        false
    }

    // Whether a file is the standard library's own: every member of it in one of the library's modules
    pub(crate) fn is_library(unit: &CompilationUnitSyntax) -> bool {
        let named: &[String] = if !unit.module_name.is_empty() {
            &unit.module_name
        } else if !unit.types.is_empty() {
            unit.types[0].module_name()
        } else {
            &[]
        };

        !named.is_empty()
            && LIBRARY_MODULES.contains(&named[0].as_str())
            && unit.types.iter().all(|t| t.module_name().is_empty() || LIBRARY_MODULES.contains(&t.module_name()[0].as_str()))
    }

    fn report(&self, id: DiagId, span: Span, message: impl Into<String>, fix: Option<&[TextEdit]>) {
        if self.ignored(id, span) {
            return;
        }

        let mut diagnostics = self.diagnostics.borrow_mut();
        match fix {
            Some(fix) if !fix.is_empty() => diagnostics.report_with_fix(id, span, message, Some(self.file), fix.to_vec()),
            _ => {
                diagnostics.report(id, span, message, Some(self.file));
            }
        }
    }

    // --- imports ------------------------------------------------------------------------------------------------------

    // Every name imported that no identifier of the file (past its imports) is
    fn imports(&self, tokens: &[Token], unit: &CompilationUnitSyntax) {
        if unit.imports.is_empty() {
            return;
        }

        let after = unit.imports.iter().map(|import| import.span.end).max().unwrap_or(0).max(0);
        let text: &str = self.file.text();
        let mut used: HashSet<&str> = HashSet::new();
        for token in tokens {
            if token.span.start < after {
                continue;
            }

            let written = &text[token.span.start as usize..token.span.end as usize];
            if token.kind == TokenKind::InterpolatedString {
                used.extend(words(written));
            } else if written.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
                used.insert(written);
            }
        }

        for import in &unit.imports {
            let kept: Vec<&String> = import.names.iter().filter(|name| used.contains(name.as_str()) || name.starts_with('_')).collect();
            if kept.len() == import.names.len() {
                continue;
            }

            // One fix for the import: its list without the unused, or the whole line when none is left
            let fix = [if kept.is_empty() {
                TextEdit::new(self.whole_lines(import.span), "")
            } else {
                TextEdit::new(self.braces(import), format!("{{ {} }}", kept.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")))
            }];
            for name in &import.names {
                if !kept.contains(&name) {
                    self.report(DiagId::UnusedImport, self.name_in(import.names_span, name), format!("'{name}' is imported and never used"), Some(&fix));
                }
            }
        }
    }

    // --- private members ----------------------------------------------------------------------------------------------

    // Every private field, property and method no identifier of the file names but its own declaration
    fn privates(&self, tokens: &[Token], unit: &CompilationUnitSyntax) {
        let text: &str = self.file.text();
        let mut named: HashMap<&str, usize> = HashMap::new();
        for token in tokens {
            let written = &text[token.span.start as usize..token.span.end as usize];
            if token.kind == TokenKind::InterpolatedString {
                for word in words(written) {
                    *named.entry(word).or_insert(0) += 1;
                }
            } else if written.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
                *named.entry(written).or_insert(0) += 1;
            }
        }

        fn walk(linter: &Linter, named: &HashMap<&str, usize>, r#type: &TypeDeclaration) {
            for member in &r#type.members {
                if let MemberDeclaration::TypeDeclaration(inner) = member {
                    walk(linter, named, inner);
                    continue;
                }

                let modifiers = member.modifiers();
                if (modifiers & Modifier::Private) == Modifier::None || (modifiers & (Modifier::Override | Modifier::Extern)) != Modifier::None {
                    continue;
                }

                let names: Vec<(String, Span)> = match member {
                    MemberDeclaration::FieldDeclaration(field) => field.declarators.iter().map(|d| (d.name.clone(), d.name_span)).collect(),
                    _ => vec![(member.name().to_string(), member.name_span())],
                };
                for (name, at) in names {
                    if name.is_empty() || name == r#type.name || name.starts_with('$') || name == "_" {
                        continue;
                    }

                    if named.get(name.as_str()).copied().unwrap_or(0) <= 1 {
                        linter.report(DiagId::UnusedPrivate, at, format!("'{}' is private and nothing in '{}' uses it", name, r#type.name), None);
                    }
                }
            }
        }

        for member in &unit.types {
            if let MemberDeclaration::TypeDeclaration(r#type) = member {
                walk(self, &named, r#type);
            }
        }
    }

    // The lines a span is on, their line ends included (what is taken out when a whole statement goes)
    fn whole_lines(&self, span: Span) -> Span {
        let text = self.file.text().as_bytes();
        let mut start = span.start.max(0) as usize;
        while start > 0 && text[start - 1] != b'\n' {
            start -= 1;
        }

        let mut end = (span.end.max(0) as usize).min(text.len());
        while end < text.len() && text[end] != b'\n' {
            end += 1;
        }

        if end < text.len() {
            end += 1;
        }

        Span::new(start as i32, end as i32)
    }

    // An import's braces and what is between them
    fn braces(&self, import: &ImportSyntax) -> Span {
        let text: &str = self.file.text();
        let (start, end) = (import.span.start.max(0) as usize, import.span.end.max(0) as usize);
        let open = index_of(text, "{", start, end.max(start));
        let close = open.and_then(|open| index_of(text, "}", open, end.max(open)));
        match (open, close) {
            (Some(open), Some(close)) => Span::new(open as i32, close as i32 + 1),
            _ => import.names_span,
        }
    }

    // Where one name sits in an import's list (the editor fades it alone), else the whole list
    fn name_in(&self, list: Span, name: &str) -> Span {
        let text: &str = self.file.text();
        let end = text.len().min(list.end.max(0) as usize);
        let mut found = index_of(text, name, list.start.max(0) as usize, end);
        while let Some(at) = found {
            let before = text[..at].chars().next_back().is_none_or(|c| !is_word_char(c));
            let after = at + name.len();
            let behind = text[after..].chars().next().is_none_or(|c| !is_word_char(c));
            if before && behind {
                return Span::new(at as i32, after as i32);
            }

            if at + 1 >= end {
                break;
            }

            found = index_of(text, name, at + 1, end);
        }

        list
    }

    // --- functions ----------------------------------------------------------------------------------------------------

    fn member(&self, member: &MemberDeclaration) {
        match member {
            MemberDeclaration::MethodDeclaration(method) => {
                if let Some(body) = &method.body {
                    self.function(&method.name, &method.parameters, body);
                }
            }
            MemberDeclaration::FieldDeclaration(field) => {
                for declarator in &field.declarators {
                    if let Some(initializer) = &declarator.initializer {
                        self.outside(initializer);
                    }
                }
            }
            MemberDeclaration::TypeDeclaration(r#type) => {
                for inner in &r#type.members {
                    self.member(inner);
                }
            }
            _ => {}
        }
    }

    // A module constant's value: its functions are plain ones (no hooks), its choices may not nest
    fn outside(&self, value: &Expression) {
        let mut walk = Walk::new(self, None, false);
        walk.expression(Some(value));
        walk.end();
    }

    // A named function: a component (PascalCase), a hook (useX) or a plain one
    fn function(&self, name: &str, parameters: &[Rc<ParameterSyntax>], body: &BlockStatement) {
        let component = name.chars().next().is_some_and(char::is_uppercase);
        let hook = Self::is_hook_name(name);
        let mut walk = Walk::new(self, Some(name.to_string()), component || hook);
        walk.open();
        for parameter in parameters {
            let declared = if !parameter.local_name.is_empty() { &parameter.local_name } else { &parameter.name };
            walk.declare(declared, parameter.name_span, true, false);
        }

        walk.body(&body.statements);
        walk.close();
        walk.end();
    }

    // A script's top-level statements walked, its scope kept for the file's functions; ended once they are walked too
    fn script(&self, script: &MethodDeclaration) -> Walk<'_, 'a> {
        let mut walk = Walk::new(self, Some(script.name.clone()), false);
        walk.open();
        walk.body(&script.body.as_ref().expect("a script body has its statements").statements);
        *self.script.borrow_mut() = Some(walk.top());
        walk.close();
        walk
    }

    fn is_hook_name(name: &str) -> bool {
        name.len() > 3 && name.starts_with("use") && name[3..].chars().next().is_some_and(char::is_uppercase)
    }
}

// --- the walk ---------------------------------------------------------------------------------------------------------

// One variable: where it is declared, whether it was read, what hook made it (its stable members), whether it belongs
// to the component (its body, its props) rather than to a callback inside it
struct LocalData {
    name: String,
    span: Span,
    is_parameter: bool,
    // A foreach's variable: one written `_x` is there only to loop (TypeScript's for-of rule)
    is_loop: bool,
    depth: i32,
    read: Cell<bool>,
    made_by: RefCell<Option<String>>,
}

type Local = Rc<LocalData>;

impl LocalData {
    fn new(name: &str, span: Span, is_parameter: bool, depth: i32, is_loop: bool) -> Local {
        Rc::new(LocalData {
            name: name.to_string(),
            span,
            is_parameter,
            is_loop,
            depth,
            read: Cell::new(false),
            made_by: RefCell::new(None),
        })
    }
}

// A walk over one named function: its scopes, where hooks may be called, the callbacks given to hooks with deps
struct Walk<'l, 'a> {
    linter: &'l Linter<'a>,
    function: Option<String>,
    is_hook_place: bool,
    scopes: Vec<HashMap<String, Local>>,
    all: Vec<Local>,
    // How deep the walk is in something a hook may not be called under: conditions, loops, callbacks, after a return
    conditional: i32,
    returned: bool,
    // How deep in nested functions (0: the named function's own body)
    functions: i32,
    // How deep in elements' attributes (a component element's are evaluated when the element is made, in its render)
    elements: i32,
    // While inside a hook's callback: the names read of the component, as paths ("size.value"), and whether in a
    // function inside it (run later: a timer's, a listener's)
    reads: Option<Vec<(Local, String, bool, bool)>>,
    reads_from: usize,
    // How deep in functions the callback's own body is
    reads_depth: i32,
}

impl<'l, 'a> Walk<'l, 'a> {
    fn new(linter: &'l Linter<'a>, function: Option<String>, is_hook_place: bool) -> Walk<'l, 'a> {
        Walk {
            linter,
            function,
            is_hook_place,
            scopes: Vec::new(),
            all: Vec::new(),
            conditional: 0,
            returned: false,
            functions: 0,
            elements: 0,
            reads: None,
            reads_from: 0,
            reads_depth: 0,
        }
    }

    // The outermost scope: a script's own variables
    fn top(&self) -> HashMap<String, Local> {
        self.scopes[0].clone()
    }

    fn open(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn close(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str, span: Span, is_parameter: bool, is_loop: bool) {
        if name.is_empty() || self.scopes.is_empty() {
            return;
        }

        let local = LocalData::new(name, span, is_parameter, self.functions, is_loop);
        self.scopes.last_mut().unwrap().insert(name.to_string(), local.clone());
        self.all.push(local);
    }

    // The unused, once the function is walked, as TypeScript's noUnusedLocals: parameters are a signature (not
    // reported), a write alone is no read, and `_` names only a loop's variable as not needed
    fn end(&self) {
        for local in &self.all {
            if !local.read.get() && !local.is_parameter && !(local.is_loop && local.name.starts_with('_')) {
                self.linter.report(DiagId::UnusedLocal, local.span, format!("'{}' is declared and never read", local.name), None);
            }
        }
    }

    fn body(&mut self, statements: &[Statement]) {
        let mut ended = false;
        for i in 0..statements.len() {
            let statement = &statements[i];
            if ended && !matches!(statement, Statement::EmptyStatement(_)) {
                // From it to the end of its block: all of it is never reached (the editor fades it)
                let last = statements[statements.len() - 1].span();
                let unreached = Span::new(statement.span().start, last.end);
                // Mended by taking it out, from the end of what leaves to the end of the block's last statement
                let fix = [TextEdit::new(Span::new(statements[i - 1].span().end, last.end), "")];
                self.linter.report(DiagId::Unreachable, unreached, "This is never reached: what comes before it always leaves", Some(&fix));
                ended = false;
            }

            self.linter.statements.borrow_mut().push(statement.span().start);
            self.statement_(Some(statement));
            self.linter.statements.borrow_mut().pop();
            if matches!(
                statement,
                Statement::ReturnStatement(_) | Statement::ThrowStatement(_) | Statement::BreakStatement(_) | Statement::ContinueStatement(_)
            ) {
                ended = true;
            }

            // A return in the function's own body (not nested in a condition): no hook may follow it
            if self.functions == 0 && self.conditional == 0 && matches!(statement, Statement::ReturnStatement(_)) {
                self.returned = true;
            }
        }
    }

    fn expression(&mut self, expression: Option<&Expression>) {
        let Some(expression) = expression else {
            return;
        };

        match expression {
            Expression::NameExpression(name) => self.read(&name.name, &name.name),
            Expression::MemberAccessExpression(member) => {
                // `size.value`: read as its whole path, for a hook's dependencies
                match (Self::path_of(expression), Self::root(expression)) {
                    (Some(path), Expression::NameExpression(root)) => self.read(&root.name, &path),
                    _ => self.expression(member.target.as_ref()),
                }
            }
            Expression::ParenthesizedExpression(inner) => self.expression(inner.inner.as_ref()),
            Expression::ElementAccessExpression(index) => {
                self.expression(index.target.as_ref());
                for at in &index.indices {
                    self.expression(Some(at));
                }
            }
            Expression::InvocationExpression(call) => self.call(call),
            Expression::ObjectCreationExpression(made) => {
                for argument in &made.arguments {
                    self.expression(argument.value.as_ref());
                }

                for initializer in &made.initializers {
                    self.expression(Some(initializer));
                }
            }
            Expression::SwitchExpression(choice) => {
                self.expression(choice.value.as_ref());
                self.conditionally(|walk| {
                    for arm in &choice.arms {
                        walk.expression(arm.condition.as_ref());
                        walk.expression(arm.result.as_ref());
                    }
                });
            }
            Expression::ArrayCreationExpression(array) => {
                self.expression(array.length.as_ref());
                for element in &array.elements {
                    self.expression(Some(element));
                }
            }
            Expression::CastExpression(cast) => self.expression(cast.operand.as_ref()),
            Expression::UnaryExpression(unary) => self.expression(unary.operand.as_ref()),
            Expression::PostfixExpression(postfix) => self.expression(postfix.operand.as_ref()),
            Expression::BinaryExpression(binary) => {
                if matches!(
                    binary.operator,
                    TokenKind::EqualEqual | TokenKind::BangEqual | TokenKind::Less | TokenKind::LessEqual | TokenKind::Greater | TokenKind::GreaterEqual
                ) {
                    let left = Self::unwrap(binary.left.as_ref()).and_then(Self::path_of);
                    if let Some(left) = left {
                        if Some(&left) == Self::unwrap(binary.right.as_ref()).and_then(Self::path_of).as_ref() {
                            self.linter.report(
                                DiagId::SelfComparison,
                                binary.span,
                                format!("'{left}' is compared with itself: the answer is always the same"),
                                None,
                            );
                        }
                    }
                }

                self.expression(binary.left.as_ref());
                // The right of `&&`, `||`, `??` runs only sometimes
                if matches!(binary.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe | TokenKind::QuestionQuestion) {
                    self.conditionally(|walk| walk.expression(binary.right.as_ref()));
                } else {
                    self.expression(binary.right.as_ref());
                }
            }
            Expression::ConditionalExpression(choice) => {
                if matches!(Self::unwrap(choice.when_true.as_ref()), Some(Expression::ConditionalExpression(_)))
                    || matches!(Self::unwrap(choice.when_false.as_ref()), Some(Expression::ConditionalExpression(_)))
                {
                    self.linter.report(
                        DiagId::NestedTernary,
                        choice.span,
                        "A choice nested in a choice: write it as a function with early returns, or an 'if'",
                        None,
                    );
                }

                self.expression(choice.condition.as_ref());
                self.conditionally(|walk| {
                    walk.expression(choice.when_true.as_ref());
                    walk.expression(choice.when_false.as_ref());
                });
            }
            Expression::AssignmentExpression(assignment) => {
                if assignment.operator == TokenKind::Equal && !assignment.initializes {
                    if let Some(target) = Self::unwrap(assignment.target.as_ref()).and_then(Self::path_of) {
                        if Some(&target) == Self::unwrap(assignment.value.as_ref()).and_then(Self::path_of).as_ref() {
                            let fix = [TextEdit::new(self.linter.whole_lines(assignment.span), "")];
                            self.linter.report(
                                DiagId::SelfAssignment,
                                assignment.span,
                                format!("'{target}' is assigned to itself: this does nothing"),
                                Some(&fix),
                            );
                        }
                    }
                }

                // Written to is not read (but `x += 1` reads it)
                match &assignment.target {
                    Some(Expression::NameExpression(declared)) if assignment.operator == TokenKind::Equal => {
                        if assignment.initializes {
                            self.declare(&declared.name, declared.span, false, false);
                        }
                    }
                    target => self.expression(target.as_ref()),
                }

                self.expression(assignment.value.as_ref());
            }
            Expression::AwaitExpression(awaited) => self.expression(awaited.operand.as_ref()),
            Expression::DestructuredExpression(destructured) => {
                self.expression(destructured.source.as_ref());
                self.conditionally(|walk| walk.expression(destructured.default.as_ref()));
            }
            Expression::TypeTestExpression(test) => {
                self.expression(test.operand.as_ref());
                if let Some(designation) = &test.designation {
                    self.declare(designation, test.designation_span, true, false);
                }
            }
            Expression::TypeCastExpression(type_cast) => self.expression(type_cast.operand.as_ref()),
            Expression::AnonymousMethodExpression(lambda) => self.lambda(lambda),
            Expression::ConditionalAccessExpression(access) => {
                self.expression(access.target.as_ref());
                self.conditionally(|walk| walk.expression(access.access.as_ref()));
            }
            Expression::PatternLabelExpression(pattern) => self.expression(pattern.condition.as_ref()),
            Expression::ObjectLiteralExpression(literal) => {
                for member in &literal.members {
                    self.expression(member.computed_key.as_ref());
                    self.expression(member.value.as_ref());
                }
            }
            Expression::ArrayLiteralExpression(list) => {
                for element in &list.elements {
                    self.expression(Some(element));
                }
            }
            _ => {}
        }
    }

    fn find(&self, name: &str) -> Option<Local> {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(name) {
                return Some(local.clone());
            }
        }

        // Past the function's own: the script's variables, as a file's are in TypeScript
        self.linter.script.borrow().as_ref().and_then(|script| script.get(name).cloned())
    }

    // --- statements -----------------------------------------------------------------------------------------------

    fn statement_(&mut self, statement: Option<&Statement>) {
        let Some(statement) = statement else {
            return;
        };

        match statement {
            Statement::BlockStatement(block) => {
                self.open();
                self.body(&block.statements);
                self.close();
            }
            Statement::LocalDeclarationStatement(declaration) => {
                for declarator in &declaration.declarators {
                    let made_by = match &declarator.initializer {
                        Some(Expression::InvocationExpression(call)) => match &call.target {
                            Some(Expression::NameExpression(hook)) => Some(hook.name.clone()),
                            _ => None,
                        },
                        _ => None,
                    };
                    self.expression(declarator.initializer.as_ref());
                    self.declare(&declarator.name, declarator.name_span, false, false);
                    if made_by.is_some() {
                        *self.all.last().unwrap().made_by.borrow_mut() = made_by;
                    }
                }
            }
            Statement::ExpressionStatement(expression) => self.expression(expression.expression.as_ref()),
            Statement::IfStatement(branch) => {
                self.expression(branch.condition.as_ref());
                if let Some(else_branch) = &branch.else_branch {
                    if Self::leaves(branch.then_branch.as_ref()) {
                        self.linter.report(
                            DiagId::ElseAfterReturn,
                            else_branch.span(),
                            "An 'else' after an 'if' that always returns: return early, and write the rest after it",
                            None,
                        );
                    }
                }

                self.conditionally(|walk| walk.statement_(branch.then_branch.as_ref()));
                self.conditionally(|walk| walk.statement_(branch.else_branch.as_ref()));
                // Some path returns here: a hook after it would not always be called
                if self.functions == 0 && (Self::returns(branch.then_branch.as_ref()) || Self::returns(branch.else_branch.as_ref())) {
                    self.returned = true;
                }
            }
            Statement::WhileStatement(r#loop) => self.conditionally(|walk| {
                walk.expression(r#loop.condition.as_ref());
                walk.statement_(r#loop.body.as_ref());
            }),
            Statement::DoWhileStatement(r#loop) => self.conditionally(|walk| {
                walk.statement_(r#loop.body.as_ref());
                walk.expression(r#loop.condition.as_ref());
            }),
            Statement::ForStatement(r#loop) => {
                self.open();
                self.conditionally(|walk| {
                    walk.statement_(r#loop.initializer.as_ref());
                    walk.expression(r#loop.condition.as_ref());
                    for increment in &r#loop.increments {
                        walk.expression(Some(increment));
                    }

                    walk.statement_(r#loop.body.as_ref());
                });
                self.close();
            }
            Statement::ForeachStatement(r#loop) => {
                self.expression(r#loop.collection.as_ref());
                self.open();
                for name in &r#loop.names {
                    self.declare(&name.name, name.name_span, false, true);
                }

                self.conditionally(|walk| walk.statement_(r#loop.body.as_ref()));
                self.close();
            }
            Statement::SwitchStatement(choice) => {
                self.expression(choice.value.as_ref());
                self.conditionally(|walk| {
                    for section in &choice.sections {
                        for label in &section.labels {
                            walk.expression(Some(label));
                        }

                        walk.open();
                        walk.body(&section.statements);
                        walk.close();
                    }
                });
            }
            Statement::ReturnStatement(exit) => self.expression(exit.value.as_ref()),
            Statement::YieldReturnStatement(yielded) => self.expression(yielded.value.as_ref()),
            Statement::ThrowStatement(thrown) => self.expression(thrown.value.as_ref()),
            Statement::TryStatement(attempt) => self.conditionally(|walk| {
                let block = |b: &Option<Rc<BlockStatement>>| b.clone().map(Statement::BlockStatement);
                walk.statement_(block(&attempt.body).as_ref());
                for handler in &attempt.catches {
                    walk.open();
                    walk.declare(&handler.name, handler.name_span, true, false);
                    walk.statement_(block(&handler.body).as_ref());
                    walk.close();
                }

                walk.statement_(block(&attempt.finally_block).as_ref());
            }),
            Statement::UsingStatement(used) => {
                self.expression(used.resource.as_ref());
                self.open();
                if used.declares {
                    self.declare(&used.name, used.name_span, true, false);
                }

                self.statement_(used.body.as_ref());
                self.close();
            }
            _ => {}
        }
    }

    // Whether a branch always leaves (its last statement a return or throw)
    fn leaves(statement: Option<&Statement>) -> bool {
        match statement {
            Some(Statement::ReturnStatement(_) | Statement::ThrowStatement(_)) => true,
            Some(Statement::BlockStatement(block)) if !block.statements.is_empty() => Self::leaves(block.statements.last()),
            _ => false,
        }
    }

    // Whether a return is anywhere in a statement (not inside a nested function)
    fn returns(statement: Option<&Statement>) -> bool {
        match statement {
            Some(Statement::ReturnStatement(_)) => true,
            Some(Statement::BlockStatement(block)) => block.statements.iter().any(|s| Self::returns(Some(s))),
            Some(Statement::IfStatement(branch)) => Self::returns(branch.then_branch.as_ref()) || Self::returns(branch.else_branch.as_ref()),
            _ => false,
        }
    }

    fn conditionally(&mut self, walk: impl FnOnce(&mut Self)) {
        self.conditional += 1;
        walk(self);
        self.conditional -= 1;
    }

    // --- expressions ----------------------------------------------------------------------------------------------

    fn unwrap(expression: Option<&Expression>) -> Option<&Expression> {
        match expression {
            Some(Expression::ParenthesizedExpression(inner)) => Self::unwrap(inner.inner.as_ref()),
            _ => expression,
        }
    }

    // A name read: marked read, and inside a hook's callback noted as a dependency it has
    fn read(&mut self, name: &str, path: &str) {
        let Some(local) = self.find(name) else {
            return;
        };

        local.read.set(true);
        // A script's variable is the file's, not the component's (as a module constant): never a dependency
        if self.reads.is_none() || local.depth > 0 || self.is_declared_in_callback(&local) || !self.all.iter().any(|l| Rc::ptr_eq(l, &local)) {
            return;
        }

        let member = if path.len() > name.len() { &path[name.len() + 1..] } else { "" };
        let stable = local.made_by.borrow().as_deref().and_then(stable_results).is_some_and(|members| {
            members.contains(&"*") || (!member.is_empty() && members.contains(&member.split('.').next().unwrap_or("")))
        });
        let later = self.functions > self.reads_depth;
        self.reads.as_mut().unwrap().push((local, path.to_string(), stable, later));
    }

    // Whether a variable was declared inside the callback being read for its dependencies
    fn is_declared_in_callback(&self, local: &Local) -> bool {
        // (the C#'s `IndexOf` is -1 for one not in the list, which is never at or past the start)
        self.all.iter().position(|l| Rc::ptr_eq(l, local)).is_some_and(|at| at >= self.reads_from)
    }

    fn path_of(expression: &Expression) -> Option<String> {
        match expression {
            Expression::NameExpression(name) => Some(name.name.clone()),
            Expression::MemberAccessExpression(member) => {
                let target = Self::path_of(member.target.as_ref()?)?;
                Some(format!("{}.{}", target, member.name))
            }
            _ => None,
        }
    }

    fn root(expression: &Expression) -> &Expression {
        match expression {
            Expression::MemberAccessExpression(member) => match &member.target {
                Some(target) => Self::root(target),
                None => expression,
            },
            _ => expression,
        }
    }

    fn call(&mut self, call: &InvocationExpression) {
        // An element: walked as written (its attributes and children), not the function the parser makes it into
        if let Some(written) = &call.native {
            self.elements += 1;
            self.call(written);
            self.elements -= 1;
            return;
        }

        let hook: Option<String> = match &call.target {
            Some(Expression::NameExpression(named)) if self.linter.react.get() && Linter::is_hook_name(&named.name) => Some(named.name.clone()),
            _ => None,
        };
        if let Some(hook) = &hook {
            if !self.is_hook_place {
                self.linter.report(
                    DiagId::HookOutsideComponent,
                    call.span,
                    format!(
                        "'{}' is called in '{}', which is neither a component (PascalCase) nor a hook (useX)",
                        hook,
                        self.function.as_deref().unwrap_or("a constant")
                    ),
                    None,
                );
            } else if self.elements > 0 && self.functions == 0 {
                self.linter.report(
                    DiagId::HookInAttribute,
                    call.span,
                    format!(
                        "'{hook}' is called in an element's attribute: a component's attributes are worked out when it is made, \
                         in its own render — call it above the markup (const x = {hook}();)"
                    ),
                    None,
                );
            } else if self.functions > 0 || self.conditional > 0 || self.returned {
                let where_ = if self.functions > 0 {
                    "inside a callback"
                } else if self.returned {
                    "after an early return"
                } else {
                    "under a condition or in a loop"
                };
                self.linter.report(
                    DiagId::HookPosition,
                    call.span,
                    format!("'{hook}' is called {where_}: hooks are called at the top of the component, in the same order every render"),
                    None,
                );
            }
        }

        // `x.method()`: read as its path (`state.set()` is a stable setter; `nav.push()` is covered by `nav`)
        self.expression(call.target.as_ref());
        self.format(call);

        if call.arguments.is_empty() {
            return;
        }

        let element = call.arguments.iter().any(|argument| argument.placement == ArgumentPlacement::Attribute);
        if let Some(hook) = &hook {
            if DEPENDENCY_HOOKS.contains(&hook.as_str()) && call.arguments.len() >= 2 {
                if let (Some(Expression::AnonymousMethodExpression(callback)), Some(Expression::ArrayLiteralExpression(deps))) =
                    (&call.arguments[0].value, &call.arguments[1].value)
                {
                    self.dependencies(hook, callback, deps);
                    return;
                }
            }
        }

        for argument in &call.arguments {
            if element {
                self.attribute(argument);
            }

            self.expression(argument.value.as_ref());
        }
    }

    // `string.format("{0} {1}", a)`: its pattern's holes against the arguments given, as C#'s CA2241
    fn format(&self, call: &InvocationExpression) {
        let Some(Expression::MemberAccessExpression(access)) = &call.target else {
            return;
        };
        if access.name != "format" || call.arguments.is_empty() {
            return;
        }
        let Some(owner) = &access.target else {
            return;
        };
        let span = owner.span();
        let who = &self.linter.file.text()[span.start as usize..span.end as usize];
        if who != "string" && who != "String" {
            return;
        }
        let Some(Expression::LiteralExpression(pattern)) = &call.arguments[0].value else {
            return;
        };
        if pattern.literal != TokenKind::StringLiteral || call.arguments.iter().any(|a| a.is_spread) {
            return;
        }

        let text: Vec<char> = Literals::text(&pattern.text).chars().collect();
        let given = call.arguments.len() - 1;
        let mut used = vec![false; given];
        let mut i = 0;
        while i < text.len() {
            let c = text[i];
            if c == '}' {
                if i + 1 < text.len() && text[i + 1] == '}' {
                    i += 2;
                    continue;
                }

                self.linter.report(
                    DiagId::FormatArguments,
                    pattern.span,
                    format!("the '}}' at {i} closes no hole: it throws when it runs; write '}}}}' for a brace"),
                    None,
                );
                return;
            }

            if c != '{' {
                i += 1;
                continue;
            }

            if i + 1 < text.len() && text[i + 1] == '{' {
                i += 2;
                continue;
            }

            let Some(close) = (i..text.len()).find(|&k| text[k] == '}') else {
                self.linter.report(DiagId::FormatArguments, pattern.span, format!("the hole at {i} is not closed: it throws when it runs"), None);
                return;
            };

            let inside: String = text[i + 1..close].iter().collect();
            let digits = inside.chars().take_while(|c| c.is_ascii_digit()).count();
            let next = inside.chars().nth(digits);
            if digits == 0 || next.is_some_and(|n| !matches!(n, ',' | ':' | ' ')) {
                self.linter.report(
                    DiagId::FormatArguments,
                    pattern.span,
                    format!("'{{{inside}}}' is no hole: a hole is '{{0}}', '{{0,8}}' or '{{0:0.00}}'; it throws when it runs"),
                    None,
                );
                return;
            }

            let index: usize = inside[..digits].parse().unwrap_or(usize::MAX);
            if index >= given {
                self.linter.report(
                    DiagId::FormatArguments,
                    pattern.span,
                    format!("'{{{inside}}}' wants argument {index}, and {given} {} given: it throws when it runs", if given == 1 { "is" } else { "are" }),
                    None,
                );
                return;
            }

            used[index] = true;
            i = close + 1;
        }

        for (k, was) in used.iter().enumerate() {
            if !was {
                self.linter.report(
                    DiagId::FormatArguments,
                    call.arguments[k + 1].span,
                    format!("argument {k} is given and no hole of the pattern uses it"),
                    None,
                );
            }
        }
    }

    // An element's attribute written inline: a handler made anew each render, a style of constants
    fn attribute(&mut self, argument: &ArgumentSyntax) {
        if argument.placement != ArgumentPlacement::Attribute {
            return;
        }

        let name = argument.name.as_str();
        if name.len() > 2
            && name.starts_with("on")
            && name[2..].chars().next().is_some_and(char::is_uppercase)
            && matches!(argument.value, Some(Expression::AnonymousMethodExpression(_)))
        {
            self.linter.report(
                DiagId::InlineHandler,
                argument.span,
                format!("'{name}' is given a function written here, made anew every render: make it once with useCallback above"),
                None,
            );
        }

        if name == "style" {
            if let Some(Expression::ObjectLiteralExpression(style)) = &argument.value {
                let constant = |value: &Option<Expression>| match value {
                    Some(Expression::LiteralExpression(_)) => true,
                    Some(Expression::UnaryExpression(unary)) => matches!(unary.operand, Some(Expression::LiteralExpression(_))),
                    _ => false,
                };
                if !style.members.is_empty() && style.members.iter().all(|member| !member.spread && constant(&member.value)) {
                    self.linter.report(
                        DiagId::InlineStyle,
                        argument.span,
                        "A style of constants written in the element: put it in the component's StyleSheet.create",
                        None,
                    );
                }
            }
        }
    }

    // useCallback/useMemo/useEffect: the callback walked for what it reads of the component, against the list given
    fn dependencies(&mut self, hook: &str, callback: &AnonymousMethodExpression, deps: &ArrayLiteralExpression) {
        let outer = self.reads.take();
        let outer_from = self.reads_from;
        let outer_depth = self.reads_depth;
        self.reads = Some(Vec::new());
        self.reads_from = self.all.len();
        self.reads_depth = self.functions + 1;
        self.lambda(callback);
        let reads = std::mem::replace(&mut self.reads, outer).unwrap_or_default();
        self.reads_from = outer_from;
        self.reads_depth = outer_depth;

        let mut listed: Vec<(String, Span)> = Vec::new();
        for dep in &deps.elements {
            self.expression(Some(dep));
            if let Some(path) = Self::unwrap(Some(dep)).and_then(Self::path_of) {
                listed.push((path, dep.span()));
            }
        }

        let mut missing: Vec<String> = Vec::new();
        for (local, path, stable, later) in &reads {
            if *stable {
                continue;
            }

            // A state is the same object every render, its value the value now: a callback reads it when it runs, never
            // stale, and so does a function an effect leaves to run later (a timer's); what a memo or an effect reads
            // as it runs is listed all the same: its list says when to work it out or run again
            if (hook == "useCallback" || *later) && matches!(local.made_by.borrow().as_deref(), Some("useState" | "useReducer")) {
                continue;
            }

            let needed = path;
            let covered = listed.iter().any(|(d, _)| {
                d == needed || needed.starts_with(&format!("{d}.")) || d.starts_with(&format!("{needed}."))
            });
            if !covered && !missing.contains(needed) {
                missing.push(needed.clone());
            }
        }

        if !missing.is_empty() {
            self.linter.report(
                DiagId::HookMissingDeps,
                deps.span,
                format!(
                    "{} reads {} but does not list {}: it would keep a stale value",
                    hook,
                    missing.join(", "),
                    if missing.len() == 1 { "it" } else { "them" }
                ),
                None,
            );
        }

        for (path, at) in &listed {
            let root = path.split('.').next().unwrap_or("");
            let read = reads.iter().any(|(local, read_path, _, _)| {
                read_path == path
                    || read_path.starts_with(&format!("{path}."))
                    || path.starts_with(&format!("{read_path}."))
                    || (local.name == root && read_path == root)
            });
            let found = self.find(root);
            let local = found.filter(|found| self.all.iter().any(|l| Rc::ptr_eq(l, found)));
            if !read || local.is_none() {
                let message = if local.is_none() {
                    format!("'{path}' is not of the component (a constant, an import): it never changes, it need not be listed")
                } else {
                    format!("'{path}' is listed but {hook}'s function never reads it")
                };
                self.linter.report(DiagId::HookExtraDeps, *at, message, None);
            }
        }
    }

    fn lambda(&mut self, lambda: &AnonymousMethodExpression) {
        self.functions += 1;
        self.open();
        for parameter in &lambda.parameters {
            self.declare(&parameter.name, parameter.name_span, true, false);
        }

        let returned = self.returned;
        let conditional = self.conditional;
        self.conditional = 0;
        if let Some(body) = &lambda.body {
            self.body(&body.statements);
        }

        self.conditional = conditional;
        self.returned = returned;
        self.close();
        self.functions -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives_read_as_the_patterns_did() {
        assert_eq!(directive("x // asl-ignore nested-ternary", "asl-ignore", Some("-next-line")), vec![" nested-ternary"]);
        assert_eq!(directive("//asl-ignore-next-line", "asl-ignore", Some("-next-line")), vec![""]);
        assert!(directive("// asl-ignored", "asl-ignore", Some("-next-line")).is_empty());
        assert_eq!(directive("a\n// asl-disable lint/inline-style\nb // asl-disable", "asl-disable", None), vec![" lint/inline-style", ""]);
        assert_eq!(Linter::rules(" lint/inline-style, unused-local -- why"), vec!["inline-style", "unused-local"]);
        assert_eq!(words("$\"{a1} and {_b}\""), vec!["a1", "and", "_b"]);
    }
}
