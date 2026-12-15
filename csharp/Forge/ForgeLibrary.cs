#nullable enable
using System;
using System.Collections.Generic;
using System.Text;

namespace ASL.Forge;

using ASL.Semantics;

/// <summary>The standard library's native work: what every one of its <c>extern</c>s is, each call one native instruction.</summary>
/// <remarks>
/// <para>
/// The library in ASL says what there is (<c>Math</c>, <c>Random</c>, <c>SHA256</c>, <c>Strings</c>...) and declares the
/// work <c>extern</c>; the work is here, one file a part: <c>.Math</c>, <c>.Text</c>, <c>.Security</c>, <c>.System</c>, <c>.Time</c>, <c>.IO</c>, <c>.Net</c>.
/// Where a call to an extern is lowered (<see cref="ForgeCompiler"/>) it asks <see cref="Find"/>, by the extern's
/// qualified name, and by its signature as well when overloads share the name (<c>Random.range(ii)i</c>,
/// <c>Math.clamp(fff)f</c>); the call becomes one instruction: A the answer's word, B, C and D the arguments' (an
/// instance's receiver first).
/// </para>
/// <para>
/// Text is the script's own: UTF-16 on its heap, its length counted in code points. A string reads as empty when it is
/// null where the library read it so, and is a fault where it faulted. Anything made here is made on the script's heap,
/// and held (<see cref="ForgeTemporaries"/>) while something else is made.
/// </para>
/// </remarks>
internal static unsafe partial class ForgeLibrary
{
    /// <summary>The handler for a library extern that is not math (<see cref="FindMath"/> is), by its name and signature.</summary>
    public static bool Find(MethodSymbol method, out delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler)
    {
        handler = ByName(method.QualifiedName + Key(method));
        if (handler == null)
        {
            handler = ByName(method.QualifiedName);
        }

        return handler != null;
    }

    // A method's signature as letters: `(ii)i` for range(min: int, max: int): int
    private static string Key(MethodSymbol method)
    {
        var key = new StringBuilder("(");
        foreach (ParameterSymbol parameter in method.Parameters)
        {
            key.Append(KindLetter(parameter.Type));
        }

        return key.Append(')').Append(KindLetter(method.ReturnType)).ToString();
    }

    private static char KindLetter(ASLType type) => type.Kind switch
    {
        TypeKind.Double => 'd',
        TypeKind.Float => 'f',
        TypeKind.Int => 'i',
        TypeKind.Long => 'l',
        TypeKind.Bool => 'b',
        TypeKind.Char => 'c',
        TypeKind.Byte => 'y',
        TypeKind.String => 's',
        TypeKind.Void => 'v',
        _ => 'p',
    };

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> ByName(string name)
    {
        delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler = SystemNamed(name);
        if (handler == null)
        {
            handler = TextNamed(name);
        }

        if (handler == null)
        {
            handler = SecurityNamed(name);
        }

        if (handler == null)
        {
            handler = TimeNamed(name);
        }

        if (handler == null)
        {
            handler = IONamed(name);
        }

        if (handler == null)
        {
            handler = NetNamed(name);
        }

        if (handler == null)
        {
            handler = AnimatedNamed(name);
        }

        if (handler == null)
        {
            handler = ReanimatedNamed(name);
        }

        if (handler == null)
        {
            handler = DataNamed(name);
        }

        if (handler == null)
        {
            handler = ReflectionNamed(name);
        }

        return handler;
    }

    // ---- words in and out ---------------------------------------------------------------------------

    private static ulong* Ref(ulong* f, int word) => (ulong*)f[word];

    private static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, ulong value)
    {
        f[ip->A] = value;
        return ip + 1;
    }

    private static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, long value) => Answer(ip, f, (ulong)value);

    private static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, bool value) => Answer(ip, f, value ? 1UL : 0UL);

    private static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, double value)
        => Answer(ip, f, BitConverter.DoubleToUInt64Bits(value));

    // A float word holds the bits of the double it widens to
    private static ForgeInstruction* AnswerFloat(ForgeInstruction* ip, ulong* f, float value)
        => Answer(ip, f, BitConverter.DoubleToUInt64Bits(value));

    private static ForgeInstruction* Answer(ForgeInstruction* ip, ulong* f, ReadOnlySpan<char> text)
        => Answer(ip, f, (ulong)ForgeStrings.Make(f, text));

    private static double Real(ulong* f, int word) => BitConverter.UInt64BitsToDouble(f[word]);

    private static float Single(ulong* f, int word) => (float)BitConverter.UInt64BitsToDouble(f[word]);

    private static ForgeInstruction* NoString(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the string was null");

    internal static ForgeInstruction* NoArray(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the array was null");

    private static ForgeInstruction* NoObject(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.NullReferenceException", "the object was null");

    // A byte[]'s bytes, as they lie (none for null)
    private static ReadOnlySpan<byte> Bytes(ulong* array)
        => array == null ? default : new ReadOnlySpan<byte>((byte*)(array + 2), (int)array[1]);

    private static ulong* NewBytes(ulong* f, ReadOnlySpan<byte> bytes)
    {
        ulong* array = Sweeper.Allocate(f, 2 + ((bytes.Length + 7L) / 8), Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(Semantics.TypeKind.Byte)));
        array[1] = (ulong)bytes.Length;
        bytes.CopyTo(new Span<byte>((byte*)(array + 2), bytes.Length));
        return array;
    }

    internal static ulong* NewInts(ulong* f, ReadOnlySpan<int> values)
    {
        ulong* array = Sweeper.Allocate(f, 2 + (((values.Length * 4L) + 7) / 8), Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(Semantics.TypeKind.Int)));
        array[1] = (ulong)values.Length;
        values.CopyTo(new Span<int>((int*)(array + 2), values.Length));
        return array;
    }

    internal static ulong* NewStrings(ulong* f, IReadOnlyList<string> parts)
    {
        ulong* array = Sweeper.Allocate(f, 2 + parts.Count, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(Semantics.TypeKind.String)));
        array[1] = (ulong)parts.Count;
        ForgeTemporaries.Hold(array);
        for (int i = 0; i < parts.Count; i++)
        {
            array[2 + i] = (ulong)ForgeStrings.Make(f, parts[i]);
        }

        ForgeTemporaries.Release(1);
        return array;
    }

    // The code points of a text, as the script counts them: a pair is one, a lone surrogate is itself
    private static int[] CodePoints(ReadOnlySpan<char> units)
    {
        var points = new List<int>(units.Length);
        for (int i = 0; i < units.Length; i++)
        {
            if (i + 1 < units.Length && char.IsSurrogatePair(units[i], units[i + 1]))
            {
                points.Add(char.ConvertToUtf32(units[i], units[i + 1]));
                i++;
            }
            else
            {
                points.Add(units[i]);
            }
        }

        return [.. points];
    }

    private static string TextOf(ReadOnlySpan<int> points)
    {
        var text = new StringBuilder(points.Length);
        foreach (int point in points)
        {
            if (point is >= 0xD800 and <= 0xDFFF)
            {
                text.Append((char)point);
            }
            else
            {
                text.Append(char.ConvertFromUtf32(point));
            }
        }

        return text.ToString();
    }
}
