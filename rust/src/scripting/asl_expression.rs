use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use super::asl_exception::{ASLCompileException, ASLException};
use super::asl_options::ASLOptions;
use super::asl_script::ASLScript;
use super::asl_script_create::ASLScriptError;
use crate::diagnostics::{Diagnostic, DiagnosticBag};
use crate::forge::forge_calls::ForgeCalls;
use crate::forge::forge_runtime::ForgeCallee;
use crate::lexing::lexer::Lexer;
use crate::lexing::token_kind::TokenKind;
use crate::source::{SourceFile, Span};

// The short forms, each the exact thing it says (GLSL's smoothstep: edges, then the value)
const PRELUDE: &str = "import { Math } from System;
function clamp(x: double, low: double, high: double): double { return Math.clamp(x, low, high); }
function lerp(a: double, b: double, t: double): double { return a + (b - a) * t; }
function smoothstep(edge0: double, edge1: double, x: double): double { const t = Math.clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0); return t * t * (3.0 - 2.0 * t); }
function sin(x: double): double { return Math.sin(x); }
function cos(x: double): double { return Math.cos(x); }
function tan(x: double): double { return Math.tan(x); }
function abs(x: double): double { return Math.abs(x); }
function min(a: double, b: double): double { return Math.min(a, b); }
function max(a: double, b: double): double { return Math.max(a, b); }
function floor(x: double): double { return Math.floor(x); }
function ceil(x: double): double { return Math.ceil(x); }
function round(x: double): double { return Math.round(x); }
function sqrt(x: double): double { return Math.sqrt(x); }
function pow(x: double, y: double): double { return Math.pow(x, y); }
function exp(x: double): double { return Math.exp(x); }
function log(x: double): double { return Math.log(x); }
function sign(x: double): double { return (double)Math.sign(x); }
function atan2(y: double, x: double): double { return Math.atan2(y, x); }
function rad(degrees: double): double { return degrees * 0.017453292519943295; }
function deg(radians: double): double { return radians * 57.29577951308232; }

";

// The words an expression says that are not variables
const NOT_NAMES: [&str; 6] = ["and", "or", "not", "true", "false", "null"];

/// One expression over named numbers, compiled once and evaluated as often as needed: what a game asks
/// of a condition, a curve, a blend weight.
///
/// ```ignore
/// let hot = ASLExpression::compile("clamp((temp - 0.3) * 2, 0, 1) > 0.5 and y > 40", &["temp", "y"])?;
/// let is_hot = hot.is_true2(0.9, 50.0)?;
/// let weight = ASLExpression::compile("smoothstep(0, 1, t)", &["t"])?.evaluate1(0.25)?;
/// ```
///
/// The expression is ASL — every operator, `?:`, `Math` — with the short forms an expression language
/// has: `clamp`, `lerp`, `smoothstep`, `sin`, `cos`, `tan`, `abs`, `min`, `max`, `floor`, `ceil`,
/// `round`, `sqrt`, `pow`, `exp`, `log`, `sign`, `atan2`, `rad`, `deg`, and `and`, `or`, `not` beside
/// `&&`, `||`, `!`. Every variable and every number is a `double` (`10 / 4` is 2.5); a condition
/// answers 1 or 0.
///
/// Each short form is a one-line function the compiler copies into the expression, and the math under
/// them runs as single native instructions, so an evaluation is the expression's own arithmetic: no
/// call to the host, nothing allocated, the numbers written straight into the frame it runs in.
///
/// The C# overloads of `Evaluate` and `IsTrue` are named by their count (`evaluate2`); disposing is
/// [`dispose`](ASLExpression::dispose), as the C# `IDisposable` is.
pub struct ASLExpression {
    script: Rc<dyn ASLScript>,
    callee: *mut ForgeCallee,
    condition: bool,
    count: i32,
    flags: Vec<bool>,
    variables: Vec<String>,
}

impl ASLExpression {
    /// The variables, in the order their values are passed.
    pub fn variables(&self) -> &[String] {
        &self.variables
    }

    /// Whether it is a condition (its value 1 or 0).
    pub fn is_condition(&self) -> bool {
        self.condition
    }

    fn new(script: Rc<dyn ASLScript>, callee: *mut ForgeCallee, condition: bool, variables: Vec<String>, flags: Vec<bool>) -> ASLExpression {
        ASLExpression { script, callee, condition, count: variables.len() as i32, flags, variables }
    }

