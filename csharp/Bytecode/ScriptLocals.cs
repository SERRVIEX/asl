#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Bytecode;

using ASL.Semantics;
using ASL.Syntax;

/// <summary>Gives private numeric script variables a frame slot when only one invocation can observe them.</summary>
internal static class ScriptLocals
{
    // Wait for the complete module. A nested function, another file in the module or a ref argument
    // may still name the same storage even if the script body never calls that function directly.
    public static void Run(BytecodeModule module)
    {
        if (!module.Functions.Any(f => f.Blocks.Count > 1 && f.Symbol is { IsScriptBody: true })) return;

        var shared = new HashSet<FieldSymbol>();
        foreach (BytecodeFunction function in module.Functions)
        {
            var body = function.Symbol is { IsScriptBody: true } script ? script.Container : null;
            foreach (BytecodeBlock block in function.Blocks)
                foreach (BytecodeInstruction ip in block.Instructions)
                    if (ip.Symbol is FieldSymbol { SetByScript: true } field
                        && (body != field.Container || ip.Op is not (Op.StaticLoad or Op.StaticStore)
                            || !ip.Type.IsNumeric || (field.Modifiers & Modifier.Private) == 0))
                        shared.Add(field);
        }

        foreach (BytecodeFunction function in module.Functions)
            if (function.Symbol is { IsScriptBody: true } && function.Blocks.Count > 1)
                Promote(function, shared);
    }

    private static void Promote(BytecodeFunction function, HashSet<FieldSymbol> shared)
    {
        var fields = new HashSet<FieldSymbol>();
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (ip.Unwind != null || ip.Op is Op.Invoke or Op.ThrowTo or Op.LandingPad or Op.Resume) return;
                if (ip.Op == Op.StaticLoad && ip.Symbol is FieldSymbol { SetByScript: true } field
                    && !shared.Contains(field)) fields.Add(field);
            }
        if (fields.Count == 0) return;

        ExcludeLiveAcrossCalls(function, fields);
        if (fields.Count == 0) return;

        // Allocate in first-use order so image bytes are independent of hash table iteration.
        var slots = new Dictionary<FieldSymbol, BytecodeOperand>();
        var locals = new List<BytecodeInstruction>();
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
            {
                if (ip.Symbol is not FieldSymbol field || !fields.Contains(field)) continue;
                if (!slots.TryGetValue(field, out BytecodeOperand slot))
                {
                    int register = function.NextRegister();
                    locals.Add(new BytecodeInstruction
                    {
                        Op = Op.Alloca, Result = register, Type = ip.Type, IntConstant = 1, Span = ip.Span,
                    });
                    slots.Add(field, slot = BytecodeOperand.Register(register));
                }

                ip.Symbol = null;
                ip.Op = ip.Op == Op.StaticLoad ? Op.Load : Op.Store;
                ip.Operands.Add(slot);
            }

        List<BytecodeInstruction> entry = function.Blocks[0].Instructions;
        int first = 0;
        while (first < entry.Count && entry[first].Op == Op.Alloca) first++;
        entry.InsertRange(first, locals);
        Optimise.Run(function);
    }

    // A read reachable from entry without a write observes the previous run. A read live across
    // a callback could observe a nested run. Both need the original field, even for private data.
    private static void ExcludeLiveAcrossCalls(BytecodeFunction function, HashSet<FieldSymbol> fields)
    {
        // Keep the input set fixed. Live sets then only grow, so the size check below
        // detects convergence even as callbacks disqualify more fields.
        var candidates = new HashSet<FieldSymbol>(fields);
        var live = function.Blocks.Select(_ => new HashSet<FieldSymbol>()).ToArray();
        var needed = new HashSet<FieldSymbol>();
        bool changed;
        do
        {
            changed = false;
            for (int b = function.Blocks.Count - 1; b >= 0; b--)
            {
                List<BytecodeInstruction> code = function.Blocks[b].Instructions;
                needed.Clear();
                for (int i = code.Count - 1; i >= 0; i--)
                {
                    BytecodeInstruction ip = code[i];
                    foreach (BytecodeOperand operand in ip.Operands)
                        if (operand.Block is { } target) needed.UnionWith(live[target.Index]);
                    foreach (BytecodeBlock target in ip.CaseTargets) needed.UnionWith(live[target.Index]);
                    if (Ops.MayCall(ip.Op)) fields.ExceptWith(needed);

                    if (ip.Symbol is not FieldSymbol field || !candidates.Contains(field)) continue;
                    if (ip.Op == Op.StaticStore) needed.Remove(field);
                    if (ip.Op == Op.StaticLoad) needed.Add(field);
                }

                if (needed.Count == live[b].Count) continue;
                (live[b], needed) = (needed, live[b]);
                changed = true;
            }
        } while (changed && fields.Count > 0);
        fields.ExceptWith(live[0]);
    }
}
