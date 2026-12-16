#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

/// <summary>Every instruction the interpreter can execute.</summary>
/// <remarks>
/// <para>
/// Deliberately more opcodes than the language has operations. One <c>add</c> that asks whether its
/// operands are floating point costs one branch every time it runs; two opcodes cost none, and the
/// answer was fixed when the expression was compiled. The dispatch an interpreter already pays for
/// can carry the type for free.
/// </para>
/// <para>
/// The real variants are <b>appended</b> rather than placed beside their integer twins. An opcode is
/// written to a library file as its number, so inserting one in the middle renumbers every opcode
/// after it and silently changes the meaning of every file already written.
/// </para>
/// </remarks>
public enum Op : byte
{
    /// <summary>An integer constant.</summary>
    ConstInt,

    /// <summary>A floating-point constant.</summary>
    ConstFloat,

    /// <summary>A boolean constant.</summary>
    ConstBool,

    /// <summary>A string constant.</summary>
    ConstString,

    /// <summary>The null reference.</summary>
    ConstNull,

    /// <summary>Reserves a frame slot for a local.</summary>
    Alloca,

    /// <summary>Reads a frame slot.</summary>
    Load,

    /// <summary>Writes a frame slot.</summary>
    Store,

    /// <summary>The address of an instance field.</summary>
    FieldAddr,

    /// <summary>Reads an instance field.</summary>
    FieldLoad,

    /// <summary>Writes an instance field.</summary>
    FieldStore,

    /// <summary>The address of a static field.</summary>
    StaticAddr,

    /// <summary>Reads a static field.</summary>
    StaticLoad,

    /// <summary>Writes a static field.</summary>
    StaticStore,

    /// <summary>Allocates an array.</summary>
    ArrayNew,

    /// <summary>The address of an element.</summary>
    ArrayAddr,

    /// <summary>Reads an element.</summary>
    ArrayLoad,

    /// <summary>Writes an element.</summary>
    ArrayStore,

    /// <summary>An array's length.</summary>
    ArrayLen,

    /// <summary>A string's length.</summary>
    StringLen,

    /// <summary>One character of a string.</summary>
    StringIndex,

    /// <summary>Copies a string into a character array.</summary>
    StringToChars,

    /// <summary>Copies a character array into a string.</summary>
    CharsToString,

    /// <summary>The runtime handle for a named type.</summary>
    TypeHandle,

    /// <summary>Addition.</summary>
    Add,

    /// <summary>Subtraction.</summary>
    Sub,

    /// <summary>Multiplication.</summary>
    Mul,

    /// <summary>Division.</summary>
    Div,

    /// <summary>Remainder.</summary>
    Rem,

    /// <summary>Negation.</summary>
    Neg,

    /// <summary>Bitwise and.</summary>
    And,

    /// <summary>Bitwise or.</summary>
    Or,

    /// <summary>Bitwise exclusive or.</summary>
    Xor,

    /// <summary>Left shift.</summary>
    Shl,

    /// <summary>Right shift.</summary>
    Shr,

    /// <summary>Bitwise complement.</summary>
    Not,

    /// <summary>Equality.</summary>
    CmpEq,

    /// <summary>Inequality.</summary>
    CmpNe,

    /// <summary>Less than.</summary>
    CmpLt,

    /// <summary>Less than or equal.</summary>
    CmpLe,

    /// <summary>Greater than.</summary>
    CmpGt,

    /// <summary>Greater than or equal.</summary>
    CmpGe,

    /// <summary>Converts between numeric types; names both ends.</summary>
    Conv,

    /// <summary>Allocates an object.</summary>
    New,

    /// <summary>Puts a value type in a reference.</summary>
    Box,

    /// <summary>Takes a value type back out of a reference.</summary>
    Unbox,

    /// <summary>A checked reference conversion.</summary>
    Cast,

    /// <summary>Whether a reference is of a type.</summary>
    IsInst,

    /// <summary>A reference conversion yielding null on failure.</summary>
    AsInst,





    /// <summary>Reads a member of an <c>any</c> by its name.</summary>
    DynamicGet,

    /// <summary>Writes a member of an <c>any</c> by its name.</summary>
    DynamicSet,

    /// <summary>An operator on two <c>any</c>s (its token kind the instruction's constant).</summary>
    DynamicBinary,

    /// <summary>Reads an item of an <c>any</c>.</summary>
    DynamicIndexGet,

    /// <summary>Writes an item of an <c>any</c>.</summary>
    DynamicIndexSet,

    /// <summary>The fields of an array of objects made one new object (<c>{ ...a, ...b }</c>).</summary>
    ObjectSpread,

    /// <summary>An <c>any</c> as a condition.</summary>
    DynamicTruthy,


    /// <summary>String equality by content.</summary>
    StrEq,

    /// <summary>String inequality by content.</summary>
    StrNe,

    /// <summary>A throw its own frame catches.</summary>
    ThrowTo,

    /// <summary>Copies a struct: the bytes move, not a pointer.</summary>
    StructStore,

    /// <summary>A direct call.</summary>
    Call,

