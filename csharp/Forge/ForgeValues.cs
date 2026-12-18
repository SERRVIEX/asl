#nullable enable
using System;

namespace ASL.Forge;

using System.Globalization;
using System.Linq;
using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>Forge's values as the host sees them, both ways.</summary>
/// <remarks>
/// <para>
/// Two views. A host function sees the runtime's <see cref="Value"/>s, as it does under any engine: a
/// string is a <see cref="ScriptString"/>, a host object its <see cref="ScriptForeign"/>, a struct a
/// <see cref="ScriptInstance"/> copied out (a struct is a value: the host gets its own), and an object
/// of the script's a <see cref="ForgeReference"/> to that same object. A host program calling a script
/// sees plain host values: numbers, <c>bool</c>, <c>string</c>, arrays, its own objects, and an
/// <see cref="ASLInstance"/> for one of the script's, converted by the types the script declares.
/// </para>
/// <para>
/// Anything made here is made on Sweeper from <see cref="ForgeStack.Calling"/>, the frame waiting on
/// the host, so a collection it starts still sees every frame of the script that is running.
/// </para>
/// </remarks>
internal static unsafe class ForgeValues
{
    private const int MaxCachedUnits = 128;
    private const int TextBuckets = 32;
    private const int BucketSize = 4;

    /// <summary>A block as a host function's value; false for a kind that cannot cross.</summary>
    /// <param name="block">The block.</param>
    /// <param name="value">The value.</param>
    /// <param name="owner">The script it comes from (its module's owner): an object the host keeps is let go of with
    /// that script, as one its own call handed back is.</param>
    public static bool TryValue(ulong* block, out Value value, int owner)
    {
        value = Value.Null;
        if (block == null)
        {
            return true;
        }

        ulong kind = Sweeper.KindOf(*block);
        if (kind == Sweeper.KindForeign)
        {
            // The host's own object, the wrapper the interpreter would hand it
            value = Foreign.Of(ForgeForeign.Target(block));
            return true;
        }

        if (kind == Sweeper.KindString)
        {
            value = Value.Ref(owner > 0 && ForgeStrings.Span(block).Length <= MaxCachedUnits
                ? CachedText(block, owner).Wrapped
                : new ScriptString(ForgeStrings.Span(block).ToString()));
            return true;
        }

        if (kind == Sweeper.KindArray)
        {
            return TryArray(block, out value, owner);
        }

        if (kind == Sweeper.KindBox)
        {
            int boxed = (int)(*block & 0xFFFFFFFF);
            value = Value.Ref(new ScriptBox(Value.Int((long)block[1]), boxed > 0 ? ForgeTypes.TypeOf(boxed) : null));
            return true;
        }

        int id = (int)(*block & 0xFFFFFFFF);
        if (kind == Sweeper.KindObject && id > 0 && ForgeTypes.TypeOf(id) is { AggregateKind: AggregateKind.Struct } structType)
        {
            value = Value.Ref(CopyOut(block, structType, owner));
            return true;
        }

        value = Value.Ref(new ForgeReference(block, owner));
        return true;
    }

    /// <summary>A host function's value as a block; null for null, or for something Forge cannot hold.</summary>
    public static ulong* Made(ulong* f, Value value, ASLType? type = null)
    {
        switch (value.Object)
        {
            case ScriptString text:
                return ForgeStrings.Make(f, text.Text);

            case ScriptForeign foreign:
                return ForgeForeign.Of(f, foreign.Target, foreign.Type ?? (type as AggregateType)?.Definition);

            case ForgeReference reference:
                return reference.Block;

            case ScriptArray array:
                return MadeArray(f, array, (type as ArrayType)?.Element);

            case ScriptInstance { Type: { } instanceType } instance:
                return CopyIn(f, instance, instanceType);

            case ScriptBox box:
                {
                    ulong* made = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, box.Type is { } boxed ? (ulong)ForgeTypes.Id(boxed) : 0));
                    made[1] = (ulong)box.Value.Bits;
                    return made;
                }

