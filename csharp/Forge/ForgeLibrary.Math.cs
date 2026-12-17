#nullable enable
using System;
using ASL.Runtime;

namespace ASL.Forge;

/// <summary>Math's externs (<c>System.Math</c>): chosen by name and signature, each call one native instruction.</summary>
/// <remarks>
/// <para>
/// <c>Math.clamp</c>, <c>Math.lerp</c>, <c>Math.sin</c> and the rest are declared <c>extern</c> in <c>Math.asl</c>, and
/// this is where they are: chosen by name and signature where a call is lowered (overloads share a name, so the
/// signature says which), the call becomes a single instruction that reads its arguments' words and writes the answer.
/// </para>
/// <para>
/// A float one rounds to float after every operation as Forge's float arithmetic does, <c>abs</c> keeps -0, a NaN
/// goes where the comparisons send it, and an int overflows as an int.
/// </para>
/// </remarks>
internal static unsafe partial class ForgeLibrary
{
    /// <summary>The native form of a Math method, by its name and signature (<c>d</c> double,
    /// <c>f</c> float, <c>i</c> int, <c>l</c> long; <c>b</c> a bool answer), as <c>System.Math.clamp(fff)f</c>.</summary>
    public static bool FindMath(
        string qualifiedName, string arguments, char returns,
        out delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, out long* table)
    {
        if (qualifiedName.StartsWith(EasingPrefix, StringComparison.Ordinal))
        {
            return FindEasing(qualifiedName, arguments, returns, out handler, out table);
        }

        Native native = (qualifiedName["System.Math.".Length..] + "(" + arguments + ")" + returns) switch
        {
            // double
            "abs(d)d" => D1(&AbsD),
            "sqrt(d)d" => D1(&Math.Sqrt),
            "cbrt(d)d" => D1(&Math.Cbrt),
            "exp(d)d" => D1(&Math.Exp),
            "log(d)d" => D1(&Math.Log),
            "log2(d)d" => D1(&Math.Log2),
            "log10(d)d" => D1(&Math.Log10),
            "sin(d)d" => D1(&Math.Sin),
            "cos(d)d" => D1(&Math.Cos),
            "tan(d)d" => D1(&Math.Tan),
            "asin(d)d" => D1(&Math.Asin),
            "acos(d)d" => D1(&Math.Acos),
            "atan(d)d" => D1(&Math.Atan),
            "floor(d)d" => D1(&Math.Floor),
            "ceil(d)d" => D1(&Math.Ceiling),
            "round(d)d" => D1(&RoundD),
            "truncate(d)d" => D1(&Math.Truncate),
            "clamp01(d)d" => D1(&Clamp01D),
            "degrees(d)d" => D1(&DegreesD),
            "radians(d)d" => D1(&RadiansD),
            "min(dd)d" => D2(&MinD),
            "max(dd)d" => D2(&MaxD),
            "pow(dd)d" => D2(&Math.Pow),
            "atan2(dd)d" => D2(&Math.Atan2),
            "mod(dd)d" => D2(&Math.IEEERemainder),
            "repeat(dd)d" => D2(&RepeatD),
            "pingPong(dd)d" => D2(&PingPongD),
            "clamp(ddd)d" => D3(&ClampD),
            "lerp(ddd)d" => D3(&LerpD),
            "lerpUnclamped(ddd)d" => D3(&LerpUnclampedD),
            "inverseLerp(ddd)d" => D3(&InverseLerpD),
            "smoothStep(ddd)d" => D3(&SmoothStepD),
            "moveTowards(ddd)d" => D3(&MoveTowardsD),
            "sign(d)i" => new Native(&SignOfD, null),

            // float
            "abs(f)f" => F1(&AbsF),
            "sqrt(f)f" => F1(&SqrtF),
            "sin(f)f" => F1(&SinF),
            "cos(f)f" => F1(&CosF),
            "tan(f)f" => F1(&TanF),
            "floor(f)f" => F1(&FloorF),
            "ceil(f)f" => F1(&CeilF),
            "round(f)f" => F1(&RoundF),
            "clamp01(f)f" => F1(&Clamp01F),
            "degrees(f)f" => F1(&DegreesF),
            "radians(f)f" => F1(&RadiansF),
            "min(ff)f" => F2(&MinF),
            "max(ff)f" => F2(&MaxF),
            "pow(ff)f" => F2(&PowF),
            "atan2(ff)f" => F2(&Atan2F),
            "repeat(ff)f" => F2(&RepeatF),
            "pingPong(ff)f" => F2(&PingPongF),
            "clamp(fff)f" => F3(&ClampF),
            "lerp(fff)f" => F3(&LerpF),
            "lerpUnclamped(fff)f" => F3(&LerpUnclampedF),
            "inverseLerp(fff)f" => F3(&InverseLerpF),
            "smoothStep(fff)f" => F3(&SmoothStepF),
            "moveTowards(fff)f" => F3(&MoveTowardsF),
            "sign(f)i" => new Native(&SignOfF, null),

            // int and long
            "abs(i)i" => I1(&AbsI),
            "sign(i)i" => I1(&SignI),
            "min(ii)i" => I2(&MinI),
            "max(ii)i" => I2(&MaxI),
            "clamp(iii)i" => I3(&ClampI),
            "abs(l)l" => L1(&AbsL),
            "min(ll)l" => L2(&MinL),
            "max(ll)l" => L2(&MaxL),
            "sign(l)i" => new Native(&SignOfL, null),

            // to an int, and the answers that are yes or no
            "floorToInt(f)i" => new Native(&FloorToIntF, null),
            "floorToInt(d)i" => new Native(&FloorToIntD, null),
            "ceilToInt(f)i" => new Native(&CeilToIntF, null),
            "ceilToInt(d)i" => new Native(&CeilToIntD, null),
            "roundToInt(f)i" => new Native(&RoundToIntF, null),
            "roundToInt(d)i" => new Native(&RoundToIntD, null),
            "log(dd)d" => D2(&LogOfD),
            "approximately(ff)b" => new Native(&ApproximatelyF, null),
            "approximately(dd)b" => new Native(&ApproximatelyD, null),
            "isNaN(d)b" => new Native(&IsNaND, null),
            "isFinite(d)b" => new Native(&IsFiniteD, null),
            _ => default,
        };
        handler = native.Handler;
        table = native.Table;
        return handler != null;
    }

