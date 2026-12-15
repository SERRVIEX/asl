#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>Evaluates numeric register expressions exposed by forwarding and inlining.</summary>
internal static class ConstantValues
{
    public static int Run(BytecodeFunction function)
    {
        var definitions = new Dictionary<int, BytecodeInstruction>();
        foreach (BytecodeBlock block in function.Blocks)
            foreach (BytecodeInstruction ip in block.Instructions)
                if (ip.HasResult && !ip.ResultIsSlot) definitions[ip.Result] = ip;

        var known = new Dictionary<int, BytecodeOperand>();
        var pending = new HashSet<int>();
        var unknown = new HashSet<int>();
        bool Value(BytecodeOperand operand, out BytecodeOperand value)
        {
            value = operand;
            if (operand.Kind is OperandKind.Immediate or OperandKind.ImmediateReal) return true;
            if (operand.Kind != OperandKind.Register || unknown.Contains(operand.Index)) return false;
            if (known.TryGetValue(operand.Index, out value)) return true;
            if (!definitions.TryGetValue(operand.Index, out BytecodeInstruction? ip) || pending.Count >= 128 || !pending.Add(operand.Index)) return false;
            bool found;
            if (ip.Op is Op.ConstInt or Op.ConstBool)
            {
                value = BytecodeOperand.Immediate(ip.IntConstant);
                found = true;
            }
            else if (ip.Op == Op.ConstFloat)
            {
                value = Real(ip.FloatConstant, ip.Type);
                found = true;
            }
            else
            {
                BytecodeOperand left = default, right = default;
                found = ip.Operands.Count is 1 or 2 && Value(ip.Operands[0], out left)
                    && (ip.Operands.Count == 1 || Value(ip.Operands[1], out right));
                value = default;
                if (found) found = Evaluate(ip, left, right, out value);
            }
            pending.Remove(operand.Index);
            if (found) known[operand.Index] = value;
            else unknown.Add(operand.Index);
            return found;
        }

        // Compute before editing: each conversion and float32 operation has its own rounding point.
        foreach (int register in definitions.Keys) Value(BytecodeOperand.Register(register), out _);
        int changed = 0;
        foreach (var pair in known)
        {
            BytecodeInstruction ip = definitions[pair.Key];
            if (ip.Op is Op.ConstInt or Op.ConstBool or Op.ConstFloat) continue;
            BytecodeOperand value = pair.Value;
            if (Ops.IsComparison(ip.Op)) ip.Type = BytecodeType.Bool;
            ip.Op = value.Kind == OperandKind.ImmediateReal ? Op.ConstFloat : Op.ConstInt;
            ip.IntConstant = value.Constant;
            ip.FloatConstant = value.Kind == OperandKind.ImmediateReal ? value.RealValue : 0;
            ip.SecondType = BytecodeType.Void;
            ip.Operands.Clear();
            ip.Unwind = null;
            changed++;
        }
        // A caller may already have compare-and-branch instructions when a callee is inlined.
        foreach (BytecodeBlock block in function.Blocks)
        {
            if (block.Instructions.Count == 0) continue;
            BytecodeInstruction branch = block.Instructions[^1];
            Op? compare = branch.Op switch
            {
                Op.BrEq or Op.BrEqReal => Op.CmpEq,
                Op.BrNe or Op.BrNeReal => Op.CmpNe,
                Op.BrLt or Op.BrLtReal => Op.CmpLt,
                Op.BrLe or Op.BrLeReal => Op.CmpLe,
                Op.BrGt or Op.BrGtReal => Op.CmpGt,
                Op.BrGe or Op.BrGeReal => Op.CmpGe,
                _ => null,
            };
            if (compare is null || branch.Operands.Count != 4
                || !Value(branch.Operands[0], out BytecodeOperand left) || !Value(branch.Operands[1], out BytecodeOperand right)
                || !Evaluate(new BytecodeInstruction { Op = compare.Value, Type = branch.Type }, left, right, out BytecodeOperand result)) continue;
            BytecodeOperand target = branch.Operands[result.Constant != 0 ? 2 : 3];
            branch.Op = Op.Br;
            branch.Operands.Clear();
            branch.Operands.Add(target);
            changed++;
        }
        // FoldImmediates keeps wide integer constants in registers, as required by the image format.
        return changed + Optimise.FoldImmediates(function);
    }

