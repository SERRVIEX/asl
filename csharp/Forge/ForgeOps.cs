#nullable enable
using System;

namespace ASL.Forge;

using System.Runtime.CompilerServices;
using ASL.Runtime;

// What a value becomes when it lands where it is going: a register keeps all 64 bits, a local narrows
// to its declared width — exactly as the interpreter's slot writes narrow (Widths.Narrow).
internal interface IFitInt
{
    static abstract ulong Fit(long value);
}

internal interface IFitReal
{
    static abstract ulong Fit(double value);
}

internal struct Whole : IFitInt
{
    public static ulong Fit(long value) => (ulong)value;
}

internal struct Int32Wide : IFitInt
{
    public static ulong Fit(long value) => (ulong)(long)(int)value;
}

internal struct ByteWide : IFitInt
{
    public static ulong Fit(long value) => (byte)value;
}

internal struct CharWide : IFitInt
{
    public static ulong Fit(long value) => (ushort)value;
}

internal struct Double64 : IFitReal
{
    public static ulong Fit(double value) => (ulong)BitConverter.DoubleToInt64Bits(value);
}

internal struct Single32 : IFitReal
{
    public static ulong Fit(double value) => (ulong)BitConverter.DoubleToInt64Bits((float)value);
}

// The operations, each a struct, so a handler written once is compiled once per operation with the
// operation inlined into it: generic code over struct type arguments is specialised, never shared.
internal interface IIntOp
{
    static abstract long Do(long a, long b);
}

internal interface IRealOp
{
    static abstract double Do(double a, double b);
}

internal interface IIntTest
{
    static abstract bool Test(long a, long b);
}

internal interface IRealTest
{
    static abstract bool Test(double a, double b);
}

internal struct AddI : IIntOp { public static long Do(long a, long b) => unchecked(a + b); }

internal struct SubI : IIntOp { public static long Do(long a, long b) => unchecked(a - b); }

internal struct MulI : IIntOp { public static long Do(long a, long b) => unchecked(a * b); }

internal struct AndI : IIntOp { public static long Do(long a, long b) => a & b; }

internal struct OrI : IIntOp { public static long Do(long a, long b) => a | b; }

internal struct XorI : IIntOp { public static long Do(long a, long b) => a ^ b; }

internal struct ShlI : IIntOp { public static long Do(long a, long b) => a << (int)b; }

internal struct ShrI : IIntOp { public static long Do(long a, long b) => a >> (int)b; }

// An int's shifts, which count by the low 5 bits (a long's above count by the low 6)
internal struct Shl32 : IIntOp { public static long Do(long a, long b) => (int)a << (int)b; }

internal struct Shr32 : IIntOp { public static long Do(long a, long b) => (int)a >> (int)b; }

internal struct Ushr32 : IIntOp { public static long Do(long a, long b) => (int)a >>> (int)b; }

internal struct UshrI : IIntOp { public static long Do(long a, long b) => (long)((ulong)a >> (int)b); }

internal struct AddR : IRealOp { public static double Do(double a, double b) => a + b; }

internal struct SubR : IRealOp { public static double Do(double a, double b) => a - b; }

internal struct MulR : IRealOp { public static double Do(double a, double b) => a * b; }

internal struct DivR : IRealOp { public static double Do(double a, double b) => a / b; }

internal struct RemR : IRealOp { public static double Do(double a, double b) => a % b; }

// Division and remainder by a divisor already known not to be zero; the one quotient that overflows
// gives what the interpreter gives
internal struct DivI : IIntOp { public static long Do(long a, long b) => a == long.MinValue && b == -1 ? a : a / b; }

internal struct RemI : IIntOp { public static long Do(long a, long b) => a == long.MinValue && b == -1 ? 0 : a % b; }

internal struct LtI : IIntTest { public static bool Test(long a, long b) => a < b; }

internal struct LeI : IIntTest { public static bool Test(long a, long b) => a <= b; }

internal struct GtI : IIntTest { public static bool Test(long a, long b) => a > b; }

internal struct GeI : IIntTest { public static bool Test(long a, long b) => a >= b; }

internal struct EqI : IIntTest { public static bool Test(long a, long b) => a == b; }