    /// <summary>A virtual call.</summary>
    CallVirt,

    /// <summary>An interface call.</summary>
    CallIface,

    /// <summary>A call with an exception edge.</summary>
    Invoke,

    /// <summary>Makes a delegate from a target and a method.</summary>
    DelegateNew,

    /// <summary>Calls through a delegate.</summary>
    CallDelegate,

    /// <summary>Turns one value into text.</summary>
    StringOf,

    /// <summary>Joins strings.</summary>
    StringConcat,

    /// <summary>Where an unwind arrives.</summary>
    LandingPad,

    /// <summary>Continues unwinding.</summary>
    Resume,

    /// <summary>An unconditional branch. (70 to 72 are no op: ASLX stores the ops by number, and they were the signals'
    /// raise, connect and disconnect, which the language no longer has.)</summary>
    Br = 73,

    /// <summary>A branch on a condition.</summary>
    BrIf,

    /// <summary>Compare and branch when equal.</summary>
    BrEq,

    /// <summary>Compare and branch when unequal.</summary>
    BrNe,

    /// <summary>Compare and branch when less.</summary>
    BrLt,

    /// <summary>Compare and branch when less or equal.</summary>
    BrLe,

    /// <summary>Compare and branch when greater.</summary>
    BrGt,

    /// <summary>Compare and branch when greater or equal.</summary>
    BrGe,

    /// <summary>A jump table.</summary>
    Switch,

    /// <summary>Returns.</summary>
    Ret,

    /// <summary>Raises an exception.</summary>
    Throw,

    /// <summary>Control never arrives here.</summary>
    Unreachable,

    /// <summary>Addition, on floating point.</summary>
    AddReal,

    /// <summary>Subtraction, on floating point.</summary>
    SubReal,

    /// <summary>Multiplication, on floating point.</summary>
    MulReal,

    /// <summary>Division, on floating point.</summary>
    DivReal,

    /// <summary>Remainder, on floating point.</summary>
    RemReal,

    /// <summary>Negation, on floating point.</summary>
    NegReal,

    /// <summary>Equality, on floating point.</summary>
    CmpEqReal,

    /// <summary>Inequality, on floating point.</summary>
    CmpNeReal,

    /// <summary>Less than, on floating point.</summary>
    CmpLtReal,

    /// <summary>Less than or equal, on floating point.</summary>
    CmpLeReal,

    /// <summary>Greater than, on floating point.</summary>
    CmpGtReal,

    /// <summary>Greater than or equal, on floating point.</summary>
    CmpGeReal,

    /// <summary>Compare and branch when equal, on floating point.</summary>
    BrEqReal,

    /// <summary>Compare and branch when unequal, on floating point.</summary>
    BrNeReal,

    /// <summary>Compare and branch when less, on floating point.</summary>
    BrLtReal,

    /// <summary>Compare and branch when less or equal, on floating point.</summary>
    BrLeReal,

    /// <summary>Compare and branch when greater, on floating point.</summary>
    BrGtReal,

    /// <summary>Compare and branch when greater or equal, on floating point.</summary>
    BrGeReal,

    /// <summary>Unsigned right shift: zeros come in from the left.</summary>
    Ushr,

    /// <summary>Calls a method of an <c>any</c> by its name (the site's), the arguments an <c>any[]</c>: found on what it
    /// holds when it runs.</summary>
    DynamicCall,

    /// <summary>Calls the function an <c>any</c> holds, the arguments an <c>any[]</c>.</summary>
    DynamicInvoke,

    /// <summary>Closes a generated iterator if the value is one.</summary>
    IteratorClose,

    /// <summary>Two functions equal, as C#'s <c>Delegate.Equals</c>: the same object and the same method (two nulls
    /// too), so <c>signal -= hud.onHp</c> finds what <c>signal += hud.onHp</c> added.</summary>
    DelegateEq,

    /// <summary>Two functions not equal: <see cref="DelegateEq"/>'s opposite.</summary>
    DelegateNe,
}

/// <summary>What one opcode is: how it prints, and whether it ends a block.</summary>
/// <param name="Op">Which instruction.</param>
/// <param name="Text">Its printed name.</param>
/// <param name="IsTerminator">Whether a block ends with it.</param>
public readonly record struct OpInfo(Op Op, string Text, bool IsTerminator);

/// <summary>The opcode table.</summary>
/// <remarks>
/// One table read by everything that needs to know about an opcode: the printer, the terminator test,
/// the verifier. They were three hand-written lists once, which is three chances for an opcode to be
/// added to one and missed in the others — and a printer that names an opcode wrongly is a debugging
/// session spent doubting the wrong thing.
/// </remarks>
public static class Ops
{
    private static readonly OpInfo[] Table = Build();

    /// <summary>How many opcodes there are.</summary>
    /// <remarks>Anything indexed by opcode is sized from this, so it cannot fall off the end.</remarks>
    public static int Count => Table.Length;

    /// <summary>Every opcode, in order.</summary>
    public static IReadOnlyList<OpInfo> All => Table;