    /// <summary>Whether a call to this method runs natively: what the inliner treats as one plain
    /// instruction.</summary>
    public static bool IsNativeMath(ASL.Semantics.MethodSymbol method)
        => MathSignature(method, out string arguments, out char returns) && FindMath(method.QualifiedName, arguments, returns, out _, out _);

    /// <summary>A method's signature in the letters <see cref="FindMath"/> takes, when it is all numbers.</summary>
    public static bool MathSignature(ASL.Semantics.MethodSymbol method, out string arguments, out char returns)
    {
        arguments = string.Empty;
        returns = Letter(method.ReturnType);
        if (returns == '?' || !method.IsStatic
            || !(method.QualifiedName.StartsWith("System.Math.", StringComparison.Ordinal) || method.QualifiedName.StartsWith(EasingPrefix, StringComparison.Ordinal))
            || method.Parameters.Count is < 1 or > 3)
        {
            return false;
        }

        var letters = new char[method.Parameters.Count];
        for (int i = 0; i < letters.Length; i++)
        {
            letters[i] = Letter(method.Parameters[i].Type);
            if (letters[i] == '?')
            {
                return false;
            }
        }

        arguments = new string(letters);
        return true;
    }

    private static char Letter(ASL.Semantics.ASLType type) => type.Kind switch
    {
        ASL.Semantics.TypeKind.Double => 'd',
        ASL.Semantics.TypeKind.Float => 'f',
        ASL.Semantics.TypeKind.Int => 'i',
        ASL.Semantics.TypeKind.Long => 'l',
        ASL.Semantics.TypeKind.Bool => 'b',
        _ => '?',
    };

    /// <summary>Says which handlers call the function in their table, and on what.</summary>
    internal static void DescribeMath(MathAdder add)
    {
        add(&RunD1, HandlerKind.Math, "double", "1");
        add(&RunD2, HandlerKind.Math, "double", "2");
        add(&RunD3, HandlerKind.Math, "double", "3");
        add(&RunF1, HandlerKind.Math, "float", "1");
        add(&RunF2, HandlerKind.Math, "float", "2");
        add(&RunF3, HandlerKind.Math, "float", "3");
        add(&RunI1, HandlerKind.Math, "int", "1");
        add(&RunI2, HandlerKind.Math, "int", "2");
        add(&RunI3, HandlerKind.Math, "int", "3");
        add(&RunL1, HandlerKind.Math, "long", "1");
        add(&RunL2, HandlerKind.Math, "long", "2");
    }

