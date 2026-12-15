#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>
/// The language's own lint (ESLint's and the React rules' work, done by the compiler): the code that runs but is bad, reported
/// as each file is parsed, so every build, check and editor sees it — <c>lint/*</c> in <see cref="DiagTable"/>.
/// </summary>
/// <remarks>
/// <list type="bullet">
/// <item><c>nested-ternary</c>: a choice inside a choice — a function or an <c>if</c> says it plainly.</item>
/// <item><c>unused-local</c>, <c>unused-import</c>: a variable never read, a name imported and never used
/// (a name starting <c>_</c> is meant to be unused).</item>
/// <item><c>unreachable</c>: what follows a <c>return</c>, <c>throw</c>, <c>break</c> or <c>continue</c> in its block.</item>
/// <item><c>else-after-return</c>: an <c>else</c> after an <c>if</c> whose branch always returns — return early instead.</item>
/// <item><c>hook-position</c> (an error): a hook (<c>useX</c>) called under a condition, in a loop, in a callback or after
/// an early return — hooks are called in the same order every render, at the top of a component or a hook.</item>
/// <item><c>hook-outside-component</c> (an error): a hook in a function that is neither a component (PascalCase) nor a
/// hook (<c>useX</c>).</item>
/// <item><c>hook-missing-deps</c>, <c>hook-extra-deps</c>: <c>useCallback</c>, <c>useMemo</c>, <c>useEffect</c> whose
/// dependencies leave out what the function reads of the component (its locals and props), or name what it does not
/// read; a state's <c>set</c> and a ref are stable and need not be listed.</item>
/// <item><c>inline-handler</c>: a function written in an element's <c>on…</c> attribute (made anew every render) — a
/// <c>useCallback</c> above.</item>
/// <item><c>inline-style</c>: an element's <c>style</c> an object of constants — a <c>StyleSheet.create</c> style.</item>
/// <item><c>format-arguments</c>: <c>string.format</c> whose pattern wants an argument not given (it throws), gives one no
/// hole uses, or leaves a brace open.</item>
/// <item><c>self-assignment</c>, <c>self-comparison</c>: <c>x = x</c>, <c>x == x</c>.</item>
/// <item><c>unused-private</c>: a private field, property or method nothing in the file names.</item>
/// </list>
/// The binder adds the lint that needs types: <c>unused-result</c>, <c>not-awaited</c>, <c>integer-division</c>.
/// Only syntax: it needs nothing resolved, so it runs on every file at once, before binding.
/// <para>
/// Told to look away as ESLint and TypeScript are: <c>// asl-ignore</c> on the line before (or at the end of the line)
/// quiets every lint on that line (or, before a statement, in all of it), <c>// asl-ignore nested-ternary, unused-local</c> only those; <c>// asl-disable
/// lint/inline-style</c> anywhere in a file quiets that rule in all of it (<c>// asl-disable</c> alone: every lint).
/// </para>
/// </remarks>
public sealed class Linter
{
    // The standard library's modules: what implements the hooks and the rest is not judged by the lint
    private static readonly HashSet<string> LibraryModules = new(StringComparer.Ordinal) { "React", "Expo", "System", "Reanimated", "Tailwind" };

    private static readonly HashSet<string> DependencyHooks = new(StringComparer.Ordinal)
    {
        "useCallback", "useMemo", "useEffect", "useLayoutEffect", "useImperativeHandle",
    };

    // The hooks whose result is stable (it is the same object every render), and what of it is stable ("*": all of it, a
    // ref or a shared value: what changes is inside it, read when it runs)
    private static readonly Dictionary<string, string[]> StableResults = new(StringComparer.Ordinal)
    {
        ["useState"] = ["set"],
        ["useRef"] = ["*"],
        ["useSharedValue"] = ["*"],
        ["useAnimatedRef"] = ["*"],
        ["useReducer"] = ["dispatch"],
    };

    private static readonly Regex Word = new(@"[A-Za-z_][A-Za-z0-9_]*", RegexOptions.Compiled);
    private static readonly Regex Ignore = new(@"//\s*asl-ignore(?:-next-line)?\b(.*)$", RegexOptions.Compiled);
    private static readonly Regex Disable = new(@"//\s*asl-disable\b(.*)$", RegexOptions.Compiled | RegexOptions.Multiline);

    private readonly SourceFile _file;
    private readonly DiagnosticBag _diagnostics;
    // Whether the file is React code (it imports from React): only there are useX functions hooks
    private bool _react;
    private readonly string[] _lines;
    // The rules the file turns off (`// asl-disable ...`); every rule when it names none
    private readonly HashSet<string> _disabled = new(StringComparer.Ordinal);
    private readonly bool _allDisabled;
    // The statements being walked, innermost last: a comment before one covers all of its lines (a hook's deps a few
    // lines under its call)
    private readonly List<int> _statements = [];
    // A script's own variables (its top-level statements' scope): its functions read them as TypeScript's do a file's
    private Dictionary<string, Local>? _script;

