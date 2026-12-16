#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Forge;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Propagates a direct callee's answer when every normal exit returns the same immediate.</summary>
internal static class ReturnFacts
{
    public static void Run(BytecodeModule module)
    {
        var known = new Dictionary<MethodSymbol, BytecodeOperand>();
        foreach (BytecodeFunction function in module.Functions)
            Record(function, known);
        if (known.Count == 0) return;

        // Only a new answer can expose more work. Keep the reverse edges between bodies,
        // not instruction indices, since optimizing a caller can remove a whole branch.
        var callers = new Dictionary<MethodSymbol, List<int>>();
        var queued = new bool[module.Functions.Count];
        var pending = new Queue<int>();
        long budget = 0;
        void Schedule(int index)
        {
            if (queued[index]) return;
            queued[index] = true;
            pending.Enqueue(index);
        }

        foreach (BytecodeFunction function in module.Functions)
            foreach (BytecodeBlock block in function.Blocks)
            {
                budget += 8L * block.Instructions.Count;
                foreach (BytecodeInstruction ip in block.Instructions)
                {
                    if (Target(ip) is not { } method) continue;
                    if (!callers.TryGetValue(method, out var sites)) callers[method] = sites = [];
                    if (sites.Count == 0 || sites[^1] != function.Index) sites.Add(function.Index);
                    if (known.ContainsKey(method)) Schedule(function.Index);
                }
            }

        var replacements = new Dictionary<int, BytecodeOperand>();
        while (pending.TryDequeue(out int index))
        {
            queued[index] = false;
            BytecodeFunction caller = module.Functions[index];
            replacements.Clear();
            foreach (BytecodeBlock block in caller.Blocks)
            {
                // Bound repeated analysis of callers with many independent callees.
                budget -= block.Instructions.Count;
                if (budget < 0) return;
                foreach (BytecodeInstruction ip in block.Instructions)
                    if (Target(ip) is { } method && known.TryGetValue(method, out var value) && Fits(value, ip.Type))
                        replacements[ip.Result] = value;
            }

            // Substitute register reads only. The call still evaluates its arguments, runs
            // its side effects and can unwind before the register acquires a value.
            if (Optimise.Rewrite(caller, replacements) == 0) continue;
            Optimise.Run(caller);
            if (Record(caller, known) && callers.TryGetValue(caller.Symbol!, out var users))
                foreach (int user in users) Schedule(user);
        }
    }

    private static MethodSymbol? Target(BytecodeInstruction ip)
        => ip.Op is Op.Call or Op.Invoke && !ip.Dispatches && ip.HasResult && !ip.ResultIsSlot && ip.Type.IsNumeric
            ? ip.Symbol as MethodSymbol : null;

    private static bool Record(BytecodeFunction function, Dictionary<MethodSymbol, BytecodeOperand> known)
    {
        if (!function.ReturnType.IsNumeric || function.Symbol is not { } method || known.ContainsKey(method)) return false;
        BytecodeOperand answer = default;
        foreach (BytecodeBlock block in function.Blocks)
        {
            var code = block.Instructions;
            if (code.Count == 0 || code[^1].Op != Op.Ret) continue;
            if (code[^1].Operands is not [var value]) return false;
            // A direct recursive return forwards the next frame's answer. Every finite
            // normal return still has to reach a base case, and at least one must exist.
            if (value.Kind == OperandKind.Register && code.Count >= 2 && code[^2] is { Op: Op.Call } call
                && call.Result == value.Index && Target(call) == method) continue;
            if (!Fits(value, function.ReturnType)) return false;
            // Use the bits for floating point. The sign of zero affects later divisions.
            if (!answer.IsNone && value.Constant != answer.Constant) return false;
            answer = value;
        }

        const Modifier dispatched = Modifier.Abstract | Modifier.Virtual | Modifier.Override | Modifier.Extern | Modifier.Async;
        if (answer.IsNone || method.Kind != SymbolKind.Method || method.IsScriptBody || (method.Modifiers & dispatched) != 0
            || method.Intrinsic != Intrinsic.None || method.IsInstantiation || method.InstantiatedFrom != null
            || method.TypeParameters.Count != 0 || method.Container is not TypeSymbol { TypeParameters.Count: 0 } owner
            || owner.AggregateKind is not (AggregateKind.Class or AggregateKind.Struct)
            || method.File is not { } file || StandardLibrary.Owns(file) || ForgeLibrary.IsNativeMath(method)) return false;

        known.Add(method, answer);
        return true;
    }

    // ASLX carries wide integers in registers. Never substitute those as immediate operands.
    private static bool Fits(BytecodeOperand value, BytecodeType type) => value.Kind switch
    {
        OperandKind.Immediate => type.IsInteger && value.Constant is >= int.MinValue and <= int.MaxValue
            && (type.Kind != BytecodeTypeKind.I1 || value.Constant is 0 or 1)
            && (type.Kind != BytecodeTypeKind.I8 || value.Constant is >= byte.MinValue and <= byte.MaxValue),
        OperandKind.ImmediateReal => type.IsFloat
            && (type.Kind != BytecodeTypeKind.F32 || BitConverter.DoubleToInt64Bits((float)value.RealValue) == value.Constant),
        _ => false,
    };
}
