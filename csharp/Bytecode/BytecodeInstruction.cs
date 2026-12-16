#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Bytecode;

using System.Globalization;
using ASL.Semantics;

/// <summary>What an operand names.</summary>
public enum OperandKind : byte
{
    /// <summary>Nothing.</summary>
    None,

    /// <summary>A virtual register, defined once by the instruction that produced it.</summary>
    Register,

    /// <summary>One of the function's parameters.</summary>
    Parameter,

    /// <summary>A block, for a branch.</summary>
    Block,

    /// <summary>A field, method or type the instruction names.</summary>
    Symbol,

    /// <summary>A frame slot, read in place.</summary>
    /// <remarks>
    /// A third of everything an interpreter like this executes is otherwise a <c>load</c>: every local
    /// lives in a slot and every read of one is an instruction. A slot operand is that same read, done
    /// by the instruction that wanted the value. The <c>alloca</c> still exists — a local whose
    /// address is taken still needs one — and this is only how a plain read of it is spelled.
    /// </remarks>
    Slot,

    /// <summary>An integer constant the instruction carries.</summary>
    /// <remarks>
    /// <c>const 17179869183</c> followed by <c>and</c> is two instructions to do one thing, and the
    /// first of them is most of the instructions in code that masks or multiplies by a constant —
    /// which is most arithmetic.
    /// </remarks>
    Immediate,

    /// <summary>A floating-point constant the instruction carries.</summary>
    ImmediateReal,
}

/// <summary>One operand of one instruction.</summary>
/// <remarks>
/// A register number, a constant, a block or a symbol — never two at once, because what an operand IS
/// is decided by its kind and every read of it is already gated on that. The block and the symbol
/// share one reference field for the same reason the C++ shares a union: an operand that carried a
/// field for each would be twice the size, and a handful of them sit inside every instruction.
/// </remarks>
public readonly struct BytecodeOperand
{
    private readonly object? _reference;

    /// <summary>What it names.</summary>
    public OperandKind Kind { get; }

    /// <summary>The register, parameter or slot number.</summary>
    public int Index { get; }

    /// <summary>The constant, for an immediate; the raw bits for a real one.</summary>
    public long Constant { get; }

    /// <summary>
    /// How many bytes a slot read touches.
    /// </summary>
    /// <remarks>
    /// Without it a slot read takes the whole eight bytes while a narrow store wrote four, and the
    /// top half of a negative integer survives from whatever was there before.
    /// </remarks>
    public int Width { get; }

    /// <summary>Whether the bytes at a slot are a float.</summary>
    /// <remarks>Four bytes that are a <c>float</c> and not an <c>int</c>: the bits do not say which.</remarks>
    public bool IsFloat { get; }

    /// <summary>The block, for <see cref="OperandKind.Block"/>.</summary>
    public BytecodeBlock? Block => _reference as BytecodeBlock;

    /// <summary>The symbol, for <see cref="OperandKind.Symbol"/>.</summary>
    public Symbol? Symbol => _reference as Symbol;

    /// <summary>Whether it names nothing.</summary>
    public bool IsNone => Kind == OperandKind.None;

    /// <summary>The real value of an <see cref="OperandKind.ImmediateReal"/>.</summary>
    public double RealValue => BitConverter.Int64BitsToDouble(Constant);

    private BytecodeOperand(OperandKind kind, int index, long constant, object? reference, int width, bool isFloat)
    {
        Kind = kind;
        Index = index;
        Constant = constant;
        _reference = reference;
        Width = width;
        IsFloat = isFloat;
    }

    /// <summary>A virtual register.</summary>
    /// <param name="index">Its number.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand Register(int index)
        => new(OperandKind.Register, index, 0, null, 8, false);

    /// <summary>One of the function's parameters.</summary>
    /// <param name="index">Its position; 0 is the receiver on an instance method.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand Parameter(int index)
        => new(OperandKind.Parameter, index, 0, null, 8, false);

    /// <summary>A frame slot, read in place.</summary>
    /// <param name="index">The slot.</param>
    /// <param name="width">How many bytes to read.</param>
    /// <param name="isFloat">Whether those bytes are a float.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand Slot(int index, int width, bool isFloat = false)
        => new(OperandKind.Slot, index, 0, null, width, isFloat);

    /// <summary>An integer constant.</summary>
    /// <param name="constant">Its value.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand Immediate(long constant)
        => new(OperandKind.Immediate, 0, constant, null, 8, false);

    /// <summary>A floating-point constant.</summary>
    /// <param name="constant">Its value.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand ImmediateReal(double constant)
        => new(OperandKind.ImmediateReal, 0, BitConverter.DoubleToInt64Bits(constant), null, 8, true);

    /// <summary>A branch target.</summary>
    /// <param name="block">The block.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand ForBlock(BytecodeBlock block)
        => new(OperandKind.Block, 0, 0, block, 8, false);

    /// <summary>Something the instruction names.</summary>
    /// <param name="symbol">The field, method or type.</param>
    /// <returns>The operand.</returns>
    public static BytecodeOperand ForSymbol(Symbol symbol)
        => new(OperandKind.Symbol, 0, 0, symbol, 8, false);

    /// <inheritdoc/>
    public override string ToString() => Kind switch
    {
        OperandKind.Register => $"%{Index}",
        OperandKind.Parameter => $"arg{Index}",
        OperandKind.Slot => $"[{Index}:{Width}{(IsFloat ? "f" : "")}]",
        OperandKind.Immediate => Constant.ToString(CultureInfo.InvariantCulture),
        OperandKind.ImmediateReal => RealValue.ToString("R", CultureInfo.InvariantCulture),
        OperandKind.Block => Block?.Name ?? "<block>",
        OperandKind.Symbol => Symbol?.Name ?? "<symbol>",
        _ => "-",
    };
}