    private Linter(SourceFile file, DiagnosticBag diagnostics)
    {
        _file = file;
        _diagnostics = diagnostics;
        _lines = file.Text.Split('\n');
        foreach (Match disable in Disable.Matches(file.Text))
        {
            var rules = Rules(disable.Groups[1].Value);
            if (rules.Count == 0) _allDisabled = true;
            _disabled.UnionWith(rules);
        }
    }

    /// <summary>Lints a parsed file.</summary>
    /// <param name="file">The file.</param>
    /// <param name="tokens">Its tokens.</param>
    /// <param name="unit">What it parsed to.</param>
    /// <param name="diagnostics">Where to report.</param>
    public static void Check(SourceFile file, IReadOnlyList<Token> tokens, CompilationUnitSyntax unit, DiagnosticBag diagnostics)
    {
        if (IsLibrary(unit)) return;
        var linter = new Linter(file, diagnostics)
        {
            _react = unit.Imports.Any(import => import.Parts.Count > 0 && import.Parts[0] is "React" or "Reanimated" or "Expo"),
        };
        linter.Imports(tokens, unit);
        linter.Privates(tokens, unit);
        // The script's own statements first: their variables are in scope in every function of the file, and are unused
        // only when none of them reads them either
        MethodDeclaration? script = unit.Types.OfType<MethodDeclaration>().FirstOrDefault(m => m.IsScriptBody && m.Body is not null);
        Walk? top = script is null ? null : linter.Script(script);
        foreach (MemberDeclaration member in unit.Types)
            if (member != script) linter.Member(member);
        top?.End();
    }

    // The rules a comment names ("lint/nested-ternary", "nested-ternary"), by their names
    private static List<string> Rules(string text)
    {
        var rules = new List<string>();
        foreach (string part in text.Split([',', ' ', '\t', '\r'], StringSplitOptions.RemoveEmptyEntries))
        {
            if (part.StartsWith("--", StringComparison.Ordinal)) break;
            rules.Add(part.StartsWith("lint/", StringComparison.Ordinal) ? part[5..] : part);
        }

        return rules;
    }

    // Whether a comment tells this rule to look away here: the file's, the line before's, or the line's own
    private bool Ignored(DiagId id, Span span)
    {
        string rule = DiagTable.Of(id).Name;
        if (_allDisabled || _disabled.Contains(rule)) return true;
        int line = _file.PositionOf(span.Start).Line - 1;
        int statement = _statements.Count > 0 ? _file.PositionOf(_statements[^1]).Line - 1 : line;
        foreach (int at in new[] { line - 1, line, statement - 1 })
        {
            if (at < 0 || at >= _lines.Length) continue;
            Match ignore = Ignore.Match(_lines[at]);
            if (!ignore.Success) continue;
            var rules = Rules(ignore.Groups[1].Value);
            if (rules.Count == 0 || rules.Contains(rule)) return true;
        }

        return false;
    }

    // Whether a file is the standard library's own: every member of it in one of the library's modules
    internal static bool IsLibrary(CompilationUnitSyntax unit)
    {
        IReadOnlyList<string> named = unit.ModuleName.Count > 0 ? unit.ModuleName : unit.Types.Count > 0 ? unit.Types[0].ModuleName : [];
        return named.Count > 0 && LibraryModules.Contains(named[0]) && unit.Types.All(t => t.ModuleName.Count == 0 || LibraryModules.Contains(t.ModuleName[0]));
    }

    private void Report(DiagId id, Span span, string message, IReadOnlyList<TextEdit>? fix = null)
    {
        if (Ignored(id, span)) return;
        if (fix is { Count: > 0 }) _diagnostics.Report(id, span, message, _file, fix);
        else _diagnostics.Report(id, span, message, _file);
    }

    // --- imports ------------------------------------------------------------------------------------------------------

    // Every name imported that no identifier of the file (past its imports) is
    private void Imports(IReadOnlyList<Token> tokens, CompilationUnitSyntax unit)
    {
        if (unit.Imports.Count == 0) return;
        int after = 0;
        foreach (ImportSyntax import in unit.Imports) after = Math.Max(after, import.Span.End);
        var used = new HashSet<string>(StringComparer.Ordinal);
        foreach (Token token in tokens)
        {
            if (token.Span.Start < after) continue;
            string text = _file.Text.Substring(token.Span.Start, token.Span.Length);
            if (token.Kind == TokenKind.InterpolatedString)
            {
                foreach (Match word in Word.Matches(text)) used.Add(word.Value);
            }
            else if (text.Length > 0 && (char.IsLetter(text[0]) || text[0] == '_'))
            {
                used.Add(text);
            }
        }

        foreach (ImportSyntax import in unit.Imports)
        {
            var kept = import.Names.Where(name => used.Contains(name) || name.StartsWith('_')).ToList();
            if (kept.Count == import.Names.Count) continue;
            // One fix for the import: its list without the unused, or the whole line when none is left
            TextEdit[] fix = [kept.Count == 0 ? new TextEdit(WholeLines(import.Span), "") : new TextEdit(Braces(import), "{ " + string.Join(", ", kept) + " }")];
            foreach (string name in import.Names)
                if (!kept.Contains(name))
                    Report(DiagId.UnusedImport, NameIn(import.NamesSpan, name), $"'{name}' is imported and never used", fix);
        }
    }

