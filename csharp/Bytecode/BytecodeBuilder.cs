#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Semantics;
using ASL.Syntax;

/// <summary>Emission: everything that appends to a function, and nothing that knows what a language
/// construct is.</summary>
/// <remarks>
/// Split from the generator because more than one thing needs the same primitives — appending
/// instructions, opening blocks, deciding between a call and an invoke — and none of that has
/// anything to do with what is being translated. Keeping it in one place is also what stops two
/// emitters from disagreeing about the entry-block rule for slots, or about which calls carry an
/// unwind edge.
/// </remarks>
public sealed class BytecodeBuilder
{
    private readonly List<BytecodeBlock> _unwindTargets = [];

    private Func<ASLType, ASLType>? _substitute;
    private BytecodeFunction? _function;
    private BytecodeBlock? _block;
    private int _blockCounter;
    private int _slotCount;
    private Span _span;

    /// <summary>The function being emitted into.</summary>
    public BytecodeFunction? Function
    {
        get => _function;
        set => _function = value;
    }

    /// <summary>The block being appended to.</summary>
    public BytecodeBlock? Block
    {
        get => _block;
        set => _block = value;
    }

    /// <summary>How many blocks this run has named, as a uniquifier for generated names.</summary>
    public int BlockCount => _blockCounter;

    /// <summary>How many frame slots the function needs.</summary>
    public int SlotCount => _slotCount;

    /// <summary>Which slot the last <see cref="EmitAlloca"/> created.</summary>
    /// <remarks>
    /// Slots are numbered in the order the allocations run, and they all run in the entry block, so
    /// this is the index the frame will use.
    /// </remarks>
    public int LastSlot => _slotCount - 1;

    /// <summary>Whether anything more may be appended.</summary>
    /// <remarks>
    /// A block that is already terminated swallows what follows: code after a <c>return</c> is
    /// unreachable, and appending to it produces an instruction the verifier is right to reject.
    /// </remarks>
    public bool Live => _block is { IsTerminated: false };

    /// <summary>Whether emission is inside a <c>try</c>.</summary>
    public bool InsideTry => _unwindTargets.Count > 0;

    /// <summary>The innermost enclosing handler, or null.</summary>
    public BytecodeBlock? CurrentUnwind => _unwindTargets.Count == 0 ? null : _unwindTargets[^1];

    /// <summary>
    /// The source every instruction emitted from here on is attributed to.
    /// </summary>
    /// <remarks>
    /// Set as the generator descends the bound tree, so a fault at run time can name the expression
    /// that raised it. Restored by the caller, which is what makes the innermost setter win.
    /// </remarks>
    public Span CurrentSpan => _span;

    /// <summary>How many handlers are pushed.</summary>
    public int UnwindDepth => _unwindTargets.Count;

    /// <summary>
    /// How a language type becomes concrete.
    /// </summary>
    /// <param name="substitution">What a type parameter turns into, or null for identity.</param>
    /// <remarks>
    /// Inside a body generated for one instantiation, a <c>T</c> is an int or a string, and every
    /// load, store and copy has to be typed as what it really is. The generator knows the
    /// substitution; this is how the builder asks about it.
    /// </remarks>
    public void UseSubstitution(Func<ASLType, ASLType>? substitution) => _substitute = substitution;

    /// <summary>The bytecode type of a language type, substitution applied.</summary>
    /// <param name="type">The language type.</param>
    /// <returns>Its bytecode type.</returns>
    public BytecodeType TypeOf(ASLType? type)
        => BytecodeType.Of(type is null || _substitute is null ? type : _substitute(type));

    /// <summary>Starts on a function.</summary>
    /// <param name="function">The function.</param>
    /// <remarks>
    /// Block numbering restarts, so names are per function and readable. The caller opens the first
    /// block, because only it knows whether the function already has one.
    /// </remarks>
    public void Begin(BytecodeFunction function)
    {
        _function = function;
        _block = null;
        _blockCounter = 0;
        _slotCount = 0;
        _unwindTargets.Clear();
    }

    /// <summary>Sets the span new instructions are attributed to.</summary>
    /// <param name="span">Where they came from.</param>
    /// <returns>The span that was in force, to restore.</returns>
    public Span SetSpan(Span span)
    {
        Span previous = _span;
        if (span.Length != 0 || span.Start != 0)
        {
            _span = span;
        }

        return previous;
    }