/// <summary>One instruction.</summary>
public sealed class BytecodeInstruction
{
    /// <summary>The result index meaning "this instruction produces nothing".</summary>
    public const int NoResult = -1;

    /// <summary>Which operation.</summary>
    public Op Op { get; set; } = Op.Unreachable;

    /// <summary>The type this field instruction last ran against.</summary>
    /// <remarks>
    /// <para>
    /// With <see cref="SiteIndex"/>, the answer to "where does this field sit" for the type that
    /// asked it last. Working it out means two dictionary lookups — one to find the type's layout,
    /// one to find the field in it — and a program that reads a field in a loop asks the same
    /// question about the same type every time round.
    /// </para>
    /// <para>
    /// Safe to keep here, unlike anything about a <em>run</em>, because a layout is decided by the
    /// symbols and not by whoever is executing them: two runtimes sharing this module would work out
    /// the same number. A site that sees a second type simply misses and asks again.
    /// </para>
    /// </remarks>
    public object? SiteType { get; set; }

    /// <summary>Where the field sat in <see cref="SiteType"/>.</summary>
    public int SiteIndex { get; set; }

    /// <summary>Whose runtime the site's cached answer belongs to.</summary>
    /// <remarks>
    /// Where <see cref="SiteType"/> and <see cref="SiteIndex"/> hold something a runtime worked out
    /// rather than something the symbols decide — the block a type's statics actually live in — the
    /// answer is only good for the runtime that made it. Two runtimes sharing this module would each
    /// find the other's block here and read a heap belonging to somebody else, so the one that made
    /// the entry is recorded and the other simply misses and asks again.
    /// </remarks>
    public object? SiteOwner { get; set; }

    /// <summary>The method a virtual call resolved to for <see cref="SiteType"/>.</summary>
    /// <remarks>
    /// Resolving one means walking the receiver's chain and comparing a name and a signature at every
    /// member of every type in it. A call in a loop asks that about the same type every time round,
    /// and the answer cannot change: a type's members are fixed once it is declared.
    /// </remarks>
    public object? SiteTarget { get; set; }