    // --- private members ----------------------------------------------------------------------------------------------

    // Every private field, property and method no identifier of the file names but its own declaration
    private void Privates(IReadOnlyList<Token> tokens, CompilationUnitSyntax unit)
    {
        var named = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (Token token in tokens)
        {
            string text = _file.Text.Substring(token.Span.Start, token.Span.Length);
            if (token.Kind == TokenKind.InterpolatedString)
            {
                foreach (Match word in Word.Matches(text)) named[word.Value] = named.GetValueOrDefault(word.Value) + 1;
            }
            else if (text.Length > 0 && (char.IsLetter(text[0]) || text[0] == '_'))
            {
                named[text] = named.GetValueOrDefault(text) + 1;
            }
        }

        void Type(TypeDeclaration type)
        {
            foreach (MemberDeclaration member in type.Members)
            {
                if (member is TypeDeclaration inner) { Type(inner); continue; }
                if ((member.Modifiers & Modifier.Private) == 0 || (member.Modifiers & (Modifier.Override | Modifier.Extern)) != 0) continue;
                IEnumerable<(string Name, Span At)> names = member is FieldDeclaration field
                    ? field.Declarators.Select(d => (d.Name, d.NameSpan))
                    : [(member.Name, member.NameSpan)];
                foreach ((string name, Span at) in names)
                {
                    if (name.Length == 0 || name == type.Name || name.StartsWith('$') || name == "_") continue;
                    if (named.GetValueOrDefault(name) <= 1)
                        Report(DiagId.UnusedPrivate, at, $"'{name}' is private and nothing in '{type.Name}' uses it");
                }
            }
        }

        foreach (TypeDeclaration type in unit.Types.OfType<TypeDeclaration>()) Type(type);
    }

    // The lines a span is on, their line ends included (what is taken out when a whole statement goes)
    private Span WholeLines(Span span)
    {
        string text = _file.Text;
        int start = span.Start;
        while (start > 0 && text[start - 1] != '\n') start--;
        int end = span.End;
        while (end < text.Length && text[end] != '\n') end++;
        if (end < text.Length) end++;
        return new Span(start, end);
    }

    // An import's braces and what is between them
    private Span Braces(ImportSyntax import)
    {
        int open = _file.Text.IndexOf('{', import.Span.Start, Math.Max(0, import.Span.End - import.Span.Start));
        int close = open < 0 ? -1 : _file.Text.IndexOf('}', open, Math.Max(0, import.Span.End - open));
        return open < 0 || close < 0 ? import.NamesSpan : new Span(open, close + 1);
    }

    // Where one name sits in an import's list (the editor fades it alone), else the whole list
    private Span NameIn(Span list, string name)
    {
        int end = Math.Min(_file.Text.Length, list.End);
        for (int at = _file.Text.IndexOf(name, list.Start, end - list.Start, StringComparison.Ordinal); at >= 0;
             at = _file.Text.IndexOf(name, at + 1, end - at - 1, StringComparison.Ordinal))
        {
            bool before = at == 0 || !(char.IsLetterOrDigit(_file.Text[at - 1]) || _file.Text[at - 1] == '_');
            int after = at + name.Length;
            bool behind = after >= _file.Text.Length || !(char.IsLetterOrDigit(_file.Text[after]) || _file.Text[after] == '_');
            if (before && behind) return new Span(at, at + name.Length);
            if (at + 1 >= end) break;
        }

        return list;
    }

    // --- functions ----------------------------------------------------------------------------------------------------

    private void Member(MemberDeclaration member)
    {
        switch (member)
        {
            case MethodDeclaration method when method.Body is not null:
                Function(method.Name, method.Parameters, method.Body);
                break;
            case FieldDeclaration field:
                foreach (VariableDeclarator declarator in field.Declarators)
                    if (declarator.Initializer is not null) Outside(declarator.Initializer);
                break;
            case TypeDeclaration type:
                foreach (MemberDeclaration inner in type.Members) Member(inner);
                break;
        }
    }

    // A module constant's value: its functions are plain ones (no hooks), its choices may not nest
    private void Outside(Expression value)
    {
        var walk = new Walk(this, null, isHookPlace: false);
        walk.Expression(value);
        walk.End();
    }