    /// <summary>Opens a new block.</summary>
    /// <param name="prefix">What to call it, before the number.</param>
    /// <returns>The block.</returns>
    public BytecodeBlock NewBlock(string prefix)
        => _function!.AddBlock(prefix + _blockCounter++);

    /// <summary>Pushes a handler that instructions from here on unwind to.</summary>
    /// <param name="landing">Where an exception arrives.</param>
    public void PushUnwind(BytecodeBlock landing) => _unwindTargets.Add(landing);

    /// <summary>Pops the innermost handler.</summary>
    public void PopUnwind() => _unwindTargets.RemoveAt(_unwindTargets.Count - 1);

    /// <summary>Takes off every handler past this depth, for code that runs outside them (a finally on its way
    /// out of the try it belongs to); <see cref="RestoreUnwind"/> puts them back.</summary>
    public List<BytecodeBlock> CutUnwind(int depth)
    {
        List<BytecodeBlock> cut = _unwindTargets.GetRange(depth, _unwindTargets.Count - depth);
        _unwindTargets.RemoveRange(depth, _unwindTargets.Count - depth);
        return cut;
    }

    /// <summary>Puts back what <see cref="CutUnwind"/> took off.</summary>
    public void RestoreUnwind(List<BytecodeBlock> cut) => _unwindTargets.AddRange(cut);

    /// <summary>Appends an instruction that produces a value.</summary>
    /// <param name="op">Which operation.</param>
    /// <param name="type">What it produces.</param>
    /// <param name="operands">Its operands.</param>
    /// <returns>The register it defined.</returns>
    public BytecodeOperand Emit(Op op, BytecodeType type, params BytecodeOperand[] operands)
        => EmitSymbol(op, type, null, operands);