    /// <summary>The function <see cref="SiteTarget"/> compiled to.</summary>
    /// <remarks>
    /// For a call that is not virtual there is nothing to resolve, so this alone is the cache and
    /// <see cref="SiteType"/> is not consulted. Only ever set for a method with a body that is not an
    /// intrinsic, so a site holding one can go straight to the frame.
    /// </remarks>
    public object? SiteCallee { get; set; }

    /// <summary>
    /// The register this defines, or <see cref="NoResult"/>.
    /// </summary>
    /// <remarks>
    /// One definition per register, always — which is what lets the verifier check
    /// use-before-definition by walking rather than by solving. When <see cref="ResultIsSlot"/> is
    /// set this is a frame slot instead, and the instruction writes its result straight into the
    /// local rather than into a register a <c>store</c> then copies out of.
    /// </remarks>
    public int Result { get; set; } = NoResult;

    /// <summary>Whether <see cref="Result"/> is a frame slot rather than a register.</summary>
    public bool ResultIsSlot { get; set; }

    /// <summary>
    /// How wide that slot is, and whether it holds a float.
    /// </summary>
    /// <remarks>
    /// Taken from the local's own <c>alloca</c>, and <b>not</b> the same question as the
    /// instruction's own type: a comparison of two floats is typed real and produces a one-byte
    /// bool. Asking the instruction writes eight bytes over a local that is then read back one byte
    /// wide, and every such local reads as false. Zero means the full width.
    /// </remarks>
    public int ResultSlotWidth { get; set; }

    /// <summary>Whether the slot the result goes into holds a float.</summary>
    public bool ResultSlotIsFloat { get; set; }

    /// <summary>The result's type, and the type the opcode operates on.</summary>
    public BytecodeType Type { get; set; }

    /// <summary>What a conversion converts <em>from</em>.</summary>
    public BytecodeType SecondType { get; set; }

    /// <summary>
    /// The language type of the operand, for the instructions that need to know what a pointer is.
    /// </summary>
    public ASLType? DeclaredType { get; set; }

    /// <summary>Its operands.</summary>
    /// <remarks>
    /// A list while it is being built and an array once it is not. The interpreter reads these on
    /// every instruction it executes, and a list costs an indirection and a bounds check that an
    /// array of exactly the right length does not — which is measurable when the loop does nothing
    /// else all day.
    /// </remarks>
    public List<BytecodeOperand> Operands { get; } = [];

    /// <summary>The operands, frozen for execution.</summary>
    public BytecodeOperand[] Args { get; private set; } = [];

    /// <summary>The case targets, frozen for execution.</summary>
    public BytecodeBlock[] Targets { get; private set; } = [];

    /// <summary>The case values, frozen for execution.</summary>
    public long[] Cases { get; private set; } = [];

    /// <summary>The field, method or type it names.</summary>
    public Symbol? Symbol { get; set; }

    /// <summary>
    /// The handler covering this instruction, or null outside any <c>try</c>.
    /// </summary>
    /// <remarks>
    /// A <c>try</c> turns the <em>calls</em> inside it into invokes, which carry their unwind edge as
    /// an operand. But a division by zero is not a call, and neither is a field read through null —
    /// so a fault raised by an ordinary instruction would have no handler to reach and would leave
    /// the function, past a <c>catch</c> written around it.
    /// </remarks>
    public BytecodeBlock? Unwind { get; set; }

    /// <summary>Whether an invoke is a virtual or interface call: one made inside a <c>try</c>, which
    /// must still run the override the object has rather than the method it names.</summary>
    public bool Dispatches { get; set; }

    /// <summary>An integer the instruction carries.</summary>
    public long IntConstant { get; set; }

    /// <summary>A real the instruction carries.</summary>
    public double FloatConstant { get; set; }

    /// <summary>Text the instruction carries.</summary>
    public string TextConstant { get; set; } = string.Empty;

    /// <summary>Where in the source it came from.</summary>
    public Span Span { get; set; }