    // A named function: a component (PascalCase), a hook (useX) or a plain one
    private void Function(string name, IReadOnlyList<ParameterSyntax> parameters, BlockStatement body)
    {
        bool component = name.Length > 0 && char.IsUpper(name[0]);
        bool hook = IsHookName(name);
        var walk = new Walk(this, name, isHookPlace: component || hook);
        walk.Open();
        foreach (ParameterSyntax parameter in parameters) walk.Declare(parameter.LocalName.Length > 0 ? parameter.LocalName : parameter.Name, parameter.NameSpan, isParameter: true);
        walk.Body(body.Statements);
        walk.Close();
        walk.End();
    }

    // A script's top-level statements walked, its scope kept for the file's functions; ended once they are walked too
    private Walk Script(MethodDeclaration script)
    {
        var walk = new Walk(this, script.Name, isHookPlace: false);
        walk.Open();
        walk.Body(script.Body!.Statements);
        _script = walk.Top;
        walk.Close();
        return walk;
    }

    private static bool IsHookName(string name) => name.Length > 3 && name.StartsWith("use", StringComparison.Ordinal) && char.IsUpper(name[3]);

    // --- the walk -----------------------------------------------------------------------------------------------------

    // One variable: where it is declared, whether it was read, what hook made it (its stable members), whether it belongs
    // to the component (its body, its props) rather than to a callback inside it
    private sealed class Local(string name, Span span, bool isParameter, int depth, bool isLoop)
    {
        public string Name { get; } = name;
        public Span Span { get; } = span;
        public bool IsParameter { get; } = isParameter;
        // A foreach's variable: one written `_x` is there only to loop (TypeScript's for-of rule)
        public bool IsLoop { get; } = isLoop;
        public int Depth { get; } = depth;
        public bool Read { get; set; }
        public string? MadeBy { get; set; }
    }

    // A walk over one named function: its scopes, where hooks may be called, the callbacks given to hooks with deps
    private sealed class Walk(Linter linter, string? function, bool isHookPlace)
    {
        private readonly List<Dictionary<string, Local>> _scopes = [];
        private readonly List<Local> _all = [];
        // How deep the walk is in something a hook may not be called under: conditions, loops, callbacks, after a return
        private int _conditional;
        private bool _returned;
        // How deep in nested functions (0: the named function's own body)
        private int _functions;
        // How deep in elements' attributes (a component element's are evaluated when the element is made, in its render)
        private int _elements;
        // While inside a hook's callback: the names read of the component, as paths ("size.value"), and whether in a
        // function inside it (run later: a timer's, a listener's)
        private List<(Local Local, string Path, bool Stable, bool Later)>? _reads;
        private int _readsFrom;
        // How deep in functions the callback's own body is
        private int _readsDepth;

        // The outermost scope: a script's own variables
        public Dictionary<string, Local> Top => _scopes[0];

        public void Open() => _scopes.Add(new Dictionary<string, Local>(StringComparer.Ordinal));

        public void Close() => _scopes.RemoveAt(_scopes.Count - 1);

        public void Declare(string name, Span span, bool isParameter = false, bool isLoop = false)
        {
            if (string.IsNullOrEmpty(name) || _scopes.Count == 0) return;
            var local = new Local(name, span, isParameter, _functions, isLoop);
            _scopes[^1][name] = local;
            _all.Add(local);
        }

        // The unused, once the function is walked, as TypeScript's noUnusedLocals: parameters are a signature (not
        // reported), a write alone is no read, and `_` names only a loop's variable as not needed
        public void End()
        {
            foreach (Local local in _all)
                if (!local.Read && !local.IsParameter && !(local.IsLoop && local.Name.StartsWith('_')))
                    linter.Report(DiagId.UnusedLocal, local.Span, $"'{local.Name}' is declared and never read");
        }

        public void Body(IReadOnlyList<Statement> statements)
        {
            bool ended = false;
            for (int i = 0; i < statements.Count; i++)
            {
                Statement statement = statements[i];
                if (ended && statement is not EmptyStatement)
                {
                    // From it to the end of its block: all of it is never reached (the editor fades it)
                    var unreached = new Span(statement.Span.Start, statements[^1].Span.End);
                    // Mended by taking it out, from the end of what leaves to the end of the block's last statement
                    TextEdit[] fix = [new TextEdit(new Span(statements[i - 1].Span.End, statements[^1].Span.End), "")];
                    linter.Report(DiagId.Unreachable, unreached, "This is never reached: what comes before it always leaves", fix);
                    ended = false;
                }

                linter._statements.Add(statement.Span.Start);
                Statement_(statement);
                linter._statements.RemoveAt(linter._statements.Count - 1);
                if (statement is ReturnStatement or ThrowStatement or BreakStatement or ContinueStatement) ended = true;
                // A return in the function's own body (not nested in a condition): no hook may follow it
                if (_functions == 0 && _conditional == 0 && statement is ReturnStatement) _returned = true;
            }
        }