    /// <summary>Adds a handler's description (<see cref="ForgeHandlers"/>).</summary>
    internal delegate void MathAdder(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, HandlerKind kind, string first, string second, string fit = "", bool ticks = false);

    /// <summary>The host function a math instruction calls when compiled code can name it, for the host's compiler to
    /// write as the processor's own instruction; nothing for the ones called through the instruction's table.</summary>
    internal static string MathName(long* function) => MathNames.Of((nint)function) ?? string.Empty;

    internal static readonly HandlerTable<string> MathNames = new(static names =>
    {
        names.Add((nint)(delegate*<double, double>)&Math.Sqrt, "Math.Sqrt");
        names.Add((nint)(delegate*<double, double>)&Math.Floor, "Math.Floor");
        names.Add((nint)(delegate*<double, double>)&Math.Ceiling, "Math.Ceiling");
        names.Add((nint)(delegate*<double, double>)&Math.Truncate, "Math.Truncate");
    });

    private static Native D1(delegate*<double, double> f) => new(&RunD1, (long*)f);

    private static Native D2(delegate*<double, double, double> f) => new(&RunD2, (long*)f);

    private static Native D3(delegate*<double, double, double, double> f) => new(&RunD3, (long*)f);

    private static Native F1(delegate*<float, float> f) => new(&RunF1, (long*)f);

    private static Native F2(delegate*<float, float, float> f) => new(&RunF2, (long*)f);

    private static Native F3(delegate*<float, float, float, float> f) => new(&RunF3, (long*)f);

    private static Native I1(delegate*<int, int> f) => new(&RunI1, (long*)f);

    private static Native I2(delegate*<int, int, int> f) => new(&RunI2, (long*)f);

    private static Native I3(delegate*<int, int, int, int> f) => new(&RunI3, (long*)f);

    private static Native L1(delegate*<long, long> f) => new(&RunL1, (long*)f);

    private static Native L2(delegate*<long, long, long> f) => new(&RunL2, (long*)f);

    // ---- words in and out: a double as its bits, a float as the bits of the double it widens to
    // (how every float word is kept), an int sign-extended -------------------------------------------

    private static double D(ulong word) => BitConverter.UInt64BitsToDouble(word);

    private static float F(ulong word) => (float)BitConverter.UInt64BitsToDouble(word);

    private static ulong Of(double value) => BitConverter.DoubleToUInt64Bits(value);

    private static ulong Of(float value) => BitConverter.DoubleToUInt64Bits(value);

    private static ulong Of(int value) => (ulong)(long)value;