    /// <summary>The case values of a switch.</summary>
    /// <remarks>
    /// Beside the operands rather than among them, because a case value is a constant and not a
    /// register — putting constants in the operand list would make every operand-walking pass
    /// special-case it.
    /// </remarks>
    public List<long> CaseValues { get; } = [];

    /// <summary>Where each case goes.</summary>
    public List<BytecodeBlock> CaseTargets { get; } = [];

    /// <summary>Whether it produces a value.</summary>
    public bool HasResult => Result != NoResult;

    /// <summary>Takes a copy of what execution reads, so nothing walks a list to run it.</summary>
    public void Freeze()
    {
        Args = [.. Operands];
        Targets = [.. CaseTargets];
        Cases = [.. CaseValues];
    }
}

/// <summary>A straight run of instructions ending in exactly one terminator.</summary>
public sealed class BytecodeBlock
{
    /// <summary>Its position in the function.</summary>
    public int Index { get; set; }

    /// <summary>What it is called.</summary>
    public string Name { get; }

    /// <summary>Its instructions, in order.</summary>
    public List<BytecodeInstruction> Instructions { get; } = [];

    /// <summary>Whether it already ends in a terminator.</summary>
    public bool IsTerminated
        => Instructions.Count > 0 && Ops.IsTerminator(Instructions[^1].Op);

    /// <summary>The instructions, frozen for execution.</summary>
    public BytecodeInstruction[] Code { get; private set; } = [];

    /// <summary>Creates a block.</summary>
    /// <param name="index">Its position in the function.</param>
    /// <param name="name">What to call it when printing.</param>
    public BytecodeBlock(int index, string name)
    {
        Index = index;
        Name = name;
    }

    /// <summary>Takes a copy of what execution walks.</summary>
    public void Freeze()
    {
        Code = [.. Instructions];
        foreach (BytecodeInstruction instruction in Code)
        {
            instruction.Freeze();
        }
    }
}

/// <summary>One compiled method.</summary>
public sealed class BytecodeFunction
{
    private int _nextRegister;
    private int _slotLimit = -1;

    /// <summary>Its dense number, assigned when the module takes it.</summary>
    /// <remarks>
    /// Everything a <em>runtime</em> works out about a function is kept in a list of the runtime's,
    /// indexed by this. Caching it on the function itself is faster to write and wrong the moment two
    /// runtimes share one module: each would overwrite the other's, and the survivor would read a
    /// table belonging to somebody else's heap.
    /// </remarks>
    public int Index { get; set; }

    /// <summary>The method it came from.</summary>
    public MethodSymbol? Symbol { get; }

    /// <summary>Its qualified name.</summary>
    public string Name { get; }

    /// <summary>What it returns.</summary>
    public BytecodeType ReturnType { get; set; }

    /// <summary>The types of its parameters.</summary>
    /// <remarks>
    /// Parameter 0 is the receiver on an instance method. Making it a real parameter rather than an
    /// implicit one means <c>self</c> needs no special case anywhere below this point.
    /// </remarks>
    public List<BytecodeType> ParameterTypes { get; } = [];

    /// <summary>Their names, for printing.</summary>
    public List<string> ParameterNames { get; } = [];

    /// <summary>Its blocks, entry first.</summary>
    public List<BytecodeBlock> Blocks { get; } = [];

    /// <summary>How many slots it can reserve.</summary>
    /// <remarks>
    /// Every <c>alloca</c> the entry block opens with, added up. Worked out once and kept — unlike
    /// the runtime facts above, this one is a property of the instructions rather than of whoever is
    /// running them, and a function called seventy million times would otherwise have it re-counted
    /// seventy million times to reach a number that cannot change.
    /// </remarks>
    public int SlotLimit
    {
        get
        {
            if (_slotLimit < 0)
            {
                _slotLimit = 0;
                if (Blocks.Count > 0)
                {
                    foreach (BytecodeInstruction instruction in Blocks[0].Instructions)
                    {
                        if (instruction.Op != Op.Alloca)
                        {
                            break;
                        }

                        _slotLimit += (int)System.Math.Max(instruction.IntConstant, 1);
                    }
                }
            }

            return _slotLimit;
        }
    }