        public void Expression(Expression? expression)
        {
            switch (expression)
            {
                case null:
                    return;
                case NameExpression name:
                    Read(name.Name, name.Name);
                    return;
                case MemberAccessExpression member:
                    // `size.value`: read as its whole path, for a hook's dependencies
                    if (PathOf(member) is { } path && Root(member) is NameExpression root) Read(root.Name, path);
                    else Expression(member.Target);
                    return;
                case ParenthesizedExpression inner:
                    Expression(inner.Inner);
                    return;
                case ElementAccessExpression index:
                    Expression(index.Target);
                    foreach (Expression at in index.Indices) Expression(at);
                    return;
                case InvocationExpression call:
                    Call(call);
                    return;
                case ObjectCreationExpression made:
                    foreach (ArgumentSyntax argument in made.Arguments) Expression(argument.Value);
                    foreach (Expression initializer in made.Initializers) Expression(initializer);
                    return;
                case SwitchExpression choice:
                    Expression(choice.Value);
                    Conditionally(() =>
                    {
                        foreach (SwitchArm arm in choice.Arms)
                        {
                            Expression(arm.Condition);
                            Expression(arm.Result);
                        }
                    });
                    return;
                case ArrayCreationExpression array:
                    Expression(array.Length);
                    foreach (Expression element in array.Elements) Expression(element);
                    return;
                case CastExpression cast:
                    Expression(cast.Operand);
                    return;
                case UnaryExpression unary:
                    Expression(unary.Operand);
                    return;
                case PostfixExpression postfix:
                    Expression(postfix.Operand);
                    return;
                case BinaryExpression binary:
                    if (binary.Operator is TokenKind.EqualEqual or TokenKind.BangEqual or TokenKind.Less or TokenKind.LessEqual
                            or TokenKind.Greater or TokenKind.GreaterEqual
                        && PathOf(Unwrap(binary.Left)!) is { } left && left == PathOf(Unwrap(binary.Right)!))
                        linter.Report(DiagId.SelfComparison, binary.Span, $"'{left}' is compared with itself: the answer is always the same");
                    Expression(binary.Left);
                    // The right of `&&`, `||`, `??` runs only sometimes
                    if (binary.Operator is TokenKind.AmpersandAmpersand or TokenKind.PipePipe or TokenKind.QuestionQuestion)
                        Conditionally(() => Expression(binary.Right));
                    else Expression(binary.Right);
                    return;
                case ConditionalExpression choice:
                    if (Unwrap(choice.WhenTrue) is ConditionalExpression || Unwrap(choice.WhenFalse) is ConditionalExpression)
                        linter.Report(DiagId.NestedTernary, choice.Span,
                            "A choice nested in a choice: write it as a function with early returns, or an 'if'");
                    Expression(choice.Condition);
                    Conditionally(() =>
                    {
                        Expression(choice.WhenTrue);
                        Expression(choice.WhenFalse);
                    });
                    return;
                case AssignmentExpression assignment:
                    if (assignment.Operator == TokenKind.Equal && !assignment.Initializes && PathOf(Unwrap(assignment.Target)!) is { } target
                        && target == PathOf(Unwrap(assignment.Value)!))
                        linter.Report(DiagId.SelfAssignment, assignment.Span, $"'{target}' is assigned to itself: this does nothing",
                            [new TextEdit(linter.WholeLines(assignment.Span), "")]);
                    // Written to is not read (but `x += 1` reads it)
                    if (assignment.Operator != TokenKind.Equal || assignment.Target is not NameExpression) Expression(assignment.Target);
                    else if (assignment.Initializes && assignment.Target is NameExpression declared) Declare(declared.Name, declared.Span);
                    Expression(assignment.Value);
                    return;
                case AwaitExpression awaited:
                    Expression(awaited.Operand);
                    return;
                case DestructuredExpression destructured:
                    Expression(destructured.Source);
                    Conditionally(() => Expression(destructured.Default));
                    return;
                case TypeTestExpression test:
                    Expression(test.Operand);
                    if (test.Designation is not null) Declare(test.Designation, test.DesignationSpan, isParameter: true);
                    return;
                case TypeCastExpression typeCast:
                    Expression(typeCast.Operand);
                    return;
                case AnonymousMethodExpression lambda:
                    Lambda(lambda);
                    return;
                case ConditionalAccessExpression access:
                    Expression(access.Target);
                    Conditionally(() => Expression(access.Access));
                    return;
                case PatternLabelExpression pattern:
                    Expression(pattern.Condition);
                    return;
                case ObjectLiteralExpression literal:
                    foreach (ObjectMemberSyntax member in literal.Members) { Expression(member.ComputedKey); Expression(member.Value); }
                    return;
                case ArrayLiteralExpression list:
                    foreach (Expression element in list.Elements) Expression(element);
                    return;
            }
        }

