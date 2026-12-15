#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Value reuse without moving work across branches, calls or exception entries.</summary>
internal static class CommonExpressions
{
    public static int Run(BytecodeFunction function)
    {
        ArgumentNullException.ThrowIfNull(function);
        if (function.Blocks.Count == 0) return 0;

        var flow = new Dominance(function);
        int changed = ForwardLocals(function, flow);
        Dictionary<int, Location> definitions = Definitions(function);
        var replacements = new Dictionary<int, BytecodeOperand>();
        var available = new Dictionary<Expression, int>();
        var work = new Stack<(int Block, List<Expression>? Added)>();
        work.Push((flow.Root, null));
        while (work.TryPop(out var step))
        {
            if (step.Added is { } leaving)
            {
                foreach (Expression key in leaving) available.Remove(key);
                continue;
            }

            var added = new List<Expression>();
            work.Push((step.Block, added));
            if (step.Block != flow.Root)
            {
                BytecodeBlock block = function.Blocks[step.Block];
                for (int i = 0; i < block.Instructions.Count; i++)
                {
                    BytecodeInstruction ip = block.Instructions[i];
                    Rewrite(ip, replacements);
                    if (!ip.HasResult || ip.ResultIsSlot || !Pure(ip) || ip.Operands.Count is < 1 or > 2) continue;
                    Location here = definitions[ip.Result];
                    if (ip.Operands.Any(o => !Stable(o, here, definitions, flow))) continue;

                    var key = new Expression(ip.Op, ip.Type, ip.SecondType, ip.DeclaredType?.Kind == TypeKind.Char, Value.Of(ip.Operands[0]),
                        ip.Operands.Count == 2 ? Value.Of(ip.Operands[1]) : default);
                    if (available.TryGetValue(key, out int previous))
                    {
                        replacements[ip.Result] = BytecodeOperand.Register(previous);
                        block.Instructions.RemoveAt(i--);
                        changed++;
                    }
                    else
                    {
                        available.Add(key, ip.Result);
                        added.Add(key);
                    }
                }
            }

            // Sibling paths get their parent's values, never each other's.
            foreach (int child in flow.Children[step.Block]) work.Push((child, null));
        }

        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions) Rewrite(ip, replacements);
        return changed;
    }

    internal static bool Pure(BytecodeInstruction ip) => ip.Type.IsNumeric && ip.Op switch
    {
        Op.Add or Op.Sub or Op.Mul or Op.Neg or Op.And or Op.Or or Op.Xor or Op.Not
            or Op.Shl or Op.Shr or Op.Ushr or Op.CmpEq or Op.CmpNe or Op.CmpLt or Op.CmpLe or Op.CmpGt or Op.CmpGe
            or Op.AddReal or Op.SubReal or Op.MulReal or Op.NegReal or Op.CmpEqReal or Op.CmpNeReal
            or Op.CmpLtReal or Op.CmpLeReal or Op.CmpGtReal or Op.CmpGeReal => true,
        Op.Conv => ip.SecondType.IsNumeric,
        _ => false,
    };

    private static bool Stable(BytecodeOperand operand, Location use, Dictionary<int, Location> definitions, Dominance flow)
        => operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal or OperandKind.Parameter
            || operand.Kind == OperandKind.Register && definitions.TryGetValue(operand.Index, out Location definition)
                && definition.Instruction.Op != Op.Alloca && flow.Before(definition, use);

    // A local that is written once, never passed by address, and read only after its write is just
    // the value it was given. Restrict this to numeric scalars: structs copy and references have GC roots.
    private static int ForwardLocals(BytecodeFunction function, Dominance flow)
    {
        Dictionary<int, Location> definitions = Definitions(function);
        var byRegister = new Dictionary<int, Local>();
        var bySlot = new Dictionary<int, Local>();
        int slot = 0;
        foreach (BytecodeInstruction ip in function.Blocks[0].Instructions)
        {
            if (ip.Op != Op.Alloca) break;
            if (ip.HasResult && ip.Type.IsNumeric && ip.IntConstant <= 1)
            {
                var local = new Local(ip.Type);
                byRegister[ip.Result] = local;
                bySlot[slot] = local;
            }
            slot += (int)Math.Max(ip.IntConstant, 1);
        }
        if (bySlot.Count == 0) return 0;

        foreach (BytecodeBlock block in function.Blocks)
        {
            for (int i = 0; i < block.Instructions.Count; i++)
            {
                BytecodeInstruction ip = block.Instructions[i];
                var here = new Location(block, i, ip);
                if (ip.HasResult && ip.ResultIsSlot && bySlot.TryGetValue(ip.Result, out Local? written)) written.Refused = true;
                for (int k = 0; k < ip.Operands.Count; k++)
                {
                    BytecodeOperand operand = ip.Operands[k];
                    if (operand.Kind == OperandKind.Slot && bySlot.TryGetValue(operand.Index, out Local? read))
                    {
                        if (operand.Width != read.Type.Width || operand.IsFloat != read.Type.IsFloat) read.Refused = true;
                        read.Reads.Add((here, k));
                    }
                    else if (operand.Kind == OperandKind.Register && byRegister.TryGetValue(operand.Index, out Local? local))
                    {
                        if (ip.Op == Op.Load && k == 0 && ip.Operands.Count == 1 && ip.HasResult && !ip.ResultIsSlot && ip.Type == local.Type)
                            local.Loads.Add(here);
                        else if (ip.Op == Op.Store && k == 1 && ip.Operands.Count == 2 && ip.Type == local.Type)
                            local.Writes.Add(here);
                        else local.Refused = true;
                    }
                }
            }
        }

        var replacements = new Dictionary<int, BytecodeOperand>();
        var removed = new HashSet<BytecodeInstruction>();
        foreach (Local local in bySlot.Values)
        {
            if (local.Refused || local.Writes.Count != 1) continue;
            Location store = local.Writes[0];
            BytecodeOperand value = store.Instruction.Operands[0];
            if (!Stable(value, store, definitions, flow) || !SameRepresentation(value, local.Type, function, definitions)) continue;
            if (local.Loads.Any(read => !flow.Before(store, read)) || local.Reads.Any(read => !flow.Before(store, read.At))) continue;

            foreach (Location load in local.Loads)
            {
                replacements[load.Instruction.Result] = value;
                removed.Add(load.Instruction);
            }
            foreach (var read in local.Reads) read.At.Instruction.Operands[read.Operand] = value;
            removed.Add(store.Instruction);
        }

        foreach (BytecodeBlock block in function.Blocks)
        {
            block.Instructions.RemoveAll(removed.Contains);
            foreach (BytecodeInstruction ip in block.Instructions) Rewrite(ip, replacements);
        }
        return removed.Count;
    }

    private static bool SameRepresentation(BytecodeOperand value, BytecodeType type, BytecodeFunction function, Dictionary<int, Location> definitions)
        => value.Kind switch
        {
            OperandKind.Parameter => value.Index < function.ParameterTypes.Count && function.ParameterTypes[value.Index] == type,
            OperandKind.Register when definitions.TryGetValue(value.Index, out Location definition)
                => (Ops.IsComparison(definition.Instruction.Op) ? BytecodeType.Bool : definition.Instruction.Type) == type,
            OperandKind.Immediate => type.Kind switch
            {
                BytecodeTypeKind.I1 => value.Constant is 0 or 1,
                BytecodeTypeKind.I8 => value.Constant is >= byte.MinValue and <= byte.MaxValue,
                BytecodeTypeKind.I32 => value.Constant is >= int.MinValue and <= int.MaxValue,
                BytecodeTypeKind.I64 => true,
                _ => false,
            },
            OperandKind.ImmediateReal => type.Kind == BytecodeTypeKind.F64 || type.Kind == BytecodeTypeKind.F32
                && BitConverter.DoubleToInt64Bits((double)(float)value.RealValue) == value.Constant,
            _ => false,
        };

    private static Dictionary<int, Location> Definitions(BytecodeFunction function)
    {
        var result = new Dictionary<int, Location>();
        foreach (BytecodeBlock block in function.Blocks)
            for (int i = 0; i < block.Instructions.Count; i++)
                if (block.Instructions[i] is { HasResult: true, ResultIsSlot: false } ip)
                    result[ip.Result] = new Location(block, i, ip);
        return result;
    }

    private static void Rewrite(BytecodeInstruction ip, Dictionary<int, BytecodeOperand> replacements)
    {
        for (int i = 0; i < ip.Operands.Count; i++)
        {
            BytecodeOperand operand = ip.Operands[i];
            while (operand.Kind == OperandKind.Register && replacements.TryGetValue(operand.Index, out BytecodeOperand next)) operand = next;
            ip.Operands[i] = operand;
        }
    }

    internal readonly record struct Location(BytecodeBlock Block, int Index, BytecodeInstruction Instruction);
    private readonly record struct Value(OperandKind Kind, int Index, long Bits, int Width, bool IsFloat)
    {
        public static Value Of(BytecodeOperand operand) => new(operand.Kind, operand.Index, operand.Constant, operand.Width, operand.IsFloat);
    }
    private readonly record struct Expression(Op Op, BytecodeType Type, BytecodeType From, bool Character, Value Left, Value Right);
    private sealed class Local(BytecodeType type)
    {
        public readonly BytecodeType Type = type;
        public readonly List<Location> Writes = [];
        public readonly List<Location> Loads = [];
        public readonly List<(Location At, int Operand)> Reads = [];
        public bool Refused;
    }

    internal sealed class Dominance
    {
        private readonly Dictionary<BytecodeBlock, int> _indices;
        private readonly int[] _enter;
        private readonly int[] _leave;
        public int Root { get; }
        public List<int>[] Children { get; }

        public Dominance(BytecodeFunction function)
        {
            Root = function.Blocks.Count;
            _indices = function.Blocks.Select((block, i) => (block, i)).ToDictionary(pair => pair.block, pair => pair.i);
            var successors = Enumerable.Range(0, Root + 1).Select(_ => new HashSet<int>()).ToArray();
            var predecessors = Enumerable.Range(0, Root + 1).Select(_ => new HashSet<int>()).ToArray();
            void Edge(int from, BytecodeBlock target)
            {
                if (!_indices.TryGetValue(target, out int to) || !successors[from].Add(to)) return;
                predecessors[to].Add(from);
            }
            Edge(Root, function.Blocks[0]);
            foreach (BytecodeBlock block in function.Blocks)
            {
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    foreach (BytecodeOperand operand in ip.Operands)
                        if (operand.Block is { } target) Edge(_indices[block], target);
                    foreach (BytecodeBlock target in ip.CaseTargets) Edge(_indices[block], target);
                    // An exception may leave before any given instruction in its block executed.
                    // Treat handlers as independent entries, never inheriting that block's values.
                    if (ip.Unwind is { } unwind) Edge(Root, unwind);
                    if (ip.Op == Op.Invoke && ip.Operands.LastOrDefault().Block is { } handler) Edge(Root, handler);
                }
            }

            var order = new List<int>();
            var visited = new bool[Root + 1];
            var walk = new Stack<(int Block, bool Exit)>();
            walk.Push((Root, false));
            while (walk.TryPop(out var step))
            {
                if (step.Exit) { order.Add(step.Block); continue; }
                if (visited[step.Block]) continue;
                visited[step.Block] = true;
                walk.Push((step.Block, true));
                foreach (int next in successors[step.Block]) walk.Push((next, false));
            }
            order.Reverse();
            int[] rank = new int[Root + 1];
            for (int i = 0; i < order.Count; i++) rank[order[i]] = i;
            int[] parent = Enumerable.Repeat(-1, Root + 1).ToArray();
            parent[Root] = Root;
            int Intersect(int a, int b)
            {
                while (a != b)
                {
                    while (rank[a] > rank[b]) a = parent[a];
                    while (rank[b] > rank[a]) b = parent[b];
                }
                return a;
            }
            bool changed;
            do
            {
                changed = false;
                foreach (int block in order.Skip(1))
                {
                    int common = -1;
                    foreach (int before in predecessors[block])
                        if (parent[before] >= 0) common = common < 0 ? before : Intersect(common, before);
                    if (parent[block] != common) { parent[block] = common; changed = true; }
                }
            } while (changed);

            Children = Enumerable.Range(0, Root + 1).Select(_ => new List<int>()).ToArray();
            for (int i = 0; i < Root; i++) if (parent[i] >= 0) Children[parent[i]].Add(i);
            _enter = Enumerable.Repeat(-1, Root + 1).ToArray();
            _leave = new int[Root + 1];
            int clock = 0;
            walk.Push((Root, false));
            while (walk.TryPop(out var step))
            {
                if (step.Exit) { _leave[step.Block] = clock; continue; }
                _enter[step.Block] = clock++;
                walk.Push((step.Block, true));
                foreach (int child in Children[step.Block]) walk.Push((child, false));
            }
        }

        public bool Before(Location definition, Location use)
        {
            return Dominates(definition.Block, use.Block)
                && (definition.Block != use.Block || definition.Index < use.Index);
        }

        public bool Dominates(BytecodeBlock definition, BytecodeBlock use)
        {
            int a = _indices[definition], b = _indices[use];
            return _enter[a] >= 0 && _enter[b] >= 0 && _enter[a] <= _enter[b] && _enter[b] < _leave[a];
        }
    }
}