    internal void InvalidateSlotLimit() => _slotLimit = -1;

    /// <summary>How many registers it defines.</summary>
    public int RegisterCount => _nextRegister;

    /// <summary>Creates a function.</summary>
    /// <param name="symbol">The method it was generated from.</param>
    /// <param name="name">Its qualified name.</param>
    public BytecodeFunction(MethodSymbol? symbol, string name)
    {
        Symbol = symbol;
        Name = name;
    }

    /// <summary>Lets go of the instructions once the function is lowered (what runs is Forge's own
    /// code then); its name, symbol and signature stay.</summary>
    public void ReleaseCode() => Blocks.Clear();

    /// <summary>Adds a block at the end.</summary>
    /// <param name="name">What to call it.</param>
    /// <returns>The block.</returns>
    public BytecodeBlock AddBlock(string name)
    {
        var block = new BytecodeBlock(Blocks.Count, name);
        Blocks.Add(block);
        return block;
    }

    /// <summary>Sets how many registers it defines: a function read from a compiled file says so itself.</summary>
    /// <param name="count">The count.</param>
    public void SetRegisterCount(int count) => _nextRegister = count;

    /// <summary>Takes the next register number.</summary>
    /// <returns>A register nothing else defines.</returns>
    public int NextRegister() => _nextRegister++;
}

/// <summary>Everything compiled together.</summary>
public sealed class BytecodeModule
{
    private int _staticSites;

    internal HashSet<TypeSymbol> ConstructedBases { get; } = [];
    internal HashSet<MethodSymbol> DynamicDelegates { get; } = [];
    internal Dictionary<MethodSymbol, IReadOnlyList<ParameterSymbol>> DynamicParameters { get; } = [];
    internal Dictionary<MethodSymbol, List<MethodSymbol>> DynamicFunctions { get; } = [];
    internal Dictionary<(TypeSymbol Type, string Name), List<MethodSymbol>> DynamicMethods { get; } = [];
    // System.Arrays's functions by name, as an array held in an any is asked for them: the array their first argument
    internal Dictionary<string, List<MethodSymbol>> DynamicArrayMethods { get; } = [];
    // System.Types's functions by name, as a Type held in an any is asked for them: the type their first argument
    internal Dictionary<string, List<MethodSymbol>> DynamicTypeMethods { get; } = [];

    /// <summary>What it is called.</summary>
    public string Name { get; }

    /// <summary>Its functions, in the order they were generated.</summary>
    public List<BytecodeFunction> Functions { get; } = [];

    /// <summary>The static initialisers of the generic types it uses, each made for the arguments it uses them with
    /// (<c>Box&lt;string&gt;</c>'s): run when it starts, after the plain ones.</summary>
    public List<MethodSymbol> GenericStaticInitializers { get; } = [];

    /// <summary>How many access sites have been claimed.</summary>
    public int StaticSiteCount => _staticSites;

    /// <summary>Creates a module.</summary>
    /// <param name="name">What to call it.</param>
    public BytecodeModule(string name) => Name = name;

    /// <summary>Adds a function.</summary>
    /// <param name="symbol">The method it came from.</param>
    /// <param name="name">Its qualified name.</param>
    /// <returns>The function.</returns>
    public BytecodeFunction AddFunction(MethodSymbol? symbol, string name)
    {
        var function = new BytecodeFunction(symbol, name) { Index = Functions.Count };
        Functions.Add(function);
        return function;
    }

    /// <summary>Takes a dense number for one static-access site.</summary>
    /// <returns>A number nothing else has.</returns>
    /// <remarks>
    /// Nothing a runtime works out may be cached on shared code: a static's address belongs to one
    /// isolate's block, so an isolate that cached one and then ended would leave the others pointing
    /// at freed memory. The <em>number</em> is shared; everything behind it is not.
    /// </remarks>
    public int ClaimStaticSite() => _staticSites++;
}