        private Local? Find(string name)
        {
            for (int i = _scopes.Count - 1; i >= 0; i--)
                if (_scopes[i].TryGetValue(name, out Local? local)) return local;
            // Past the function's own: the script's variables, as a file's are in TypeScript
            return linter._script is { } script && script.TryGetValue(name, out Local? outer) ? outer : null;
        }

        // --- statements -----------------------------------------------------------------------------------------------

        private void Statement_(Statement? statement)
        {
            switch (statement)
            {
                case null:
                    return;
                case BlockStatement block:
                    Open();
                    Body(block.Statements);
                    Close();
                    return;
                case LocalDeclarationStatement declaration:
                    foreach (VariableDeclarator declarator in declaration.Declarators)
                    {
                        string? madeBy = declarator.Initializer is InvocationExpression { Target: NameExpression hook } ? hook.Name : null;
                        Expression(declarator.Initializer);
                        Declare(declarator.Name, declarator.NameSpan);
                        if (madeBy is not null) _all[^1].MadeBy = madeBy;
                    }

                    return;
                case ExpressionStatement expression:
                    Expression(expression.Expression);
                    return;
                case IfStatement branch:
                    Expression(branch.Condition);
                    if (branch.ElseBranch is not null && Leaves(branch.ThenBranch))
                        linter.Report(DiagId.ElseAfterReturn, branch.ElseBranch.Span,
                            "An 'else' after an 'if' that always returns: return early, and write the rest after it");
                    Conditionally(() => Statement_(branch.ThenBranch));
                    Conditionally(() => Statement_(branch.ElseBranch));
                    // Some path returns here: a hook after it would not always be called
                    if (_functions == 0 && (Returns(branch.ThenBranch) || Returns(branch.ElseBranch))) _returned = true;
                    return;
                case WhileStatement loop:
                    Conditionally(() =>
                    {
                        Expression(loop.Condition);
                        Statement_(loop.Body);
                    });
                    return;
                case DoWhileStatement loop:
                    Conditionally(() =>
                    {
                        Statement_(loop.Body);
                        Expression(loop.Condition);
                    });
                    return;
                case ForStatement loop:
                    Open();
                    Conditionally(() =>
                    {
                        Statement_(loop.Initializer);
                        Expression(loop.Condition);
                        foreach (Expression increment in loop.Increments) Expression(increment);
                        Statement_(loop.Body);
                    });
                    Close();
                    return;
                case ForeachStatement loop:
                    Expression(loop.Collection);
                    Open();
                    foreach (VariableDeclarator name in loop.Names) Declare(name.Name, name.NameSpan, isLoop: true);
                    Conditionally(() => Statement_(loop.Body));
                    Close();
                    return;
                case SwitchStatement choice:
                    Expression(choice.Value);
                    Conditionally(() =>
                    {
                        foreach (SwitchSection section in choice.Sections)
                        {
                            foreach (Expression label in section.Labels) Expression(label);
                            Open();
                            Body(section.Statements);
                            Close();
                        }
                    });
                    return;
                case ReturnStatement exit:
                    Expression(exit.Value);
                    return;
                case YieldReturnStatement yielded:
                    Expression(yielded.Value);
                    return;
                case ThrowStatement thrown:
                    Expression(thrown.Value);
                    return;
                case TryStatement attempt:
                    Conditionally(() =>
                    {
                        Statement_(attempt.Body);
                        foreach (CatchClause handler in attempt.Catches)
                        {
                            Open();
                            Declare(handler.Name, handler.NameSpan, isParameter: true);
                            Statement_(handler.Body);
                            Close();
                        }

                        Statement_(attempt.FinallyBlock);
                    });
                    return;
                case UsingStatement used:
                    Expression(used.Resource);
                    Open();
                    if (used.Declares) Declare(used.Name, used.NameSpan, isParameter: true);
                    Statement_(used.Body);
                    Close();
                    return;
            }
        }

        // Whether a branch always leaves (its last statement a return or throw)
        private static bool Leaves(Statement? statement) => statement switch
        {
            ReturnStatement or ThrowStatement => true,
            BlockStatement { Statements.Count: > 0 } block => Leaves(block.Statements[^1]),
            _ => false,
        };

        // Whether a return is anywhere in a statement (not inside a nested function)
        private static bool Returns(Statement? statement) => statement switch
        {
            ReturnStatement => true,
            BlockStatement block => block.Statements.Any(Returns),
            IfStatement branch => Returns(branch.ThenBranch) || Returns(branch.ElseBranch),
            _ => false,
        };

        private void Conditionally(Action walk)
        {
            _conditional++;
            walk();
            _conditional--;
        }

        // --- expressions ----------------------------------------------------------------------------------------------

        private static Expression? Unwrap(Expression? expression) => expression is ParenthesizedExpression inner ? Unwrap(inner.Inner) : expression;

