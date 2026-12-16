#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Forge;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Specializes direct calls whose constant arguments reduce a helper to a small inline body.</summary>
internal sealed class FunctionSpecialization
{
    private const int MaxArguments = 8;
    private const int MaxBlocks = 24;
    private const int MaxInstructions = 64;
    private const int MaxInlineCost = 6;
    private const int VariantsPerMethod = 4;
    private const int ModuleAttempts = 128;
    private const int ModuleGrowth = 256;

    private readonly Dictionary<BytecodeFunction, List<Variant>?> _cache = [];
    private int _attempts = ModuleAttempts;
    private int _growth = ModuleGrowth;

    public Inline.Plan? TryPlan(BytecodeFunction callee, BytecodeInstruction call)
    {
        if (call.Dispatches || call.Unwind != null || call.Type != callee.ReturnType || !call.Type.IsNumeric
            || call.Operands.Count is 0 or > MaxArguments || !call.Operands.Exists(IsImmediate)) return null;

        if (!_cache.TryGetValue(callee, out var variants))
        {
            if (_attempts == 0) return null;
            variants = Eligible(callee) ? [] : null;
            _cache.Add(callee, variants);
        }
        if (variants == null) return null;

        // Each parameter has one representation. Compare the actual bits so that
        // signed zeros and distinct real values cannot share an answer.
        Span<long?> bits = stackalloc long?[call.Operands.Count];
        for (int i = 0; i < bits.Length; i++)
        {
            var arg = call.Operands[i];
            if (IsImmediate(arg) && !Fits(arg, callee.ParameterTypes[i])) return null;
            bits[i] = IsImmediate(arg) ? arg.Constant : null;
        }
        foreach (var variant in variants)
            if (bits.SequenceEqual(variant.Bits)) return Charge(variant.Plan);

        // A rejected signature is cached too. Repeated calls must never cause
        // unbounded reanalysis, even for a helper that cannot be simplified.
        if (variants.Count == VariantsPerMethod || _attempts == 0) return null;
        _attempts--;
        var copy = Substitute(callee, call.Operands);
        Optimise.Run(copy);
        var plan = Inline.PlanFor(copy);
        if (plan != null && Cost(plan) > MaxInlineCost) plan = null;
        variants.Add(new Variant(bits.ToArray(), plan));
        return Charge(plan);
    }

    public void Invalidate(BytecodeFunction function) => _cache.Remove(function);

    private static int Cost(Inline.Plan plan) => plan.Body.Count + (plan.DirectReturn ? 0 : 1);

    private Inline.Plan? Charge(Inline.Plan? plan)
    {
        if (plan == null) return null;
        int growth = Math.Max(0, Cost(plan) - 1);
        if (growth > _growth) return null;
        _growth -= growth;
        return plan;
    }

    private static bool IsImmediate(BytecodeOperand operand)
        => operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal;

    private static bool Fits(BytecodeOperand arg, BytecodeType type)
        => arg.Kind == OperandKind.Immediate
            ? type.IsInteger && arg.Constant is >= int.MinValue and <= int.MaxValue
                && (type.Kind != BytecodeTypeKind.I1 || arg.Constant is 0 or 1)
                && (type.Kind != BytecodeTypeKind.I8 || arg.Constant is >= byte.MinValue and <= byte.MaxValue)
            : type.IsFloat && (type.Kind != BytecodeTypeKind.F32
                || BitConverter.DoubleToInt64Bits((float)arg.RealValue) == arg.Constant);