            default:
                return null;
        }
    }

    /// <summary>A host value as the word a parameter of this type holds.</summary>
    public static ulong WordOf(ulong* f, object? value, ASLType? type)
    {
        bool real = type is PrimitiveType { Kind: TypeKind.Float or TypeKind.Double };
        bool single = type is PrimitiveType { Kind: TypeKind.Float };
        switch (value)
        {
            case null:
                return 0;
            case bool flag:
                return flag ? 1UL : 0UL;
            case char letter:
                return letter;
            case float number:
                return Bits(number);
            case double number:
                return Bits(single ? (float)number : number);
            case decimal number:
                return real ? Bits(single ? (float)number : (double)number) : (ulong)(long)number;
            case Enum member:
                return (ulong)Convert.ToInt64(member, CultureInfo.InvariantCulture);
            case sbyte or byte or short or ushort or int or uint or long or ulong:
                {
                    long number = Convert.ToInt64(value, CultureInfo.InvariantCulture);
                    return real ? Bits(single ? (float)number : number) : (ulong)number;
                }

            case string text:
                return (ulong)ForgeStrings.Make(f, text);
            case ForgeInstance instance:
                return (ulong)instance.Block;
            case Value script:
                return script.Object is null ? (ulong)script.Bits : (ulong)Made(f, script);
            case Array array:
                return (ulong)MadeArray(f, array, (type as ArrayType)?.Element);
            default:
                return (ulong)ForgeForeign.Of(f, value, (type as AggregateType)?.Definition);
        }
    }

    /// <summary>A host program's argument as the word a parameter of this type holds, checked first: a value the
    /// parameter cannot hold is an <see cref="ArgumentException"/> naming it, never a word read as something else.</summary>
    /// <remarks>A number given where the script keeps any value (<c>any</c>, <c>unknown</c>, <c>int?</c>, a union of
    /// different types) is boxed the way the script boxes it; a list given for an array is made that array.</remarks>
    public static ulong ArgumentOf(ulong* f, object? value, ASLType? type, string name)
    {
        if (type is null || value is null || value is Value or ForgeInstance)
        {
            if (value is null && type is { IsValueType: true } and not NullableType) throw Mismatch(value, type, name);
            ulong word = WordOf(f, value, type);

            // A struct's words are read as its class says: nothing else may be given for one
            return Layout.StructOf(type) is { } given && !IsOf((ulong*)word, given) ? throw Mismatch(value, type!, name) : word;
        }

        switch (type.Kind)
        {
            case TypeKind.Bool:
                return value is bool ? WordOf(f, value, type) : throw Mismatch(value, type, name);

            case TypeKind.Byte or TypeKind.Int or TypeKind.Long or TypeKind.Char:
                {
                    if (value is Enum)
                    {
                        value = Convert.ToInt64(value, CultureInfo.InvariantCulture);
                    }

                    if (Whole(value) is not { } number)
                    {
                        throw Mismatch(value, type, name);
                    }

                    (long low, long high) = type.Kind switch
                    {
                        TypeKind.Byte => (byte.MinValue, byte.MaxValue),
                        TypeKind.Int => (int.MinValue, int.MaxValue),
                        TypeKind.Char => (0, 0x10FFFF),
                        _ => (long.MinValue, long.MaxValue),
                    };
                    return number >= low && number <= high
                        ? (ulong)number
                        : throw new ArgumentOutOfRangeException(name, value, $"'{name}' is {type}: {value} does not fit");
                }

            case TypeKind.Float or TypeKind.Double:
                return value is sbyte or byte or short or ushort or int or uint or long or ulong or float or double or decimal
                    ? WordOf(f, value, type)
                    : throw Mismatch(value, type, name);

            case TypeKind.String:
                return value is string or char ? WordOf(f, value.ToString(), type) : throw Mismatch(value, type, name);

            case TypeKind.Any or TypeKind.Nullable:
                {
                    ASLType? inner = (type as NullableType)?.Element;
                    if (inner is not null)
                    {
                        // The number checked as the type it is a nullable of, then boxed as that type
                        ulong word = ArgumentOf(f, value, inner, name);
                        return inner.Kind is TypeKind.String ? word : (ulong)Boxed(f, word, BytecodeType.Of(inner).Kind);
                    }

                    return BoxKind(value) is { } kind ? (ulong)Boxed(f, WordOf(f, value, null), kind) : WordOf(f, value, type);
                }

            case TypeKind.Array:
                {
                    ASLType element = ((ArrayType)type).Element;
                    if (value is string || value is not System.Collections.IEnumerable items)
                    {
                        throw Mismatch(value, type, name);
                    }

                    // Each item checked as the element; numbers and bools made into the element's own host type so the
                    // array is kept as the script keeps its arrays of it
                    var list = new System.Collections.Generic.List<object?>();
                    int at = 0;
                    foreach (object? item in items)
                    {
                        list.Add(Element(item, element, $"{name}[{at++}]"));
                    }

                    Type kept = element.Kind switch
                    {
                        TypeKind.Bool => typeof(bool),
                        TypeKind.Byte => typeof(byte),
                        TypeKind.Int => typeof(int),
                        TypeKind.Char => typeof(char),
                        TypeKind.Long => typeof(long),
                        TypeKind.Float => typeof(float),
                        TypeKind.Double => typeof(double),
                        _ => typeof(object),
                    };
                    if (element is AggregateType { Definition.AggregateKind: AggregateKind.Enum } enumeration)
                    {
                        kept = BytecodeType.Of(enumeration).Kind switch
                        {
                            BytecodeTypeKind.I8 => typeof(byte),
                            BytecodeTypeKind.I32 => typeof(int),
                            _ => typeof(long),
                        };
                    }

                    var made = Array.CreateInstance(kept, list.Count);
                    for (int i = 0; i < list.Count; i++)
                    {
                        made.SetValue(kept == typeof(object) || list[i] is null ? list[i] : Convert.ChangeType(list[i], kept, CultureInfo.InvariantCulture), i);
                    }

                    return (ulong)MadeArray(f, made, element);
                }

            case TypeKind.Aggregate when type is AggregateType { Definition.AggregateKind: AggregateKind.Enum } enumeration:
                {
                    object? number = value is Enum ? Convert.ToInt64(value, CultureInfo.InvariantCulture) : value;
                    return enumeration.Definition.BackingType is { } backing
                        ? ArgumentOf(f, number, backing, name)
                        : Whole(number) is { } whole ? (ulong)whole : throw Mismatch(value, type, name);
                }

            case TypeKind.Aggregate:
                // A script object is given as itself; a number, bool or text is not one
                return value is bool or char or string or sbyte or byte or short or ushort or int or uint or long or ulong
                    or float or double or decimal or Array
                    ? throw Mismatch(value, type, name)
                    : WordOf(f, value, type);

            default:
                return WordOf(f, value, type);
        }
    }

    // The small ints and both bools, boxed once: what a script's answer to the host usually is (a count, a flag, 0 or
    // 1 for "cancel"), handed over with no garbage
    private const int SmallestBoxed = -128;
    private static readonly object[] BoxedInts = [.. Enumerable.Range(SmallestBoxed, 1152).Select(n => (object)n)];
    private static readonly object BoxedTrue = true, BoxedFalse = false;

    private static object Boxed(int value)
        => (uint)(value - SmallestBoxed) < (uint)BoxedInts.Length ? BoxedInts[value - SmallestBoxed] : value;

    /// <summary>A word as a plain host value, read as the type the script declares it.</summary>
    public static object? ObjectOf(ulong word, ASLType? type, ForgeScript? script) => type switch
    {
        null => ObjectOfReference((ulong*)word, script),
        { Kind: TypeKind.Void } => null,
        { Kind: TypeKind.Bool } => word != 0 ? BoxedTrue : BoxedFalse,
        { Kind: TypeKind.Byte } => (byte)word,
        { Kind: TypeKind.Int } => Boxed((int)(long)word),
        { Kind: TypeKind.Long } => (long)word,
        { Kind: TypeKind.Float } => (float)BitConverter.UInt64BitsToDouble(word),
        { Kind: TypeKind.Double } => BitConverter.UInt64BitsToDouble(word),
        { Kind: TypeKind.Char } => (int)word is var point && point <= char.MaxValue ? (char)point : char.ConvertFromUtf32(point),
        AggregateType { Definition.AggregateKind: AggregateKind.Enum } => (long)word,
        ArrayType array => ArrayOf((ulong*)word, array.Element, script),
        _ => ObjectOfReference((ulong*)word, script),
    };

    /// <summary>A reference as a plain host value: text, the host's object, an array, a boxed number, or one of the script's.</summary>
    public static object? ObjectOfReference(ulong* block, ForgeScript? script)
    {
        if (block == null)
        {
            return null;
        }

        ulong kind = Sweeper.KindOf(*block);
        return kind switch
        {
            Sweeper.KindString when script is { Owner: > 0 } && ForgeStrings.Span(block).Length <= MaxCachedUnits
                => CachedText(block, script.Owner).Text,
            Sweeper.KindString => ForgeStrings.Span(block).ToString(),
            Sweeper.KindForeign => ForgeForeign.Target(block),
            Sweeper.KindBox => ForgeCasts.ValueOf(block),
            Sweeper.KindArray => ArrayOf(block, null, script),
            _ => new ForgeInstance(block, script),
        };
    }

    // A block address may be reused after a collection. Compare the full UTF-16 contents and retain
    // only immutable managed copies. Moving hits to the front protects hot keys from one-off strings.
    private static ref HostText CachedText(ulong* block, int owner)
    {
        HostText[] entries = ForgeLimits.HostTextFor(owner) ??= new HostText[TextBuckets * BucketSize];
        ReadOnlySpan<char> text = ForgeStrings.Span(block);
        int first = (ForgeStrings.Hash(block) & (TextBuckets - 1)) * BucketSize;
        int slot = first;
        while (slot < first + BucketSize && entries[slot].Text is { } candidate)
        {
            if (text.SequenceEqual(candidate.AsSpan()))
            {
                if (slot == first) return ref entries[first];
                break;
            }
            slot++;
        }

        HostText entry = slot < first + BucketSize && entries[slot].Text is not null
            ? entries[slot]
            : new HostText(text.ToString());
        for (int i = Math.Min(slot, first + BucketSize - 1); i > first; i--) entries[i] = entries[i - 1];
        entries[first] = entry;
        return ref entries[first];
    }

    /// <summary>Whether a block is an object of exactly this class (a struct made from a generic one, of that generic).</summary>
    internal static bool IsOf(ulong* block, TypeSymbol type)
        => block != null && Sweeper.KindOf(*block) == Sweeper.KindObject && (int)(uint)*block is var id && id > 0
            && ForgeTypes.TypeOf(id) is var made && (ReferenceEquals(made, type) || ReferenceEquals(made.InstantiatedFrom, type));

    // An array item checked as its element, in the host type the made array keeps it as
    private static object? Element(object? item, ASLType element, string name)
    {
        switch (element.Kind)
        {
            case TypeKind.Bool:
                return item is bool ? item : throw Mismatch(item, element, name);
            case TypeKind.Byte or TypeKind.Int or TypeKind.Long or TypeKind.Char:
                {
                    ulong word = ArgumentOf(null, item, element, name);
                    return element.Kind switch
                    {
                        TypeKind.Byte => (object)(byte)word,
                        TypeKind.Int => (int)(long)word,
                        TypeKind.Char => (char)word,
                        _ => (long)word,
                    };
                }

            case TypeKind.Float or TypeKind.Double:
                {
                    if (item is not (sbyte or byte or short or ushort or int or uint or long or ulong or float or double or decimal))
                    {
                        throw Mismatch(item, element, name);
                    }

                    double number = Convert.ToDouble(item, CultureInfo.InvariantCulture);
                    return element.Kind == TypeKind.Float ? (float)number : (object)number;
                }

            case TypeKind.Aggregate when element is AggregateType { Definition.AggregateKind: AggregateKind.Enum }:
                return Convert.ToInt64(item is Enum ? Convert.ToInt64(item, CultureInfo.InvariantCulture) : Whole(item)
                    ?? throw Mismatch(item, element, name), CultureInfo.InvariantCulture);
            case TypeKind.String:
                return item is null or string ? item : item is char letter ? letter.ToString() : throw Mismatch(item, element, name);
            default:
                return item;
        }
    }

    // A whole number as a long; null when it is not one (a real with a fraction, text, anything else)
    private static long? Whole(object? value) => value switch
    {
        sbyte or byte or short or ushort or int or uint or long => Convert.ToInt64(value, CultureInfo.InvariantCulture),
        ulong number => number <= long.MaxValue ? (long)number : null,
        char letter => letter,
        float or double or decimal when Convert.ToDecimal(value, CultureInfo.InvariantCulture) is var real
            && real == decimal.Truncate(real) && real >= long.MinValue && real <= long.MaxValue => (long)real,
        _ => null,
    };

    // The kind a host number or bool is boxed as when the script keeps it as any value; null for what is not boxed
    private static BytecodeTypeKind? BoxKind(object value) => value switch
    {
        bool => BytecodeTypeKind.I1,
        byte or sbyte => BytecodeTypeKind.I8,
        short or ushort or int or char => BytecodeTypeKind.I32,
        uint or long or ulong or Enum => BytecodeTypeKind.I64,
        float => BytecodeTypeKind.F32,
        double or decimal => BytecodeTypeKind.F64,
        _ => null,
    };

    // A number's box, as the script makes one
    private static ulong* Boxed(ulong* f, ulong word, BytecodeTypeKind kind)
    {
        ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ForgeCasts.Tag(kind)));
        box[1] = word;
        return box;
    }

    private static ArgumentException Mismatch(object? value, ASLType type, string name) =>
        new($"'{name}' is {type}: {(value is null ? "null" : $"a {value.GetType().Name} ({value})")} cannot be given to it", name);

    private static ulong Bits(double value) => (ulong)BitConverter.DoubleToInt64Bits(value);

    // A Forge array as a host array: by the element type the script declares, else by how it is kept
    private static object? ArrayOf(ulong* block, ASLType? element, ForgeScript? script)
    {
        if (block == null)
        {
            return null;
        }

        int length = (int)block[1];
        if ((*block & Sweeper.ArrayOfStructs) != 0)
        {
            // Each a copy of its own, the array held by the host's call meanwhile
            ForgeTemporaries.Hold(block);
            var structs = new object?[length];
            for (int i = 0; i < length; i++)
            {
                structs[i] = ObjectOfReference(ForgeStructs.ReadElement(ForgeStack.Calling, block, i), script);
            }

            ForgeTemporaries.Release(1);
            return structs;
        }

        int size = (int)(*block & 0xFF);
        bool references = (*block & Sweeper.ArrayOfReferences) != 0;
        if (references)
        {
            if (element is { Kind: TypeKind.String })
            {
                var texts = new string?[length];
                for (int i = 0; i < length; i++)
                {
                    texts[i] = ObjectOfReference((ulong*)block[2 + i], script) as string;
                }

                return texts;
            }

            var items = new object?[length];
            for (int i = 0; i < length; i++)
            {
                items[i] = ObjectOf(block[2 + i], element, script);
            }

            return items;
        }

        byte* data = (byte*)(block + 2);
        switch (element?.Kind)
        {
            case TypeKind.Bool:
                return Fill(length, i => data[i] != 0);
            case TypeKind.Byte:
                return new ReadOnlySpan<byte>(data, length).ToArray();
            case TypeKind.Int:
                return new ReadOnlySpan<int>(data, length).ToArray();
            case TypeKind.Char:
                return Fill(length, i => (char)((int*)data)[i]);
            case TypeKind.Float:
                return new ReadOnlySpan<float>(data, length).ToArray();
            case TypeKind.Double:
                return new ReadOnlySpan<double>(data, length).ToArray();
            default:
                return size switch
                {
                    1 => new ReadOnlySpan<byte>(data, length).ToArray(),
                    4 => new ReadOnlySpan<int>(data, length).ToArray(),
                    _ => new ReadOnlySpan<long>(data, length).ToArray(),
                };
        }
    }

    private static T[] Fill<T>(int length, Func<int, T> at)
    {
        var made = new T[length];
        for (int i = 0; i < length; i++)
        {
            made[i] = at(i);
        }

        return made;
    }

    // A host array as a Forge array, kept as the script's arrays of that element are
    private static ulong* MadeArray(ulong* f, Array array, ASLType? element)
    {
        Type type = array.GetType().GetElementType() ?? typeof(object);
        int size = type == typeof(bool) || type == typeof(byte) || type == typeof(sbyte) ? 1
            : type == typeof(int) || type == typeof(char) || type == typeof(float) || type == typeof(uint) ? 4
            : 8;
        bool references = !type.IsPrimitive && !type.IsEnum;
        if (references)
        {
            size = 8;
        }

        ASLType actual = element is not null && element.Kind != TypeKind.Any ? element
            : ForgeArrays.Primitive(type == typeof(bool) ? TypeKind.Bool : type == typeof(byte) || type == typeof(sbyte) ? TypeKind.Byte
                : type == typeof(char) ? TypeKind.Char : type == typeof(float) ? TypeKind.Float : type == typeof(double) ? TypeKind.Double
                : type == typeof(int) || type == typeof(uint) ? TypeKind.Int : type == typeof(long) || type == typeof(ulong) ? TypeKind.Long
                : type == typeof(string) ? TypeKind.String : !references ? TypeKind.Long : TypeKind.Any);
        ulong info = ForgeArrays.Info(actual);
        TypeSymbol? structElement = references ? Layout.StructOf(actual) : null;
        ulong* made = structElement is null
            ? Sweeper.Allocate(f, 2 + (((array.Length * (long)size) + 7) / 8), Sweeper.Header(Sweeper.KindArray, info))
            : ForgeStructs.MakeArray(f, array.Length, info, ForgeTypes.Id(structElement));
        made[1] = (ulong)array.Length;
        byte* data = (byte*)(made + 2);
        if (!references)
        {
            for (int i = 0; i < array.Length; i++)
            {
                object? item = array.GetValue(i);
                switch (item)
                {
                    case bool flag: data[i] = flag ? (byte)1 : (byte)0; break;
                    case float number: ((float*)data)[i] = number; break;
                    case double number: ((double*)data)[i] = number; break;
                    case char letter: ((int*)data)[i] = letter; break;
                    default:
                        long value = Convert.ToInt64(item, CultureInfo.InvariantCulture);
                        switch (size)
                        {
                            case 1: data[i] = (byte)value; break;
                            case 4: ((int*)data)[i] = (int)value; break;
                            default: ((long*)data)[i] = value; break;
                        }

                        break;
                }
            }

            return made;
        }

        ForgeTemporaries.Hold(made);
        for (int i = 0; i < array.Length; i++)
        {
            ulong word = WordOf(f, array.GetValue(i), element);
            if (structElement is null)
            {
                made[2 + i] = word;
            }
            else if (word != 0)
            {
                if (!IsOf((ulong*)word, structElement))
                {
                    ForgeTemporaries.Release(1);
                    throw Mismatch(array.GetValue(i), actual, $"[{i}]");
                }

                ForgeStructs.WriteElement(f, made, i, (ulong*)word);
            }
        }

        ForgeTemporaries.Release(1);
        return made;
    }

    // A Forge array as a host function's value
    private static bool TryArray(ulong* block, out Value value, int owner)
    {
        value = Value.Null;
        int length = (int)block[1];
        if ((*block & Sweeper.ArrayOfStructs) != 0)
        {
            TypeSymbol held = ForgeTypes.TypeOf(ForgeArrays.StructOf(*block));
            var structs = new ScriptArray(length, FieldShape.Full);
            for (int i = 0; i < length; i++)
            {
                structs.Write(i, Value.Ref(CopyOut(ForgeArrays.Place(block, i), held, owner)));
            }

            value = Value.Ref(structs);
            return true;
        }

        bool references = (*block & Sweeper.ArrayOfReferences) != 0;
        int size = (int)(*block & 0xFF);
        var array = new ScriptArray(length, references ? FieldShape.Full : new FieldShape(size, false) { IsNumber = true });
        for (int i = 0; i < length; i++)
        {
            if (references)
            {
                if (!TryValue((ulong*)block[2 + i], out Value element, owner))
                {
                    return false;
                }

                array.Write(i, element);
            }
            else
            {
                array.Write(i, Value.Int(size switch
                {
                    1 => ((byte*)(block + 2))[i],
                    2 => ((ushort*)(block + 2))[i],
                    4 => ((int*)(block + 2))[i],
                    _ => (long)block[2 + i],
                }));
            }
        }

        value = Value.Ref(array);
        return true;
    }

    // A host function's array as a Forge array, of structs when it is declared to give those
    private static ulong* MadeArray(ulong* f, ScriptArray array, ASLType? declared)
    {
        if (Layout.StructOf(declared) is { } held)
        {
            ulong* structs = ForgeStructs.MakeArray(f, array.Length, ForgeArrays.Info(declared!), ForgeTypes.Id(held));
            ForgeTemporaries.Hold(structs);
            for (int i = 0; i < array.Length; i++)
            {
                ulong* one = Made(f, array.Read(i));
                if (IsOf(one, held)) ForgeStructs.WriteElement(f, structs, i, one);
            }

            ForgeTemporaries.Release(1);
            return structs;
        }

        bool references = array.HoldsReferences;
        int size = references ? 8 : array.Shape.Width;
        ulong info = ForgeArrays.Info(references ? TypeKind.Any : size == 1 ? TypeKind.Byte : size == 4 ? TypeKind.Int : TypeKind.Long);
        ulong* made = Sweeper.Allocate(f, 2 + (((array.Length * (long)size) + 7) / 8), Sweeper.Header(Sweeper.KindArray, info));
        made[1] = (ulong)array.Length;
        if (!references)
        {
            for (int i = 0; i < array.Length; i++)
            {
                long bits = array.Read(i).Bits;
                switch (size)
                {
                    case 1: ((byte*)(made + 2))[i] = (byte)bits; break;
                    case 2: ((ushort*)(made + 2))[i] = (ushort)bits; break;
                    case 4: ((int*)(made + 2))[i] = (int)bits; break;
                    default: made[2 + i] = (ulong)bits; break;
                }
            }

            return made;
        }

        for (int i = 0; i < array.Length; i++)
        {
            made[2 + i] = 0;
        }

        ForgeTemporaries.Hold(made);
        for (int i = 0; i < array.Length; i++)
        {
            Value element = array.Read(i);
            ulong* item = Made(f, element);
            if (item == null && !element.IsNull)
            {
                ForgeTemporaries.Release(1);
                return null;
            }

            made[2 + i] = (ulong)item;
        }

        ForgeTemporaries.Release(1);
        return made;
    }

    /// <summary>A struct as a host function's value: a copy.</summary>
    internal static Value StructOf(ulong* block, TypeSymbol type, int owner) => Value.Ref(CopyOut(block, type, owner));

    // A struct copied out to the host: its fields, a nested struct copied with it
    private static ScriptInstance CopyOut(ulong* block, TypeSymbol type, int owner)
    {
        RuntimeLayout layout = RuntimeLayout.Of(type);
        var instance = new ScriptInstance(type, layout.Shapes);
        for (int i = 0; i < layout.Shapes.Length; i++)
        {
            if (layout.Inline[i])
            {
                instance.Write(i, Value.Ref(CopyOut(ForgeCells.Inside(block, layout.Places[i]), layout.StructFields[i]!, owner)));
                continue;
            }

            ulong word = ForgeCells.Read(block, layout.Places[i]);
            if (layout.References[i] || layout.StructFields[i] is not null)
            {
                TryValue((ulong*)word, out Value field, owner);
                instance.Write(i, field);
            }
            else
            {
                instance.Write(i, Value.Int((long)word));
            }
        }

        return instance;
    }

    // A struct (or object) the host made, copied in as one of the script's
    private static ulong* CopyIn(ulong* f, ScriptInstance instance, TypeSymbol type)
    {
        ulong* made = ForgeStructs.Make(f, type);
        ForgeTemporaries.Hold(made);
        CopyInFields(f, made, instance, type);
        ForgeTemporaries.Release(1);
        return made;
    }

    // The owner is held by CopyIn while any reference fields are copied in and can collect.
    private static void CopyInFields(ulong* f, ulong* made, ScriptInstance instance, TypeSymbol type)
    {
        RuntimeLayout layout = RuntimeLayout.Of(type);
        for (int i = 0; i < layout.Shapes.Length && i < instance.FieldCount; i++)
        {
            Value field = instance.Read(i);
            int place = layout.Places[i];
            if (layout.StructFields[i] is { } nested)
            {
                if (field.Object is ScriptInstance child)
                {
                    CopyInFields(f, layout.Inline[i] ? ForgeCells.Inside(made, place) : (ulong*)ForgeCells.Read(made, place), child, nested);
                }

                continue;
            }

            ForgeCells.Write(made, place, layout.References[i] ? (ulong)Made(f, field) : (ulong)field.Bits);
        }
    }

    // Plain Call results need only the text. A native argument or callback result also needs a wrapper.
    internal struct HostText
    {
        private ScriptString? _wrapped;
        public readonly string Text;

        public ScriptString Wrapped => _wrapped ??= new ScriptString(Text);

        public HostText(string text) => Text = text;
    }
}