        // A name read: marked read, and inside a hook's callback noted as a dependency it has
        private void Read(string name, string path)
        {
            if (Find(name) is not { } local) return;
            local.Read = true;
            // A script's variable is the file's, not the component's (as a module constant): never a dependency
            if (_reads is null || local.Depth > 0 || IsDeclaredInCallback(local) || !_all.Contains(local)) return;
            string member = path.Length > name.Length ? path[(name.Length + 1)..] : "";
            bool stable = local.MadeBy is not null && StableResults.TryGetValue(local.MadeBy, out string[]? members)
                && (Array.IndexOf(members, "*") >= 0 || (member.Length > 0 && Array.IndexOf(members, member.Split('.')[0]) >= 0));
            _reads.Add((local, path, stable, _functions > _readsDepth));
        }

        // Whether a variable was declared inside the callback being read for its dependencies
        private bool IsDeclaredInCallback(Local local) => _all.IndexOf(local) >= _readsFrom;

        private static string? PathOf(Expression expression) => expression switch
        {
            NameExpression name => name.Name,
            MemberAccessExpression member when PathOf(member.Target!) is { } target => target + "." + member.Name,
            _ => null,
        };

        private static Expression? Root(Expression expression) => expression is MemberAccessExpression member ? Root(member.Target!) : expression;

        private void Call(InvocationExpression call)
        {
            // An element: walked as written (its attributes and children), not the function the parser makes it into
            if (call.Native is { } written)
            {
                _elements++;
                Call(written);
                _elements--;
                return;
            }

            string? hook = linter._react && call.Target is NameExpression named && IsHookName(named.Name) ? named.Name : null;
            if (hook is not null)
            {
                if (!isHookPlace)
                    linter.Report(DiagId.HookOutsideComponent, call.Span,
                        $"'{hook}' is called in '{function ?? "a constant"}', which is neither a component (PascalCase) nor a hook (useX)");
                else if (_elements > 0 && _functions == 0)
                    linter.Report(DiagId.HookInAttribute, call.Span,
                        $"'{hook}' is called in an element's attribute: a component's attributes are worked out when it is made, " +
                        $"in its own render — call it above the markup (const x = {hook}();)");
                else if (_functions > 0 || _conditional > 0 || _returned)
                    linter.Report(DiagId.HookPosition, call.Span,
                        $"'{hook}' is called {(_functions > 0 ? "inside a callback" : _returned ? "after an early return" : "under a condition or in a loop")}: " +
                        "hooks are called at the top of the component, in the same order every render");
            }

            // `x.method()`: read as its path (`state.set()` is a stable setter; `nav.push()` is covered by `nav`)
            Expression(call.Target);
            Format(call);

            if (call.Arguments.Count == 0) return;
            bool element = call.Arguments.Any(argument => argument.Placement == ArgumentPlacement.Attribute);
            if (hook is not null && DependencyHooks.Contains(hook) && call.Arguments.Count >= 2
                && call.Arguments[0].Value is AnonymousMethodExpression callback && call.Arguments[1].Value is ArrayLiteralExpression deps)
            {
                Dependencies(hook, callback, deps);
                return;
            }

            foreach (ArgumentSyntax argument in call.Arguments)
            {
                if (element) Attribute(argument);
                Expression(argument.Value);
            }
        }

        // `string.format("{0} {1}", a)`: its pattern's holes against the arguments given, as C#'s CA2241
        private void Format(InvocationExpression call)
        {
            if (call.Target is not MemberAccessExpression { Name: "format", Target: { } owner } || call.Arguments.Count == 0) return;
            string who = linter._file.Text.Substring(owner.Span.Start, owner.Span.Length);
            if (who is not ("string" or "String")) return;
            if (call.Arguments[0].Value is not LiteralExpression { Literal: TokenKind.StringLiteral } pattern || call.Arguments.Any(a => a.IsSpread)) return;
            string text = Semantics.Literals.Text(pattern.Text);
            int given = call.Arguments.Count - 1;
            var used = new bool[given];
            for (int i = 0; i < text.Length; i++)
            {
                char c = text[i];
                if (c == '}')
                {
                    if (i + 1 < text.Length && text[i + 1] == '}') { i++; continue; }
                    linter.Report(DiagId.FormatArguments, pattern.Span, $"the '}}' at {i} closes no hole: it throws when it runs; write '}}}}' for a brace");
                    return;
                }

                if (c != '{') continue;
                if (i + 1 < text.Length && text[i + 1] == '{') { i++; continue; }
                int close = text.IndexOf('}', i);
                if (close < 0)
                {
                    linter.Report(DiagId.FormatArguments, pattern.Span, $"the hole at {i} is not closed: it throws when it runs");
                    return;
                }

                string inside = text[(i + 1)..close];
                int end = 0;
                while (end < inside.Length && char.IsAsciiDigit(inside[end])) end++;
                if (end == 0 || (end < inside.Length && inside[end] is not (',' or ':' or ' ')))
                {
                    linter.Report(DiagId.FormatArguments, pattern.Span, $"'{{{inside}}}' is no hole: a hole is '{{0}}', '{{0,8}}' or '{{0:0.00}}'; it throws when it runs");
                    return;
                }

                int index = int.Parse(inside[..end], System.Globalization.CultureInfo.InvariantCulture);
                if (index >= given)
                {
                    linter.Report(DiagId.FormatArguments, pattern.Span,
                        $"'{{{inside}}}' wants argument {index}, and {given} {(given == 1 ? "is" : "are")} given: it throws when it runs");
                    return;
                }

                used[index] = true;
                i = close;
            }

            for (int k = 0; k < given; k++)
                if (!used[k])
                    linter.Report(DiagId.FormatArguments, call.Arguments[k + 1].Span, $"argument {k} is given and no hole of the pattern uses it");
        }