    /// Compiles an expression over named variables: `variables` their names, in the order their values
    /// will be passed. The expression, ready to evaluate; else its errors, which point into the
    /// expression as written (the file "expression").
    pub fn compile(expression: &str, variables: &[&str]) -> Result<ASLExpression, ASLCompileException> {
        ASLExpression::compile_with_flags(expression, variables, &[])
    }

    /// Compiles an expression over named variables, some of them flags: a flag is a `bool` in the
    /// expression (`not on_ground`, `flying ? 2 : 1`), passed as a number like the rest (any value but
    /// 0 is true). `flags` which of them are flags; empty for none.
    pub fn compile_with_flags(expression: &str, variables: &[&str], flags: &[&str]) -> Result<ASLExpression, ASLCompileException> {
        let names: Vec<String> = variables.iter().map(|v| v.to_string()).collect();
        let is_flag: Vec<bool> = names.iter().map(|v| flags.contains(&v.as_str())).collect();
        let (body, origin) = ASLExpression::spelled(expression);
        let parameters: Vec<String> = names.iter().zip(&is_flag).map(|(v, &flag)| format!("{}{}", v, if flag { ": bool" } else { ": double" })).collect();
        let parameters = parameters.join(", ");
        let number_head = format!("{}function Evaluate({}): double {{ return ", PRELUDE, parameters);
        let condition_head = format!("{}function Evaluate({}): bool {{ return ", PRELUDE, parameters);

        // As a number; failing that, as a condition. When both fail, the errors of the one that came
        // closer: a condition read as a number has one more (it is not a number)
        let as_number = match ASLExpression::make(&format!("{}{}; }}\nreturn 0;", number_head, body), false, &names, &is_flag) {
            Ok(made) => return Ok(made),
            Err(failed) => failed,
        };

        let as_condition = match ASLExpression::make(&format!("{}{}; }}\nreturn 0;", condition_head, body), true, &names, &is_flag) {
            Ok(made) => return Ok(made),
            Err(failed) => failed,
        };

        Err(if as_condition.errors().len() < as_number.errors().len() {
            ASLExpression::anchored(&as_condition, expression, condition_head.len() as i32, &origin)
        } else {
            ASLExpression::anchored(&as_number, expression, number_head.len() as i32, &origin)
        })
    }

    /// The variables an expression reads, in the order it first reads them: every name that is not
    /// called (a short form, `Math.sin(…)`), not a member after a dot, and not one of `and`, `or`,
    /// `not`, `true`, `false`; `this.speed` reads `speed`. What a host passes to
    /// [`compile`](ASLExpression::compile) when any name it is given is a variable (an animation's).
    pub fn names(expression: &str) -> Vec<String> {
        let file = Rc::new(SourceFile::new("expression", expression));
        let mut bag = DiagnosticBag::new();
        let tokens = Lexer::new(&file, &mut bag).tokenize();
        let not_names: HashSet<&str> = NOT_NAMES.into_iter().collect();
        let mut names: Vec<String> = Vec::new();
        for i in 0..tokens.len() {
            if tokens[i].kind != TokenKind::Identifier {
                continue;
            }

            let name = tokens[i].text_in(&file);
            let next = tokens.get(i + 1).map(|t| t.kind).unwrap_or(TokenKind::EndOfFile);
            let member = i > 0
                && tokens[i - 1].kind == TokenKind::Dot
                && !(i > 1 && tokens[i - 2].kind == TokenKind::Identifier && tokens[i - 2].text_in(&file) == "this");
            if member || next == TokenKind::LeftParen || next == TokenKind::Dot || not_names.contains(name) || names.iter().any(|n| n == name) {
                continue;
            }

            names.push(name.to_string());
        }

        names
    }

    /// The value, with no variables.
    pub fn evaluate0(&self) -> Result<f64, ASLException> {
        self.run(&[])
    }

    /// The value for one variable.
    pub fn evaluate1(&self, a: f64) -> Result<f64, ASLException> {
        self.run(&[self.word(0, a)])
    }

    /// The value for two variables.
    pub fn evaluate2(&self, a: f64, b: f64) -> Result<f64, ASLException> {
        self.run(&[self.word(0, a), self.word(1, b)])
    }

    /// The value for three variables.
    pub fn evaluate3(&self, a: f64, b: f64, c: f64) -> Result<f64, ASLException> {
        self.run(&[self.word(0, a), self.word(1, b), self.word(2, c)])
    }