internal struct NeI : IIntTest { public static bool Test(long a, long b) => a != b; }

internal struct LtR : IRealTest { public static bool Test(double a, double b) => a < b; }

internal struct LeR : IRealTest { public static bool Test(double a, double b) => a <= b; }

internal struct GtR : IRealTest { public static bool Test(double a, double b) => a > b; }

internal struct GeR : IRealTest { public static bool Test(double a, double b) => a >= b; }

internal struct EqR : IRealTest { public static bool Test(double a, double b) => a == b; }

internal struct NeR : IRealTest { public static bool Test(double a, double b) => a != b; }

// How an array's elements are kept: at their own width, so a million ints are four megabytes. Load
// answers the value as the interpreter's array.Read does (a float as a double's bits); Store narrows
// as its array.Write does.
internal unsafe interface IElement
{
    static abstract int Size { get; }

    static abstract ulong Load(byte* data, long index);

    static abstract void Store(byte* data, long index, ulong value);
}

internal unsafe struct ByteElement : IElement
{
    public static int Size => 1;

    public static ulong Load(byte* data, long index) => data[index];

    public static void Store(byte* data, long index, ulong value) => data[index] = (byte)value;
}

internal unsafe struct IntElement : IElement
{
    public static int Size => 4;

    public static ulong Load(byte* data, long index) => (ulong)(long)((int*)data)[index];

    public static void Store(byte* data, long index, ulong value) => ((int*)data)[index] = (int)value;
}

internal unsafe struct LongElement : IElement
{
    public static int Size => 8;

    public static ulong Load(byte* data, long index) => ((ulong*)data)[index];

    public static void Store(byte* data, long index, ulong value) => ((ulong*)data)[index] = value;
}

internal unsafe struct SingleElement : IElement
{
    public static int Size => 4;

    public static ulong Load(byte* data, long index)
        => (ulong)BitConverter.DoubleToInt64Bits(((float*)data)[index]);

    public static void Store(byte* data, long index, ulong value)
        => ((float*)data)[index] = (float)BitConverter.Int64BitsToDouble((long)value);
}

/// <summary>How a call's arguments reach the callee's parameters: up to three from the call instruction's
/// own B, C and D (no count, no list to walk), more from its call site's list.</summary>
internal unsafe interface IArguments
{
    static abstract void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters);
}

internal unsafe struct NoArguments : IArguments
{
    public static void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters)
    {
    }
}

internal unsafe struct OneArgument : IArguments
{
    public static void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters)
        => parameters[0] = f[ip->B];
}

internal unsafe struct TwoArguments : IArguments
{
    public static void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters)
    {
        parameters[0] = f[ip->B];
        parameters[1] = f[ip->C];
    }
}

internal unsafe struct ThreeArguments : IArguments
{
    public static void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters)
    {
        parameters[0] = f[ip->B];
        parameters[1] = f[ip->C];
        parameters[2] = f[ip->D];
    }
}

internal unsafe struct SiteArguments : IArguments
{
    public static void Copy(ForgeInstruction* ip, ForgeCallSite* site, ulong* f, ulong* parameters)
    {
        int* arguments = ForgeCallSite.Arguments(site);
        int count = site->ArgumentCount;
        for (int i = 0; i < count; i++)
        {
            parameters[i] = f[arguments[i]];
        }
    }
}