    private static bool Eligible(BytecodeFunction callee)
    {
        const Modifier excluded = Modifier.Abstract | Modifier.Virtual | Modifier.Override | Modifier.Extern | Modifier.Async;
        if (callee.Blocks.Count is 0 or > MaxBlocks || callee.RegisterCount > 256
            || callee.Symbol is not { Kind: SymbolKind.Method, IsStatic: true, IsScriptBody: false } method
            || (method.Modifiers & excluded) != 0 || method.Intrinsic != Intrinsic.None || method.IsInstantiation
            || method.InstantiatedFrom != null || method.TypeParameters.Count != 0
            || method.Container is not TypeSymbol { TypeParameters.Count: 0 } owner
            || owner.AggregateKind is not (AggregateKind.Class or AggregateKind.Struct)
            || method.File is not { } file || StandardLibrary.Owns(file) || ForgeLibrary.IsNativeMath(method)
            || method.Parameters.Count != callee.ParameterTypes.Count) return false;
        for (int i = 0; i < method.Parameters.Count; i++)
            if (method.Parameters[i].Mode != ParameterMode.Value || !callee.ParameterTypes[i].IsNumeric) return false;

        int work = 0;
        BytecodeOperand first = default;
        bool varies = false;
        foreach (var block in callee.Blocks)
            foreach (var ip in block.Instructions)
            {
                work += 1 + ip.CaseValues.Count;
                if (work > MaxInstructions || ip.Unwind != null || !Scalar(ip)) return false;
                // A loop is unlikely to reduce to a straight-line body. Only clone
                // forward edges so an unreachable cycle cannot outlive the copy.
                foreach (var operand in ip.Operands)
                    if (operand.Block is { } target && target.Index <= block.Index) return false;
                foreach (var target in ip.CaseTargets)
                    if (target.Index <= block.Index) return false;
                if (ip.Op != Op.Ret) continue;
                if (ip.Operands is not [var result]) return false;
                if (!IsImmediate(result) || !first.IsNone && (result.Kind != first.Kind || result.Constant != first.Constant))
                    varies = true;
                first = result;
            }
        // If every return is the same immediate, ReturnFacts already knows it.
        return varies;
    }

    // No calls, allocation, receiver, escaped addresses or handlers. A division
    // that might fault remains an instruction on the selected path.
    private static bool Scalar(BytecodeInstruction ip) => ip.Op switch
    {
        Op.Br or Op.BrIf or Op.Switch or Op.Ret => true,
        Op.BrEq or Op.BrNe or Op.BrLt or Op.BrLe or Op.BrGt or Op.BrGe
            or Op.BrEqReal or Op.BrNeReal or Op.BrLtReal or Op.BrLeReal or Op.BrGtReal or Op.BrGeReal
            or Op.Alloca or Op.Load or Op.Store or Op.ConstInt or Op.ConstFloat or Op.ConstBool
            or Op.Div or Op.Rem or Op.DivReal or Op.RemReal => ip.Type.IsNumeric,
        _ => CommonExpressions.Pure(ip),
    };

    // Rebuild all control-flow edges before optimizing. The original function
    // remains the entry for callers with different arguments, including hosts.
    private static BytecodeFunction Substitute(BytecodeFunction source, List<BytecodeOperand> args)
    {
        var copy = new BytecodeFunction(source.Symbol, source.Name) { ReturnType = source.ReturnType };
        copy.SetRegisterCount(source.RegisterCount);
        copy.ParameterTypes.AddRange(source.ParameterTypes);
        foreach (var block in source.Blocks) copy.AddBlock(block.Name);
        foreach (var block in source.Blocks)
            foreach (var ip in block.Instructions)
            {
                var next = new BytecodeInstruction
                {
                    Op = ip.Op, Type = ip.Type, SecondType = ip.SecondType, DeclaredType = ip.DeclaredType,
                    Result = ip.Result, ResultIsSlot = ip.ResultIsSlot, ResultSlotWidth = ip.ResultSlotWidth,
                    ResultSlotIsFloat = ip.ResultSlotIsFloat, IntConstant = ip.IntConstant,
                    FloatConstant = ip.FloatConstant, Span = ip.Span,
                };
                foreach (var input in ip.Operands)
                    next.Operands.Add(input.Kind switch
                    {
                        OperandKind.Parameter when IsImmediate(args[input.Index]) => args[input.Index],
                        OperandKind.Block => BytecodeOperand.ForBlock(copy.Blocks[input.Block!.Index]),
                        _ => input,
                    });
                next.CaseValues.AddRange(ip.CaseValues);
                foreach (var target in ip.CaseTargets) next.CaseTargets.Add(copy.Blocks[target.Index]);
                copy.Blocks[block.Index].Instructions.Add(next);
            }
        return copy;
    }

    private sealed record Variant(long?[] Bits, Inline.Plan? Plan);
}