        // An element's attribute written inline: a handler made anew each render, a style of constants
        private void Attribute(ArgumentSyntax argument)
        {
            if (argument.Placement != ArgumentPlacement.Attribute) return;
            string name = argument.Name;
            if (name.Length > 2 && name.StartsWith("on", StringComparison.Ordinal) && char.IsUpper(name[2]) && argument.Value is AnonymousMethodExpression)
                linter.Report(DiagId.InlineHandler, argument.Span,
                    $"'{name}' is given a function written here, made anew every render: make it once with useCallback above");
            if (name == "style" && argument.Value is ObjectLiteralExpression style && style.Members.Count > 0
                && style.Members.All(member => !member.Spread && member.Value is LiteralExpression or UnaryExpression { Operand: LiteralExpression }))
                linter.Report(DiagId.InlineStyle, argument.Span, "A style of constants written in the element: put it in the component's StyleSheet.create");
        }

        // useCallback/useMemo/useEffect: the callback walked for what it reads of the component, against the list given
        private void Dependencies(string hook, AnonymousMethodExpression callback, ArrayLiteralExpression deps)
        {
            var outer = _reads;
            int outerFrom = _readsFrom;
            int outerDepth = _readsDepth;
            _reads = [];
            _readsFrom = _all.Count;
            _readsDepth = _functions + 1;
            Lambda(callback);
            List<(Local Local, string Path, bool Stable, bool Later)> reads = _reads;
            _reads = outer;
            _readsFrom = outerFrom;
            _readsDepth = outerDepth;

            var listed = new List<(string Path, Expression At)>();
            foreach (Expression dep in deps.Elements)
            {
                Expression(dep);
                if (PathOf(Unwrap(dep)!) is { } path) listed.Add((path, dep));
            }

            var missing = new List<string>();
            foreach (var (local, path, stable, later) in reads)
            {
                if (stable) continue;
                // A state is the same object every render, its value the value now: a callback reads it when it runs, never
                // stale, and so does a function an effect leaves to run later (a timer's); what a memo or an effect reads
                // as it runs is listed all the same: its list says when to work it out or run again
                if ((hook == "useCallback" || later) && local.MadeBy is "useState" or "useReducer") continue;
                string needed = path;
                bool covered = listed.Exists(d => d.Path == needed || needed.StartsWith(d.Path + ".", StringComparison.Ordinal)
                                                  || d.Path.StartsWith(needed + ".", StringComparison.Ordinal));
                if (!covered && !missing.Contains(needed)) missing.Add(needed);
            }

            if (missing.Count > 0)
                linter.Report(DiagId.HookMissingDeps, deps.Span, $"{hook} reads {string.Join(", ", missing)} but does not list {(missing.Count == 1 ? "it" : "them")}: " +
                    "it would keep a stale value");

            foreach (var (path, at) in listed)
            {
                string root = path.Split('.')[0];
                bool read = reads.Exists(r => r.Path == path || r.Path.StartsWith(path + ".", StringComparison.Ordinal)
                                              || path.StartsWith(r.Path + ".", StringComparison.Ordinal) || (r.Local.Name == root && r.Path == root));
                Local? found = Find(root);
                Local? local = found is not null && _all.Contains(found) ? found : null;
                if (!read || local is null)
                    linter.Report(DiagId.HookExtraDeps, at.Span, local is null
                        ? $"'{path}' is not of the component (a constant, an import): it never changes, it need not be listed"
                        : $"'{path}' is listed but {hook}'s function never reads it");
            }
        }

        private void Lambda(AnonymousMethodExpression lambda)
        {
            _functions++;
            Open();
            foreach (ParameterSyntax parameter in lambda.Parameters) Declare(parameter.Name, parameter.NameSpan, isParameter: true);
            bool returned = _returned;
            int conditional = _conditional;
            _conditional = 0;
            if (lambda.Body is not null) Body(lambda.Body.Statements);
            _conditional = conditional;
            _returned = returned;
            Close();
            _functions--;
        }
    }
}
