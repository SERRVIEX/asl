#nullable enable
using System.Collections.Generic;

namespace ASL.Syntax;

/// <summary>Anything that is executed for its effect.</summary>
public abstract class Statement : Node;

/// <summary>Statements in braces.</summary>
public sealed class BlockStatement : Statement
{
    /// <summary>The statements, in order.</summary>
    public IReadOnlyList<Statement> Statements { get; set; } = [];
}

/// <summary>One name and its initialiser in a declaration.</summary>
/// <param name="Name">The name.</param>
/// <param name="NameSpan">Where it sits.</param>
/// <param name="Initializer">Its initial value, or null.</param>
public readonly record struct VariableDeclarator(string Name, Span NameSpan, Expression? Initializer);

/// <summary>Declaring one or more locals.</summary>
public sealed class LocalDeclarationStatement : Statement
{
    /// <summary>
    /// Whether no type was written (<c>let</c>, <c>const</c>): it is the value's.
    /// </summary>
    /// <remarks>
    /// Static inference, never dynamic: the type is whatever the initialiser produced, decided at
    /// compile time. A variable that could hold anything is <c>any</c>, and it is a different thing.
    /// </remarks>
    public bool IsAuto { get; set; }

    /// <summary>Whether the value is folded into every use.</summary>
    public bool IsConst { get; set; }

    /// <summary>
    /// Written with <c>let</c> or <c>const</c>: a <c>const</c> is a binding never written again, not a
    /// value worked out when compiling, so at a module's top it is a read-only field whatever its value.
    /// </summary>
    public bool IsLetOrConst { get; set; }

    /// <summary>The declared type, or null when it was inferred.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>A ref local (<c>ref p = ref items[i];</c>): another name for the variable its initialiser names.</summary>
    public bool IsRef { get; set; }

    /// <summary>A final ref local (<c>ref final p = ref items[i];</c>): it reads through and is never written.</summary>
    public bool IsRefFinal { get; set; }

    /// <summary>The names being declared.</summary>
    public IReadOnlyList<VariableDeclarator> Declarators { get; set; } = [];
}

/// <summary>An expression evaluated for its effect.</summary>
public sealed class ExpressionStatement : Statement
{
    /// <summary>The expression.</summary>
    public Expression? Expression { get; set; }
}

/// <summary>A branch.</summary>
public sealed class IfStatement : Statement
{
    /// <summary>What decides.</summary>
    public Expression? Condition { get; set; }

    /// <summary>What runs when it holds.</summary>
    public Statement? ThenBranch { get; set; }

    /// <summary>What runs when it does not, or null.</summary>
    public Statement? ElseBranch { get; set; }
}

/// <summary>A loop that tests before each pass.</summary>
public sealed class WhileStatement : Statement
{
    /// <summary>What decides.</summary>
    public Expression? Condition { get; set; }

    /// <summary>What repeats.</summary>
    public Statement? Body { get; set; }
}

/// <summary>A loop that tests after each pass.</summary>
public sealed class DoWhileStatement : Statement
{
    /// <summary>What repeats.</summary>
    public Statement? Body { get; set; }

    /// <summary>What decides.</summary>
    public Expression? Condition { get; set; }
}

/// <summary>A counted loop.</summary>
public sealed class ForStatement : Statement
{
    /// <summary>What runs once before the loop; a declaration or an expression.</summary>
    public Statement? Initializer { get; set; }

    /// <summary>What decides, or null for a loop with no test.</summary>
    public Expression? Condition { get; set; }

    /// <summary>What runs after each pass.</summary>
    public IReadOnlyList<Expression> Increments { get; set; } = [];

    /// <summary>What repeats.</summary>
    public Statement? Body { get; set; }
}

/// <summary>A loop over a collection.</summary>
public sealed class ForeachStatement : Statement
{
    /// <summary>Whether each element is unpacked into several names.</summary>
    public bool IsDestructuring { get; set; }

    /// <summary>The names bound to each element.</summary>
    public IReadOnlyList<VariableDeclarator> Names { get; set; } = [];

    /// <summary>What is iterated.</summary>
    public Expression? Collection { get; set; }

    /// <summary>What repeats.</summary>
    public Statement? Body { get; set; }
}

/// <summary>One arm of a switch.</summary>
public sealed class SwitchSection : Node
{
    /// <summary>The values this arm matches.</summary>
    public IReadOnlyList<Expression> Labels { get; set; } = [];

    /// <summary>Whether this arm is the default.</summary>
    public bool HasDefault { get; set; }

    /// <summary>What runs.</summary>
    public IReadOnlyList<Statement> Statements { get; set; } = [];
}

/// <summary>A multi-way branch.</summary>
public sealed class SwitchStatement : Statement
{
    /// <summary>What is matched.</summary>
    public Expression? Value { get; set; }

    /// <summary>The arms, in source order.</summary>
    public IReadOnlyList<SwitchSection> Sections { get; set; } = [];
}

/// <summary>Leaving the nearest loop or switch.</summary>
public sealed class BreakStatement : Statement;

/// <summary>Starting the nearest loop's next pass.</summary>
public sealed class ContinueStatement : Statement;

/// <summary>Leaving the method, with a value or without one.</summary>
public sealed class ReturnStatement : Statement
{
    /// <summary>The value, or null.</summary>
    public Expression? Value { get; set; }
}

/// <summary>Producing one value from an iterator.</summary>
public sealed class YieldReturnStatement : Statement
{
    /// <summary>The value.</summary>
    public Expression? Value { get; set; }
}

/// <summary>Ending an iterator.</summary>
public sealed class YieldBreakStatement : Statement;

/// <summary>Raising an exception.</summary>
public sealed class ThrowStatement : Statement
{
    /// <summary>What to raise, or null to re-raise inside a catch.</summary>
    public Expression? Value { get; set; }
}

/// <summary>One handler on a try.</summary>
public sealed class CatchClause : Node
{
    /// <summary>What it catches, or null for a bare catch.</summary>
    public TypeSyntax? ExceptionType { get; set; }

    /// <summary>The name bound to the exception.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>What runs.</summary>
    public BlockStatement? Body { get; set; }
}

/// <summary>Guarded code, with handlers and a block that always runs.</summary>
public sealed class TryStatement : Statement
{
    /// <summary>The guarded block.</summary>
    public BlockStatement? Body { get; set; }

    /// <summary>The handlers, in source order.</summary>
    public IReadOnlyList<CatchClause> Catches { get; set; } = [];

    /// <summary>What runs however the block was left, or null.</summary>
    public BlockStatement? FinallyBlock { get; set; }
}

/// <summary>Owning a resource for the length of a block.</summary>
public sealed class UsingStatement : Statement
{
    /// <summary>Whether it declares a name rather than only naming a value.</summary>
    public bool Declares { get; set; }

    /// <summary>The declared type, or null when inferred or when nothing is declared.</summary>
    public TypeSyntax? Type { get; set; }

    /// <summary>The declared name.</summary>
    public string Name { get; set; } = string.Empty;

    /// <summary>Where the name sits.</summary>
    public Span NameSpan { get; set; }

    /// <summary>The resource.</summary>
    public Expression? Resource { get; set; }

    /// <summary>What runs while it is owned.</summary>
    public Statement? Body { get; set; }
}

/// <summary>A lone semicolon.</summary>
public sealed class EmptyStatement : Statement;