    /// The value for four variables.
    pub fn evaluate4(&self, a: f64, b: f64, c: f64, d: f64) -> Result<f64, ASLException> {
        self.run(&[self.word(0, a), self.word(1, b), self.word(2, c), self.word(3, d)])
    }

    /// The value for any number of variables, in [`variables`](ASLExpression::variables)' order.
    pub fn evaluate(&self, values: &[f64]) -> Result<f64, ASLException> {
        if values.len() <= 16 {
            let mut words = [0u64; 16];
            for (i, &value) in values.iter().enumerate() {
                words[i] = self.word(i, value);
            }

            return self.run(&words[..values.len()]);
        }

        let words: Vec<u64> = values.iter().enumerate().map(|(i, &value)| self.word(i, value)).collect();
        self.run(&words)
    }

    /// Whether it holds for one variable (any value but 0).
    pub fn is_true1(&self, a: f64) -> Result<bool, ASLException> {
        Ok(self.evaluate1(a)? != 0.0)
    }

    /// Whether it holds for two variables.
    pub fn is_true2(&self, a: f64, b: f64) -> Result<bool, ASLException> {
        Ok(self.evaluate2(a, b)? != 0.0)
    }

    /// Whether it holds for three variables.
    pub fn is_true3(&self, a: f64, b: f64, c: f64) -> Result<bool, ASLException> {
        Ok(self.evaluate3(a, b, c)? != 0.0)
    }

    /// Lets go of the script the expression runs in.
    pub fn dispose(&self) {
        self.script.dispose();
    }

    // # Panics
    // Forge cannot run the expression (the C# `NotSupportedException`), or the expression's script
    // threw as it was made (it has no statics to throw).
    fn make(source: &str, condition: bool, variables: &[String], flags: &[bool]) -> Result<ASLExpression, ASLCompileException> {
        // No time limit of its own: an expression has no loop to run away in
        let options = ASLOptions { file_name: "expression.asl".to_string(), time_limit: Duration::ZERO, ..ASLOptions::new() };
        let forge = match <dyn ASLScript>::forge_script(source, Some(options)) {
            Ok(forge) => forge,
            Err(ASLScriptError::Compile(failed)) => return Err(failed),
            Err(ASLScriptError::Script(thrown)) => panic!("the expression's script threw as it was made: {}", thrown),
            Err(ASLScriptError::Image(refused)) => panic!("the expression's compiled file does not load: {}", refused),
        };

        let function = forge.find_function("Evaluate", variables.len() as i32).unwrap_or_else(|| panic!("the expression's function was not made"));
        let mut reason: Option<String> = None;
        let callee = forge.lowered().prepare(&function, &mut reason);
        if callee.is_null() {
            forge.dispose();
            panic!("Forge cannot run the expression: {}", reason.unwrap_or_default());
        }

        Ok(ASLExpression::new(forge, callee, condition, variables.to_vec(), flags.to_vec()))
    }

    // The words expression languages have: `and`, `or`, `not`, and `this.` before a variable; and every
    // number is a real, as in any expression language (`10 / 4` is 2.5, not 2). The origin says where
    // in the expression each byte of the result came from (one more for its end), so errors can point
    // at what was written.
    //
    // The C# regex `\b(?<word>and|or|not)\b|this\.|(?<![\w.])(?<whole>\d+)(?![\w.])`, scanned by hand
    // left to right as the regex finds its matches.
    fn spelled(expression: &str) -> (String, Vec<i32>) {
        let mut text = String::with_capacity(expression.len() + 16);
        let mut from: Vec<i32> = Vec::with_capacity(expression.len() + 16);
        let copy = |text: &mut String, from: &mut Vec<i32>, start: usize, end: usize| {
            text.push_str(&expression[start..end]);
            from.extend((start..end).map(|i| i as i32));
        };

        let mut at = 0;
        let mut scan = 0;
        while scan < expression.len() {
            let before = expression[..scan].chars().next_back();
            let rest = &expression[scan..];
            if let Some(length) = ASLExpression::word_at(before, rest) {
                copy(&mut text, &mut from, at, scan);
                let with = match &rest[..length] {
                    "and" => "&&",
                    "or" => "||",
                    _ => "!",
                };
                text.push_str(with);
                from.extend(std::iter::repeat_n(scan as i32, with.len()));
                scan += length;
                at = scan;
            } else if rest.starts_with("this.") {
                copy(&mut text, &mut from, at, scan);
                scan += "this.".len();
                at = scan;
            } else if let Some(length) = ASLExpression::whole(before, rest) {
                copy(&mut text, &mut from, at, scan + length);
                text.push_str(".0");
                let last = (scan + length - 1) as i32;
                from.extend([last, last]);
                scan += length;
                at = scan;
            } else {
                scan += rest.chars().next().map(char::len_utf8).unwrap_or(1);
            }
        }

        copy(&mut text, &mut from, at, expression.len());
        from.push(expression.len() as i32);
        (text, from)
    }