    private static ForgeInstruction* RunD1(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<double, double>)ip->Table)(D(f[ip->B])));
        return ip + 1;
    }

    private static ForgeInstruction* RunD2(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<double, double, double>)ip->Table)(D(f[ip->B]), D(f[ip->C])));
        return ip + 1;
    }

    private static ForgeInstruction* RunD3(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<double, double, double, double>)ip->Table)(D(f[ip->B]), D(f[ip->C]), D(f[ip->D])));
        return ip + 1;
    }

    private static ForgeInstruction* RunF1(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<float, float>)ip->Table)(F(f[ip->B])));
        return ip + 1;
    }

    private static ForgeInstruction* RunF2(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<float, float, float>)ip->Table)(F(f[ip->B]), F(f[ip->C])));
        return ip + 1;
    }

    private static ForgeInstruction* RunF3(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<float, float, float, float>)ip->Table)(F(f[ip->B]), F(f[ip->C]), F(f[ip->D])));
        return ip + 1;
    }

    private static ForgeInstruction* RunI1(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<int, int>)ip->Table)((int)(long)f[ip->B]));
        return ip + 1;
    }

    private static ForgeInstruction* RunI2(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<int, int, int>)ip->Table)((int)(long)f[ip->B], (int)(long)f[ip->C]));
        return ip + 1;
    }

    private static ForgeInstruction* RunI3(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of(((delegate*<int, int, int, int>)ip->Table)((int)(long)f[ip->B], (int)(long)f[ip->C], (int)(long)f[ip->D]));
        return ip + 1;
    }

    private static ForgeInstruction* RunL1(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)((delegate*<long, long>)ip->Table)((long)f[ip->B]);
        return ip + 1;
    }

    private static ForgeInstruction* RunL2(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = (ulong)((delegate*<long, long, long>)ip->Table)((long)f[ip->B], (long)f[ip->C]);
        return ip + 1;
    }

    private static ForgeInstruction* SignOfD(ForgeInstruction* ip, ulong* f)
    {
        double x = D(f[ip->B]);
        f[ip->A] = Of(x < 0 ? -1 : x > 0 ? 1 : 0);
        return ip + 1;
    }

    private static ForgeInstruction* SignOfF(ForgeInstruction* ip, ulong* f)
    {
        float x = F(f[ip->B]);
        f[ip->A] = Of(x < 0 ? -1 : x > 0 ? 1 : 0);
        return ip + 1;
    }

    private static ForgeInstruction* SignOfL(ForgeInstruction* ip, ulong* f)
    {
        long x = (long)f[ip->B];
        f[ip->A] = Of(x < 0 ? -1 : x > 0 ? 1 : 0);
        return ip + 1;
    }

    private static ForgeInstruction* FloorToIntD(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Floor(D(f[ip->B]))));
        return ip + 1;
    }

    private static ForgeInstruction* FloorToIntF(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Floor((double)F(f[ip->B]))));
        return ip + 1;
    }

    private static ForgeInstruction* CeilToIntF(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Ceiling((double)F(f[ip->B]))));
        return ip + 1;
    }

    private static ForgeInstruction* CeilToIntD(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Ceiling(D(f[ip->B]))));
        return ip + 1;
    }

    private static ForgeInstruction* RoundToIntD(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Round(D(f[ip->B]), MidpointRounding.AwayFromZero)));
        return ip + 1;
    }

    private static ForgeInstruction* RoundToIntF(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Of((int)IntegerConversion.FromReal(Math.Round((double)F(f[ip->B]), MidpointRounding.AwayFromZero)));
        return ip + 1;
    }

    // Within a millionth of the larger, or eight epsilons (0.00001 each)
    private static ForgeInstruction* ApproximatelyF(ForgeInstruction* ip, ulong* f)
    {
        // As the library wrote it: a double literal times a float is a double, so the bound is one
        float a = F(f[ip->B]), b = F(f[ip->C]);
        double bound = MaxD(0.000001 * MaxF(AbsF(a), AbsF(b)), (double)((float)0.00001 * 8));
        f[ip->A] = AbsF(b - a) < bound ? 1UL : 0UL;
        return ip + 1;
    }

    // Within a billionth of the larger, or 1e-12 near zero
    private static ForgeInstruction* ApproximatelyD(ForgeInstruction* ip, ulong* f)
    {
        double a = D(f[ip->B]), b = D(f[ip->C]);
        double bound = Math.Max(1e-9 * Math.Max(Math.Abs(a), Math.Abs(b)), 1e-12);
        f[ip->A] = Math.Abs(b - a) < bound ? 1UL : 0UL;
        return ip + 1;
    }

    private static ForgeInstruction* IsNaND(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = double.IsNaN(D(f[ip->B])) ? 1UL : 0UL;
        return ip + 1;
    }

    private static ForgeInstruction* IsFiniteD(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = double.IsFinite(D(f[ip->B])) ? 1UL : 0UL;
        return ip + 1;
    }

    // ---- the bodies -----------------------------------------------------------------------------------

    private static double LogOfD(double x, double @base) => Math.Log(x) / Math.Log(@base);

    // IEEE's: the sign bit cleared, so -0 is 0
    private static double AbsD(double x) => Math.Abs(x);

    private static double MinD(double a, double b) => a < b ? a : b;

    private static double MaxD(double a, double b) => a > b ? a : b;

    private static double ClampD(double x, double low, double high) => x < low ? low : x > high ? high : x;

    private static double Clamp01D(double x) => ClampD(x, 0, 1);

    private static double RoundD(double x) => Math.Round(x, MidpointRounding.AwayFromZero);

    private static double LerpD(double from, double to, double t) => from + ((to - from) * Clamp01D(t));

    private static double LerpUnclampedD(double from, double to, double t) => from + ((to - from) * t);

    private static double InverseLerpD(double from, double to, double value)
        => from == to ? 0 : Clamp01D((value - from) / (to - from));

    private static double SmoothStepD(double from, double to, double t)
    {
        double x = Clamp01D(t);
        return LerpUnclampedD(from, to, x * x * (3 - (2 * x)));
    }

    private static double MoveTowardsD(double from, double to, double maxStep)
    {
        double gap = to - from;
        return AbsD(gap) <= maxStep ? to : from + ((gap < 0 ? -1 : gap > 0 ? 1 : 0) * maxStep);
    }

    private static double RepeatD(double x, double length)
    {
        if (length == 0)
        {
            return 0;
        }

        double wrapped = x - (Math.Floor(x / length) * length);
        return ClampD(wrapped, 0, length);
    }

    private static double PingPongD(double x, double length)
    {
        double wrapped = RepeatD(x, length * 2);
        return length - AbsD(wrapped - length);
    }

    private static double DegreesD(double radians) => radians * 57.29577951308232;

    private static double RadiansD(double degrees) => degrees * 0.017453292519943295;

    private static float AbsF(float x) => Math.Abs(x);

    private static float MinF(float a, float b) => a < b ? a : b;

    private static float MaxF(float a, float b) => a > b ? a : b;

    private static float ClampF(float x, float low, float high) => x < low ? low : x > high ? high : x;

    private static float Clamp01F(float x) => ClampF(x, 0, 1);

    private static float SqrtF(float x) => (float)Math.Sqrt(x);

    private static float SinF(float x) => (float)Math.Sin(x);

    private static float CosF(float x) => (float)Math.Cos(x);

    private static float TanF(float x) => (float)Math.Tan(x);

    private static float FloorF(float x) => (float)Math.Floor(x);

    private static float CeilF(float x) => (float)Math.Ceiling(x);

    private static float RoundF(float x) => (float)Math.Round(x, MidpointRounding.AwayFromZero);

    private static float PowF(float x, float y) => (float)Math.Pow(x, y);

    private static float Atan2F(float y, float x) => (float)Math.Atan2(y, x);

    private static float LerpF(float from, float to, float t) => from + ((to - from) * Clamp01F(t));

    private static float LerpUnclampedF(float from, float to, float t) => from + ((to - from) * t);

    private static float InverseLerpF(float from, float to, float value)
        => from == to ? 0 : Clamp01F((value - from) / (to - from));

    private static float SmoothStepF(float from, float to, float t)
    {
        float x = Clamp01F(t);
        return LerpUnclampedF(from, to, x * x * (3 - (2 * x)));
    }

    private static float MoveTowardsF(float from, float to, float maxStep)
    {
        float gap = to - from;
        return AbsF(gap) <= maxStep ? to : from + ((float)(gap < 0 ? -1 : gap > 0 ? 1 : 0) * maxStep);
    }

    private static float RepeatF(float x, float length)
    {
        if (length == 0)
        {
            return 0;
        }

        float wrapped = x - (FloorF(x / length) * length);
        return ClampF(wrapped, 0, length);
    }

    private static float PingPongF(float x, float length)
    {
        float wrapped = RepeatF(x, length * 2);
        return length - AbsF(wrapped - length);
    }

    private static float DegreesF(float radians) => radians * (float)57.29577951308232;

    private static float RadiansF(float degrees) => degrees * (float)0.017453292519943295;

    private static int AbsI(int x) => x < 0 ? -x : x;

    private static int SignI(int x) => x < 0 ? -1 : x > 0 ? 1 : 0;

    private static int MinI(int a, int b) => a < b ? a : b;

    private static int MaxI(int a, int b) => a > b ? a : b;

    private static int ClampI(int x, int low, int high) => x < low ? low : x > high ? high : x;

    private static long AbsL(long x) => x < 0 ? -x : x;

    private static long MinL(long a, long b) => a < b ? a : b;

    private static long MaxL(long a, long b) => a > b ? a : b;

    // A handler and the function it calls
    private readonly struct Native(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, long* table)
    {
        public readonly delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> Handler = handler;
        public readonly long* Table = table;
    }
}