    private static bool Evaluate(BytecodeInstruction ip, BytecodeOperand left, BytecodeOperand right, out BytecodeOperand value)
    {
        value = default;
        if (!ip.Type.IsNumeric) return false;
        bool real = left.Kind == OperandKind.ImmediateReal;
        if (ip.Op == Op.Conv)
        {
            if (!ip.SecondType.IsNumeric || real != ip.SecondType.IsFloat) return false;
            // Boolean casts from real values are not an arithmetic conversion emitted by the
            // language. Leave that backend-specific combination untouched.
            if (real && ip.Type.Kind == BytecodeTypeKind.I1) return false;
            if (ip.Type.IsFloat)
            {
                // int -> float is one conversion; int -> double -> float can double-round.
                double converted = real ? left.RealValue : ip.Type.Kind == BytecodeTypeKind.F32 ? (float)left.Constant : (double)left.Constant;
                value = Real(converted, ip.Type);
            }
            else
            {
                long converted = real ? IntegerConversion.FromReal(left.RealValue) : left.Constant;
                if (real && ip.DeclaredType?.Kind == TypeKind.Char) converted = unchecked((ushort)converted);
                else if (!real && ip.Type.Kind == BytecodeTypeKind.I1) converted = converted != 0 ? 1 : 0;
                value = Integer(converted, ip.Type);
            }
            return true;
        }

        bool unary = ip.Op is Op.Neg or Op.NegReal or Op.Not;
        if (real != ip.Type.IsFloat || !unary && right.Kind != left.Kind) return false;
        if (real)
        {
            double a = left.RealValue, b = right.RealValue;
            double answer;
            switch (ip.Op)
            {
                case Op.Add: case Op.AddReal: answer = a + b; break;
                case Op.Sub: case Op.SubReal: answer = a - b; break;
                case Op.Mul: case Op.MulReal: answer = a * b; break;
                case Op.Div: case Op.DivReal: answer = a / b; break;
                case Op.Rem: case Op.RemReal: answer = a % b; break;
                case Op.Neg: case Op.NegReal: answer = -a; break;
                case Op.CmpEq: case Op.CmpEqReal: value = Boolean(a == b); return true;
                case Op.CmpNe: case Op.CmpNeReal: value = Boolean(a != b); return true;
                case Op.CmpLt: case Op.CmpLtReal: value = Boolean(a < b); return true;
                case Op.CmpLe: case Op.CmpLeReal: value = Boolean(a <= b); return true;
                case Op.CmpGt: case Op.CmpGtReal: value = Boolean(a > b); return true;
                case Op.CmpGe: case Op.CmpGeReal: value = Boolean(a >= b); return true;
                default: return false;
            }
            value = Real(answer, ip.Type);
            return true;
        }

        long x = left.Constant, y = right.Constant, result;
        bool int32 = ip.Type.Kind != BytecodeTypeKind.I64;
        unchecked
        {
            switch (ip.Op)
            {
                case Op.Add: result = x + y; break;
                case Op.Sub: result = x - y; break;
                case Op.Mul: result = x * y; break;
                case Op.Div when y != 0: result = x == long.MinValue && y == -1 ? long.MinValue : x / y; break;
                case Op.Rem when y != 0: result = x == long.MinValue && y == -1 ? 0 : x % y; break;
                case Op.Neg: result = -x; break;
                case Op.Not: result = ip.Type.Kind == BytecodeTypeKind.I1 ? x == 0 ? 1 : 0 : ~x; break;
                case Op.And: result = x & y; break;
                case Op.Or: result = x | y; break;
                case Op.Xor: result = x ^ y; break;
                case Op.Shl: result = int32 ? (int)x << (int)y : x << (int)y; break;
                case Op.Shr: result = int32 ? (int)x >> (int)y : x >> (int)y; break;
                case Op.Ushr: result = int32 ? (int)x >>> (int)y : x >>> (int)y; break;
                case Op.CmpEq: value = Boolean(x == y); return true;
                case Op.CmpNe: value = Boolean(x != y); return true;
                case Op.CmpLt: value = Boolean(x < y); return true;
                case Op.CmpLe: value = Boolean(x <= y); return true;
                case Op.CmpGt: value = Boolean(x > y); return true;
                case Op.CmpGe: value = Boolean(x >= y); return true;
                default: return false;
            }
        }
        value = Integer(result, ip.Type);
        return true;
    }

    private static BytecodeOperand Integer(long value, BytecodeType type) => BytecodeOperand.Immediate(type.Kind switch
    {
        BytecodeTypeKind.I8 => unchecked((byte)value),
        BytecodeTypeKind.I32 => unchecked((int)value),
        _ => value,
    });
    private static BytecodeOperand Real(double value, BytecodeType type)
        => BytecodeOperand.ImmediateReal(type.Kind == BytecodeTypeKind.F32 ? (float)value : value);
    private static BytecodeOperand Boolean(bool value) => BytecodeOperand.Immediate(value ? 1 : 0);
}