    // `\b(and|or|not)\b` at the start of `rest`: its length
    fn word_at(before: Option<char>, rest: &str) -> Option<usize> {
        if before.is_some_and(ASLExpression::is_word) {
            return None;
        }

        ["and", "or", "not"].into_iter().find(|w| rest.starts_with(w) && !rest[w.len()..].chars().next().is_some_and(ASLExpression::is_word)).map(str::len)
    }

    // `(?<![\w.])\d+(?![\w.])` at the start of `rest`: its length
    fn whole(before: Option<char>, rest: &str) -> Option<usize> {
        if before.is_some_and(|c| ASLExpression::is_word(c) || c == '.') {
            return None;
        }

        let length = rest.bytes().take_while(u8::is_ascii_digit).count();
        let after = rest[length..].chars().next();
        if length == 0 || after.is_some_and(|c| ASLExpression::is_word(c) || c == '.') {
            return None;
        }

        Some(length)
    }

    // The regex's `\w`
    fn is_word(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    // The errors that fall in the expression, pointing at the expression as written rather than at the function made of it
    fn anchored(failed: &ASLCompileException, expression: &str, start: i32, origin: &[i32]) -> ASLCompileException {
        let written = Rc::new(SourceFile::new("expression", expression));
        let length = origin.len() as i32 - 1;
        let mut errors: Vec<Diagnostic> = Vec::with_capacity(failed.errors().len());
        for error in failed.errors() {
            let begin = error.span.start - start;
            if begin < 0 || begin > length {
                errors.push(error.clone());
                continue;
            }

            let end = (error.span.end - start).clamp(begin, length);
            let mut moved = error.clone();
            moved.span = Span::new(origin[begin as usize], origin[begin as usize].max(origin[end as usize]));
            moved.file = Some(written.clone());
            moved.notes = Vec::new();
            errors.push(moved);
        }

        ASLCompileException::new(errors)
    }

    fn bits(value: f64) -> u64 {
        value.to_bits()
    }

    // A value as its parameter takes it: a flag 1 or 0, a number its bits (a value past the variables is left to Run to refuse)
    fn word(&self, index: usize, value: f64) -> u64 {
        if index < self.flags.len() && self.flags[index] {
            u64::from(value != 0.0)
        } else {
            ASLExpression::bits(value)
        }
    }

    // # Panics
    // Not as many values as variables (the C# `ArgumentException`).
    fn run(&self, words: &[u64]) -> Result<f64, ASLException> {
        if words.len() as i32 != self.count {
            panic!(
                "the expression takes {} value{}, not {}",
                self.variables.len(),
                if self.variables.len() == 1 { "" } else { "s" },
                words.len()
            );
        }

        let mut result = 0u64;
        let thrown = ForgeCalls::invoke(self.callee, words, &mut result);
        if !thrown.is_null() {
            // SAFETY: the callee was prepared by the script this expression holds, which is alive while it is
            return Err(unsafe { ASLException::of(thrown, None, (*self.callee).owner) });
        }

        Ok(if self.condition { if result != 0 { 1.0 } else { 0.0 } } else { f64::from_bits(result) })
    }
}

#[cfg(test)]
mod tests {
    use super::ASLExpression;

    #[test]
    fn expressions_are_spelled_as_asl() {
        let (text, origin) = ASLExpression::spelled("a and not b or 10 / 4 > this.x2 + 1.5");
        assert_eq!(text, "a && ! b || 10.0 / 4.0 > x2 + 1.5");
        assert_eq!(origin.len(), text.len() + 1);
        assert_eq!(origin[2], 2);
        assert_eq!(*origin.last().unwrap(), 37);
        let (text, _) = ASLExpression::spelled("band x1 order 3a");
        assert_eq!(text, "band x1 order 3a");
    }
}