/// <summary>The handlers: one small function per kind of instruction, reached through a pointer.</summary>
/// <remarks>
/// Each reads its operands straight from frame words, writes its result straight to one, and hands
/// back the next instruction. No operand kinds, no bounds checks, no values with a reference in them —
/// so no garbage-collector write barrier on any of it: the frame is native memory the collector never
/// sees.
/// </remarks>
internal static unsafe class ForgeOps
{
    public static ForgeInstruction* Int<TOp, TFit>(ForgeInstruction* ip, ulong* f)
        where TOp : struct, IIntOp
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TOp.Do((long)f[ip->B], (long)f[ip->C]));
        return ip + 1;
    }

    public static ForgeInstruction* Real<TOp, TFit>(ForgeInstruction* ip, ulong* f)
        where TOp : struct, IRealOp
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit(TOp.Do(R(f[ip->B]), R(f[ip->C])));
        return ip + 1;
    }

    public static ForgeInstruction* CompareInt<TTest, TFit>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TTest.Test((long)f[ip->B], (long)f[ip->C]) ? 1 : 0);
        return ip + 1;
    }

    public static ForgeInstruction* CompareReal<TTest, TFit>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TTest.Test(R(f[ip->B]), R(f[ip->C])) ? 1 : 0);
        return ip + 1;
    }

    public static ForgeInstruction* BranchInt<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
        => TTest.Test((long)f[ip->B], (long)f[ip->C]) ? ip->Taken : ip->NotTaken;

    public static ForgeInstruction* BranchReal<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
        => TTest.Test(R(f[ip->B]), R(f[ip->C])) ? ip->Taken : ip->NotTaken;

    // The same with the second operand a constant the instruction carries (D, or Table's bits for a real
    // one): `n - 1`, `n <= 0`, `x * 0.5` read one word fewer, and their frames copy in no constant for it
    public static ForgeInstruction* IntK<TOp, TFit>(ForgeInstruction* ip, ulong* f)
        where TOp : struct, IIntOp
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TOp.Do((long)f[ip->B], ip->D));
        return ip + 1;
    }

    public static ForgeInstruction* RealK<TOp, TFit>(ForgeInstruction* ip, ulong* f)
        where TOp : struct, IRealOp
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit(TOp.Do(R(f[ip->B]), R(ip->Real)));
        return ip + 1;
    }

    public static ForgeInstruction* CompareIntK<TTest, TFit>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TTest.Test((long)f[ip->B], ip->D) ? 1 : 0);
        return ip + 1;
    }

    public static ForgeInstruction* CompareRealK<TTest, TFit>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TTest.Test(R(f[ip->B]), R(ip->Real)) ? 1 : 0);
        return ip + 1;
    }

    public static ForgeInstruction* BranchIntK<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
        => TTest.Test((long)f[ip->B], ip->D) ? ip->Taken : ip->NotTaken;

    public static ForgeInstruction* BranchRealK<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
        => TTest.Test(R(f[ip->B]), R(ip->Real)) ? ip->Taken : ip->NotTaken;

    public static ForgeInstruction* BranchIntKTick<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
    {
        ForgeLimits.Tick(f);
        return TTest.Test((long)f[ip->B], ip->D) ? ip->Taken : ip->NotTaken;
    }

    public static ForgeInstruction* BranchRealKTick<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
    {
        ForgeLimits.Tick(f);
        return TTest.Test(R(f[ip->B]), R(ip->Real)) ? ip->Taken : ip->NotTaken;
    }

    public static ForgeInstruction* BranchIf(ForgeInstruction* ip, ulong* f)
        => f[ip->A] != 0 ? ip->Taken : ip->NotTaken;

    public static ForgeInstruction* Jump(ForgeInstruction* ip, ulong* f) => ip->Taken;

    // Before a jump back to a loop's start: one tick of the script's time (ForgeLimits)
    public static ForgeInstruction* Tick(ForgeInstruction* ip, ulong* f)
    {
        ForgeLimits.Tick(f);
        return ip + 1;
    }

    // The same branches with the tick in them: what a loop's back edge becomes, so counting its time
    // costs no instruction of its own (ForgeTicking)
    public static ForgeInstruction* BranchIntTick<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IIntTest
    {
        ForgeLimits.Tick(f);
        return TTest.Test((long)f[ip->B], (long)f[ip->C]) ? ip->Taken : ip->NotTaken;
    }

    public static ForgeInstruction* BranchRealTick<TTest>(ForgeInstruction* ip, ulong* f)
        where TTest : struct, IRealTest
    {
        ForgeLimits.Tick(f);
        return TTest.Test(R(f[ip->B]), R(f[ip->C])) ? ip->Taken : ip->NotTaken;
    }

    public static ForgeInstruction* BranchIfTick(ForgeInstruction* ip, ulong* f)
    {
        ForgeLimits.Tick(f);
        return f[ip->A] != 0 ? ip->Taken : ip->NotTaken;
    }

    public static ForgeInstruction* JumpTick(ForgeInstruction* ip, ulong* f)
    {
        ForgeLimits.Tick(f);
        return ip->Taken;
    }

    public static ForgeInstruction* Copy<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit((long)f[ip->B]);
        return ip + 1;
    }

    public static ForgeInstruction* CopyReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit(R(f[ip->B]));
        return ip + 1;
    }

    public static ForgeInstruction* Negate<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(unchecked(-(long)f[ip->B]));
        return ip + 1;
    }

    public static ForgeInstruction* NegateReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit(-R(f[ip->B]));
        return ip + 1;
    }

    // Conversions, by Interpreter.Convert's rules
    public static ForgeInstruction* IntToReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit((long)f[ip->B]);
        return ip + 1;
    }

    public static ForgeInstruction* IntToSingle<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit((float)(long)f[ip->B]);
        return ip + 1;
    }

    public static ForgeInstruction* RealToInt<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(IntegerConversion.FromReal(R(f[ip->B])));
        return ip + 1;
    }

    public static ForgeInstruction* ToBool<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(f[ip->B] != 0 ? 1 : 0);
        return ip + 1;
    }

    // Two operations as one: the first's result is used only by the second, so it is never stored.
    // Left: second(first(B, C), D). Right: second(D, first(B, C)). The same two roundings as apart: a
    // float's first result is rounded to float before the second uses it.
    public static ForgeInstruction* RealLeft<TFirst, TSecond, TFit>(ForgeInstruction* ip, ulong* f)
        where TFirst : struct, IRealOp
        where TSecond : struct, IRealOp
        where TFit : struct, IFitReal
    {
        double first = R(TFit.Fit(TFirst.Do(R(f[ip->B]), R(f[ip->C]))));
        f[ip->A] = TFit.Fit(TSecond.Do(first, R(f[ip->D])));
        return ip + 1;
    }

    public static ForgeInstruction* RealRight<TFirst, TSecond, TFit>(ForgeInstruction* ip, ulong* f)
        where TFirst : struct, IRealOp
        where TSecond : struct, IRealOp
        where TFit : struct, IFitReal
    {
        double first = R(TFit.Fit(TFirst.Do(R(f[ip->B]), R(f[ip->C]))));
        f[ip->A] = TFit.Fit(TSecond.Do(R(f[ip->D]), first));
        return ip + 1;
    }

    public static ForgeInstruction* IntLeft<TFirst, TSecond, TFit>(ForgeInstruction* ip, ulong* f)
        where TFirst : struct, IIntOp
        where TSecond : struct, IIntOp
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TSecond.Do(TFirst.Do((long)f[ip->B], (long)f[ip->C]), (long)f[ip->D]));
        return ip + 1;
    }

    public static ForgeInstruction* IntRight<TFirst, TSecond, TFit>(ForgeInstruction* ip, ulong* f)
        where TFirst : struct, IIntOp
        where TSecond : struct, IIntOp
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(TSecond.Do((long)f[ip->D], TFirst.Do((long)f[ip->B], (long)f[ip->C])));
        return ip + 1;
    }

    // Division and remainder: a zero divisor is a fault Forge does not raise itself — it marks
    // the frame (word 1) and stops, and the call is run again on the interpreter, which raises it. A
    // function lowered here touches nothing but its own frame, so running it again changes nothing.
    public static ForgeInstruction* IntChecked<TOp, TFit>(ForgeInstruction* ip, ulong* f)
        where TOp : struct, IIntOp
        where TFit : struct, IFitInt
    {
        long divisor = (long)f[ip->C];
        if (divisor == 0)
        {
            return ForgeExceptions.Raise(ip, f, "System.DivideByZeroException", "divided by zero");
        }

        f[ip->A] = TFit.Fit(TOp.Do((long)f[ip->B], divisor));
        return ip + 1;
    }

    public static ForgeInstruction* NotBool<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(f[ip->B] == 0 ? 1 : 0);
        return ip + 1;
    }

    public static ForgeInstruction* Complement<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(~(long)f[ip->B]);
        return ip + 1;
    }

    // Arrays: a heap block, its header (Sweeper: kind, element width, whether they are references),
    // its length, then the elements. A handle is the block's address; null is 0.
    public static ForgeInstruction* NewArray<TElement>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
    {
        long length = (long)f[ip->B];
        if (length < 0 || length > int.MaxValue)
        {
            return ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", "an array cannot be shorter than nothing");
        }

        long words = 2 + (((length * TElement.Size) + 7) / 8);
        ulong* block = Sweeper.Allocate(f, words, Sweeper.Header(Sweeper.KindArray, (uint)ip->D));
        block[1] = (ulong)length;
        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    public static ForgeInstruction* LoadElement<TElement, TFit>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
        where TFit : struct, IFitInt
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        f[ip->A] = TFit.Fit((long)TElement.Load((byte*)(array + 2), index));
        return ip + 1;
    }

    public static ForgeInstruction* StoreElement<TElement>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
    {
        var array = (ulong*)f[ip->B];
        long index = (long)f[ip->C];
        if (array == null || (ulong)index >= array[1])
        {
            return array == null
                ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null")
                : ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", ForgeExceptions.Outside(index, (long)array[1], "an array"));
        }

        TElement.Store((byte*)(array + 2), index, f[ip->D]);
        return ip + 1;
    }

    public static ForgeInstruction* ArrayLength<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var array = (ulong*)f[ip->B];
        if (array == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null");
        }

        f[ip->A] = TFit.Fit((long)array[1]);
        return ip + 1;
    }

    // A switch over cases close together: [lowest case][how many][target per value from the lowest]
    public static ForgeInstruction* SwitchDense(ForgeInstruction* ip, ulong* f)
    {
        long* table = ip->Table;
        ulong at = unchecked((ulong)((long)f[ip->B] - table[0]));
        return at < (ulong)table[1] ? (ForgeInstruction*)table[2 + (long)at] : ip->NotTaken;
    }

    // A switch over cases far apart: [how many][case, target]..., sorted by case, found by halving
    public static ForgeInstruction* SwitchSparse(ForgeInstruction* ip, ulong* f)
    {
        long* table = ip->Table;
        long value = (long)f[ip->B];
        long low = 0, high = table[0] - 1;
        while (low <= high)
        {
            long middle = (low + high) >> 1;
            long found = table[1 + (middle * 2)];
            if (found == value)
            {
                return (ForgeInstruction*)table[2 + (middle * 2)];
            }

            if (found < value)
            {
                low = middle + 1;
            }
            else
            {
                high = middle - 1;
            }
        }

        return ip->NotTaken;
    }

    public static ForgeInstruction* Call<TFit, TArguments>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
        where TArguments : struct, IArguments
    {
        ulong* g = Called<TArguments>(ip, f, out ForgeInstruction* next);
        if (g != null)
        {
            f[ip->A] = TFit.Fit((long)g[0]);
        }

        return next;
    }

    public static ForgeInstruction* CallReal<TFit, TArguments>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
        where TArguments : struct, IArguments
    {
        ulong* g = Called<TArguments>(ip, f, out ForgeInstruction* next);
        if (g != null)
        {
            f[ip->A] = TFit.Fit(R(g[0]));
        }

        return next;
    }

    // Delegates: a heap block of their own kind, [header: its delegate type's id][target, or null][the
    // callee's descriptor]. B is the target's word (C: whether there is one), D the type, Table the callee.
    public static ForgeInstruction* NewDelegate(ForgeInstruction* ip, ulong* f)
    {
        ulong* made = Sweeper.Allocate(f, 3, Sweeper.Header(Sweeper.KindDelegate, (ulong)(uint)ip->D));
        made[1] = ip->C != 0 ? f[ip->B] : 0UL;
        made[2] = (ulong)ip->Table;
        f[ip->A] = (ulong)made;
        return ip + 1;
    }

    // Two functions are equal as C#'s delegates are: the same block, or both made from the same method on the same
    // target (`hud.onHp` twice gives two blocks that are one function). Two nulls are equal, a null and a function not.
    private static bool SameDelegate(ulong* a, ulong* b)
        => a == b || (a != null && b != null && Sweeper.KindOf(*a) == Sweeper.KindDelegate && Sweeper.KindOf(*b) == Sweeper.KindDelegate
            && a[1] == b[1] && a[2] == b[2]);

    public static ForgeInstruction* DelegateEqual(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = SameDelegate((ulong*)f[ip->B], (ulong*)f[ip->C]) ? 1UL : 0UL;
        return ip + 1;
    }

    public static ForgeInstruction* DelegateNotEqual(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = SameDelegate((ulong*)f[ip->B], (ulong*)f[ip->C]) ? 0UL : 1UL;
        return ip + 1;
    }

    public static ForgeInstruction* AdaptDelegate(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        if (value == null)
        {
            f[ip->A] = 0;
            return ip + 1;
        }
        if (Sweeper.KindOf(*value) != Sweeper.KindDelegate)
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"{ForgeDynamic.Describe(value)} is not a function");
        return NewDelegate(ip, f);
    }

    public static ForgeInstruction* CallDelegate<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        ulong* g = CalledThrough(ip, f, out ForgeInstruction* next);
        if (g != null)
        {
            f[ip->A] = TFit.Fit((long)g[0]);
        }

        return next;
    }

    public static ForgeInstruction* CallDelegateReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        ulong* g = CalledThrough(ip, f, out ForgeInstruction* next);
        if (g != null)
        {
            f[ip->A] = TFit.Fit(R(g[0]));
        }

        return next;
    }

    // A value made text (`"" + value`): its class's own ToString, as CallOverride; a null is no call, its text "null"
    public static ForgeInstruction* TextOverride(ForgeInstruction* ip, ulong* f)
    {
        var site = (ForgeCallSite*)ip->Table;
        return f[ForgeCallSite.Arguments(site)[0]] == 0 ? ip + 1 : CallOverride<Whole>(ip, f);
    }

    // A virtual call to a method the runtime also implements (ToString, Equals, GetHashCode): an object
    // whose class overrides it runs the override and skips the next instruction; anything else (a
    // string, an array, a class that does not override it) falls through to the next, the runtime's own
    public static ForgeInstruction* CallOverride<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var site = (ForgeCallSite*)ip->Table;
        var receiver = (ulong*)f[ForgeCallSite.Arguments(site)[0]];
        if (receiver == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf(site->Name)}' was called on a null");
        }

        long type = (long)(*receiver & 0xFFFFFFFF);
        if (Sweeper.KindOf(*receiver) != Sweeper.KindObject || (ulong)type >= (ulong)site->TargetCount
            || site->Targets[type] == null)
        {
            return ip + 1;
        }

        ulong* g = Called(ip, f, out ForgeInstruction* next);
        if (g == null)
        {
            return next;
        }

        f[ip->A] = TFit.Fit((long)g[0]);
        return ip + 2;
    }

    // Control at a point the compiler proved it never reaches: the interpreter's fault
    public static ForgeInstruction* Unreachable(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", "control reached an unreachable point");

    // Objects: a heap block, its header (Sweeper: kind and class id, ForgeTypes), then a word per
    // field in RuntimeLayout's order. C is the word count, D the class id.
    public static ForgeInstruction* NewObject(ForgeInstruction* ip, ulong* f)
    {
        ulong* block = Sweeper.Allocate(f, ip->C, Sweeper.Header(Sweeper.KindObject, (ulong)ip->D));
        f[ip->A] = (ulong)block;
        return ip + 1;
    }

    // A field: C is its word in the object (1 + its index). A null object is a fault.
    public static ForgeInstruction* LoadField<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit((long)target[ip->C]);
        return ip + 1;
    }

    public static ForgeInstruction* LoadFieldReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit(R(target[ip->C]));
        return ip + 1;
    }

    // Stores narrow to the field's type, as the interpreter's instance writes do; D is the value's word
    public static ForgeInstruction* StoreField<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        target[ip->C] = TFit.Fit((long)f[ip->D]);
        return ip + 1;
    }

    public static ForgeInstruction* StoreFieldReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        var target = (ulong*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        target[ip->C] = TFit.Fit(R(f[ip->D]));
        return ip + 1;
    }

    // The same of a plain struct's field that takes less than a word, C bytes on
    public static ForgeInstruction* LoadCell<TElement, TFit>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
        where TFit : struct, IFitInt
    {
        var target = (byte*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        f[ip->A] = TFit.Fit((long)TElement.Load(target + ip->C, 0));
        return ip + 1;
    }

    public static ForgeInstruction* StoreCell<TElement>(ForgeInstruction* ip, ulong* f)
        where TElement : struct, IElement
    {
        var target = (byte*)f[ip->B];
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException",
                $"'{ForgeExceptions.NameOf((int)(nint)ip->Table)}' was read through a null");
        }

        TElement.Store(target + ip->C, 0, f[ip->D]);
        return ip + 1;
    }

    // Exceptions: a landing pad reads what was caught; a throw inside a try goes to its catch (Taken);
    // a throw with no catch here, or a rethrow, leaves the frame. Throwing null throws the runtime's
    // "an exception with no value", as the interpreter does.
    public static ForgeInstruction* Landing(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = f[ForgeStack.ExceptionWord];
        return ip + 1;
    }

    public static ForgeInstruction* ThrowOut(ForgeInstruction* ip, ulong* f)
    {
        var thrown = (ulong*)f[ip->B];
        if (thrown == null)
        {
            thrown = ForgeExceptions.Make(f, "System.Exception", "an exception with no value");
        }

        f[1] = (ulong)thrown;
        return null;
    }

    public static ForgeInstruction* ThrowTo(ForgeInstruction* ip, ulong* f)
    {
        var thrown = (ulong*)f[ip->B];
        if (thrown == null)
        {
            thrown = ForgeExceptions.Make(f, "System.Exception", "an exception with no value");
        }

        f[ForgeStack.ExceptionWord] = (ulong)thrown;
        return ip->Taken;
    }

    public static ForgeInstruction* Rethrow(ForgeInstruction* ip, ulong* f)
    {
        var thrown = (ulong*)f[ForgeStack.ExceptionWord];
        if (thrown == null)
        {
            thrown = ForgeExceptions.Make(f, "System.Exception", "an exception with no value");
        }

        f[1] = (ulong)thrown;
        return null;
    }

    // A static field: Table is its word in the module's block for its type
    public static ForgeInstruction* LoadStatic<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        f[ip->A] = TFit.Fit(*(long*)ip->Table);
        return ip + 1;
    }

    public static ForgeInstruction* LoadStaticReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        f[ip->A] = TFit.Fit(R(*(ulong*)ip->Table));
        return ip + 1;
    }

    public static ForgeInstruction* StoreStatic<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitInt
    {
        *(ulong*)ip->Table = TFit.Fit((long)f[ip->D]);
        return ip + 1;
    }

    public static ForgeInstruction* StoreStaticReal<TFit>(ForgeInstruction* ip, ulong* f)
        where TFit : struct, IFitReal
    {
        *(ulong*)ip->Table = TFit.Fit(R(f[ip->D]));
        return ip + 1;
    }

    public static ForgeInstruction* Return(ForgeInstruction* ip, ulong* f)
    {
        f[0] = f[ip->A];
        return null;
    }

    public static ForgeInstruction* ReturnNothing(ForgeInstruction* ip, ulong* f) => null;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double R(ulong bits) => BitConverter.Int64BitsToDouble((long)bits);

    // A call: the callee's frame starts where this one ends. What it throws is thrown on from here: to
    // this instruction's catch (an invoke's unwind edge), or out of this frame. An invoke goes on to its
    // continue block (Taken), a plain call to the next instruction.
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static ulong* Enter<TArguments>(ForgeInstruction* ip, ulong* f, ForgeCallSite* site, ForgeCallee* callee)
        where TArguments : struct, IArguments
    {
        ulong* g = f + site->CallerFrameWords;
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        if (g + callee->FrameWords > context->End) return null;
        int depth = ++context->Depth;
        if (depth > ForgeStack.MostDepth
            || (depth & 31) == 0 && !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            return null;
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        TArguments.Copy(ip, site, f, g + ForgeStack.FirstParameter);
        ForgeStack.Run(callee, g);
        context->Depth--;
        return g;
    }

    // Finds the callee (by the receiver's class for a virtual call), runs it; null and the next
    // instruction in `next` when the call itself raised or what it called threw
    // Optimize the call core immediately; its entry handler can still gain tiered profile optimization.
    [MethodImpl(MethodImplOptions.AggressiveInlining | MethodImplOptions.AggressiveOptimization)]
    private static ulong* Called(ForgeInstruction* ip, ulong* f, out ForgeInstruction* next)
        => Called<SiteArguments>(ip, f, out next);

    [MethodImpl(MethodImplOptions.AggressiveInlining | MethodImplOptions.AggressiveOptimization)]
    private static ulong* Called<TArguments>(ForgeInstruction* ip, ulong* f, out ForgeInstruction* next)
        where TArguments : struct, IArguments
    {
        ForgeLimits.Tick(f);
        var site = (ForgeCallSite*)ip->Table;
        ForgeCallee* callee = site->Callee;
        if (callee == null)
        {
            var receiver = (ulong*)f[ForgeCallSite.Arguments(site)[0]];
            if (receiver == null)
            {
                next = MissingCall(ip, f, site, true);
                return null;
            }

            long type = (long)(*receiver & 0xFFFFFFFF);
            callee = (ulong)type < (ulong)site->TargetCount ? site->Targets[type] : null;
        }

        if (callee == null || callee->Code == null)
        {
            next = MissingCall(ip, f, site, false);
            return null;
        }

        ulong* g = Enter<TArguments>(ip, f, site, callee);
        if (g == null)
        {
            next = ForgeExceptions.Raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return null;
        }

        if (g[1] != 0)
        {
            next = ForgeExceptions.Throw(ip, f, (ulong*)g[1]);
            return null;
        }

        next = ip->Taken != null ? ip->Taken : ip + 1;
        return g;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static ForgeInstruction* MissingCall(ForgeInstruction* ip, ulong* f, ForgeCallSite* site, bool isNull)
        => isNull ? ForgeExceptions.Raise(ip, f, "System.NullReferenceException", $"'{ForgeExceptions.NameOf(site->Name)}' was called on a null")
            : ForgeExceptions.Raise(ip, f, "System.NotImplementedException", ForgeExceptions.Unsupported + ForgeExceptions.NameOf(site->Name));

    // A delegate called: its target (when it carries one) ahead of the call's own arguments, as the
    // interpreter puts it; the site's arguments are the delegate, then those
    // Optimize the call core immediately; its entry handler can still gain tiered profile optimization.
    [MethodImpl(MethodImplOptions.AggressiveInlining | MethodImplOptions.AggressiveOptimization)]
    private static ulong* CalledThrough(ForgeInstruction* ip, ulong* f, out ForgeInstruction* next)
    {
        ForgeLimits.Tick(f);
        var site = (ForgeCallSite*)ip->Table;
        int* arguments = ForgeCallSite.Arguments(site);
        var made = (ulong*)f[arguments[0]];
        if (made == null || Sweeper.KindOf(*made) != Sweeper.KindDelegate)
        {
            next = ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the delegate was null");
            return null;
        }

        var callee = (ForgeCallee*)made[2];
        ulong* g = f + site->CallerFrameWords;
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        if (g + callee->FrameWords > context->End)
        {
            next = ForgeExceptions.Raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return null;
        }
        int depth = ++context->Depth;
        if (depth > ForgeStack.MostDepth
            || (depth & 31) == 0 && !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            next = ForgeExceptions.Raise(ip, f, "System.StackOverflowException", "calls nested too deep");
            return null;
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        int at = ForgeStack.FirstParameter;
        if (made[1] != 0)
        {
            g[at++] = made[1];
        }

        for (int i = 1; i < site->ArgumentCount; i++)
        {
            g[at++] = f[arguments[i]];
        }

        ForgeStack.Run(callee, g);
        context->Depth--;
        if (g[1] != 0)
        {
            next = ForgeExceptions.Throw(ip, f, (ulong*)g[1]);
            return null;
        }

        next = ip->Taken != null ? ip->Taken : ip + 1;
        return g;
    }
}
