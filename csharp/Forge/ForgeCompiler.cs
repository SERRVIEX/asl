#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Lowers a function's bytecode into Forge's instructions.</summary>
/// <remarks>
/// <para>
/// The bytecode is decoded once, here, instead of every time an instruction runs: each operand becomes
/// the frame word it lives in, each opcode the handler for exactly its operation and the width its
/// result is stored at, and each branch target a pointer. What is left for the run is a call per
/// instruction and the arithmetic.
/// </para>
/// <para>
/// So far it takes numbers, locals and branches: the integer and real arithmetic, comparisons,
/// conversions, constants, loads and stores to locals, branches and returns. A function using anything
/// else is not lowered (null, and the reason) and stays with the interpreter.
/// </para>
/// </remarks>
public static unsafe class ForgeCompiler
{
    /// <summary>Lowers a function, or says why it cannot be.</summary>
    /// <param name="function">The function.</param>
    /// <param name="reason">Why not, when it is not lowered.</param>
    /// <returns>The lowered function, or null.</returns>
    public static ForgeFunction? Compile(BytecodeFunction function, out string? reason)
    {
        ArgumentNullException.ThrowIfNull(function);
        var module = new ForgeModule(null);
        ForgeFunction? lowered = module.Compile(function, out reason);
        if (lowered is null)
        {
            module.Dispose();
            return null;
        }

        lowered.OwnsModule = true;
        return lowered;
    }

    /// <summary>Lowers one function into its descriptor (ForgeModule.Prepare).</summary>
    internal static bool Lower(
        BytecodeFunction function, ForgeModule module, ForgeCallee* callee, out string? reason, out int count, out string listing)
        => new Lowering(function, module, callee).Run(out reason, out count, out listing);

    private sealed class Lowering(BytecodeFunction function, ForgeModule module, ForgeCallee* self)
    {
        // Marks a result nobody reads, until the frame's size is known
        private const int Discard = -2;

        private readonly List<Pending> _code = [];
        private readonly Dictionary<int, int> _registerReads = [];
        // The bytecode type of each register (from the instruction that writes it) and local (its alloca)
        private readonly Dictionary<int, BytecodeType> _registerTypes = [];
        private readonly Dictionary<int, BytecodeType> _slotTypes = [];
        // The instruction that writes each register, and the parameters that are addresses (ref, out,
        // a struct method's self): what an address is, as opposed to an object
        private readonly Dictionary<int, Op> _registerOps = [];
        private readonly HashSet<int> _addressParameters = [];
        private readonly Dictionary<string, ulong> _strings = [];
        private readonly Dictionary<int, int> _slotReads = [];
        // Where each register and local is read: (block, instruction)
        private readonly Dictionary<(OperandKind Kind, int Index), HashSet<(BytecodeBlock, int)>> _readSites = [];
        // The blocks that jump to each block
        private readonly Dictionary<BytecodeBlock, HashSet<BytecodeBlock>> _predecessors = [];
        private BytecodeBlock? _next;
        private BytecodeBlock? _current;
        private readonly Dictionary<BytecodeBlock, int> _blockStart = [];
        private readonly Dictionary<int, int> _slotOfRegister = [];

        // Locals that only ever hold their parameter: read straight from the parameter's word, no copy
        private readonly Dictionary<int, int> _parameterSlots = [];

        // Struct locals kept in the frame rather than on the heap: by slot, where their block starts, how
        // many fields, their class, and whether anything takes their address (rather than only reading
        // and writing their fields)
        private readonly Dictionary<int, (int Base, int Fields, TypeSymbol Type, bool Addressed)> _frameStructs = [];

        // Registers holding a call's struct result
        private readonly HashSet<int> _structResults = [];

        // The registers a struct's `new` (its zero value) is made in only to be copied into a struct kept in the
        // frame: nothing is made, the kept one's fields are zeroed. By register, the slot it is copied into
        private readonly Dictionary<int, int> _zeroNews = [];

        // Registers a kept struct was read into whole (its address), by register: its slot
        private readonly Dictionary<int, int> _loadedStructs = [];
        private readonly Dictionary<ulong, int> _constantIndex = [];
        private readonly List<ulong> _constants = [];
        private ForgeStringJoins? _joins;
        private int _slotsAt;
        private int[] _slotWords = [];
        private int _registersAt;
        private int[] _registerWords = [];
        private int _constantsAt;

        // How many constants there were when the instruction being lowered began: one its own operands
        // added and that it then carries itself (Carry) is taken back, so no frame copies it in
        private int _constantsBefore;
        private string? _failure;

        public bool Run(out string? reason, out int count, out string listing)
        {
            count = 0;
            listing = string.Empty;
            foreach (BytecodeType type in function.ParameterTypes)
            {
                if (!type.IsNumeric && type.Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct))
                {
                    reason = $"a parameter of type {type.Kind}";
                    return false;
                }
            }

            if (function.Symbol is { } method)
            {
                bool receiver = method.Container is TypeSymbol && !method.IsStatic;
                if (receiver && method.Container is TypeSymbol { AggregateKind: AggregateKind.Struct })
                {
                    _addressParameters.Add(0);
                }

                for (int i = 0; i < method.Parameters.Count; i++)
                {
                    if (method.Parameters[i].Mode != ParameterMode.Value)
                    {
                        _addressParameters.Add((receiver ? 1 : 0) + i);
                    }
                }
            }

            if (!function.ReturnType.IsNumeric
                && function.ReturnType.Kind is not (BytecodeTypeKind.Void or BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct))
            {
                reason = $"returns {function.ReturnType.Kind}";
                return false;
            }

            // Locals: the allocas at the top of the entry block, numbered in order, as the interpreter
            // numbers them; their registers are addresses, used only by loads and stores.
            int slots = 0;
            if (function.Blocks.Count > 0)
            {
                foreach (BytecodeInstruction instruction in CodeOf(function.Blocks[0]))
                {
                    if (instruction.Op != Op.Alloca)
                    {
                        break;
                    }

                    if (instruction.HasResult)
                    {
                        _slotOfRegister[instruction.Result] = slots;
                    }

                    slots += (int)Math.Max(instruction.IntConstant, 1);
                }
            }

            slots = Math.Max(slots, function.SlotLimit);
            _slotsAt = ForgeStack.FirstParameter + function.ParameterTypes.Count;
            slots = AllocateSlots(slots, out bool hasConcat);
            if (hasConcat) _joins = new ForgeStringJoins(function);
            int blocks = FindFrameStructs(_slotsAt + slots);
            _registersAt = _slotsAt + slots + blocks;

            CountReads();
            _registerWords = ForgeRegisters.Allocate(function, _registerTypes, out int registerWords, _joins);
            _constantsAt = _registersAt + registerWords;
            FindParameterSlots();
            for (int b = 0; b < function.Blocks.Count; b++)
            {
                BytecodeBlock block = function.Blocks[b];
                _blockStart[block] = _code.Count;
                _current = block;
                _next = b + 1 < function.Blocks.Count ? function.Blocks[b + 1] : null;
                BytecodeInstruction[] code = CodeOf(block);

                bool entryAllocas = b == 0;
                for (int i = 0; i < code.Length; i++)
                {
                    BytecodeInstruction ip = code[i];
                    _constantsBefore = _constants.Count;
                    if (ip.Op != Op.Alloca && Fuse(code, i) is int used and > 0)
                    {
                        entryAllocas = false;
                        i += used - 1;
                        continue;
                    }

                    if (ip.Op == Op.Alloca)
                    {
                        if (!entryAllocas)
                        {
                            reason = "a local reserved after the start";
                            return false;
                        }

                        // A struct local starts as a new struct, as the interpreter's alloca makes one
                        if (ip.Type.Kind == BytecodeTypeKind.Struct && _slotOfRegister.TryGetValue(ip.Result, out int structSlot))
                        {
                            if (ip.Type.Aggregate is not { } structType)
                            {
                                reason = "a struct local of no type";
                                return false;
                            }

                            RuntimeLayout structLayout = RuntimeLayout.Of(structType);
                            if (_frameStructs.TryGetValue(structSlot, out var held))
                            {
                                // Kept in the frame: no allocation, its fields frame words
                                Emit(
                                    held.Addressed ? &ForgeStructs.FrameStruct : &ForgeStructs.FrameStructLocal,
                                    FrameSlot(structSlot),
                                    held.Fields,
                                    held.Base,
                                    d: module.TypeId(structType));
                            }
                            else
                            {
                                Emit(
                                    structLayout.HasStructFields ? &ForgeStructs.NewDeep : &ForgeOps.NewObject,
                                    FrameSlot(structSlot),
                                    0,
                                    1 + structLayout.Shapes.Length,
                                    d: module.TypeId(structType));
                            }
                        }

                        continue;
                    }

                    entryAllocas = false;
                    int first = _code.Count;
                    if (!Lower(ip))
                    {
                        reason = _failure ?? ip.Op.ToString();
                        return false;
                    }

                    // Inside a try: what this instruction faults with goes to the try's catch
                    if (ip.Unwind is { } landing && ip.Op != Op.Invoke)
                    {
                        for (int k = first; k < _code.Count; k++)
                        {
                            Pending made = _code[k];
                            if (made.Taken is null && made.NotTaken is null && made.Cases is null)
                            {
                                made.NotTaken = landing;
                                _code[k] = made;
                            }
                        }
                    }
                }

                // A block that runs off its end falls into the next one, which is the next in memory
                if ((code.Length == 0 || !Terminates(code[^1].Op)) && b + 1 == function.Blocks.Count)
                {
                    Emit(&ForgeOps.ReturnNothing, 0, 0, 0);
                }
            }

            int discard = _constantsAt + _constants.Count;
            int frameWords = discard + 1;
            for (int i = 0; i < _code.Count; i++)
            {
                Pending p = _code[i];
                if (p.Instruction.A == Discard)
                {
                    p.Instruction.A = discard;
                    _code[i] = p;
                }
            }

            bool hasTicks = false;
            // A jump to a test runs the test itself: one dispatch fewer at the bottom of every loop
            for (int i = 0; i < _code.Count; i++)
            {
                Pending p = _code[i];
                if (p.Name == "&ForgeOps.Tick") hasTicks = true;
                if (p.Name == "&ForgeOps.Jump" && p.Taken is not null && _blockStart[p.Taken] < _code.Count)
                {
                    // Only an instruction that never falls through to the next one can be copied away
                    // from it: a two-way branch, a switch, an invoke (which goes on to its own block).
                    // One that only carries a catch (NotTaken) goes on to whatever follows it.
                    Pending target = _code[_blockStart[p.Taken]];
                    if ((target.Taken is not null && target.NotTaken is not null) || target.Cases is not null)
                    {
                        _code[i] = target;
                    }
                }
            }

            if (hasTicks) FuseTicks();

            var native = (ForgeInstruction*)module.Allocate(Math.Max(_code.Count, 1) * sizeof(ForgeInstruction));
            for (int i = 0; i < _code.Count; i++)
            {
                native[i] = _code[i].Instruction;
                ref ForgeInstruction instruction = ref native[i];
                instruction.Taken = _code[i].Taken is { } taken ? native + _blockStart[taken] : null;
                instruction.NotTaken = _code[i].NotTaken is { } notTaken ? native + _blockStart[notTaken] : null;
                if (_code[i].Cases is { } cases && _code[i].CaseTargets is { } targets)
                {
                    instruction.Table = SwitchTable(native, cases, targets, instruction.NotTaken);
                }

                if (_code[i].Site != null)
                {
                    _code[i].Site->CallerFrameWords = frameWords;
                    instruction.Table = (long*)_code[i].Site;
                }
            }

            // The listing only when something will read it (a tool, a test): kept for every function of
            // every script otherwise, it was most of what a running script held
            var text = new System.Text.StringBuilder();
            for (int i = 0; module.KeepListings && i < _code.Count; i++)
            {
                Pending p = _code[i];
                text.Append(i.ToString("D3", System.Globalization.CultureInfo.InvariantCulture)).Append("  ")
                    .Append(p.Name.Replace("&ForgeOps.", string.Empty, StringComparison.Ordinal))
                    .Append(System.Globalization.CultureInfo.InvariantCulture, $"  a={p.Instruction.A} b={p.Instruction.B} c={p.Instruction.C}");
                if (p.Taken is not null)
                {
                    text.Append(System.Globalization.CultureInfo.InvariantCulture, $"  -> {_blockStart[p.Taken]:D3}");
                }

                if (p.NotTaken is not null)
                {
                    text.Append(System.Globalization.CultureInfo.InvariantCulture, $" / {_blockStart[p.NotTaken]:D3}");
                }

                text.AppendLine();
            }

            // The descriptor calls read: filled last, so a call into it while it was being lowered
            // (recursion) finds it complete by the time anything runs
            var constants = (ulong*)module.Allocate(Math.Max(_constants.Count, 1) * sizeof(ulong));
            for (int i = 0; i < _constants.Count; i++)
            {
                constants[i] = _constants[i];
            }