    /// <summary>Appends an instruction that produces a value and names a symbol.</summary>
    /// <param name="op">Which operation.</param>
    /// <param name="type">What it produces.</param>
    /// <param name="symbol">The field, method or type it names.</param>
    /// <param name="operands">Its operands.</param>
    /// <returns>The register it defined.</returns>
    public BytecodeOperand EmitSymbol(
        Op op, BytecodeType type, Symbol? symbol, params BytecodeOperand[] operands)
    {
        if (!Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction
        {
            Op = op,
            Type = type,
            Symbol = symbol,
            Span = _span,
            Unwind = CurrentUnwind,
            Result = _function!.NextRegister(),
        };

        instruction.Operands.AddRange(operands);
        _block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    /// <summary>Appends an instruction that produces nothing.</summary>
    /// <param name="op">Which operation.</param>
    /// <param name="type">The type it operates on.</param>
    /// <param name="symbol">The field, method or type it names.</param>
    /// <param name="operands">Its operands.</param>
    /// <returns>The instruction, so a caller can set a constant on it.</returns>
    public BytecodeInstruction? EmitVoid(
        Op op, BytecodeType type, Symbol? symbol, params BytecodeOperand[] operands)
    {
        if (!Live)
        {
            return null;
        }

        var instruction = new BytecodeInstruction
        {
            Op = op,
            Type = type,
            Symbol = symbol,
            Span = _span,
            Unwind = CurrentUnwind,
        };

        instruction.Operands.AddRange(operands);
        _block!.Instructions.Add(instruction);
        return instruction;
    }

    /// <summary>
    /// Reserves a frame slot, always in the entry block.
    /// </summary>
    /// <param name="type">What the slot holds.</param>
    /// <returns>The register naming its address.</returns>
    /// <remarks>
    /// <para>
    /// A reservation inside a loop body would take a fresh slot every iteration — the frame would
    /// grow without bound, and every slot would keep whatever it last held alive. This is a
    /// correctness rule here rather than a style one, because the collector traces frame slots.
    /// </para>
    /// <para>
    /// At the <b>front</b> of the entry block, ahead of every instruction that is not itself a
    /// reservation. Locals are met as the body is walked, so one appended wherever the generator had
    /// got to could sit behind ordinary code; if anything in front of it throws, the block is left
    /// part way, that reservation never runs, and its slot is out of range for the rest of the
    /// function — reads give nothing, writes go nowhere. A reservation takes no operands, so the
    /// front is always safe.
    /// </para>
    /// </remarks>
    public BytecodeOperand EmitAlloca(BytecodeType type)
    {
        if (_function is null || _function.Blocks.Count == 0)
        {
            return default;
        }

        // A struct local occupies as many slots as its bytes need, and its address is the address of
        // the first. Consecutive, so the storage is contiguous the way the layout assumes — the frame
        // is sized once and never moves, so an address into it is stable for as long as the local is.
        int slots = SlotsFor(type);
        _slotCount += slots;

        var instruction = new BytecodeInstruction
        {
            Op = Op.Alloca,
            Type = type,
            Span = _span,

            // How many slots it needs, worked out HERE. A struct's slot count comes from its layout,
            // and asking for that layout is a walk of the type — which a function called two million
            // times would do two million times, for an answer fixed when it was compiled.
            IntConstant = slots,
            Result = _function.NextRegister(),
        };

        List<BytecodeInstruction> entry = _function.Blocks[0].Instructions;
        int at = 0;
        while (at < entry.Count && entry[at].Op == Op.Alloca)
        {
            at++;
        }

        entry.Insert(at, instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    /// <summary>How many eight-byte slots a value of this type occupies.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Its slot count.</returns>
    public static int SlotsFor(BytecodeType type)
    {
        if (type.Kind != BytecodeTypeKind.Struct || type.Aggregate is null)
        {
            return 1;
        }

        int bytes = Layout.Of(type.Aggregate).Size;
        return bytes == 0 ? 1 : (bytes + 7) / 8;
    }

    /// <summary>Appends an unconditional branch.</summary>
    /// <param name="target">Where to go.</param>
    public void EmitBranch(BytecodeBlock target)
    {
        if (!Live)
        {
            return;
        }

        var instruction = new BytecodeInstruction { Op = Op.Br, Span = _span };
        instruction.Operands.Add(BytecodeOperand.ForBlock(target));
        _block!.Instructions.Add(instruction);
    }

    /// <summary>Appends a conditional branch.</summary>
    /// <param name="condition">What decides.</param>
    /// <param name="whenTrue">Where to go when it holds.</param>
    /// <param name="whenFalse">Where to go when it does not.</param>
    public void EmitBranchIf(BytecodeOperand condition, BytecodeBlock whenTrue, BytecodeBlock whenFalse)
    {
        if (!Live)
        {
            return;
        }

        var instruction = new BytecodeInstruction { Op = Op.BrIf, Span = _span };
        instruction.Operands.Add(condition);
        instruction.Operands.Add(BytecodeOperand.ForBlock(whenTrue));
        instruction.Operands.Add(BytecodeOperand.ForBlock(whenFalse));
        _block!.Instructions.Add(instruction);
    }

    /// <summary>Appends a return.</summary>
    /// <param name="value">What to return, or nothing.</param>
    public void EmitReturn(BytecodeOperand value)
    {
        if (!Live)
        {
            return;
        }

        var instruction = new BytecodeInstruction { Op = Op.Ret, Span = _span };
        if (!value.IsNone)
        {
            instruction.Operands.Add(value);
        }

        _block!.Instructions.Add(instruction);
    }

    /// <summary>Appends an integer or floating-point constant.</summary>
    /// <param name="value">Its value.</param>
    /// <param name="type">What it is.</param>
    /// <returns>The register holding it.</returns>
    public BytecodeOperand ConstInt(long value, BytecodeType type)
    {
        if (!Live)
        {
            return default;
        }

        var instruction = new BytecodeInstruction
        {
            Op = type.IsFloat ? Op.ConstFloat : Op.ConstInt,
            Type = type,
            Span = _span,
            IntConstant = value,
            FloatConstant = value,
            Result = _function!.NextRegister(),
        };

        _block!.Instructions.Add(instruction);
        return BytecodeOperand.Register(instruction.Result);
    }

    /// <summary>Appends a call, as an invoke when there is somewhere to unwind to.</summary>
    /// <param name="op">Which dispatch.</param>
    /// <param name="type">What it returns.</param>
    /// <param name="method">Which method.</param>
    /// <param name="operands">The receiver, then the arguments.</param>
    /// <returns>The register holding the result, or nothing.</returns>
    /// <remarks>
    /// Outside a <c>try</c> a call is a call. Inside one it is an invoke, and the two edges it carries
    /// are what make the handler reachable in the graph — which is the point of doing this rather
    /// than keeping a table of protected byte ranges on the side. Keeping the decision in one place
    /// is what stops half the call sites from forgetting the edge.
    /// </remarks>
    public BytecodeOperand EmitCall(
        Op op, BytecodeType type, Symbol? method, params BytecodeOperand[] operands)
    {
        if (!Live)
        {
            return default;
        }

        if (_unwindTargets.Count == 0)
        {
            if (type.IsVoid)
            {
                EmitVoid(op, type, method, operands);
                return default;
            }

            return EmitSymbol(op, type, method, operands);
        }

        BytecodeBlock continueBlock = NewBlock("cont");
        var instruction = new BytecodeInstruction
        {
            Op = Op.Invoke,
            Type = type,
            Symbol = method,
            Span = _span,
            Dispatches = op is Op.CallVirt or Op.CallIface,
        };

        instruction.Operands.AddRange(operands);
        instruction.Operands.Add(BytecodeOperand.ForBlock(continueBlock));
        instruction.Operands.Add(BytecodeOperand.ForBlock(_unwindTargets[^1]));

        if (!type.IsVoid)
        {
            instruction.Result = _function!.NextRegister();
        }

        _block!.Instructions.Add(instruction);
        _block = continueBlock;

        return type.IsVoid ? default : BytecodeOperand.Register(instruction.Result);
    }

    /// <summary>Which call opcode a method needs.</summary>
    /// <param name="method">The method.</param>
    /// <returns>The dispatch.</returns>
    /// <remarks>
    /// <para>
    /// An <c>override</c> IS virtual. Asking only about <c>virtual</c> calls every override in the
    /// language directly, on the static type of the receiver — three classes deep, a variable typed
    /// as the middle one holding the derived one runs the middle one's method. That is not an
    /// optimisation being too eager; it is polymorphism not happening.
    /// </para>
    /// <para>
    /// The one exception is a <c>final</c> type: nothing can derive from it, so a receiver of that
    /// static type is exactly that type and the target is already known. That is the only
    /// devirtualisation sound without knowing the whole program — and a whole-program assumption is
    /// one a language with loadable libraries does not get to make.
    /// </para>
    /// </remarks>
    public static Op DispatchOpFor(MethodSymbol? method)
    {
        if (method is null)
        {
            return Op.Call;
        }

        var owner = method.Container as TypeSymbol;

        // An interface member carries no `virtual` modifier because there is nothing else it could be.
        if (owner is { AggregateKind: AggregateKind.Interface })
        {
            return Op.CallIface;
        }

        const Modifier replaceable = Modifier.Virtual | Modifier.Abstract | Modifier.Override;
        if ((method.Modifiers & replaceable) == 0)
        {
            return Op.Call;
        }

        return owner is not null && (owner.Modifiers & Modifier.Final) != 0 ? Op.Call : Op.CallVirt;
    }

    /// <summary>The address of a location.</summary>
    /// <param name="place">The location.</param>
    /// <returns>The register holding its address, or nothing when it has none.</returns>
    public BytecodeOperand AddressOf(Place place) => place.Kind switch
    {
        // Already an address — a slot IS where the value lives.
        PlaceKind.Slot => place.Base,
        PlaceKind.Field => EmitSymbol(Op.FieldAddr, BytecodeType.Pointer, place.Field, place.Base),
        PlaceKind.Static => EmitSymbol(Op.StaticAddr, BytecodeType.Pointer, place.Field),
        PlaceKind.Element => Emit(Op.ArrayAddr, BytecodeType.Pointer, place.Base, place.Index),

        // An indexer is a pair of calls, so there is no address to hand out. Taking a reference
        // through one is refused in the binder rather than silently passing a copy.
        _ => default,
    };

    /// <summary>Reads from a location.</summary>
    /// <param name="place">The location.</param>
    /// <param name="declared">The type it holds, before substitution.</param>
    /// <returns>The register holding the value.</returns>
    /// <remarks>
    /// A struct reads like anything else: what comes out is the struct, not the place it sits in.
    /// Handing back the address instead — which is what a runtime that lays structs out as bytes
    /// wants — gives the next field access a pointer to a slot rather than something with fields,
    /// and it reads through nothing. Value semantics are preserved by the <em>store</em>, which
    /// copies; that is the one operation they need.
    /// </remarks>
    public BytecodeOperand LoadFrom(Place place, ASLType? declared)
    {
        ASLType? type = declared is null || _substitute is null ? declared : _substitute(declared);
        BytecodeType loaded = BytecodeType.Of(type);
        return place.Kind switch
        {
            PlaceKind.Slot => Emit(Op.Load, loaded, place.Base),
            PlaceKind.Field => EmitSymbol(Op.FieldLoad, loaded, place.Field, place.Base),
            PlaceKind.Static => EmitSymbol(Op.StaticLoad, loaded, place.Field),
            PlaceKind.Element => Emit(Op.ArrayLoad, loaded, place.Base, place.Index),
            PlaceKind.Indexer =>
                EmitCall(DispatchOpFor(place.Getter), loaded, place.Getter, [place.Base, place.Index, .. place.MoreIndices]),
            PlaceKind.Property => place.HasBase
                ? EmitCall(DispatchOpFor(place.Getter), loaded, place.Getter, place.Base)
                : EmitCall(DispatchOpFor(place.Getter), loaded, place.Getter),
            _ => default,
        };
    }

    /// <summary>Writes to a location.</summary>
    /// <param name="place">The location.</param>
    /// <param name="value">What to put there.</param>
    /// <param name="declared">The type it holds, before substitution.</param>
    /// <remarks>
    /// One implementation, because a store that forgets the write barrier on a field is not a bug
    /// that shows up in a test — it shows up as an object the collector frees while something still
    /// points at it.
    /// </remarks>
    public void StoreTo(Place place, BytecodeOperand value, ASLType? declared)
    {
        ASLType? type = declared is null || _substitute is null ? declared : _substitute(declared);

        // Assigning a struct copies its bytes into the destination. That is the whole of value
        // semantics, and it is why nothing else needs a defensive clone.
        //
        // Except where there is no destination to copy into. A property and an indexer are a pair of
        // calls, not a place — `h.At = v` is `h.At(v)` — so the struct goes across as the argument
        // and the setter decides where it lands. Copying into the address of a property meant
        // copying into nothing, which is what it said.
        if (Layout.StructOf(type) is { } structType
            && place.Kind is not (PlaceKind.Property or PlaceKind.Indexer))
        {
            BytecodeInstruction? copy = EmitVoid(
                Op.StructStore, BytecodeType.Of(type), structType, AddressOf(place), value);

            // How many bytes to copy, decided here. Asking the type at run time is a layout lookup
            // per assignment, and a struct assignment is the one thing value semantics does most.
            if (copy is not null)
            {
                copy.IntConstant = Layout.Of(structType).Size;
            }

            return;
        }

        BytecodeType stored = BytecodeType.Of(type);
        switch (place.Kind)
        {
            case PlaceKind.Slot:
                EmitVoid(Op.Store, stored, null, value, place.Base);
                return;

            // A field and an array element have stores of their own rather than an address plus a
            // generic store, because the write barrier attaches to those two and to nothing else.
            case PlaceKind.Field:
                EmitVoid(Op.FieldStore, stored, place.Field, place.Base, value);
                return;

            case PlaceKind.Static:
                EmitVoid(Op.StaticStore, stored, place.Field, value);
                return;

            case PlaceKind.Element:
                EmitVoid(Op.ArrayStore, stored, null, place.Base, place.Index, value);
                return;

            case PlaceKind.Indexer:
                // The SET operator, and it takes the index: `g[i] = v` is `g.operator[]=(i, v)`.
                // Passing the get operator with no index calls the wrong method with the wrong
                // arguments, and the assignment stores nothing at all.
                if (place.Setter is not null)
                {
                    EmitCall(
                        DispatchOpFor(place.Setter),
                        BytecodeType.Void,
                        place.Setter,
                        [place.Base, place.Index, .. place.MoreIndices, value]);
                }

                return;

            case PlaceKind.Property:
                if (place.Setter is null)
                {
                    return;
                }

                if (place.HasBase)
                {
                    EmitCall(
                        DispatchOpFor(place.Setter), BytecodeType.Void, place.Setter, place.Base, value);
                }
                else
                {
                    EmitCall(DispatchOpFor(place.Setter), BytecodeType.Void, place.Setter, value);
                }

                return;

            default:
                return;
        }
    }
}