    /// <summary>Looks up what an opcode is.</summary>
    /// <param name="op">The opcode.</param>
    /// <returns>Its row.</returns>
    public static OpInfo Of(Op op) => Table[(int)op];

    /// <summary>The printed name of an opcode.</summary>
    /// <param name="op">The opcode.</param>
    /// <returns>Its text.</returns>
    public static string NameOf(Op op) => Table[(int)op].Text;

    /// <summary>Whether a block ends with this opcode.</summary>
    /// <param name="op">The opcode.</param>
    /// <returns>Whether it is a terminator.</returns>
    public static bool IsTerminator(Op op) => Table[(int)op].IsTerminator;

    /// <summary>Whether an instruction can run user code, including implicit callbacks.</summary>
    internal static bool MayCall(Op op) => op is Op.Call or Op.CallVirt or Op.CallIface or Op.CallDelegate or Op.Invoke
        or Op.IteratorClose or Op.DynamicCall or Op.DynamicInvoke or Op.DynamicGet or Op.DynamicSet
        or Op.DynamicIndexGet or Op.DynamicIndexSet or Op.DynamicBinary or Op.ObjectSpread or Op.StringOf;

    /// <summary>
    /// Whether the result is a <c>bool</c> while the instruction's type names what it compared.
    /// </summary>
    /// <remarks>
    /// Anything reasoning about the type of a RESULT has to ask this first, or it reads a comparison
    /// of two doubles as producing a double.
    /// </remarks>
    public static bool IsComparison(Op op) => op is Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe
        or Op.CmpGt or Op.CmpGe or Op.CmpEqReal or Op.CmpNeReal or Op.CmpLtReal or Op.CmpLeReal
        or Op.CmpGtReal or Op.CmpGeReal or Op.StrEq or Op.StrNe or Op.DelegateEq or Op.DelegateNe or Op.IsInst;

    private static OpInfo[] Build()
    {
        (string Text, bool IsTerminator)[] table =
        [
            ("const", false),
            ("const", false),
            ("const.bool", false),
            ("const.str", false),
            ("const.null", false),
            ("alloca", false),
            ("load", false),
            ("store", false),
            ("field.addr", false),
            ("field.load", false),
            ("field.store", false),
            ("static.addr", false),
            ("static.load", false),
            ("static.store", false),
            ("array.new", false),
            ("array.addr", false),
            ("array.load", false),
            ("array.store", false),
            ("array.len", false),
            ("string.len", false),
            ("string.index", false),
            ("string.to.chars", false),
            ("chars.to.string", false),
            ("type.handle", false),
            ("add", false),
            ("sub", false),
            ("mul", false),
            ("div", false),
            ("rem", false),
            ("neg", false),
            ("and", false),
            ("or", false),
            ("xor", false),
            ("shl", false),
            ("shr", false),
            ("not", false),
            ("cmp.eq", false),
            ("cmp.ne", false),
            ("cmp.lt", false),
            ("cmp.le", false),
            ("cmp.gt", false),
            ("cmp.ge", false),
            ("conv", false),
            ("new", false),
            ("box", false),
            ("unbox", false),
            ("cast", false),
            ("isinst", false),
            ("asinst", false),
            ("dynamic.get", false),
            ("dynamic.set", false),
            ("dynamic.binary", false),
            ("dynamic.index.get", false),
            ("dynamic.index.set", false),
            ("object.spread", false),
            ("dynamic.truthy", false),
            ("str.eq", false),
            ("str.ne", false),
            ("throw.to", true),
            ("struct.store", false),
            ("call", false),
            ("call.virt", false),
            ("call.iface", false),
            ("invoke", true),
            ("delegate.new", false),
            ("call.delegate", false),
            ("str.of", false),
            ("str.concat", false),
            ("landingpad", false),
            ("resume", true),
            ("signal.emit", false),
            ("signal.connect", false),
            ("signal.disconnect", false),
            ("br", true),
            ("br.if", true),
            ("br.eq", true),
            ("br.ne", true),
            ("br.lt", true),
            ("br.le", true),
            ("br.gt", true),
            ("br.ge", true),
            ("switch", true),
            ("ret", true),
            ("throw", true),
            ("unreachable", true),
            ("add.r", false),
            ("sub.r", false),
            ("mul.r", false),
            ("div.r", false),
            ("rem.r", false),
            ("neg.r", false),
            ("cmp.eq.r", false),
            ("cmp.ne.r", false),
            ("cmp.lt.r", false),
            ("cmp.le.r", false),
            ("cmp.gt.r", false),
            ("cmp.ge.r", false),
            ("br.eq.r", true),
            ("br.ne.r", true),
            ("br.lt.r", true),
            ("br.le.r", true),
            ("br.gt.r", true),
            ("br.ge.r", true),
            ("ushr", false),
            ("dyncall", false),
            ("dyninvoke", false),
            ("iterator.close", false),
            ("delegate.eq", false),
            ("delegate.ne", false),
        ];

        var rows = new OpInfo[table.Length];
        for (int i = 0; i < table.Length; i++)
        {
            rows[i] = new OpInfo((Op)i, table[i].Text, table[i].IsTerminator);
        }

        return rows;
    }
}