            // The words that hold references: the parameters, locals and registers typed as one
            // Word 1 (an exception thrown out) and the caught exception's word are references in every frame
            var references = new SortedSet<int> { 1, ForgeStack.ExceptionWord };
            for (int i = 0; i < function.ParameterTypes.Count; i++)
            {
                if (function.ParameterTypes[i].Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct
                    && !_addressParameters.Contains(i))
                {
                    references.Add(ForgeStack.FirstParameter + i);
                }
            }

            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    if (ip.Op == Op.Alloca)
                    {
                        // (A parameter's own local is the parameter's word, already one)
                        if (ip.Type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct && _slotOfRegister.TryGetValue(ip.Result, out int slot)
                            && !_parameterSlots.ContainsKey(slot))
                        {
                            references.Add(FrameSlot(slot));
                        }
                    }
                    else if (ip.HasResult && ResultType(ip).Kind == BytecodeTypeKind.Ptr)
                    {
                        references.Add(ip.ResultIsSlot ? FrameSlot(ip.Result) : RegisterWord(ip.Result));
                    }
                }
            }

            // A struct kept in the frame: its reference fields are this frame's reference words, and so are the structs
            // inside it (each its own object on the heap, as an object's are followed)
            foreach (var kept in _frameStructs.Values)
            {
                RuntimeLayout layout = RuntimeLayout.Of(kept.Type);
                for (int k = 0; k < layout.References.Length; k++)
                {
                    if (layout.References[k] || layout.StructFields[k] is not null)
                    {
                        references.Add(kept.Base + 1 + k);
                    }
                }
            }

            var referenceWords = (int*)module.Allocate(Math.Max(references.Count, 1) * sizeof(int));
            int at = 0;
            int clearedFrom = references.Count;
            foreach (int word in references)
            {
                if (word >= _slotsAt && clearedFrom == references.Count)
                {
                    clearedFrom = at;
                }

                referenceWords[at++] = word;
            }

            self->Module = module.Id;
            self->Owner = module.Owner;
            self->Returns = function.ReturnType.Kind switch
            {
                BytecodeTypeKind.Void => ForgeCallee.ReturnsNothing,
                BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct => ForgeCallee.ReturnsReference,
                BytecodeTypeKind.F32 or BytecodeTypeKind.F64 => ForgeCallee.ReturnsReal,
                _ => ForgeCallee.ReturnsNumber,
            };
            self->ReferenceWords = referenceWords;
            self->ReferenceCount = references.Count;
            self->ClearedReferencesFrom = clearedFrom;
            self->Code = native;
            self->Constants = constants;
            self->ConstantCount = _constants.Count;
            self->ConstantsAt = _constantsAt;
            self->FrameWords = frameWords;
            self->Parameters = function.ParameterTypes.Count;
            self->LocalsAt = _slotsAt;
            self->Locals = slots;

            if (module.KeepListings)
            {
                text.Append("references:");
                foreach (int word in references)
                {
                    text.Append(' ').Append(word);
                }

                text.AppendLine();
            }
            reason = null;
            count = _code.Count;
            listing = text.ToString();
            return true;
        }

        // Fuse only within a block. No target can enter between the tick and its branch.
        // Compact in emission order while targets are still symbolic, before patching pointers.
        private void FuseTicks()
        {
            int read = 0, write = 0;
            for (int b = 0; b < function.Blocks.Count; b++)
            {
                int end = b + 1 < function.Blocks.Count ? _blockStart[function.Blocks[b + 1]] : _code.Count;
                if (read != write) _blockStart[function.Blocks[b]] = write;
                while (read < end)
                {
                    Pending current = _code[read];
                    if (current.Name == "&ForgeOps.Tick" && read + 1 < end)
                    {
                        Pending branch = _code[read + 1];
                        nint ticking = ForgeTicking.Of((nint)branch.Instruction.Handler);
                        if (ticking != 0 && branch.Site == null && branch.Cases is null)
                        {
                            branch.Instruction.Handler = (delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)ticking;
                            branch.Name = "tick " + branch.Name;
                            current = branch;
                            read++;
                        }
                    }

                    if (write != read) _code[write] = current;
                    write++;
                    read++;
                }
            }
            _code.RemoveRange(write, _code.Count - write);
        }

        // The distance between sorted long keys can exceed long.MaxValue. Only narrow
        // after proving the dense table fits. Zero selects the sparse representation.
        private static int DenseSwitchRange(long[] cases)
        {
            Int128 distance = (Int128)cases[^1] - cases[0];
            return distance < Math.Clamp(cases.Length * 3L, 16, 4096) ? (int)distance + 1 : 0;
        }

        // A switch's table, dense (a target per value from the lowest case) when the cases are close
        // together, else the cases sorted with their targets — as SwitchDense and SwitchSparse read them
        private long* SwitchTable(ForgeInstruction* native, long[] cases, BytecodeBlock[] targets, ForgeInstruction* otherwise)
        {
            long lowest = cases[0];
            int range = DenseSwitchRange(cases);
            long* table;
            if (range != 0)
            {
                table = (long*)module.Allocate((2 + range) * sizeof(long));
                table[0] = lowest;
                table[1] = range;
                for (long v = 0; v < range; v++)
                {
                    table[2 + v] = (long)otherwise;
                }

                for (int k = 0; k < cases.Length; k++)
                {
                    table[2 + (cases[k] - lowest)] = (long)(native + _blockStart[targets[k]]);
                }
            }
            else
            {
                table = (long*)module.Allocate((1 + (cases.Length * 2)) * sizeof(long));
                table[0] = cases.Length;
                for (int k = 0; k < cases.Length; k++)
                {
                    table[1 + (k * 2)] = cases[k];
                    table[2 + (k * 2)] = (long)(native + _blockStart[targets[k]]);
                }
            }

            return table;
        }

        private BytecodeInstruction[] CodeOf(BytecodeBlock block)
        {
            if (block is { Code.Length: 0, Instructions.Count: > 0 })
            {
                block.Freeze();
            }

            return _joins?.CodeOf(block) ?? block.Code;
        }

        private static bool Terminates(Op op)
            => op is Op.Br or Op.Ret or Op.BrIf or Op.Switch or Op.Throw or Op.ThrowTo or Op.Resume or Op.Invoke
                or Op.BrLt or Op.BrLe or Op.BrGt or Op.BrGe or Op.BrEq or Op.BrNe
                or Op.BrLtReal or Op.BrLeReal or Op.BrGtReal or Op.BrGeReal or Op.BrEqReal or Op.BrNeReal;

        private void Emit(
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, int a, int b, int c,
            BytecodeBlock? taken = null, BytecodeBlock? notTaken = null,
            [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(handler))] string name = "", int d = 0)
        {
            // A branch back to a block already lowered closes a loop: a tick of the script's time first,
            // so a loop that never ends is one the time limit and the host's cancel can stop
            if ((taken is not null && _blockStart.ContainsKey(taken)) || (notTaken is not null && _blockStart.ContainsKey(notTaken)))
            {
                _code.Add(new Pending
                {
                    Name = "&ForgeOps.Tick",
                    Instruction = new ForgeInstruction { Handler = &ForgeOps.Tick },
                });
            }

            _code.Add(new Pending
            {
                Name = name,
                Instruction = new ForgeInstruction { Handler = handler, A = a, B = b, C = c, D = d },
                Taken = taken,
                NotTaken = notTaken,
            });
        }

        // The form of a handler that carries its second operand itself, when that operand is a constant:
        // the integer in D (one that fits), a real's bits in Table. The frame word the operand was given is
        // taken back when this instruction's own read added it, so no frame copies it in at each call
        private bool Carry(ref delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, BytecodeOperand[] args,
            int a0, int a1, out long bits)
        {
            bits = 0;
            if (args.Length < 2 || a0 == a1 || ForgeCarrying.Of((nint)handler) is not (nint carrying and not 0, bool real))
            {
                return false;
            }

            BytecodeOperand operand = args[1];
            if (operand.Kind != (real ? OperandKind.ImmediateReal : OperandKind.Immediate)
                || (!real && operand.Constant is < int.MinValue or > int.MaxValue))
            {
                return false;
            }

            bits = operand.Constant;
            handler = (delegate*<ForgeInstruction*, ulong*, ForgeInstruction*>)carrying;
            if (_constants.Count > _constantsBefore && a1 == _constantsAt + _constants.Count - 1)
            {
                _constantIndex.Remove(_constants[^1]);
                _constants.RemoveAt(_constants.Count - 1);
            }

            return true;
        }

        private void EmitCarrying(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, int a, int b, long bits,
            BytecodeBlock? taken, BytecodeBlock? notTaken, string name)
        {
            bool real = ForgeCarrying.IsReal((nint)handler);
            Emit(handler, a, b, 0, taken, notTaken, name + " carried", d: real ? 0 : (int)bits);
            if (real)
            {
                Pending made = _code[^1];
                made.Instruction.Table = (long*)bits;
                _code[^1] = made;
            }
        }

        // An arithmetic or compare instruction's name in a listing: the bytecode's
        private static string NameOf(BytecodeInstruction ip) => ip.Op.ToString();

        private int Constant(ulong bits)
        {
            if (!_constantIndex.TryGetValue(bits, out int index))
            {
                index = _constants.Count;
                _constants.Add(bits);
                _constantIndex[bits] = index;
            }

            return _constantsAt + index;
        }

        // The frame word an operand is read from, or -1 when it is not one the core reads
        private int Word(in BytecodeOperand operand) => operand.Kind switch
        {
            OperandKind.Register => RegisterWord(operand.Index),
            OperandKind.Parameter => ForgeStack.FirstParameter + operand.Index,
            OperandKind.Slot => SlotWord(operand.Index),
            OperandKind.Immediate or OperandKind.ImmediateReal => Constant((ulong)operand.Constant),
            _ => -1,
        };

        private int RegisterWord(int register) => _registersAt + _registerWords[register];

        // Where an instruction's result goes, and the width it is stored at there
        private int Destination(BytecodeInstruction ip, out int width, out bool isFloat)
        {
            width = 8;
            isFloat = false;
            if (!ip.HasResult)
            {
                return Discard;
            }

            if (ip.ResultIsSlot)
            {
                width = ip.ResultSlotWidth == 0 ? 8 : ip.ResultSlotWidth;
                isFloat = ip.ResultSlotIsFloat;
                return FrameSlot(ip.Result);
            }

            // A register holds an int as an int and a float as a float: 2147483647 + 1 is -2147483648
            // there too, and every float operation rounds to float; what is passed on as an
            // argument is already the value its parameter would hold. Only arithmetic and conversions
            // can make one that does not fit (a load, a constant, a call's result fits already), and
            // only theirs is typed by what they make: a comparison or a StringOf is typed by its operand
            if (!MakesItsType(ip.Op))
            {
                return RegisterWord(ip.Result);
            }

            width = ip.Type.Kind switch
            {
                BytecodeTypeKind.I32 or BytecodeTypeKind.F32 => 4,
                BytecodeTypeKind.I8 => 1,
                _ => 8,
            };
            isFloat = ip.Type.Kind == BytecodeTypeKind.F32;
            return RegisterWord(ip.Result);
        }

        private static bool MakesItsType(Op op) => op is Op.Add or Op.Sub or Op.Mul or Op.Div or Op.Rem or Op.Neg
            or Op.And or Op.Or or Op.Xor or Op.Shl or Op.Shr or Op.Ushr or Op.Not or Op.AddReal or Op.SubReal
            or Op.MulReal or Op.DivReal or Op.RemReal or Op.NegReal or Op.Conv;

        private bool Fail(string why)
        {
            _failure = why;
            return false;
        }

        private bool Lower(BytecodeInstruction ip)
        {
            // A local's address used as a value (passed as ref or out): made into its register first
            for (int k = 0; k < ip.Args.Length; k++)
            {
                BytecodeOperand operand = ip.Args[k];
                if (operand.Kind == OperandKind.Register && _slotOfRegister.TryGetValue(operand.Index, out int addressed)
                    && !(ip.Op == Op.Load && k == 0) && !(ip.Op == Op.Store && k == 1) && !(ip.Op == Op.StructStore && k == 0))
                {
                    Emit(&ForgeStructs.AddressOfSlot, RegisterWord(operand.Index), 0, FrameSlot(addressed));
                }
            }

            BytecodeOperand[] args = ip.Args;
            int a0 = args.Length > 0 ? Word(args[0]) : -1;
            int a1 = args.Length > 1 ? Word(args[1]) : -1;

            switch (ip.Op)
            {
                case Op.ConstInt or Op.ConstBool:
                    return Unary(ip, Constant((ulong)ip.IntConstant), real: false, negate: false);
                case Op.ConstFloat:
                    return Unary(ip, Constant((ulong)BitConverter.DoubleToInt64Bits(ip.FloatConstant)), real: true, negate: false);

                case Op.Store:
                    {
                        if (args.Length < 2 || a0 < 0)
                        {
                            return Fail("a store with nothing to store");
                        }

                        if (args[1].Kind != OperandKind.Register || !_slotOfRegister.TryGetValue(args[1].Index, out int slot))
                        {
                            return StoreThrough(ip, a0, Word(args[1]));
                        }

                        // A parameter's own local: it is the parameter's word already
                        if (_parameterSlots.ContainsKey(slot))
                        {
                            return true;
                        }

                        // A reference kept in a local: the word as it is
                        if (ip.Type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct)
                        {
                            Emit(&ForgeOps.Copy<Whole>, FrameSlot(slot), a0, 0);
                            return true;
                        }

                        if (!ip.Type.IsNumeric)
                        {
                            return Fail($"a store of {ip.Type.Kind}");
                        }

                        FieldShape shape = Widths.ShapeOf(ip.Type);
                        int width = shape.Width;
                        bool isFloat = shape.IsFloat;
                        if (ip.Type.IsFloat)
                        {
                            Emit(FitCopyReal(width, isFloat), FrameSlot(slot), a0, 0);
                        }
                        else
                        {
                            Emit(FitCopy(width), FrameSlot(slot), a0, 0);
                        }

                        return true;
                    }

                case Op.Load:
                    {
                        if (args.Length < 1)
                        {
                            return Fail("a load of nothing");
                        }

                        if (args[0].Kind != OperandKind.Register || !_slotOfRegister.TryGetValue(args[0].Index, out int slot))
                        {
                            return LoadThrough(ip, Word(args[0]));
                        }

                        return Unary(ip, SlotWord(slot), ip.Type.IsFloat, negate: false);
                    }

                case Op.ConstNull:
                    return Unary(ip, Constant(0), real: false, negate: false);

                case Op.ConstString:
                    return Unary(ip, Text(ip.TextConstant), real: false, negate: false);

                case Op.DynamicGet:
                    if (!Strings(&ForgeDynamic.Get, ip, a0, 0)) return false;
                    NameDynamic(ip);
                    return true;

                case Op.DynamicSet:
                    if (a0 < 0 || a1 < 0) return false;
                    Emit(&ForgeDynamic.Set, 0, a0, a1);
                    NameDynamic(ip);
                    return true;

                case Op.DynamicBinary:
                    return Strings(&ForgeDynamic.Binary, ip, a0, a1, (int)ip.IntConstant);

                case Op.DynamicCall:
                    if (!Strings(&ForgeDynamicCalls.Call, ip, a0, a1)) return false;
                    NameDynamic(ip);
                    return true;

                case Op.DynamicInvoke:
                    if (!Strings(&ForgeDynamicCalls.Invoke, ip, a0, a1)) return false;
                    NameDynamic(ip);
                    return true;

                case Op.IteratorClose:
                    if (a0 < 0) return false;
                    Emit(&ForgeDynamicCalls.CloseIterator, 0, a0, 0);
                    return true;

                case Op.DynamicIndexGet:
                    return Strings(&ForgeDynamic.Item, ip, a0, a1);

                case Op.ObjectSpread:
                    return Strings(&ForgeDynamic.Spread, ip, a0, 0);

                case Op.DynamicTruthy:
                    return Strings(&ForgeDynamic.Truthy, ip, a0, 0);

                case Op.DynamicIndexSet:
                    {
                        int a2 = ip.Args.Length > 2 ? Word(ip.Args[2]) : -1;
                        if (a0 < 0 || a1 < 0 || a2 < 0) return false;
                        Emit(&ForgeDynamic.SetItem, 0, a0, a1, d: a2);
                        return true;
                    }

                case Op.TypeHandle:
                    {
                        ulong* handle = ForgeHandles.For(module.Id, ip.TextConstant ?? string.Empty);
                        if (handle == null)
                        {
                            return Fail("a type handle with no Type class");
                        }

                        Emit(&ForgeOps.Copy<Whole>, Destination(ip, out _, out _), Constant((ulong)handle), 0);
                        return true;
                    }

                case Op.Unreachable:
                    Emit(&ForgeOps.Unreachable, 0, 0, 0);
                    return true;

                case Op.StringConcat:
                    return _joins != null && _joins.TryGetIntegers(ip, out uint integers)
                        ? ConcatMany(ip, integers)
                        : Strings(&ForgeStringOps.Concat, ip, a0, a1);
                case Op.StrEq: return Strings(&ForgeStringOps.Equal, ip, a0, a1);
                case Op.StrNe: return Strings(&ForgeStringOps.NotEqual, ip, a0, a1);
                case Op.DelegateEq: return Strings(&ForgeOps.DelegateEqual, ip, a0, a1);
                case Op.DelegateNe: return Strings(&ForgeOps.DelegateNotEqual, ip, a0, a1);
                case Op.StringLen: return Strings(&ForgeStringOps.Length, ip, a0, 0);
                case Op.StringIndex: return Strings(&ForgeStringOps.Index, ip, a0, a1);
                case Op.StringToChars: return Strings(&ForgeStringOps.ToChars, ip, a0, 0);
                case Op.CharsToString: return Strings(&ForgeStringOps.FromChars, ip, a0, 0);
                case Op.StringOf: return TextOfValue(ip, a0);

                case Op.ArrayNew:
                    {
                        int to = Destination(ip, out _, out bool isFloat);
                        if (a0 < 0 || isFloat)
                        {
                            return false;
                        }

                        // Every element of a struct array a struct of its own, as NewArray makes them
                        if (ip.Symbol is TypeSymbol elementType)
                        {
                            Emit(&ForgeStructs.NewStructArray, to, a0, (int)ForgeArrays.Info(ip.DeclaredType!), d: ForgeTypes.Id(elementType));
                            return true;
                        }

                        delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> make = ip.SecondType.Kind switch
                        {
                            BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct => &ForgeOps.NewArray<LongElement>,
                            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.NewArray<ByteElement>,
                            BytecodeTypeKind.I32 => &ForgeOps.NewArray<IntElement>,
                            BytecodeTypeKind.I64 or BytecodeTypeKind.F64 => &ForgeOps.NewArray<LongElement>,
                            BytecodeTypeKind.F32 => &ForgeOps.NewArray<SingleElement>,
                            _ => null,
                        };
                        if (make == null)
                        {
                            return Fail($"an array of {ip.SecondType.Kind}");
                        }

                        // The element type and collector layout are fixed when this instruction is lowered.
                        Emit(make, to, a0, 0, d: (int)ForgeArrays.Info(ip.DeclaredType!));
                        return true;
                    }

                case Op.ArrayLoad:
                    {
                        int to = Destination(ip, out int width, out bool isFloat);
                        if (a0 < 0 || a1 < 0 || (ip.ResultIsSlot && isFloat != ip.Type.IsFloat))
                        {
                            return false;
                        }

                        delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> load = ip.Type.Kind switch
                        {
                            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.LoadElement<ByteElement, Whole>,
                            BytecodeTypeKind.I32 => width == 1 ? &ForgeOps.LoadElement<IntElement, ByteWide> : &ForgeOps.LoadElement<IntElement, Whole>,
                            BytecodeTypeKind.I64 => width switch
                            {
                                4 => &ForgeOps.LoadElement<LongElement, Int32Wide>,
                                1 => &ForgeOps.LoadElement<LongElement, ByteWide>,
                                _ => &ForgeOps.LoadElement<LongElement, Whole>,
                            },
                            BytecodeTypeKind.F64 => width == 4 ? null : &ForgeOps.LoadElement<LongElement, Whole>,
                            BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct => &ForgeOps.LoadElement<LongElement, Whole>,
                            BytecodeTypeKind.F32 => &ForgeOps.LoadElement<SingleElement, Whole>,
                            _ => null,
                        };
                        if (load == null)
                        {
                            return Fail($"a load of {ip.Type.Kind}");
                        }

                        Emit(load, to, a0, a1);
                        return true;
                    }

                case Op.ArrayStore:
                    {
                        int value = args.Length > 2 ? Word(args[2]) : -1;
                        if (a0 < 0 || a1 < 0 || value < 0)
                        {
                            return false;
                        }

                        delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> store = ip.Type.Kind switch
                        {
                            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.StoreElement<ByteElement>,
                            BytecodeTypeKind.I32 => &ForgeOps.StoreElement<IntElement>,
                            BytecodeTypeKind.I64 or BytecodeTypeKind.F64 or BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct => &ForgeOps.StoreElement<LongElement>,
                            BytecodeTypeKind.F32 => &ForgeOps.StoreElement<SingleElement>,
                            _ => null,
                        };
                        if (store == null)
                        {
                            return Fail($"a store of {ip.Type.Kind}");
                        }

                        Emit(store, 0, a0, a1, d: value);
                        return true;
                    }

                case Op.ArrayLen:
                    {
                        int to = Destination(ip, out int width, out bool isFloat);
                        if (a0 < 0 || isFloat)
                        {
                            return false;
                        }

                        Emit(width switch
                        {
                            4 => &ForgeOps.ArrayLength<Int32Wide>,
                            1 => &ForgeOps.ArrayLength<ByteWide>,
                            _ => &ForgeOps.ArrayLength<Whole>,
                        }, to, a0, 0);
                        return true;
                    }

                case Op.Add: return Int<AddI>(ip, a0, a1);
                case Op.Sub: return Int<SubI>(ip, a0, a1);
                case Op.Mul: return Int<MulI>(ip, a0, a1);
                case Op.And: return Int<AndI>(ip, a0, a1);
                case Op.Or: return Int<OrI>(ip, a0, a1);
                case Op.Xor: return Int<XorI>(ip, a0, a1);
                case Op.Shl: return ip.Type.Kind == BytecodeTypeKind.I64 ? Int<ShlI>(ip, a0, a1) : Int<Shl32>(ip, a0, a1);
                case Op.Shr: return ip.Type.Kind == BytecodeTypeKind.I64 ? Int<ShrI>(ip, a0, a1) : Int<Shr32>(ip, a0, a1);
                case Op.Ushr: return ip.Type.Kind == BytecodeTypeKind.I64 ? Int<UshrI>(ip, a0, a1) : Int<Ushr32>(ip, a0, a1);
                case Op.Div: return Int<DivI>(ip, a0, a1, checkedDivisor: true);
                case Op.Rem: return Int<RemI>(ip, a0, a1, checkedDivisor: true);
                case Op.RemReal: return Real<RemR>(ip, a0, a1);
                case Op.Not:
                    {
                        int to = Destination(ip, out int width, out bool isFloat);
                        if (a0 < 0 || isFloat || !ip.Type.IsInteger)
                        {
                            return false;
                        }

                        bool flag = ip.Type.Kind == BytecodeTypeKind.I1;
                        Emit(width switch
                        {
                            4 => flag ? &ForgeOps.NotBool<Int32Wide> : &ForgeOps.Complement<Int32Wide>,
                            1 => flag ? &ForgeOps.NotBool<ByteWide> : &ForgeOps.Complement<ByteWide>,
                            _ => flag ? &ForgeOps.NotBool<Whole> : &ForgeOps.Complement<Whole>,
                        }, to, a0, 0);
                        return true;
                    }

                case Op.AddReal: return Real<AddR>(ip, a0, a1);
                case Op.SubReal: return Real<SubR>(ip, a0, a1);
                case Op.MulReal: return Real<MulR>(ip, a0, a1);
                case Op.DivReal: return Real<DivR>(ip, a0, a1);

                case Op.Neg:
                    return a0 >= 0 && Unary(ip, a0, real: false, negate: true);
                case Op.NegReal:
                    return a0 >= 0 && Unary(ip, a0, real: true, negate: true);

                case Op.CmpLt: return CompareInt<LtI>(ip, a0, a1);
                case Op.CmpLe: return CompareInt<LeI>(ip, a0, a1);
                case Op.CmpGt: return CompareInt<GtI>(ip, a0, a1);
                case Op.CmpGe: return CompareInt<GeI>(ip, a0, a1);
                case Op.CmpEq: return CompareInt<EqI>(ip, a0, a1);
                case Op.CmpNe: return CompareInt<NeI>(ip, a0, a1);
                case Op.CmpLtReal: return CompareReal<LtR>(ip, a0, a1);
                case Op.CmpLeReal: return CompareReal<LeR>(ip, a0, a1);
                case Op.CmpGtReal: return CompareReal<GtR>(ip, a0, a1);
                case Op.CmpGeReal: return CompareReal<GeR>(ip, a0, a1);
                case Op.CmpEqReal: return CompareReal<EqR>(ip, a0, a1);
                case Op.CmpNeReal: return CompareReal<NeR>(ip, a0, a1);

                case Op.Conv: return Conversion(ip, a0);

                case Op.Br:
                    // To the block laid out next: nothing to do, it is the next instruction
                    if (!ReferenceEquals(args[0].Block, _next))
                    {
                        Emit(&ForgeOps.Jump, 0, 0, 0, args[0].Block);
                    }

                    return true;
                case Op.BrIf:
                    if (a0 < 0)
                    {
                        return false;
                    }

                    Emit(&ForgeOps.BranchIf, a0, 0, 0, args[1].Block, args[2].Block);
                    return true;

                case Op.BrLt: return Branch(&ForgeOps.BranchInt<LtI>, args, a0, a1);
                case Op.BrLe: return Branch(&ForgeOps.BranchInt<LeI>, args, a0, a1);
                case Op.BrGt: return Branch(&ForgeOps.BranchInt<GtI>, args, a0, a1);
                case Op.BrGe: return Branch(&ForgeOps.BranchInt<GeI>, args, a0, a1);
                case Op.BrEq: return Branch(&ForgeOps.BranchInt<EqI>, args, a0, a1);
                case Op.BrNe: return Branch(&ForgeOps.BranchInt<NeI>, args, a0, a1);
                case Op.BrLtReal: return Branch(&ForgeOps.BranchReal<LtR>, args, a0, a1);
                case Op.BrLeReal: return Branch(&ForgeOps.BranchReal<LeR>, args, a0, a1);
                case Op.BrGtReal: return Branch(&ForgeOps.BranchReal<GtR>, args, a0, a1);
                case Op.BrGeReal: return Branch(&ForgeOps.BranchReal<GeR>, args, a0, a1);
                case Op.BrEqReal: return Branch(&ForgeOps.BranchReal<EqR>, args, a0, a1);
                case Op.BrNeReal: return Branch(&ForgeOps.BranchReal<NeR>, args, a0, a1);

                // An invoke is a call inside a try, a virtual one too
                case Op.Call or Op.Invoke:
                    return ip.Dispatches ? LowerVirtualCall(ip) : LowerCall(ip);

                case Op.DelegateNew:
                    {
                        if (ip.Symbol is not MethodSymbol method || module.Resolve(method) is not { } target)
                        {
                            return Fail("a delegate to a method with no body here");
                        }

                        ForgeCallee* callee = module.Prepare(target, out string? why);
                        if (callee == null)
                        {
                            return Fail($"a delegate to {target.Name} ({why})");
                        }

                        bool carries = args.Length > 0;
                        if (carries && a0 < 0)
                        {
                            return false;
                        }

                        int type = ip.DeclaredType is AggregateType { Definition: { AggregateKind: AggregateKind.Delegate } kind }
                            ? module.TypeId(kind) : 0;
                        Emit(ip.IntConstant != 0 ? &ForgeOps.AdaptDelegate : &ForgeOps.NewDelegate, Destination(ip, out _, out _), carries ? a0 : 0, carries ? 1 : 0, d: type);
                        Pending made = _code[^1];
                        made.Instruction.Table = (long*)callee;
                        _code[^1] = made;
                        return true;
                    }

                case Op.CallDelegate:
                    {
                        if (!LowerSite(ip, null, null, 0, ip.Type, "delegate"))
                        {
                            return false;
                        }

                        Pending made = _code[^1];
                        bool real = ip.Type.IsFloat || (ip.ResultIsSlot && ip.ResultSlotIsFloat);
                        bool single = ip.ResultIsSlot && ip.ResultSlotIsFloat && ip.ResultSlotWidth == 4;
                        int width = ip.ResultIsSlot ? ip.ResultSlotWidth : 8;
                        made.Instruction.Handler = real
                            ? (single ? &ForgeOps.CallDelegateReal<Single32> : &ForgeOps.CallDelegateReal<Double64>)
                            : width switch
                            {
                                4 => &ForgeOps.CallDelegate<Int32Wide>,
                                1 => &ForgeOps.CallDelegate<ByteWide>,
                                _ => &ForgeOps.CallDelegate<Whole>,
                            };
                        made.Name = "call delegate";
                        _code[^1] = made;
                        return true;
                    }

                case Op.LandingPad:
                    {
                        int to = Destination(ip, out _, out bool isFloat);
                        if (isFloat)
                        {
                            return false;
                        }

                        Emit(&ForgeOps.Landing, to, 0, 0);
                        return true;
                    }

                case Op.Throw:
                    if (args.Length == 0)
                    {
                        Emit(&ForgeOps.Rethrow, 0, 0, 0);
                        return true;
                    }

                    if (a0 < 0)
                    {
                        return false;
                    }

                    Emit(&ForgeOps.ThrowOut, 0, a0, 0);
                    return true;

                case Op.ThrowTo:
                    if (a0 < 0 || args.Length < 2 || args[1].Block is null)
                    {
                        return Fail("a throw with nowhere to go");
                    }

                    Emit(&ForgeOps.ThrowTo, 0, a0, 0, args[1].Block);
                    return true;

                case Op.Resume:
                    Emit(&ForgeOps.Rethrow, 0, 0, 0);
                    return true;

                case Op.CallVirt or Op.CallIface:
                    return LowerVirtualCall(ip);

                case Op.New:
                    {
                        if (ip.Symbol is not TypeSymbol { AggregateKind: AggregateKind.Class or AggregateKind.Struct } type)
                        {
                            return Fail("a new that is not of a class or a struct");
                        }

                        // A zero struct only copied into a kept one: made there, by the copy
                        if (ip.HasResult && _zeroNews.ContainsKey(ip.Result))
                        {
                            return true;
                        }

                        RuntimeLayout layout = RuntimeLayout.Of(type);
                        int to = Destination(ip, out _, out bool isFloat);
                        if (isFloat)
                        {
                            return false;
                        }

                        // A class with struct fields makes their objects with it
                        Emit(layout.HasStructFields ? &ForgeStructs.NewDeep : &ForgeOps.NewObject, to, 0, 1 + layout.Shapes.Length, d: module.TypeId(type));
                        return true;
                    }

                case Op.StructStore:
                    {
                        if (args.Length < 2 || a1 < 0)
                        {
                            return Fail("a struct copy of nothing");
                        }

                        BytecodeOperand target = args[0];

                        // Into a struct kept in the frame, field by field: from another one kept in the
                        // frame, or from a by-value parameter (always a struct, never null)
                        if (FrameStructOf(target) is { } into)
                        {
                            if (FrameStructOf(args[1]) is { } source)
                            {
                                for (int k = 1; k <= into.Fields; k++)
                                {
                                    Emit(&ForgeOps.Copy<Whole>, into.Base + k, source.Base + k, 0);
                                }

                                return true;
                            }

                            if (args[1].Kind == OperandKind.Register && _zeroNews.ContainsKey(args[1].Index))
                            {
                                int zero = Constant(0);
                                for (int k = 1; k <= into.Fields; k++)
                                {
                                    Emit(&ForgeOps.Copy<Whole>, into.Base + k, zero, 0);
                                }

                                return true;
                            }

                            if (IsStructParameter(args[1]) || IsStructResult(args[1]))
                            {
                                FieldSymbol[] fields = FieldsOf(into.Type);
                                for (int k = 1; k <= into.Fields; k++)
                                {
                                    Emit(&ForgeOps.LoadField<Whole>, into.Base + k, a1, k);
                                    Pending made = _code[^1];
                                    made.Instruction.Table = (long*)(nint)ForgeExceptions.Name(k - 1 < fields.Length ? fields[k - 1].Name : "field");
                                    _code[^1] = made;
                                }

                                return true;
                            }
                        }

                        if (target.Kind == OperandKind.Register && _slotOfRegister.TryGetValue(target.Index, out int local))
                        {
                            Emit(&ForgeStructs.StoreAt, 0, 0, FrameSlot(local), d: a1);
                            return true;
                        }

                        if (a0 < 0)
                        {
                            return Fail("a struct copy into nothing");
                        }

                        if (IsAddress(target))
                        {
                            Emit(&ForgeStructs.StoreAt, 0, a0, -1, d: a1);
                        }
                        else
                        {
                            Emit(&ForgeStructs.StoreInto, 0, a0, 0, d: a1);
                        }

                        return true;
                    }

                case Op.FieldAddr:
                    {
                        if (FieldWord(ip) is not int word || a0 < 0)
                        {
                            return Fail("a field the core cannot find");
                        }

                        int to = Destination(ip, out _, out bool isFloat);
                        if (isFloat)
                        {
                            return false;
                        }

                        Emit(&ForgeStructs.AddressOfField, to, a0, word, d: ForgeExceptions.Name(((FieldSymbol)ip.Symbol!).Name));
                        return true;
                    }

                case Op.ArrayAddr:
                    {
                        // Only where an element is a whole word, as every address the core makes is
                        if (a0 < 0 || a1 < 0 || ip.Type.Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct
                            or BytecodeTypeKind.I64 or BytecodeTypeKind.F64))
                        {
                            return Fail($"the address of an element of {ip.Type.Kind}");
                        }

                        Emit(&ForgeStructs.AddressOfElement, Destination(ip, out _, out _), a0, a1);
                        return true;
                    }

                case Op.StaticAddr:
                    {
                        FieldShape shape = FieldShape.Full;
                        ulong* word = ip.Symbol is FieldSymbol field ? module.StaticWord(field, out shape) : null;
                        if (word == null)
                        {
                            return Fail("a static the core cannot find");
                        }

                        Emit(&ForgeStructs.AddressOfStatic, Destination(ip, out _, out _), 0, 0);
                        Pending made = _code[^1];
                        made.Instruction.Table = (long*)word;
                        _code[^1] = made;
                        return true;
                    }

                case Op.IsInst or Op.AsInst or Op.Cast:
                    {
                        if (ip.Op == Op.Cast && ip.DeclaredType is ArrayType array)
                        {
                            int arraySite = module.ArrayCasts.Count;
                            module.ArrayCasts.Add(array);
                            Emit(&ForgeCasts.CastArray, Destination(ip, out _, out _), a0, 0, d: arraySite);
                            return true;
                        }

                        if (ip.Symbol is null && a0 >= 0 && ip.DeclaredType is { } primitive
                            && ForgeCasts.PrimitiveCode(primitive) is > 0 and var code)
                        {
                            Emit(ip.Op == Op.IsInst ? &ForgeCasts.IsPrimitive : ip.Op == Op.Cast ? &ForgeCasts.CastPrimitive : &ForgeCasts.AsPrimitive,
                                Destination(ip, out _, out _), a0, 0, d: code);
                            return true;
                        }

                        if (ip.Symbol is not TypeSymbol target || a0 < 0)
                        {
                            return Fail("a type test of no type");
                        }

                        int to = Destination(ip, out _, out bool isFloat);
                        if (isFloat)
                        {
                            return false;
                        }

                        long* table = ForgeCasts.Table(module, target, out int site);
                        Emit(ip.Op switch
                        {
                            Op.IsInst => &ForgeCasts.Is,
                            Op.AsInst => &ForgeCasts.As,
                            _ => &ForgeCasts.Cast,
                        }, to, a0, 0, d: site);
                        Pending made = _code[^1];
                        made.Instruction.Table = table;
                        _code[^1] = made;
                        return true;
                    }

                case Op.Box:
                    {
                        int to = Destination(ip, out _, out bool isFloat);
                        if (a0 < 0 || isFloat)
                        {
                            return false;
                        }

                        // A struct: a copy of its own on the heap, an object of its class
                        if (ip.Symbol is TypeSymbol { AggregateKind: AggregateKind.Struct })
                        {
                            Emit(&ForgeStructs.Box, to, a0, 0);
                            return true;
                        }

                        // A number's box says which kind of number it holds (ForgeCasts.Tag), so what reads it
                        // back — a host, a description — knows 1.5 from its bits and true from 1
                        Emit(&ForgeCasts.Box, to, a0, ip.Symbol is TypeSymbol boxed
                            ? module.TypeId(boxed)
                            : ip.DeclaredType?.Kind == TypeKind.Char ? ForgeCasts.CharTag
                            : ip.SecondType.Kind != BytecodeTypeKind.Void ? ForgeCasts.Tag(ip.SecondType.Kind)
                            : ip.Args.Length > 0 ? ForgeCasts.Tag(TypeOf(ip.Args[0]).Kind) : 0);
                        return true;
                    }

                case Op.Unbox:
                    {
                        int to = Destination(ip, out int width, out bool isFloat);
                        if (a0 < 0)
                        {
                            return false;
                        }

                        // A struct out of an `any`: the object its box made, checked to be of its class
                        if (ip.Symbol is TypeSymbol { AggregateKind: AggregateKind.Struct } structType)
                        {
                            Emit(&ForgeStructs.Unbox, to, a0, ForgeTypes.Id(structType));
                            return true;
                        }

                        Emit(isFloat ? &ForgeCasts.Unbox<Whole> : width switch
                        {
                            4 => &ForgeCasts.Unbox<Int32Wide>,
                            1 => &ForgeCasts.Unbox<ByteWide>,
                            _ => &ForgeCasts.Unbox<Whole>,
                        }, to, a0, (int)ip.IntConstant, d: ip.Type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct ? 0
                            : ip.DeclaredType?.Kind == TypeKind.Char ? ForgeCasts.CharTag : (int)ip.Type.Kind);
                        return true;
                    }

                case Op.StaticLoad:
                    {
                        FieldShape shape = FieldShape.Full;
                        ulong* word = ip.Symbol is FieldSymbol field ? module.StaticWord(field, out shape) : null;
                        if (word == null)
                        {
                            return Fail("a static the core cannot find");
                        }

                        int to = Destination(ip, out int width, out bool isFloat);
                        if (shape.IsFloat || ip.Type.IsFloat)
                        {
                            if (ip.ResultIsSlot && !isFloat)
                            {
                                return false;
                            }

                            Emit(width == 4 && isFloat ? &ForgeOps.LoadStaticReal<Single32> : &ForgeOps.LoadStaticReal<Double64>, to, 0, 0);
                        }
                        else
                        {
                            if (isFloat)
                            {
                                return false;
                            }

                            Emit(width switch
                            {
                                4 => &ForgeOps.LoadStatic<Int32Wide>,
                                1 => &ForgeOps.LoadStatic<ByteWide>,
                                _ => &ForgeOps.LoadStatic<Whole>,
                            }, to, 0, 0);
                        }

                        Pending made = _code[^1];
                        made.Instruction.Table = (long*)word;
                        _code[^1] = made;
                        return true;
                    }

                case Op.StaticStore:
                    {
                        FieldShape shape = FieldShape.Full;
                        ulong* word = ip.Symbol is FieldSymbol field ? module.StaticWord(field, out shape) : null;
                        if (word == null || a0 < 0)
                        {
                            return Fail("a static the core cannot find");
                        }

                        // Narrowed to the field's width, as StaticBlock.PutAt narrows
                        Emit((shape.Width, shape.IsFloat) switch
                        {
                            (4, true) => &ForgeOps.StoreStaticReal<Single32>,
                            (4, false) => &ForgeOps.StoreStatic<Int32Wide>,
                            (1, _) => &ForgeOps.StoreStatic<ByteWide>,
                            _ => &ForgeOps.StoreStatic<Whole>,
                        }, 0, 0, 0, d: a0);
                        Pending made = _code[^1];
                        made.Instruction.Table = (long*)word;
                        _code[^1] = made;
                        return true;
                    }

                case Op.FieldLoad:
                    {
                        if (FieldWord(ip) is not int word || a0 < 0)
                        {
                            return Fail("a field the core cannot find");
                        }

                        int to = Destination(ip, out int width, out bool isFloat);

                        // A field of a struct kept in the frame is a frame word
                        if (FrameStructOf(args[0]) is { } kept)
                        {
                            if (ip.Type.IsFloat)
                            {
                                if (ip.ResultIsSlot && !isFloat)
                                {
                                    return false;
                                }

                                Emit(width == 4 && isFloat ? &ForgeOps.CopyReal<Single32> : &ForgeOps.CopyReal<Double64>, to, kept.Base + word, 0);
                                return true;
                            }

                            if (isFloat)
                            {
                                return false;
                            }

                            Emit(FitCopy(width), to, kept.Base + word, 0);
                            return true;
                        }

                        if (ip.Type.IsFloat)
                        {
                            if (ip.ResultIsSlot && !isFloat)
                            {
                                return false;
                            }

                            Emit(width == 4 && isFloat ? &ForgeOps.LoadFieldReal<Single32> : &ForgeOps.LoadFieldReal<Double64>, to, a0, word);
                        }
                        else
                        {
                            if (isFloat)
                            {
                                return false;
                            }

                            Emit(width switch
                            {
                                4 => &ForgeOps.LoadField<Int32Wide>,
                                1 => &ForgeOps.LoadField<ByteWide>,
                                _ => &ForgeOps.LoadField<Whole>,
                            }, to, a0, word);
                        }

                        NameField(ip);
                        return true;
                    }

                case Op.FieldStore:
                    {
                        if (FieldWord(ip) is not int word || a0 < 0 || a1 < 0)
                        {
                            return Fail("a field the core cannot find");
                        }

                        // Narrowed to the field's type, as the interpreter's instance writes are
                        delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> store = ip.Type.Kind switch
                        {
                            BytecodeTypeKind.I32 => &ForgeOps.StoreField<Int32Wide>,
                            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.StoreField<ByteWide>,
                            BytecodeTypeKind.F32 => &ForgeOps.StoreFieldReal<Single32>,
                            BytecodeTypeKind.I64 or BytecodeTypeKind.F64 or BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct => &ForgeOps.StoreField<Whole>,
                            _ => null,
                        };
                        if (store == null)
                        {
                            return Fail($"a field of {ip.Type.Kind}");
                        }

                        // Into a struct kept in the frame: the frame word, narrowed as the field is
                        if (FrameStructOf(args[0]) is { } kept)
                        {
                            Emit(ip.Type.Kind switch
                            {
                                BytecodeTypeKind.I32 => &ForgeOps.Copy<Int32Wide>,
                                BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.Copy<ByteWide>,
                                BytecodeTypeKind.F32 => &ForgeOps.CopyReal<Single32>,
                                _ => &ForgeOps.Copy<Whole>,
                            }, kept.Base + word, a1, 0);
                            return true;
                        }

                        Emit(store, 0, a0, word, d: a1);
                        NameField(ip);
                        return true;
                    }

                case Op.Switch:
                    {
                        BytecodeBlock? otherwise = args.Length > 1 ? args[1].Block : null;
                        if (a0 < 0 || otherwise is null)
                        {
                            return Fail("a switch with no default");
                        }

                        // The first target for each case, as the interpreter takes the first that matches
                        var first = new Dictionary<long, BytecodeBlock>();
                        for (int k = 0; k < ip.Cases.Length && k < ip.Targets.Length; k++)
                        {
                            first.TryAdd(ip.Cases[k], ip.Targets[k]);
                        }

                        if (first.Count == 0)
                        {
                            Emit(&ForgeOps.Jump, 0, 0, 0, otherwise);
                            return true;
                        }

                        long[] cases = [.. first.Keys.Order()];
                        bool dense = DenseSwitchRange(cases) != 0;
                        Emit(dense ? &ForgeOps.SwitchDense : &ForgeOps.SwitchSparse, 0, a0, 0, null, otherwise);
                        Pending made = _code[^1];
                        made.Cases = cases;
                        made.CaseTargets = [.. cases.Select(c => first[c])];
                        _code[^1] = made;
                        return true;
                    }

                case Op.Ret:
                    if (args.Length == 0)
                    {
                        Emit(&ForgeOps.ReturnNothing, 0, 0, 0);
                        return true;
                    }

                    if (a0 < 0)
                    {
                        return false;
                    }

                    // A struct kept in the frame goes back as a copy on the heap: the frame does not outlive this
                    if (FrameStructOf(args[0]) is not null)
                    {
                        Emit(&ForgeStructs.Materialize, a0, a0, 0);
                    }

                    Emit(&ForgeOps.Return, a0, 0, 0);
                    return true;

                default:
                    return false;
            }
        }

        // How often each register and each local is read, so a fusion can tell a temporary nobody else
        // reads from a value that is still needed
        // Forwarding and inlining can leave numeric locals with no reads or writes. Keep their
        // portable slot numbers stable, but omit their storage in the lowered frame. Struct locals
        // retain initialization and reference locals retain their existing root/lifetime semantics.
        private int AllocateSlots(int count, out bool hasConcat)
        {
            hasConcat = false;
            var removable = new bool[count];
            var used = new bool[count];
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    hasConcat |= ip.Op == Op.StringConcat;
                    if (ip.Op == Op.Alloca && ip.Type.IsNumeric && ip.IntConstant <= 1
                        && _slotOfRegister.TryGetValue(ip.Result, out int slot)) removable[slot] = true;
                    if (ip.ResultIsSlot && ip.HasResult) used[ip.Result] = true;
                    foreach (BytecodeOperand operand in ip.Args)
                    {
                        if (operand.Kind == OperandKind.Slot) used[operand.Index] = true;
                        else if (operand.Kind == OperandKind.Register
                            && _slotOfRegister.TryGetValue(operand.Index, out int address)) used[address] = true;
                    }
                }
            }

            _slotWords = new int[count];
            int words = 0;
            for (int slot = 0; slot < count; slot++)
                _slotWords[slot] = removable[slot] && !used[slot] ? -1 : words++;
            return words;
        }

        private int FrameSlot(int slot) => _slotsAt + _slotWords[slot];

        private int SlotWord(int slot) => _parameterSlots.TryGetValue(slot, out int word) ? word : FrameSlot(slot);

        // A double, long or int local stored once, from its parameter, and after that only read: never
        // written, never addressed (a `ref`, a struct's field) — so it can be the parameter's word. An
        // int arrives as an int already: every int result is kept to 32 bits, in a register too
        private void FindParameterSlots()
        {
            var stores = new Dictionary<int, int>();
            var from = new Dictionary<int, int>();
            var spoiled = new HashSet<int>();
            for (int b = 0; b < function.Blocks.Count; b++)
            {
                foreach (BytecodeInstruction ip in CodeOf(function.Blocks[b]))
                {
                    if (ip.Op == Op.Alloca)
                    {
                        continue;
                    }

                    if (ip.HasResult && ip.ResultIsSlot)
                    {
                        spoiled.Add(ip.Result);
                    }

                    BytecodeOperand[] args = ip.Args;
                    for (int k = 0; k < args.Length; k++)
                    {
                        if (args[k].Kind != OperandKind.Register || !_slotOfRegister.TryGetValue(args[k].Index, out int slot))
                        {
                            continue;
                        }

                        if (ip.Op == Op.Store && k == 1 && args.Length == 2)
                        {
                            stores[slot] = stores.GetValueOrDefault(slot) + 1;
                            // A whole word the caller wrote: a number, or a reference (the parameter's word is
                            // one of the frame's reference words already, so the collector still sees it)
                            if (b == 0 && args[0].Kind == OperandKind.Parameter
                                && (ip.Type.Kind is BytecodeTypeKind.F64 or BytecodeTypeKind.I64 or BytecodeTypeKind.I32
                                    || ip.Type.Kind == BytecodeTypeKind.Ptr && !_addressParameters.Contains(args[0].Index)))
                            {
                                from[slot] = args[0].Index;
                            }
                        }
                        else if (!(ip.Op == Op.Load && k == 0))
                        {
                            spoiled.Add(slot);
                        }
                    }
                }
            }

            foreach ((int slot, int parameter) in from)
            {
                if (stores[slot] == 1 && !spoiled.Contains(slot) && !_frameStructs.ContainsKey(slot))
                {
                    _parameterSlots[slot] = ForgeStack.FirstParameter + parameter;
                }
            }
        }

        private void CountReads()
        {
            foreach (BytecodeBlock block in function.Blocks)
            {
                BytecodeInstruction[] code = CodeOf(block);
                for (int at = 0; at < code.Length; at++)
                {
                    BytecodeInstruction ip = code[at];
                    if (ip.Op == Op.Alloca)
                    {
                        if (_slotOfRegister.TryGetValue(ip.Result, out int reserved))
                        {
                            _slotTypes[reserved] = ip.Type;
                        }
                    }
                    else if (ip.HasResult && !ip.ResultIsSlot)
                    {
                        _registerTypes[ip.Result] = ResultType(ip);
                        _registerOps[ip.Result] = ip.Op;
                    }

                    foreach (BytecodeBlock target in ip.Targets) Jump(block, target);
                    if (ip.Unwind is { } unwind) Jump(block, unwind);
                    for (int k = 0; k < ip.Args.Length; k++)
                    {
                        BytecodeOperand operand = ip.Args[k];
                        if (operand.Block is { } to) Jump(block, to);
                        if (ip.Op == Op.Store && k == 1)
                        {
                            continue;
                        }

                        if (operand.Kind == OperandKind.Slot)
                        {
                            Bump(_slotReads, operand.Index);
                            Site(OperandKind.Slot, operand.Index, block, at);
                        }
                        else if (operand.Kind == OperandKind.Register)
                        {
                            if (_slotOfRegister.TryGetValue(operand.Index, out int slot))
                            {
                                Bump(_slotReads, slot);
                                Site(OperandKind.Slot, slot, block, at);
                            }
                            else
                            {
                                Bump(_registerReads, operand.Index);
                                Site(OperandKind.Register, operand.Index, block, at);
                            }
                        }
                    }
                }
            }

            void Jump(BytecodeBlock from, BytecodeBlock to)
            {
                if (!_predecessors.TryGetValue(to, out HashSet<BytecodeBlock>? sources))
                {
                    _predecessors[to] = sources = [];
                }

                sources.Add(from);
            }

            void Site(OperandKind kind, int index, BytecodeBlock block, int at)
            {
                if (!_readSites.TryGetValue((kind, index), out HashSet<(BytecodeBlock, int)>? sites))
                {
                    _readSites[(kind, index)] = sites = [];
                }

                sites.Add((block, at));
            }

            static void Bump(Dictionary<int, int> counts, int key)
                => counts[key] = counts.GetValueOrDefault(key) + 1;
        }

        // What an instruction produces. Its type is that, except where the instruction carries its
        // operand's type instead (a value made text is typed as the value): those that make strings,
        // arrays and objects always make a reference, and those that compare make a flag
        private static BytecodeType ResultType(BytecodeInstruction ip) => ip.Op switch
        {
            Op.ConstString or Op.ConstNull or Op.StringConcat or Op.StringOf or Op.StringToChars
                or Op.CharsToString or Op.New or Op.ArrayNew or Op.Box or Op.AsInst or Op.Cast or Op.DelegateNew
                or Op.DynamicGet or Op.DynamicIndexGet or Op.ObjectSpread or Op.TypeHandle
                or Op.DynamicCall or Op.DynamicInvoke => BytecodeType.Pointer,
            Op.IsInst => BytecodeType.Bool,
            Op.StrEq or Op.StrNe or Op.DelegateEq or Op.DelegateNe or Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe or Op.CmpGt or Op.CmpGe
                or Op.CmpEqReal or Op.CmpNeReal or Op.CmpLtReal or Op.CmpLeReal or Op.CmpGtReal or Op.CmpGeReal
                => BytecodeType.Bool,
            Op.StringLen or Op.StringIndex or Op.ArrayLen => BytecodeType.Long,

            // An address points into a frame, an object or a static block: never something to follow
            Op.FieldAddr or Op.StaticAddr or Op.ArrayAddr or Op.Alloca => BytecodeType.Long,
            _ when ip.Type.Kind == BytecodeTypeKind.Struct => BytecodeType.Pointer,
            _ => ip.Type,
        };

        // What an operand is: a number of some width, a real, or a reference
        private BytecodeType TypeOf(in BytecodeOperand operand) => operand.Kind switch
        {
            OperandKind.Parameter when _addressParameters.Contains(operand.Index) => BytecodeType.Long,
            OperandKind.Parameter when operand.Index < function.ParameterTypes.Count
                => function.ParameterTypes[operand.Index].Kind == BytecodeTypeKind.Struct ? BytecodeType.Pointer : function.ParameterTypes[operand.Index],
            OperandKind.Register => _registerTypes.GetValueOrDefault(operand.Index),
            OperandKind.Slot => _slotTypes.GetValueOrDefault(operand.Index),
            OperandKind.ImmediateReal => BytecodeType.Double,
            _ => BytecodeType.Long,
        };

        // A string constant's word: the string made once for the module, never collected
        private int Text(string text)
        {
            if (!_strings.TryGetValue(text, out ulong made))
            {
                made = (ulong)ForgeStrings.Constant(module, text);
                _strings[text] = made;
            }

            return Constant(made);
        }

        // The compare-and-branch handler for a compare
        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> BranchFor(Op op) => op switch
        {
            Op.CmpLt => &ForgeOps.BranchInt<LtI>,
            Op.CmpLe => &ForgeOps.BranchInt<LeI>,
            Op.CmpGt => &ForgeOps.BranchInt<GtI>,
            Op.CmpGe => &ForgeOps.BranchInt<GeI>,
            Op.CmpEq => &ForgeOps.BranchInt<EqI>,
            Op.CmpNe => &ForgeOps.BranchInt<NeI>,
            Op.CmpLtReal => &ForgeOps.BranchReal<LtR>,
            Op.CmpLeReal => &ForgeOps.BranchReal<LeR>,
            Op.CmpGtReal => &ForgeOps.BranchReal<GtR>,
            Op.CmpGeReal => &ForgeOps.BranchReal<GeR>,
            Op.CmpEqReal => &ForgeOps.BranchReal<EqR>,
            Op.CmpNeReal => &ForgeOps.BranchReal<NeR>,
            _ => null,
        };

        // Whether an operand reads what an instruction wrote
        private static bool Reads(in BytecodeOperand operand, BytecodeInstruction writer)
            => writer.ResultIsSlot
                ? operand.Kind == OperandKind.Slot && operand.Index == writer.Result
                : operand.Kind == OperandKind.Register && operand.Index == writer.Result;

        private int ReadsOf(BytecodeInstruction writer)
            => writer.ResultIsSlot
                ? _slotReads.GetValueOrDefault(writer.Result)
                : _registerReads.GetValueOrDefault(writer.Result);

        // A read bypassed on one edge may still run after real work on the other
        // edge. Only discard a register when its defining block owns every read.
        private bool ReadOutsideBlock(int register, BytecodeBlock owner)
        {
            if (_readSites.TryGetValue((OperandKind.Register, register), out var sites))
                foreach (var (block, _) in sites)
                    if (block != owner) return true;
            return false;
        }

        // A compare whose result only decides a branch, lowered as one compare-and-branch. Answers how
        // many bytecode instructions it took (0: none, lowered one at a time).
        //
        //   1. `c = cmp a, b; br.if c, T, F` with c read nowhere else.
        //   2. `local = cmp a, b; br B` where B starts `br.if local, T, F` and nothing else reads local:
        //      the right-hand side of a `&&`.
        //   3. `c = cmp a, b; store c -> local; br.if c, T, F` where F starts `br.if local, T2, F2`,
        //      T ends as in 2 into F's local, and nothing else reads either: the left-hand side of a
        //      `&&`. False skips straight to F2; true runs T, which decides for itself.
        private int Fuse(BytecodeInstruction[] code, int i)
        {
            if (DynamicUnbox(code, i) || ArrayField(code, i) || BitwiseChain(code, i) || Chain(code, i) || FieldThrough(code, i))
            {
                return 2;
            }

            BytecodeInstruction ip = code[i];
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> branch = BranchFor(ip.Op);
            if (branch == null || !ip.HasResult || ip.Args.Length < 2 || i + 1 >= code.Length)
            {
                return 0;
            }
            if (!ip.ResultIsSlot && ReadOutsideBlock(ip.Result, _current!)) return 0;

            int a0 = Word(ip.Args[0]);
            int a1 = Word(ip.Args[1]);
            if (a0 < 0 || a1 < 0)
            {
                return 0;
            }

            // What the compare decides: its result, and a bool local it is copied into first
            (OperandKind Kind, int Index) result = ip.ResultIsSlot
                ? (OperandKind.Slot, ip.Result)
                : (OperandKind.Register, ip.Result);
            if (ip.ResultIsSlot && ip.ResultSlotWidth != 1)
            {
                return 0;
            }

            var consumed = new HashSet<(BytecodeBlock, int)>();
            var skipped = new HashSet<(OperandKind, int)> { result };
            BytecodeBlock self = _current!;
            int at = i + 1;
            int? copiedTo = null;
            if (code[at] is { Op: Op.Store } copy && copy.Type.Kind == BytecodeTypeKind.I1 && Reads(copy.Args[0], ip)
                && copy.Args[1].Kind == OperandKind.Register && _slotOfRegister.TryGetValue(copy.Args[1].Index, out int local)
                && at + 1 < code.Length)
            {
                copiedTo = local;
                skipped.Add((OperandKind.Slot, local));
                consumed.Add((self, at));
                at++;
            }

            BytecodeInstruction last = code[at];
            BytecodeBlock? whenTrue;
            BytecodeBlock? whenFalse;
            if (last.Op == Op.BrIf && Reads(last.Args[0], ip))
            {
                consumed.Add((self, at));
                whenTrue = last.Args[1].Block;
                whenFalse = last.Args[2].Block;
            }
            else if (last.Op == Op.Br && ip.ResultIsSlot)
            {
                whenTrue = whenFalse = last.Args[0].Block;
            }
            else
            {
                return 0;
            }

            whenTrue = Thread(whenTrue, Known(result, copiedTo, true), consumed, skipped);
            whenFalse = Thread(whenFalse, Known(result, copiedTo, false), consumed, skipped);
            if (whenTrue is null || whenFalse is null)
            {
                return 0;
            }

            // Every read of every value left unwritten has to have been one of those followed
            foreach ((OperandKind, int) value in skipped)
            {
                if (_readSites.TryGetValue(value, out HashSet<(BytecodeBlock, int)>? sites) && !sites.IsSubsetOf(consumed))
                {
                    return 0;
                }
            }

            // And a block followed through is still run when it is come to another way: a loop's header
            // when the loop goes round again. Coming to it from a block that does not write the locals
            // left unwritten, it would read what they held before, which was never written.
            var passed = new HashSet<BytecodeBlock>();
            foreach ((BytecodeBlock block, int _) in consumed) passed.Add(block);
            passed.Remove(self);
            foreach (BytecodeBlock block in passed)
            {
                foreach (BytecodeBlock from in _predecessors.GetValueOrDefault(block) ?? [])
                {
                    if (from == self || passed.Contains(from)) continue;
                    foreach ((OperandKind kind, int index) in skipped)
                    {
                        if (kind == OperandKind.Slot && !WritesSlot(from, index)) return 0;
                    }
                }
            }

            if (Carry(ref branch, ip.Args, a0, a1, out long carried))
            {
                EmitCarrying(branch, 0, a0, carried, whenTrue, whenFalse, $"test {ip.Op}");
            }
            else
            {
                Emit(branch, 0, a0, a1, whenTrue, whenFalse, name: $"test {ip.Op}");
            }

            return at - i + 1;
        }

        // Whether a block writes a local: a store through its address, or an instruction writing it straight
        private bool WritesSlot(BytecodeBlock block, int slot)
        {
            foreach (BytecodeInstruction ip in CodeOf(block))
            {
                if (ip.HasResult && ip.ResultIsSlot && ip.Result == slot) return true;
                if (ip.Op == Op.Store && ip.Args.Length == 2 && ip.Args[1].Kind == OperandKind.Register
                    && _slotOfRegister.TryGetValue(ip.Args[1].Index, out int to) && to == slot) return true;
            }

            return false;
        }

        private static Dictionary<(OperandKind, int), bool> Known((OperandKind, int) result, int? copiedTo, bool value)
        {
            var known = new Dictionary<(OperandKind, int), bool> { [result] = value };
            if (copiedTo is int local)
            {
                known[(OperandKind.Slot, local)] = value;
            }

            return known;
        }

        // Where a branch on a known bool really ends up: through blocks that only pass that bool along
        // (load it, copy it into another bool local, branch on it, or jump), to the first block that
        // does something else. Null when the walk stops in the middle of a block.
        private BytecodeBlock? Thread(
            BytecodeBlock? start,
            Dictionary<(OperandKind, int), bool> known,
            HashSet<(BytecodeBlock, int)> consumed,
            HashSet<(OperandKind, int)> skipped)
        {
            BytecodeBlock? block = start;
            for (int steps = 0; block is not null && steps < 32; steps++)
            {
                BytecodeInstruction[] code = CodeOf(block);
                var reads = new List<(BytecodeBlock, int)>();
                var writes = new List<(OperandKind, int)>();
                var learned = new Dictionary<(OperandKind, int), bool>(known);
                BytecodeBlock? next = null;
                bool passed = false;
                for (int k = 0; k < code.Length && !passed; k++)
                {
                    BytecodeInstruction ip = code[k];
                    if (ip.Op == Op.Load && ip.Type.Kind == BytecodeTypeKind.I1 && ip.HasResult && !ip.ResultIsSlot
                        && ip.Args[0].Kind == OperandKind.Register && _slotOfRegister.TryGetValue(ip.Args[0].Index, out int from)
                        && learned.TryGetValue((OperandKind.Slot, from), out bool loaded))
                    {
                        if (ReadOutsideBlock(ip.Result, block)) return null;
                        learned[(OperandKind.Register, ip.Result)] = loaded;
                        writes.Add((OperandKind.Register, ip.Result));
                        reads.Add((block, k));
                        continue;
                    }

                    if (ip.Op == Op.Store && ip.Type.Kind == BytecodeTypeKind.I1 && ValueOf(ip.Args[0], learned) is bool stored
                        && ip.Args[1].Kind == OperandKind.Register && _slotOfRegister.TryGetValue(ip.Args[1].Index, out int to))
                    {
                        learned[(OperandKind.Slot, to)] = stored;
                        writes.Add((OperandKind.Slot, to));
                        reads.Add((block, k));
                        continue;
                    }

                    if (ip.Op == Op.BrIf && ValueOf(ip.Args[0], learned) is bool decided)
                    {
                        reads.Add((block, k));
                        next = decided ? ip.Args[1].Block : ip.Args[2].Block;
                        passed = true;
                        continue;
                    }

                    if (ip.Op == Op.Br)
                    {
                        next = ip.Args[0].Block;
                        passed = true;
                        continue;
                    }

                    break;
                }

                if (!passed)
                {
                    // Lands here: only at its start, with nothing of it skipped
                    return reads.Count == 0 && writes.Count == 0 ? block : null;
                }

                consumed.UnionWith(reads);
                skipped.UnionWith(writes);
                known = learned;
                block = next;
            }

            return null;
        }

        private bool? ValueOf(in BytecodeOperand operand, Dictionary<(OperandKind, int), bool> known) => operand.Kind switch
        {
            OperandKind.Register when !_slotOfRegister.ContainsKey(operand.Index)
                => known.TryGetValue((OperandKind.Register, operand.Index), out bool value) ? value : null,
            OperandKind.Slot => known.TryGetValue((OperandKind.Slot, operand.Index), out bool value) ? value : null,
            _ => null,
        };

        // Keep the original pair for dynamic fallbacks; a declared primitive field skips its box
        // and the unbox at runtime. The receiver/name cache and all other dynamic behavior stay shared.
        private bool DynamicUnbox(BytecodeInstruction[] code, int i)
        {
            BytecodeInstruction get = code[i];
            if (get.Op != Op.DynamicGet || i + 1 >= code.Length || !get.HasResult || get.ResultIsSlot
                || get.Args.Length != 1 || get.SiteTarget is not string || ReadsOf(get) != 1) return false;
            BytecodeInstruction unbox = code[i + 1];
            if (unbox.Op != Op.Unbox || !unbox.HasResult || !unbox.Type.IsNumeric || unbox.Args.Length != 1
                || !Reads(unbox.Args[0], get) || unbox.Unwind != get.Unwind || UsedElsewhere(get, unbox)) return false;
            int target = Word(get.Args[0]);
            if (target < 0) return false;
            int boxed = Destination(get, out _, out bool boxedFloat);
            if (boxedFloat) return false;
            int to = Destination(unbox, out int width, out bool isFloat);
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> read = isFloat ? &ForgeDynamic.GetUnboxed<Whole> : width switch
            {
                4 => &ForgeDynamic.GetUnboxed<Int32Wide>,
                1 => &ForgeDynamic.GetUnboxed<ByteWide>,
                _ => &ForgeDynamic.GetUnboxed<Whole>,
            };
            Emit(read, boxed, target, 0, name: "dynamic field unboxed " + unbox.Type);
            NameDynamic(get);
            Pending first = _code[^1];
            first.NotTaken = get.Unwind;
            _code[^1] = first;
            Emit(isFloat ? &ForgeCasts.Unbox<Whole> : width switch
            {
                4 => &ForgeCasts.Unbox<Int32Wide>,
                1 => &ForgeCasts.Unbox<ByteWide>,
                _ => &ForgeCasts.Unbox<Whole>,
            }, to, boxed, (int)unbox.IntConstant,
                d: unbox.DeclaredType?.Kind == TypeKind.Char ? ForgeCasts.CharTag : (int)unbox.Type.Kind);
            Pending second = _code[^1];
            second.NotTaken = unbox.Unwind;
            _code[^1] = second;
            return true;
        }

        // `element = array[index]; value = element.field`: keep the object pointer inside one
        // handler. Both original checks still run, in order, and report through the same catch edge.
        private bool ArrayField(BytecodeInstruction[] code, int i)
        {
            BytecodeInstruction element = code[i];
            if (element.Op != Op.ArrayLoad || i + 1 >= code.Length || !element.HasResult || element.ResultIsSlot
                || element.Type.Kind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct)
                || element.Args.Length != 2 || ReadsOf(element) != 1)
            {
                return false;
            }

            BytecodeInstruction field = code[i + 1];
            if (field.Op != Op.FieldLoad || !field.HasResult || !field.Type.IsNumeric || field.Args.Length != 1
                || !Reads(field.Args[0], element) || field.Unwind != element.Unwind
                || FieldWord(field) is not int word || field.Symbol is not FieldSymbol symbol
                || UsedElsewhere(element, field))
            {
                return false;
            }

            int array = Word(element.Args[0]), index = Word(element.Args[1]);
            if (array < 0 || index < 0) return false;
            int to = Destination(field, out int width, out bool isFloat);
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler;
            if (field.Type.IsFloat)
            {
                if (field.ResultIsSlot && !isFloat) return false;
                handler = width == 4 && isFloat ? &ForgeArrayFields.LoadReal<Single32> : &ForgeArrayFields.LoadReal<Double64>;
            }
            else
            {
                if (isFloat) return false;
                handler = width switch
                {
                    4 => &ForgeArrayFields.Load<Int32Wide>,
                    1 => &ForgeArrayFields.Load<ByteWide>,
                    _ => &ForgeArrayFields.Load<Whole>,
                };
            }

            Emit(handler, to, array, index, d: word, name: "array field " + field.Type);
            Pending made = _code[^1];
            made.Instruction.Table = (long*)(nint)ForgeExceptions.Name(symbol.Name);
            made.NotTaken = element.Unwind;
            _code[^1] = made;
            return true;
        }

        // `a = &obj.field; load a` (or `store v, a`), a read nowhere else: the field read (or written) as
        // a field. A closure reads what it captured this way, and a compound assignment writes this way.
        private bool FieldThrough(BytecodeInstruction[] code, int i)
        {
            BytecodeInstruction address = code[i];
            if (address.Op != Op.FieldAddr || i + 1 >= code.Length || !address.HasResult || address.ResultIsSlot
                || ReadsOf(address) != 1 || FieldWord(address) is not int word || address.Args.Length < 1
                || FrameStructOf(address.Args[0]) is not null || address.Symbol is not FieldSymbol field)
            {
                return false;
            }

            int target = Word(address.Args[0]);
            BytecodeInstruction use = code[i + 1];
            if (target < 0 || use.Unwind != address.Unwind || UsedElsewhere(address, use))
            {
                return false;
            }

            if (use.Op == Op.Load && use.Args.Length == 1 && Reads(use.Args[0], address))
            {
                int to = Destination(use, out int width, out bool isFloat);
                if (use.Type.IsFloat)
                {
                    if (use.ResultIsSlot && !isFloat)
                    {
                        return false;
                    }

                    Emit(width == 4 && isFloat ? &ForgeOps.LoadFieldReal<Single32> : &ForgeOps.LoadFieldReal<Double64>, to, target, word);
                }
                else
                {
                    if (isFloat || use.Type.Kind == BytecodeTypeKind.Struct)
                    {
                        return false;
                    }

                    Emit(width switch
                    {
                        4 => &ForgeOps.LoadField<Int32Wide>,
                        1 => &ForgeOps.LoadField<ByteWide>,
                        _ => &ForgeOps.LoadField<Whole>,
                    }, to, target, word);
                }
            }
            else if (use.Op == Op.Store && use.Args.Length == 2 && Reads(use.Args[1], address) && Word(use.Args[0]) is int value and >= 0)
            {
                delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> store = use.Type.Kind switch
                {
                    BytecodeTypeKind.I32 => &ForgeOps.StoreField<Int32Wide>,
                    BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => &ForgeOps.StoreField<ByteWide>,
                    BytecodeTypeKind.F32 => &ForgeOps.StoreFieldReal<Single32>,
                    BytecodeTypeKind.I64 or BytecodeTypeKind.F64 or BytecodeTypeKind.Ptr => &ForgeOps.StoreField<Whole>,
                    _ => null,
                };
                if (store == null)
                {
                    return false;
                }

                Emit(store, 0, target, word, d: value);
            }
            else
            {
                return false;
            }

            // The same fault the address would have raised, and to the same catch
            Pending made = _code[^1];
            made.Instruction.Table = (long*)(nint)ForgeExceptions.Name(field.Name);
            if (address.Unwind is { } landing)
            {
                made.NotTaken = landing;
            }

            _code[^1] = made;
            return true;
        }

        // Whether anything but this one instruction names a register: read counts leave out a store's
        // address, and an address a later store writes through must still be made
        private bool UsedElsewhere(BytecodeInstruction writer, BytecodeInstruction only)
        {
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    if (ReferenceEquals(ip, only) || ReferenceEquals(ip, writer))
                    {
                        continue;
                    }

                    foreach (BytecodeOperand operand in ip.Args)
                    {
                        if (Reads(operand, writer))
                        {
                            return true;
                        }
                    }
                }
            }

            return false;
        }

        // The measured mask-search and sorting loops repeatedly execute these pairs. Keep the set
        // bounded instead of multiplying every binary operation into every possible superinstruction.
        private bool BitwiseChain(BytecodeInstruction[] code, int i)
        {
            BytecodeInstruction first = code[i];
            if (i + 1 >= code.Length || !first.HasResult || first.ResultIsSlot || ReadsOf(first) != 1
                || first.Type.Kind is not (BytecodeTypeKind.I32 or BytecodeTypeKind.I64)) return false;
            BytecodeInstruction second = code[i + 1];
            if (second.Type != first.Type || second.Args.Length != 2 || first.Unwind != second.Unwind) return false;
            bool left = Reads(second.Args[0], first);
            bool right = !left && Reads(second.Args[1], first);
            if (!left && !right) return false;
            int to = Destination(second, out int width, out bool isFloat);
            if (isFloat || width != first.Type.Width) return false;
            int other = Word(second.Args[left ? 1 : 0]);
            if (other < 0 || first.Args.Length == 0) return false;
            int b = Word(first.Args[0]);
            if (b < 0) return false;

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler;
            if (first.Op is Op.Neg or Op.Not && second.Op == Op.And && first.Args.Length == 1)
            {
                handler = (first.Op, width) switch
                {
                    (Op.Neg, 4) => &ForgeBitwise.AndNeg<Int32Wide>,
                    (Op.Neg, _) => &ForgeBitwise.AndNeg<Whole>,
                    (Op.Not, 4) => &ForgeBitwise.AndNot<Int32Wide>,
                    _ => &ForgeBitwise.AndNot<Whole>,
                };
                Emit(handler, to, b, other, name: $"bitwise {first.Op}->{second.Op}");
                return true;
            }

            if (first.Args.Length != 2) return false;
            int c = Word(first.Args[1]);
            if (c < 0) return false;
            handler = (first.Op, second.Op) switch
            {
                (Op.Or, Op.Or) => IntChain<OrI, OrI>(left, width),
                (Op.Or, Op.Shl) => width == 4 ? IntChain<OrI, Shl32>(left, width) : IntChain<OrI, ShlI>(left, width),
                (Op.Or, Op.Shr) => width == 4 ? IntChain<OrI, Shr32>(left, width) : IntChain<OrI, ShrI>(left, width),
                (Op.Or, Op.Ushr) => width == 4 ? IntChain<OrI, Ushr32>(left, width) : IntChain<OrI, UshrI>(left, width),
                (Op.Shr, Op.Xor) => width == 4 ? IntChain<Shr32, XorI>(left, width) : IntChain<ShrI, XorI>(left, width),
                (Op.Ushr, Op.Xor) => width == 4 ? IntChain<Ushr32, XorI>(left, width) : IntChain<UshrI, XorI>(left, width),
                _ => null,
            };
            if (handler == null) return false;
            Emit(handler, to, b, c, d: other, name: $"bitwise {first.Op}->{second.Op}");
            return true;
        }

        // `t = a op1 b; x = t op2 c` (or `c op2 t`), t a register read nowhere else: one instruction
        private bool Chain(BytecodeInstruction[] code, int i)
        {
            BytecodeInstruction first = code[i];
            if (i + 1 >= code.Length || !first.HasResult || first.ResultIsSlot || first.Args.Length < 2
                || ReadsOf(first) != 1)
            {
                return false;
            }

            BytecodeInstruction second = code[i + 1];
            bool real = IsRealOp(first.Op);
            if (real != IsRealOp(second.Op) || (!real && (!IsIntOp(first.Op) || !IsIntOp(second.Op)))
                || second.Args.Length < 2)
            {
                return false;
            }

            bool left = Reads(second.Args[0], first);
            bool right = !left && Reads(second.Args[1], first);
            int b = Word(first.Args[0]);
            int c = Word(first.Args[1]);
            int other = Word(second.Args[left ? 1 : 0]);
            if ((!left && !right) || b < 0 || c < 0 || other < 0)
            {
                return false;
            }

            int to = Destination(second, out int width, out bool isFloat);
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler;
            if (real)
            {
                if (second.ResultIsSlot && !isFloat)
                {
                    return false;
                }

                handler = RealChain(first.Op, second.Op, left, width == 4);
            }
            else
            {
                if (isFloat)
                {
                    return false;
                }

                handler = IntChain(first.Op, second.Op, left, width);
            }

            if (handler == null)
            {
                return false;
            }

            Emit(handler, to, b, c, d: other, name: $"chain {first.Op}->{second.Op}");
            return true;
        }

        private static bool IsRealOp(Op op) => op is Op.AddReal or Op.SubReal or Op.MulReal or Op.DivReal or Op.RemReal;

        private static bool IsIntOp(Op op) => op is Op.Add or Op.Sub or Op.Mul;

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> RealChain(Op first, Op second, bool left, bool single)
            => first switch
            {
                Op.AddReal => RealChain<AddR>(second, left, single),
                Op.SubReal => RealChain<SubR>(second, left, single),
                Op.MulReal => RealChain<MulR>(second, left, single),
                Op.DivReal => RealChain<DivR>(second, left, single),
                Op.RemReal => RealChain<RemR>(second, left, single),
                _ => null,
            };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> RealChain<TFirst>(Op second, bool left, bool single)
            where TFirst : struct, IRealOp
            => second switch
            {
                Op.AddReal => RealChain<TFirst, AddR>(left, single),
                Op.SubReal => RealChain<TFirst, SubR>(left, single),
                Op.MulReal => RealChain<TFirst, MulR>(left, single),
                Op.DivReal => RealChain<TFirst, DivR>(left, single),
                Op.RemReal => RealChain<TFirst, RemR>(left, single),
                _ => null,
            };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> RealChain<TFirst, TSecond>(bool left, bool single)
            where TFirst : struct, IRealOp
            where TSecond : struct, IRealOp
            => (left, single) switch
            {
                (true, false) => &ForgeOps.RealLeft<TFirst, TSecond, Double64>,
                (true, true) => &ForgeOps.RealLeft<TFirst, TSecond, Single32>,
                (false, false) => &ForgeOps.RealRight<TFirst, TSecond, Double64>,
                (false, true) => &ForgeOps.RealRight<TFirst, TSecond, Single32>,
            };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> IntChain(Op first, Op second, bool left, int width)
            => first switch
            {
                Op.Add => IntChain<AddI>(second, left, width),
                Op.Sub => IntChain<SubI>(second, left, width),
                Op.Mul => IntChain<MulI>(second, left, width),
                _ => null,
            };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> IntChain<TFirst>(Op second, bool left, int width)
            where TFirst : struct, IIntOp
            => second switch
            {
                Op.Add => IntChain<TFirst, AddI>(left, width),
                Op.Sub => IntChain<TFirst, SubI>(left, width),
                Op.Mul => IntChain<TFirst, MulI>(left, width),
                _ => null,
            };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> IntChain<TFirst, TSecond>(bool left, int width)
            where TFirst : struct, IIntOp
            where TSecond : struct, IIntOp
            => (left, width) switch
            {
                (true, 4) => &ForgeOps.IntLeft<TFirst, TSecond, Int32Wide>,
                (true, 1) => &ForgeOps.IntLeft<TFirst, TSecond, ByteWide>,
                (true, _) => &ForgeOps.IntLeft<TFirst, TSecond, Whole>,
                (false, 4) => &ForgeOps.IntRight<TFirst, TSecond, Int32Wide>,
                (false, 1) => &ForgeOps.IntRight<TFirst, TSecond, ByteWide>,
                (false, _) => &ForgeOps.IntRight<TFirst, TSecond, Whole>,
            };

        // A string instruction: its result a word, its operands words (B, C, D)
        private bool Strings(
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, BytecodeInstruction ip, int b, int c, int d = 0)
        {
            int to = Destination(ip, out _, out bool isFloat);
            if (b < 0 || c < 0 || d < 0 || isFloat)
            {
                return false;
            }

            Emit(handler, to, b, c, d: d);
            return true;
        }

        // A negative entry marks the complement of a word holding an integer to format.
        private bool ConcatMany(BytecodeInstruction ip, uint integers)
        {
            int count = ip.Args.Length;
            var pieces = (int*)module.Allocate(count * sizeof(int));
            for (int i = 0; i < count; i++)
            {
                int word = Word(ip.Args[i]);
                if (word < 0) return false;
                pieces[i] = (integers & (1u << i)) == 0 ? word : ~word;
            }

            int to = Destination(ip, out _, out bool isFloat);
            if (isFloat) return false;
            Emit(&ForgeStringOps.ConcatMany, to, count, 0);
            Pending made = _code[^1];
            made.Instruction.Table = (long*)pieces;
            _code[^1] = made;
            return true;
        }

        // A value as text (StringOf), by what it is: an enum's member name, true or false, a char, a
        // real as the language prints one, a number, or a string as itself ("null" for none)
        private bool TextOfValue(BytecodeInstruction ip, int from)
        {
            if (from < 0)
            {
                return false;
            }

            if (ip.DeclaredType is AggregateType { Definition: { AggregateKind: AggregateKind.Enum } enumeration })
            {
                EnumMemberSymbol[] members = [.. enumeration.Members.OfType<EnumMemberSymbol>()];
                var table = (long*)module.Allocate((1 + (members.Length * 2)) * sizeof(long));
                table[0] = members.Length;
                for (int i = 0; i < members.Length; i++)
                {
                    table[1 + (i * 2)] = members[i].Value;
                    table[2 + (i * 2)] = (long)ForgeStrings.Constant(module, members[i].Name);
                }

                if (!Strings(&ForgeStringOps.OfEnum, ip, from, 0))
                {
                    return false;
                }

                Pending made = _code[^1];
                made.Instruction.Table = table;
                _code[^1] = made;
                return true;
            }

            return ip.Type.Kind switch
            {
                BytecodeTypeKind.I1 => Strings(&ForgeStringOps.OfBool, ip, from, Text("true"), Text("false")),
                BytecodeTypeKind.F32 => Strings(&ForgeStringOps.OfSingle, ip, from, 0),
                BytecodeTypeKind.F64 => Strings(&ForgeStringOps.OfReal, ip, from, 0),
                BytecodeTypeKind.I8 or BytecodeTypeKind.I32 or BytecodeTypeKind.I64 => ip.DeclaredType is { Kind: TypeKind.Char }
                    ? Strings(&ForgeStringOps.OfChar, ip, from, 0)
                    : Strings(&ForgeStringOps.OfLong, ip, from, 0),
                BytecodeTypeKind.Ptr when ip.DeclaredType is { Kind: TypeKind.String }
                    => Strings(&ForgeStringOps.OfString, ip, from, Text("null")),
                _ => TextOfReference(ip, from),
            };
        }

        // An object's text: its class's own ToString when it has one (called, and the next instruction
        // skipped), else what the interpreter's Describe writes
        private bool TextOfReference(BytecodeInstruction ip, int from)
        {
            ForgeCallee** own = module.ToStringTable(out int count);
            if (!LowerSite(ip, null, own, count, BytecodeType.Pointer, "toString"))
            {
                return false;
            }

            Pending dispatch = _code[^1];
            dispatch.Instruction.Handler = &ForgeOps.TextOverride;
            dispatch.Name = "own ToString";
            _code[^1] = dispatch;
            return Strings(&ForgeJSONObjects.Describe, ip, from, 0);
        }

        // A method the runtime implements: the string ones, and Equals, GetHashCode and ToString
        private bool LowerIntrinsic(BytecodeInstruction ip, MethodSymbol method)
        {
            // An invoke's edges are not arguments: it goes on to its continue block after
            BytecodeOperand[] args = ip.Op == Op.Invoke ? ip.Args[..^2] : ip.Args;
            if (ip.Op == Op.Invoke)
            {
                int before = _code.Count;
                if (!LowerIntrinsic(ip, method, args))
                {
                    return false;
                }

                for (int k = before; k < _code.Count; k++)
                {
                    Pending made = _code[k];
                    made.NotTaken ??= ip.Args[^1].Block;
                    _code[k] = made;
                }

                Emit(&ForgeOps.Jump, 0, 0, 0, ip.Args[^2].Block);
                return true;
            }

            return LowerIntrinsic(ip, method, args);
        }

        private bool LowerIntrinsic(BytecodeInstruction ip, MethodSymbol method, BytecodeOperand[] args)
        {
            int b = args.Length > 0 ? Word(args[0]) : 0;
            int c = args.Length > 1 ? Word(args[1]) : 0;
            int d = args.Length > 2 ? Word(args[2]) : 0;

            // Math's externs, by name and signature: its overloads share names
            if (method.Intrinsic == Intrinsic.None && LowerMath(ip, method, args))
            {
                return true;
            }

            if (method.Intrinsic == Intrinsic.None && ForgeLibrary.Find(method, out var host))
            {
                // The library's own work, run natively; a real lands only in a real local, a double only in
                // one of its width (a float word holds the double it widens to)
                bool real = method.ReturnType.Kind is TypeKind.Double or TypeKind.Float;
                bool single = method.ReturnType.Kind == TypeKind.Float;
                int to = Destination(ip, out int width, out bool isFloat);
                if (b < 0 || c < 0 || d < 0 || (ip.ResultIsSlot && (isFloat != real || (real && !single && width != 8))))
                {
                    return Fail($"a call to {method.QualifiedName} the core cannot read");
                }

                Emit(host, to, b, c);
                Pending made = _code[^1];
                made.Instruction.D = d;
                _code[^1] = made;
                if (!real && !isFloat && width < 8 && ip.ResultIsSlot)
                {
                    Emit(FitCopy(width), to, to, 0);
                }

                return true;
            }

            bool reference = args.Length > 0 && TypeOf(args[0]).Kind == BytecodeTypeKind.Ptr;
            if (method.Intrinsic == Intrinsic.None)
            {
                return LowerHostCall(ip, method, args);
            }

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = method.Intrinsic switch
            {
                Intrinsic.ToUpper => &ForgeStringOps.ToUpper,
                Intrinsic.ToLower => &ForgeStringOps.ToLower,
                Intrinsic.Trim => &ForgeStringOps.Trim,
                Intrinsic.Substring => &ForgeStringOps.Substring,
                Intrinsic.IndexOf => &ForgeStringOps.IndexOf,
                Intrinsic.Contains => &ForgeStringOps.Contains,
                Intrinsic.StartsWith => &ForgeStringOps.StartsWith,
                Intrinsic.EndsWith => &ForgeStringOps.EndsWith,
                Intrinsic.Replace => &ForgeStringOps.Replace,
                Intrinsic.Join => &ForgeStringOps.Join,
                Intrinsic.Split => &ForgeStringOps.Split,
                Intrinsic.CharAt => &ForgeStringOps.CharAt,
                Intrinsic.JSONParse => &ForgeJSONObjects.Parse,
                Intrinsic.JSONStringify => &ForgeJSONObjects.Stringify,
                Intrinsic.ObjectKeys => &ForgeDynamic.Keys,
                Intrinsic.GetType => &ForgeHandles.OfObject,
                Intrinsic.Equals => reference ? &ForgeStringOps.ReferenceEquals
                    : args.Length > 1 && TypeOf(args[1]).Kind == BytecodeTypeKind.Ptr ? &ForgeStringOps.NumberEqualsBox
                    : &ForgeStringOps.NumberEquals,
                Intrinsic.GetHashCode => reference ? &ForgeStringOps.ReferenceHash : &ForgeStringOps.NumberHash,
                Intrinsic.CompareTo => reference ? &ForgeStringOps.ReferenceCompare : &ForgeStringOps.NumberCompare,

                // The interpreter's Describe of a bare number is its bits as an integer, whatever it holds
                Intrinsic.ToString => reference ? &ForgeStringOps.ToStringOfReference : &ForgeStringOps.OfLong,
                _ => null,
            };
            if (handler == null)
            {
                return Fail($"the intrinsic {method.Intrinsic}");
            }

            if (method.Intrinsic == Intrinsic.ToString && reference)
            {
                d = Text("null");
            }

            if (method.Intrinsic == Intrinsic.Substring && args.Length == 2) d = Constant(int.MaxValue);

            // JSON.stringify(value): no keys, no space
            if (method.Intrinsic == Intrinsic.JSONStringify && args.Length == 1)
            {
                c = Constant(0);
                d = Constant(0);
            }

            return Strings(handler, ip, b, c, d);
        }

        // A call to a function a host binds, found when it runs: the arguments' words and what they hold
        private bool LowerHostCall(BytecodeInstruction ip, MethodSymbol method, BytecodeOperand[] args)
        {
            var words = new int[args.Length];
            var kinds = new int[args.Length];
            for (int k = 0; k < args.Length; k++)
            {
                words[k] = Word(args[k]);
                BytecodeTypeKind kind = TypeOf(args[k]).Kind;
                if (words[k] < 0 || kind == BytecodeTypeKind.F32)
                {
                    return Fail($"a call to {method.QualifiedName} with an argument the core cannot read");
                }

                kinds[k] = kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct ? ForgeHostCalls.KindReference : ForgeHostCalls.KindNumber;
            }

            int to = Destination(ip, out int width, out bool isFloat);
            int result = !ip.HasResult || ip.Type.Kind == BytecodeTypeKind.Void ? ForgeHostCalls.KindNothing
                : ip.Type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct ? ForgeHostCalls.KindReference
                : ip.Type.Kind == BytecodeTypeKind.F64 ? ForgeHostCalls.KindReal
                : ForgeHostCalls.KindNumber;
            if (ip.HasResult && (ip.Type.Kind == BytecodeTypeKind.F32 || (isFloat && width != 8)))
            {
                return Fail($"a call to {method.QualifiedName} giving back a narrow real");
            }

            Emit(&ForgeHostCalls.Call, to, 0, 0, d: ForgeHostCalls.Site(module.Id, method.QualifiedName, words, kinds, result, ip.DeclaredType ?? method.ReturnType));
            if (result == ForgeHostCalls.KindNumber && ip.ResultIsSlot && width < 8)
            {
                Emit(FitCopy(width), to, to, 0);
            }

            return true;
        }

        // Whether an operand is an address (somewhere a value lives) rather than a value: a ref or out
        // parameter, a struct method's self, or what field.addr and static.addr make
        private bool IsAddress(in BytecodeOperand operand) => operand.Kind switch
        {
            OperandKind.Parameter => _addressParameters.Contains(operand.Index),
            OperandKind.Register => _slotOfRegister.ContainsKey(operand.Index)
                || _registerOps.GetValueOrDefault(operand.Index) is Op.FieldAddr or Op.StaticAddr or Op.ArrayAddr,
            _ => false,
        };

        // A store through an address, at the width of what is stored (the slot rules)
        private bool StoreThrough(BytecodeInstruction ip, int value, int address)
        {
            if (address < 0)
            {
                return Fail("a store through an address the core cannot read");
            }

            FieldShape shape = ip.Type.Kind is BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct ? FieldShape.Full : Widths.ShapeOf(ip.Type);
            Emit((shape.Width, shape.IsFloat) switch
            {
                (4, true) => &ForgeStructs.StoreAtWordReal<Single32>,
                (4, false) => &ForgeStructs.StoreAtWord<Int32Wide>,
                (1, _) => &ForgeStructs.StoreAtWord<ByteWide>,
                _ => &ForgeStructs.StoreAtWord<Whole>,
            }, 0, address, 0, d: value);
            return true;
        }

        // A load through an address, at the width of where it lands
        private bool LoadThrough(BytecodeInstruction ip, int address)
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (address < 0)
            {
                return Fail("a load through an address the core cannot read");
            }

            if (ip.Type.IsFloat)
            {
                if (ip.ResultIsSlot && !isFloat)
                {
                    return false;
                }

                Emit(width == 4 && isFloat ? &ForgeStructs.LoadAtReal<Single32> : &ForgeStructs.LoadAtReal<Double64>, to, address, 0);
            }
            else
            {
                if (isFloat)
                {
                    return false;
                }

                Emit(width switch
                {
                    4 => &ForgeStructs.LoadAt<Int32Wide>,
                    1 => &ForgeStructs.LoadAt<ByteWide>,
                    _ => &ForgeStructs.LoadAt<Whole>,
                }, to, address, 0);
            }

            return true;
        }

        // A field instruction's Table: the field's name, for "was read through a null"
        // Which struct locals can live in the frame, and where: a struct of plain fields (no struct inside)
        // whose every use is reading or writing a field, copying it whole, passing it to a call (which
        // copies it, or reads it in place for a struct's own method) or returning it (which copies it to
        // the heap). Anything else — boxing it, taking a field's address, keeping it as a value — leaves it
        // on the heap. The blocks go after the slots; the words they take.
        private int FindFrameStructs(int first)
        {
            if (function.Blocks.Count == 0)
            {
                return 0;
            }

            // The registers calls leave a struct in (a register is written once)
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    if (ip.Op is Op.Call or Op.CallVirt or Op.CallIface or Op.Invoke && ip.HasResult && !ip.ResultIsSlot
                        && ip.Type.Kind == BytecodeTypeKind.Struct && !_slotOfRegister.ContainsKey(ip.Result))
                    {
                        _structResults.Add(ip.Result);
                    }
                }
            }

            // A struct's `new` with no constructor after it: a register read once, by the copy into a local
            var news = new Dictionary<int, TypeSymbol>();
            var reads = new Dictionary<int, int>();
            var copiedInto = new Dictionary<int, int>();
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    if (ip.Op == Op.New && ip.HasResult && !ip.ResultIsSlot && ip.Symbol is TypeSymbol { AggregateKind: AggregateKind.Struct } made
                        && !_slotOfRegister.ContainsKey(ip.Result))
                    {
                        news[ip.Result] = made;
                    }

                    for (int k = 0; k < ip.Args.Length; k++)
                    {
                        if (ip.Args[k].Kind != OperandKind.Register) continue;
                        reads[ip.Args[k].Index] = reads.GetValueOrDefault(ip.Args[k].Index) + 1;
                        if (ip.Op == Op.StructStore && k == 1 && ip.Args.Length == 2 && SlotOf(ip.Args[0]) is int into)
                        {
                            copiedInto[ip.Args[k].Index] = into;
                        }
                    }
                }
            }

            var zeroNews = new Dictionary<int, int>();
            foreach ((int register, TypeSymbol made) in news)
            {
                if (reads.GetValueOrDefault(register) == 1 && copiedInto.TryGetValue(register, out int into)) zeroNews[register] = into;
            }

            var candidates = new Dictionary<int, TypeSymbol>();
            foreach (BytecodeInstruction ip in CodeOf(function.Blocks[0]))
            {
                if (ip.Op != Op.Alloca)
                {
                    break;
                }

                if (ip.Type is { Kind: BytecodeTypeKind.Struct, Aggregate: { } type } && _slotOfRegister.TryGetValue(ip.Result, out int slot)
                    && !RuntimeLayout.Of(type).HasStructFields)
                {
                    candidates[slot] = type;
                }
            }

            if (candidates.Count == 0)
            {
                return 0;
            }

            var addressed = new HashSet<int>();
            var refused = new HashSet<int>();
            var loaded = new Dictionary<int, int>();
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in CodeOf(block))
                {
                    if (ip.Op == Op.Alloca)
                    {
                        continue;
                    }

                    for (int k = 0; k < ip.Args.Length; k++)
                    {
                        if (SlotOf(ip.Args[k]) is not int slot || !candidates.ContainsKey(slot))
                        {
                            continue;
                        }

                        switch (ip.Op)
                        {
                            case Op.FieldLoad or Op.FieldStore when k == 0:
                                break;

                            // Read whole into a register: the struct's address (it is kept where it can be pointed
                            // at), the register then used only below
                            case Op.Load when k == 0 && ip.HasResult && !ip.ResultIsSlot && !_slotOfRegister.ContainsKey(ip.Result):
                                loaded[ip.Result] = slot;
                                addressed.Add(slot);
                                break;
                            case Op.StructStore:
                                {
                                    // Field by field when the other side is kept too, or (into a kept one)
                                    // a parameter or a call's result; through the struct's address otherwise
                                    BytecodeOperand other = ip.Args[1 - k];
                                    bool inline = k == 0
                                        ? (SlotOf(other) is int source && candidates.ContainsKey(source)) || IsStructParameter(other) || IsStructResult(other)
                                            || (other.Kind == OperandKind.Register && zeroNews.ContainsKey(other.Index))
                                        : SlotOf(other) is int into && candidates.ContainsKey(into);
                                    if (!inline)
                                    {
                                        addressed.Add(slot);
                                    }

                                    break;
                                }

                            case Op.Call or Op.CallVirt or Op.CallIface or Op.Invoke:
                                addressed.Add(slot);
                                break;

                            // Returned: copied to the heap from where it is (Materialize reads its fields
                            // in place; compiled code hands them back as values)
                            case Op.Ret:
                                break;
                            default:
                                refused.Add(slot);
                                break;
                        }
                    }
                }
            }

            // A struct's address read into a register must not outlive the frame: the register is used as the local
            // is (its fields read and written, copied from or into, passed to a call, returned as a copy). Kept
            // anywhere or boxed, the struct goes back to the heap
            if (loaded.Count > 0)
            {
                foreach (BytecodeBlock block in function.Blocks)
                {
                    foreach (BytecodeInstruction ip in CodeOf(block))
                    {
                        for (int k = 0; k < ip.Args.Length; k++)
                        {
                            if (ip.Args[k].Kind != OperandKind.Register || !loaded.TryGetValue(ip.Args[k].Index, out int slot)) continue;
                            bool inPlace = ip.Op switch
                            {
                                Op.FieldLoad or Op.FieldStore => k == 0,
                                Op.StructStore => ip.Args.Length == 2,
                                Op.Call or Op.CallVirt or Op.CallIface or Op.Invoke or Op.Ret => true,
                                _ => false,
                            };
                            if (!inPlace) refused.Add(slot);
                        }
                    }
                }
            }

            // A copy between two kept structs is field by field only while both stay kept: one that is
            // refused makes the copy go through the other's address
            bool changed = true;
            while (changed)
            {
                changed = false;
                foreach (BytecodeBlock block in function.Blocks)
                {
                    foreach (BytecodeInstruction ip in CodeOf(block))
                    {
                        if (ip.Op != Op.StructStore || ip.Args.Length < 2
                            || SlotOf(ip.Args[0]) is not int into || SlotOf(ip.Args[1]) is not int from)
                        {
                            continue;
                        }

                        bool intoKept = candidates.ContainsKey(into) && !refused.Contains(into);
                        bool fromKept = candidates.ContainsKey(from) && !refused.Contains(from);
                        if (intoKept && !fromKept && addressed.Add(into))
                        {
                            changed = true;
                        }

                        if (fromKept && !intoKept && addressed.Add(from))
                        {
                            changed = true;
                        }
                    }
                }
            }

            int words = 0;
            foreach ((int slot, TypeSymbol type) in candidates.OrderBy(c => c.Key))
            {
                if (refused.Contains(slot))
                {
                    continue;
                }

                int fields = RuntimeLayout.Of(type).Shapes.Length;
                _frameStructs[slot] = (first + words, fields, type, addressed.Contains(slot));
                words += 1 + fields;
            }

            // A register read from a kept struct is that struct from here on (its word holds the block's address)
            foreach ((int register, int slot) in loaded)
            {
                if (_frameStructs.ContainsKey(slot)) _loadedStructs[register] = slot;
            }

            // Only into a struct that stays in the frame, and one of the type made (else the copy reads a real object)
            foreach ((int register, int into) in zeroNews)
            {
                if (_frameStructs.TryGetValue(into, out var kept) && ReferenceEquals(kept.Type, news[register])) _zeroNews[register] = into;
            }

            return words;
        }

        // The struct kept in the frame an operand names, if it names one
        private (int Base, int Fields, TypeSymbol Type, bool Addressed)? FrameStructOf(in BytecodeOperand operand)
            => SlotOf(operand) is int slot && _frameStructs.TryGetValue(slot, out var kept) ? kept : null;

        // The slot an operand names: the slot itself, or the register its alloca made
        private int? SlotOf(in BytecodeOperand operand) => operand.Kind switch
        {
            OperandKind.Slot => operand.Index,
            OperandKind.Register when _slotOfRegister.TryGetValue(operand.Index, out int slot) => slot,
            OperandKind.Register when _loadedStructs.TryGetValue(operand.Index, out int loaded) => loaded,
            _ => null,
        };

        // A register a call's struct result is in: an object the callee made, always there to be read
        private bool IsStructResult(in BytecodeOperand operand)
            => operand.Kind == OperandKind.Register && _structResults.Contains(operand.Index);

        // A by-value struct parameter: the caller's struct, always there to be read
        private bool IsStructParameter(in BytecodeOperand operand)
            => operand.Kind == OperandKind.Parameter && !_addressParameters.Contains(operand.Index)
                && operand.Index < function.ParameterTypes.Count && function.ParameterTypes[operand.Index].Kind == BytecodeTypeKind.Struct;

        private static FieldSymbol[] FieldsOf(TypeSymbol type)
        {
            RuntimeLayout layout = RuntimeLayout.Of(type);
            var fields = new FieldSymbol[layout.Shapes.Length];
            foreach ((FieldSymbol field, int index) in layout.Indices)
            {
                if (index < fields.Length)
                {
                    fields[index] = field;
                }
            }

            return fields;
        }

        // The member an `any` is asked for, by its name's id
        private void NameDynamic(BytecodeInstruction ip)
        {
            Pending made = _code[^1];
            made.Instruction.Table = (long*)(nint)ForgeExceptions.Name((string)ip.SiteTarget!);
            _code[^1] = made;
        }

        private void NameField(BytecodeInstruction ip)
        {
            Pending made = _code[^1];
            made.Instruction.Table = (long*)(nint)ForgeExceptions.Name(((FieldSymbol)ip.Symbol!).Name);
            _code[^1] = made;
        }

        // The word of an object a field is at: after the type id, at RuntimeLayout's index, which is the
        // same in every class deriving from the one that declared it (a base's fields come first)
        private static int? FieldWord(BytecodeInstruction ip)
        {
            if (ip.Symbol is not FieldSymbol { IsStatic: false } field || field.Container is not TypeSymbol owner)
            {
                return null;
            }

            int index = RuntimeLayout.IndexOf(owner, field);
            return index < 0 ? null : 1 + index;
        }

        // A virtual or interface call: the callee found through the receiver's type id in a table of
        // every class's override (ForgeModule.DispatchTable)
        private bool LowerVirtualCall(BytecodeInstruction ip)
        {
            if (ip.Symbol is not MethodSymbol method || ip.Args.Length == 0)
            {
                return Fail("a virtual call with no method");
            }

            // A method the runtime implements: an override if the object's class has one, else its own
            if (method.Intrinsic != Intrinsic.None)
            {
                if (TypeOf(ip.Args[0]).Kind != BytecodeTypeKind.Ptr)
                {
                    return LowerIntrinsic(ip, method);
                }

                ForgeCallee** overrides = module.DispatchTable(method, out int known);
                if (!LowerSite(ip, null, overrides, known, BytecodeType.Long, method.Name))
                {
                    return false;
                }

                Pending dispatch = _code[^1];
                dispatch.Instruction.Handler = &ForgeOps.CallOverride<Whole>;
                dispatch.Name = "override " + method.Name;
                _code[^1] = dispatch;
                return LowerIntrinsic(ip, method);
            }

            ForgeCallee** targets = module.DispatchTable(method, out int count);
            return LowerSite(ip, null, targets, count, ip.Type, method.Name);
        }

        // A direct call to a function of the module: the callee lowered too (or being lowered: a
        // recursive call), the arguments copied into its frame, which starts where this one ends
        private bool LowerCall(BytecodeInstruction ip)
        {
            if (ip.Symbol is not MethodSymbol method)
            {
                return Fail("a call with no method");
            }

            if (module.Resolve(method) is not { } target)
            {
                // An intrinsic, a standard host function run natively, or one a host binds (or nothing
                // does: the interpreter's fault when called), all lowered where the call is
                return LowerIntrinsic(ip, method);
            }

            // The library's small double math (Clamp, Min, Max, Abs, Sin, Sqrt...) as one native
            // instruction rather than a frame: what a game's per-frame expressions are made of
            if (ip.Op == Op.Call && (LowerBulk(ip, method, target) || LowerMath(ip, method, ip.Args)))
            {
                return true;
            }

            ForgeCallee* callee = module.Prepare(target, out string? why);
            if (callee == null)
            {
                return Fail($"a call to {target.Name} ({why})");
            }

            return LowerSite(ip, callee, null, 0, target.ReturnType, target.Name);
        }

        private bool LowerBulk(BytecodeInstruction ip, MethodSymbol method, BytecodeFunction target)
        {
            MethodSymbol definition = method.InstantiatedFrom ?? method;
            if (definition.File is not { } file || !StandardLibrary.Owns(file)) return false;
            if (definition.QualifiedName != "System.Arrays.fill")
                return LowerBulkCopy(ip, method, definition);
            if (ip.Args.Length != 2 || target.ParameterTypes.Count != 2 || !target.ParameterTypes[1].IsNumeric)
                return false;

            // Generic MethodSymbols retain T in their signature; the monomorphised bytecode
            // function carries the actual element representation (also when loaded from ASLX).
            BytecodeType element = target.ParameterTypes[1];
            int source = Word(ip.Args[0]), value = Word(ip.Args[1]);
            if (source < 0 || value < 0) return false;
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = element.Width switch
            {
                1 => &ForgeBulk.Fill<byte>,
                4 => &ForgeBulk.Fill<uint>,
                _ => &ForgeBulk.Fill<ulong>,
            };
            Emit(handler, Destination(ip, out _, out _), source, value);
            Pending made = _code[^1];
            made.Instruction.D = element.Kind == BytecodeTypeKind.F32 ? 1 : 0;
            made.Name = "fill " + element;
            _code[^1] = made;
            return true;
        }

        private bool LowerBulkCopy(BytecodeInstruction ip, MethodSymbol method, MethodSymbol definition)
        {
            bool slice = definition.QualifiedName == "System.Arrays.slice";
            if ((!slice && definition.QualifiedName != "System.Arrays.concat") || ip.Args.Length != (slice ? 3 : 2)
                || definition.TypeParameters.Count != 1 || method.TypeArguments.Count != 1
                || definition.ReturnType is not ArrayType { Element: TypeParameterType parameter }
                || !ReferenceEquals(parameter.Symbol, definition.TypeParameters[0])) return false;
            if (slice && (method.Parameters.Count != 3 || method.Parameters[1].Type.Kind != TypeKind.Int
                || method.Parameters[2].Type.Kind != TypeKind.Any)) return false;

            // TypeArguments survive lowering and ASLX loading even after the callee's bytecode has
            // been released. The generic signature itself still contains T.
            ASLType declared = method.TypeArguments[0];
            BytecodeType element = BytecodeType.Of(declared);
            if (!element.IsNumeric) return false;
            int source = Word(ip.Args[0]), other = Word(ip.Args[1]);
            int end = slice ? Word(ip.Args[2]) : 0;
            if (source < 0 || other < 0 || end < 0) return false;
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = (slice, element.Kind) switch
            {
                (true, BytecodeTypeKind.I1 or BytecodeTypeKind.I8) => &ForgeBulk.Slice<BulkByteCopy>,
                (false, BytecodeTypeKind.I1 or BytecodeTypeKind.I8) => &ForgeBulk.Concat<BulkByteCopy>,
                (true, BytecodeTypeKind.I32) => &ForgeBulk.Slice<BulkIntCopy>,
                (false, BytecodeTypeKind.I32) => &ForgeBulk.Concat<BulkIntCopy>,
                (true, BytecodeTypeKind.F32) => &ForgeBulk.Slice<BulkSingleCopy>,
                (false, BytecodeTypeKind.F32) => &ForgeBulk.Concat<BulkSingleCopy>,
                (true, _) => &ForgeBulk.Slice<BulkLongCopy>,
                _ => &ForgeBulk.Concat<BulkLongCopy>,
            };
            Emit(handler, Destination(ip, out _, out _), source, other, d: end);
            Pending made = _code[^1];
            made.Instruction.Table = (long*)(nuint)ForgeArrays.Info(declared);
            made.Name = (slice ? "slice " : "concat ") + element;
            _code[^1] = made;
            return true;
        }

        private bool LowerMath(BytecodeInstruction ip, MethodSymbol method, BytecodeOperand[] args)
        {
            if (!ForgeLibrary.MathSignature(method, out string letters, out char returns) || letters.Length != args.Length
                || !ForgeLibrary.FindMath(method.QualifiedName, letters, returns, out var handler, out long* table))
            {
                return false;
            }

            foreach (BytecodeOperand arg in args)
            {
                if (Word(arg) < 0)
                {
                    return false;
                }
            }

            // A real lands only in a real local, an integer only in an integer one of its width
            int to = Destination(ip, out int width, out bool isFloat);
            bool real = returns is 'd' or 'f';
            if (ip.ResultIsSlot && (isFloat != real || (returns == 'd' && width != 8) || (returns == 'i' && width != 4)
                || (returns == 'l' && width != 8)))
            {
                return false;
            }

            Emit(handler, to, Word(args[0]), args.Length > 1 ? Word(args[1]) : 0);
            Pending made = _code[^1];
            made.Instruction.Table = table;
            made.Instruction.D = args.Length > 2 ? Word(args[2]) : 0;
            _code[^1] = made;

            // A yes or no lands as 0 or 1 in a narrower local
            if (returns == 'b' && ip.ResultIsSlot && width < 8)
            {
                Emit(FitCopy(width), to, to, 0);
            }

            return true;
        }

        private bool LowerSite(
            BytecodeInstruction ip, ForgeCallee* callee, ForgeCallee** targets, int targetCount, BytecodeType returns, string name)
        {
            // An invoke's last two operands are its edges: where it goes on, and where a throw lands
            bool invoke = ip.Op == Op.Invoke;
            int count = invoke ? ip.Args.Length - 2 : ip.Args.Length;
            var site = (ForgeCallSite*)module.Allocate(sizeof(ForgeCallSite) + (count * sizeof(int)));
            site->Callee = callee;
            site->Targets = targets;
            site->TargetCount = targetCount;
            site->ArgumentCount = count;
            site->Name = ForgeExceptions.Name(name);
            int* arguments = ForgeCallSite.Arguments(site);
            for (int k = 0; k < count; k++)
            {
                int word = Word(ip.Args[k]);
                if (word < 0)
                {
                    return Fail("an argument the core cannot read");
                }

                arguments[k] = word;
            }

            // A real by where it lands as much as by what the callee says: a call through a generic
            // interface is typed T, and a T that is a double lands in a double local
            int to = Destination(ip, out int width, out bool isFloat);
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler;
            if (returns.IsFloat || (ip.ResultIsSlot && isFloat))
            {
                if (ip.ResultIsSlot && !isFloat)
                {
                    return false;
                }

                handler = (width == 4 && isFloat, count) switch
                {
                    (true, 0) => &ForgeOps.CallReal<Single32, NoArguments>,
                    (true, 1) => &ForgeOps.CallReal<Single32, OneArgument>,
                    (true, 2) => &ForgeOps.CallReal<Single32, TwoArguments>,
                    (true, 3) => &ForgeOps.CallReal<Single32, ThreeArguments>,
                    (true, _) => &ForgeOps.CallReal<Single32, SiteArguments>,
                    (false, 0) => &ForgeOps.CallReal<Double64, NoArguments>,
                    (false, 1) => &ForgeOps.CallReal<Double64, OneArgument>,
                    (false, 2) => &ForgeOps.CallReal<Double64, TwoArguments>,
                    (false, 3) => &ForgeOps.CallReal<Double64, ThreeArguments>,
                    (false, _) => &ForgeOps.CallReal<Double64, SiteArguments>,
                };
            }
            else
            {
                if (isFloat)
                {
                    return false;
                }

                handler = (width, count) switch
                {
                    (4, 0) => &ForgeOps.Call<Int32Wide, NoArguments>,
                    (4, 1) => &ForgeOps.Call<Int32Wide, OneArgument>,
                    (4, 2) => &ForgeOps.Call<Int32Wide, TwoArguments>,
                    (4, 3) => &ForgeOps.Call<Int32Wide, ThreeArguments>,
                    (4, _) => &ForgeOps.Call<Int32Wide, SiteArguments>,
                    (1, 0) => &ForgeOps.Call<ByteWide, NoArguments>,
                    (1, 1) => &ForgeOps.Call<ByteWide, OneArgument>,
                    (1, 2) => &ForgeOps.Call<ByteWide, TwoArguments>,
                    (1, 3) => &ForgeOps.Call<ByteWide, ThreeArguments>,
                    (1, _) => &ForgeOps.Call<ByteWide, SiteArguments>,
                    (_, 0) => &ForgeOps.Call<Whole, NoArguments>,
                    (_, 1) => &ForgeOps.Call<Whole, OneArgument>,
                    (_, 2) => &ForgeOps.Call<Whole, TwoArguments>,
                    (_, 3) => &ForgeOps.Call<Whole, ThreeArguments>,
                    (_, _) => &ForgeOps.Call<Whole, SiteArguments>,
                };
            }

            // Up to three arguments ride on the instruction itself (IArguments)
            Emit(handler, to, count > 0 ? arguments[0] : 0, count > 1 ? arguments[1] : 0, name: "call " + name,
                d: count > 2 ? arguments[2] : 0);
            Pending made = _code[^1];
            made.Site = site;
            if (invoke)
            {
                made.Taken = ip.Args[^2].Block;
                made.NotTaken = ip.Args[^1].Block;
            }

            _code[^1] = made;
            return true;
        }

        private bool Branch(
            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, BytecodeOperand[] args, int a0, int a1,
            [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(handler))] string name = "")
        {
            if (a0 < 0 || a1 < 0 || args.Length < 4)
            {
                return false;
            }

            if (Carry(ref handler, args, a0, a1, out long carried))
            {
                EmitCarrying(handler, 0, a0, carried, args[2].Block, args[3].Block, name);
                return true;
            }

            Emit(handler, 0, a0, a1, args[2].Block, args[3].Block, name);
            return true;
        }

        private bool Int<TOp>(BytecodeInstruction ip, int a0, int a1, bool checkedDivisor = false)
            where TOp : struct, IIntOp
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (a0 < 0 || a1 < 0 || isFloat)
            {
                return false;
            }

            if (checkedDivisor)
            {
                Emit(width switch
                {
                    4 => &ForgeOps.IntChecked<TOp, Int32Wide>,
                    1 => &ForgeOps.IntChecked<TOp, ByteWide>,
                    _ => &ForgeOps.IntChecked<TOp, Whole>,
                }, to, a0, a1);
                return true;
            }

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = width switch
            {
                4 => &ForgeOps.Int<TOp, Int32Wide>,
                1 => &ForgeOps.Int<TOp, ByteWide>,
                _ => &ForgeOps.Int<TOp, Whole>,
            };
            if (Carry(ref handler, ip.Args, a0, a1, out long carried))
            {
                EmitCarrying(handler, to, a0, carried, null, null, NameOf(ip));
                return true;
            }

            Emit(handler, to, a0, a1, name: NameOf(ip));
            return true;
        }

        private bool Real<TOp>(BytecodeInstruction ip, int a0, int a1)
            where TOp : struct, IRealOp
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (a0 < 0 || a1 < 0 || (ip.ResultIsSlot && !isFloat))
            {
                return false;
            }

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = width == 4 ? &ForgeOps.Real<TOp, Single32> : &ForgeOps.Real<TOp, Double64>;
            if (Carry(ref handler, ip.Args, a0, a1, out long carried))
            {
                EmitCarrying(handler, to, a0, carried, null, null, NameOf(ip));
                return true;
            }

            Emit(handler, to, a0, a1, name: NameOf(ip));
            return true;
        }

        private bool CompareInt<TTest>(BytecodeInstruction ip, int a0, int a1)
            where TTest : struct, IIntTest
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (a0 < 0 || a1 < 0 || isFloat)
            {
                return false;
            }

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = width switch
            {
                4 => &ForgeOps.CompareInt<TTest, Int32Wide>,
                1 => &ForgeOps.CompareInt<TTest, ByteWide>,
                _ => &ForgeOps.CompareInt<TTest, Whole>,
            };
            if (Carry(ref handler, ip.Args, a0, a1, out long carried))
            {
                EmitCarrying(handler, to, a0, carried, null, null, NameOf(ip));
                return true;
            }

            Emit(handler, to, a0, a1, name: NameOf(ip));
            return true;
        }

        private bool CompareReal<TTest>(BytecodeInstruction ip, int a0, int a1)
            where TTest : struct, IRealTest
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (a0 < 0 || a1 < 0 || isFloat)
            {
                return false;
            }

            delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = width switch
            {
                4 => &ForgeOps.CompareReal<TTest, Int32Wide>,
                1 => &ForgeOps.CompareReal<TTest, ByteWide>,
                _ => &ForgeOps.CompareReal<TTest, Whole>,
            };
            if (Carry(ref handler, ip.Args, a0, a1, out long carried))
            {
                EmitCarrying(handler, to, a0, carried, null, null, NameOf(ip));
                return true;
            }

            Emit(handler, to, a0, a1, name: NameOf(ip));
            return true;
        }

        // A copy or a negation, its handler chosen by where its result lands
        private bool Unary(BytecodeInstruction ip, int from, bool real, bool negate)
        {
            int to = Destination(ip, out int width, out bool isFloat);
            if (from < 0)
            {
                return false;
            }

            if (real)
            {
                if (ip.ResultIsSlot && !isFloat)
                {
                    return false;
                }

                Emit(negate ? FitNegateReal(width, isFloat) : FitCopyReal(width, isFloat), to, from, 0);
            }
            else
            {
                if (isFloat)
                {
                    return false;
                }

                Emit(negate ? FitNegate(width) : FitCopy(width), to, from, 0);
            }

            return true;
        }

        private bool Conversion(BytecodeInstruction ip, int from)
        {
            BytecodeType source = ip.SecondType;
            BytecodeType target = ip.Type;
            int to = Destination(ip, out int width, out bool isFloat);
            if (from < 0 || !source.IsNumeric || !target.IsNumeric)
            {
                return false;
            }

            if (target.IsFloat)
            {
                if (ip.ResultIsSlot && !isFloat)
                {
                    return false;
                }

                bool single = target.Kind == BytecodeTypeKind.F32 || width == 4;
                if (source.IsFloat)
                {
                    Emit(single ? &ForgeOps.CopyReal<Single32> : &ForgeOps.CopyReal<Double64>, to, from, 0);
                }
                else if (target.Kind == BytecodeTypeKind.F32)
                {
                    Emit(&ForgeOps.IntToSingle<Single32>, to, from, 0);
                }
                else
                {
                    Emit(single ? &ForgeOps.IntToReal<Single32> : &ForgeOps.IntToReal<Double64>, to, from, 0);
                }

                return true;
            }

            if (isFloat)
            {
                return false;
            }

            // The narrower of the conversion's width and the destination's
            int narrow = target.Kind switch
            {
                BytecodeTypeKind.I8 => 1,
                BytecodeTypeKind.I32 => 4,
                _ => 8,
            };
            int fit = Math.Min(narrow, width);
            if (source.IsFloat)
            {
                Emit(ip.DeclaredType?.Kind == TypeKind.Char ? &ForgeOps.RealToInt<CharWide> : fit switch
                {
                    4 => &ForgeOps.RealToInt<Int32Wide>,
                    1 => &ForgeOps.RealToInt<ByteWide>,
                    _ => &ForgeOps.RealToInt<Whole>,
                }, to, from, 0);
            }
            else if (target.Kind == BytecodeTypeKind.I1)
            {
                Emit(&ForgeOps.ToBool<Whole>, to, from, 0);
            }
            else
            {
                Emit(FitCopy(fit), to, from, 0);
            }

            return true;
        }

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> FitCopy(int width) => width switch
        {
            4 => &ForgeOps.Copy<Int32Wide>,
            1 => &ForgeOps.Copy<ByteWide>,
            _ => &ForgeOps.Copy<Whole>,
        };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> FitCopyReal(int width, bool isFloat)
            => width == 4 && isFloat ? &ForgeOps.CopyReal<Single32> : &ForgeOps.CopyReal<Double64>;

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> FitNegate(int width) => width switch
        {
            4 => &ForgeOps.Negate<Int32Wide>,
            1 => &ForgeOps.Negate<ByteWide>,
            _ => &ForgeOps.Negate<Whole>,
        };

        private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> FitNegateReal(int width, bool isFloat)
            => width == 4 && isFloat ? &ForgeOps.NegateReal<Single32> : &ForgeOps.NegateReal<Double64>;

        // A lowered instruction before its targets are pointers
        private struct Pending
        {
            public string Name;
            public ForgeInstruction Instruction;
            public BytecodeBlock? Taken;
            public BytecodeBlock? NotTaken;
            public long[]? Cases;
            public BytecodeBlock[]? CaseTargets;
            public ForgeCallSite* Site;
        }
    }
}
