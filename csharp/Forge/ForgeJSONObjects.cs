#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>
/// <c>JSON</c>: <c>JSON.parse(text)</c> makes real objects (each of the object type its keys make, as an
/// object literal's is), arrays and numbers, held as an <c>any</c>; <c>JSON.stringify(value, keys?, space?)</c> writes
/// objects by their fields, arrays, lists, numbers and strings. An object of one object type put where another is wanted
/// (<c>let s: Settings = JSON.parse(text);</c>) is made that type, field by field by name (<see cref="Reshape"/>).
/// </summary>
internal static unsafe class ForgeJSONObjects
{
    // How deep a document may nest: deeper is refused, not a stack overflow
    internal const int Deepest = 512;

    // Types for what parsing makes: their own, as no compilation is at hand when it runs
    private static readonly TypeSystem Types = new();
    private static readonly Dictionary<List<(string Name, ASLType Type)>, TypeSymbol> Shapes = new(new ForgeJSONPlans.SameKeys());

    // A layout holds host metadata even when the corresponding ASL object was tiny. Collect
    // between documents, never while the decoder holds partly constructed types outside the heap.
    private const int ShapeBudget = 1024;
    private static int _nextShapeCollection = ShapeBudget;

    internal static void CollectShapesIfNeeded(ulong* frame)
    {
        if (Shapes.Count >= _nextShapeCollection) Sweeper.Collect(frame, collectShapes: true);
    }

    internal static ShapeSweep? BeginShapeSweep() => Shapes.Count == 0 ? null : new ShapeSweep();

    /// <summary>Traces generated layouts alongside live objects and arrays, including host roots.</summary>
    internal sealed class ShapeSweep
    {
        private readonly HashSet<TypeSymbol> _dead = [.. Shapes.Values];
        private readonly Stack<TypeSymbol> _pending = [];

        public void Mark(TypeSymbol? type)
        {
            if (type is { IsShape: true } && _dead.Remove(type)) _pending.Push(type);
        }

        public void Mark(ASLType? type)
        {
            while (type is ArrayType array) type = array.Element;
            if (type is AggregateType aggregate) Mark(aggregate.Definition);
        }

        public void Finish()
        {
            // A field may now be null and an array empty. Their declared element layouts
            // still matter when the script writes another value or serializes the object.
            while (_pending.TryPop(out TypeSymbol? type))
                foreach (Symbol member in type.Members)
                    if (member is FieldSymbol field) Mark(field.Type);

            if (_dead.Count > 0)
            {
                var owned = new Owned(_dead);
                foreach (var pair in Shapes)
                    if (_dead.Contains(pair.Value)) Shapes.Remove(pair.Key);

                // Invalidate all type-dependent lookups before a later allocation reuses an ID.
                ForgeJSONPlans.ForgetShapes();
                ForgeDynamic.Forget(owned);
                RuntimeLayout.Forget(owned);
                Types.Forget(owned);
                ForgeTypes.Forget(owned);
            }

            // Large live documents should not force a full collection on every subsequent parse.
            _nextShapeCollection = Math.Max(ShapeBudget, Shapes.Count * 2);
        }
    }

    // ---- JSON.parse ---------------------------------------------------------------------------

    // Parse: A the result, B the text
    public static ForgeInstruction* Parse(ForgeInstruction* ip, ulong* f)
    {
        var text = (ulong*)f[ip->B];
        if (text == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", "\"null\" is not valid JSON");
        }

        CollectShapesIfNeeded(f);
        Node node;
        try
        {
            // Parsing creates host nodes only. The input stays in its frame until Make allocates.
            ReadOnlySpan<char> source = ForgeStrings.Span(text);
            int at = 0;
            node = Read(source, ref at, 0);
            SkipSpace(source, ref at);
            if (at < source.Length)
            {
                throw Unexpected(source, at);
            }
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        f[ip->A] = Make(f, node, Types.Any);
        return ip + 1;
    }

    // ---- JSON.stringify -----------------------------------------------------------------------

    // Stringify: A the text, B the value, C the keys to keep (null: all), D the space (a number of spaces or a string)
    public static ForgeInstruction* Stringify(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        var keys = (ulong*)f[ip->C];
        var space = (ulong*)f[ip->D];
        var writer = Writer.Take(IndentOf(space));
        if (keys != null && Sweeper.KindOf(*keys) == Sweeper.KindArray && ForgeDynamic.ItemKind(keys) == BytecodeTypeKind.Ptr)
        {
            writer.Keys = [];
            for (long i = 0; i < (long)keys[1]; i++)
            {
                var key = (ulong*)keys[2 + i];
                if (key != null && Sweeper.KindOf(*key) == Sweeper.KindString) writer.Keys.Add(ForgeStrings.Span(key).ToString());
            }
        }

        bool said = writer.Value(value, 0);
        if (writer.Fault is { } fault)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", fault);
        }

        // Nothing JSON can say (a function): no text
        if (said)
        {
            // Copy the chunks straight into the VM's final string, avoiding a flattened host copy.
            int length = writer.Text.Length;
            ulong* result = ForgeStrings.Reserve(f, length);
            writer.Text.CopyTo(0, new Span<char>(result + 2, length), length);
            ForgeStrings.Finish(result);
            f[ip->A] = (ulong)result;
        }
        else
        {
            f[ip->A] = 0;
        }

        writer.Recycle();
        return ip + 1;
    }

    // ---- a value as text -----------------------------------------------------------------------

    // Describe: A the text of B, a reference no ToString of its own answered: a string itself, null "null", a number
    // as its type writes it, an object's fields and an array's items as JSON
    public static ForgeInstruction* Describe(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        f[ip->A] = value != null && Sweeper.KindOf(*value) == Sweeper.KindString ? (ulong)value : (ulong)ForgeStrings.Make(f, TextOf(f, value));
        return ip + 1;
    }

    /// <summary>What a value is as text when nothing of its own says.</summary>
    public static string TextOf(ulong* f, ulong* value)
    {
        if (value == null) return "null";
        if (ForgeHandles.NameOf(value) is { } name) return name;
        switch (Sweeper.KindOf(*value))
        {
            case Sweeper.KindString:
                return ForgeStrings.Span(value).ToString();
            case Sweeper.KindBox:
                return ForgeStrings.Span(ForgeDynamic.TextOfBox(f, value)).ToString();
            case Sweeper.KindForeign:
                return ForgeForeign.Target(value)?.ToString() ?? "foreign";
            case Sweeper.KindDelegate:
                return "function";
            default:
                var writer = new Writer();
                writer.Value(value, 0);
                if (writer.Fault is null) return writer.Text.ToString();
                int id = (int)(*value & 0xFFFFFFFF);
                return Sweeper.KindOf(*value) == Sweeper.KindObject && id > 0 ? ForgeTypes.TypeOf(id).Name : "object";
        }
    }

    // ---- two values the same ------------------------------------------------------------------

    // Same: A whether B and C are the same value: numbers and text by value, objects and arrays entry by entry
    // (what a style or a list of dependencies is compared by), anything else by being the same object
    public static ForgeInstruction* Same(ForgeInstruction* ip, ulong* f)
    {
        f[ip->A] = Same((ulong*)f[ip->B], (ulong*)f[ip->C], 0) ? 1UL : 0UL;
        return ip + 1;
    }

    // ---- an object made another object type ---------------------------------------------------

    /// <summary>
    /// An object of one object type made the object type wanted: a new one, each
    /// field taken from the field of its name (a number made the field's kind, an object or an array of them made what the
    /// field holds). Null, with why, when it cannot be: a field it needs is not there, or holds what the field cannot.
    /// </summary>
    public static ulong* Reshape(ulong* f, ulong* value, TypeSymbol target, out string? fault)
    {
        fault = null;
        TypeSymbol source = ForgeTypes.TypeOf((int)(*value & 0xFFFFFFFF));
        RuntimeLayout from = RuntimeLayout.Of(source);
        RuntimeLayout to = RuntimeLayout.Of(target);
        ForgeTemporaries.Hold(value);
        ulong* made = ForgeStructs.Make(f, target);
        ForgeTemporaries.Hold(made);
        foreach ((FieldSymbol field, int index) in to.Indices)
        {
            int given = -1;
            FieldSymbol? match = null;
            foreach ((FieldSymbol candidate, int at) in from.Indices)
            {
                if (candidate.Name == field.Name)
                {
                    given = at;
                    match = candidate;
                    break;
                }
            }

            ASLType wanted = ForgeDynamic.Resolved(field.Type, target);

            // A struct goes only where that same one is kept
            if (match is not null && from.StructFields[given] is { } held && ReferenceEquals(held, to.StructFields[index]))
            {
                ForgeStructs.WriteField(f, made, to, index, ForgeStructs.ReadField(f, value, from, given));
                continue;
            }

            BytecodeTypeKind wantedKind = to.References[index] ? BytecodeTypeKind.Ptr : BytecodeType.Of(wanted).Kind;
            if (match is null && ForgeProperties.Get(value, field.Name, out ulong added))
            {
                if (Fit(f, added, BytecodeTypeKind.Ptr, wanted, wantedKind, out ulong fitted) is { } wrongAdded)
                {
                    fault = $"'{field.Name}' is a '{wanted}' and cannot hold {wrongAdded}";
                    break;
                }
                ForgeCells.Write(made, to.Places[index], fitted);
                continue;
            }
            if (match is null || from.StructFields[given] is not null)
            {
                // Not there: fine for one that may be left out (or may be null)
                if (field.IsOptional || wanted is NullableType || wanted.Kind is TypeKind.Any) continue;
                fault = $"'{target.Name}' needs '{field.Name}'";
                break;
            }

            BytecodeTypeKind givenKind = from.References[given] ? BytecodeTypeKind.Ptr : BytecodeType.Of(ForgeDynamic.Resolved(match.Type, source)).Kind;

            // A null given for one that may be left out is as if it were left out (JSON writes "nothing" as null): a
            // number or a flag not there reads as its default
            if (field.IsOptional && givenKind == BytecodeTypeKind.Ptr && ForgeCells.Read(value, from.Places[given]) == 0)
            {
                continue;
            }

            if (Fit(f, ForgeCells.Read(value, from.Places[given]), givenKind, wanted, wantedKind, out ulong word) is { } wrong)
            {
                fault = $"'{field.Name}' is a '{wanted}' and cannot hold {wrong}";
                break;
            }

            ForgeCells.Write(made, to.Places[index], word);
        }

        ForgeTemporaries.Release(2);
        return fault is null ? made : null;
    }

    // The object type with these fields, one for each set of fields (in any order)
    internal static TypeSymbol ShapeOf(List<(string Name, ASLType Type)> fields)
    {
        // Keep names and types separate. A legal key like "a:int,b" must not alias two fields.
        var key = new List<(string Name, ASLType Type)>(fields.Count);
        foreach ((string field, ASLType type) in fields) key.Add((field, ForgeArrays.Canonical(type)));
        key.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));
        if (Shapes.TryGetValue(key, out TypeSymbol? shape))
        {
            return shape;
        }

        string name = fields.Count == 0 ? "{}" : "{ " + string.Join(", ", fields.Select(p => p.Name + ": " + p.Type)) + " }";
        shape = new TypeSymbol(name, AggregateKind.Class) { Modifiers = Modifier.Public, IsShape = true };
        foreach ((string field, ASLType type) in fields)
        {
            shape.Members.Add(new FieldSymbol(field, type) { Container = shape, Modifiers = Modifier.Public });
        }

        Shapes[key] = shape;
        return shape;
    }

    private static Node Read(ReadOnlySpan<char> text, ref int at, int depth, Fields? previous = null)
    {
        if (depth > Deepest)
        {
            throw new Malformed($"JSON nested deeper than {Deepest} at position {at}");
        }

        SkipSpace(text, ref at);
        if (at >= text.Length)
        {
            throw new Malformed("Unexpected end of JSON input");
        }

        switch (text[at])
        {
            case '{':
                {
                    at++;
                    var fields = new Fields([]);
                    SkipSpace(text, ref at);
                    if (at < text.Length && text[at] == '}')
                    {
                        at++;
                        return fields;
                    }

                    while (true)
                    {
                        SkipSpace(text, ref at);
                        if (at >= text.Length || text[at] != '"') throw Unexpected(text, at);
                        // Consecutive records often have the same keys in the same order.
                        int index = fields.Values.Count;
                        string? hint = previous is not null && index < previous.Values.Count ? previous.Values[index].Key : null;
                        string key = ReadText(text, ref at, hint);
                        SkipSpace(text, ref at);
                        if (at >= text.Length || text[at] != ':') throw Unexpected(text, at);
                        at++;
                        Node value = Read(text, ref at, depth + 1);

                        fields.Put(key, value);

                        SkipSpace(text, ref at);
                        if (at < text.Length && text[at] == ',')
                        {
                            at++;
                            continue;
                        }

                        if (at < text.Length && text[at] == '}')
                        {
                            at++;
                            return fields;
                        }

                        throw Unexpected(text, at);
                    }
                }

            case '[':
                {
                    at++;
                    var items = new List<Node>();
                    SkipSpace(text, ref at);
                    if (at < text.Length && text[at] == ']')
                    {
                        at++;
                        return new Items(items);
                    }

                    while (true)
                    {
                        items.Add(Read(text, ref at, depth + 1, items.Count == 0 ? null : items[^1] as Fields));
                        SkipSpace(text, ref at);
                        if (at < text.Length && text[at] == ',')
                        {
                            at++;
                            continue;
                        }

                        if (at < text.Length && text[at] == ']')
                        {
                            at++;
                            return new Items(items);
                        }

                        throw Unexpected(text, at);
                    }
                }

            case '"':
                return new Text(ReadText(text, ref at));
            case 't' when text[at..].StartsWith("true", StringComparison.Ordinal):
                at += 4;
                return new Flag(true);
            case 'f' when text[at..].StartsWith("false", StringComparison.Ordinal):
                at += 5;
                return new Flag(false);
            case 'n' when text[at..].StartsWith("null", StringComparison.Ordinal):
                at += 4;
                return Nothing.Value;
            case '-' or (>= '0' and <= '9'):
                return ReadNumber(text, ref at);
            default:
                throw Unexpected(text, at);
        }
    }

    private static Number ReadNumber(ReadOnlySpan<char> text, ref int at)
    {
        int start = at;
        bool whole = true;
        if (text[at] == '-') at++;
        if (at >= text.Length) throw new Malformed("Unexpected end of JSON input");
        if (text[at] == '0') at++;
        else if (text[at] is >= '1' and <= '9') while (at < text.Length && char.IsAsciiDigit(text[at])) at++;
        else throw Unexpected(text, at);

        if (at < text.Length && text[at] == '.')
        {
            whole = false;
            at++;
            if (at >= text.Length || !char.IsAsciiDigit(text[at])) throw Unexpected(text, at);
            while (at < text.Length && char.IsAsciiDigit(text[at])) at++;
        }

        if (at < text.Length && text[at] is 'e' or 'E')
        {
            whole = false;
            at++;
            if (at < text.Length && text[at] is '+' or '-') at++;
            if (at >= text.Length || !char.IsAsciiDigit(text[at])) throw Unexpected(text, at);
            while (at < text.Length && char.IsAsciiDigit(text[at])) at++;
        }

        // Up to fifteen digits fit a double as they are
        if (whole && at - start <= 15)
        {
            bool negative = text[start] == '-';
            long digits = 0;
            for (int i = negative ? start + 1 : start; i < at; i++) digits = digits * 10 + (text[i] - '0');
            return new Number(negative ? -(double)digits : digits, whole);
        }

        double value = double.Parse(text[start..at], NumberStyles.Float, CultureInfo.InvariantCulture);
        return new Number(value, whole);
    }

    // What a text stops being only itself at: its end, an escape, and what may not be in one
    private static readonly SearchValues<char> Special = SearchValues.Create([.. Enumerable.Range(0, ' ').Select(c => (char)c), '"', '\\']);

    private static string ReadText(ReadOnlySpan<char> text, ref int at, string? hint = null)
    {
        at++;
        int plain = text[at..].IndexOfAny(Special);
        if (plain >= 0 && text[at + plain] == '"')
        {
            ReadOnlySpan<char> whole = text.Slice(at, plain);
            at += plain + 1;
            return hint is not null && whole.SequenceEqual(hint) ? hint : whole.ToString();
        }

        var built = new StringBuilder();
        while (true)
        {
            if (at >= text.Length) throw new Malformed("Unterminated string in JSON at position " + at);
            char c = text[at++];
            if (c == '"') return built.ToString();
            if (c < ' ') throw new Malformed($"Bad control character in string literal in JSON at position {at - 1}");
            if (c != '\\')
            {
                built.Append(c);
                continue;
            }

            if (at >= text.Length) throw new Malformed("Unterminated string in JSON at position " + at);
            char escape = text[at++];
            switch (escape)
            {
                case '"': built.Append('"'); break;
                case '\\': built.Append('\\'); break;
                case '/': built.Append('/'); break;
                case 'b': built.Append('\b'); break;
                case 'f': built.Append('\f'); break;
                case 'n': built.Append('\n'); break;
                case 'r': built.Append('\r'); break;
                case 't': built.Append('\t'); break;
                case 'u' when at + 4 <= text.Length
                    && int.TryParse(text.Slice(at, 4), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out int code):
                    built.Append((char)code);
                    at += 4;
                    break;
                default:
                    throw new Malformed($"Bad escaped character in JSON at position {at - 1}");
            }
        }
    }

    private static void SkipSpace(ReadOnlySpan<char> text, ref int at)
    {
        while (at < text.Length && text[at] is ' ' or '\t' or '\n' or '\r') at++;
    }

    private static Malformed Unexpected(ReadOnlySpan<char> text, int at) => at >= text.Length
        ? new Malformed("Unexpected end of JSON input")
        : new Malformed($"Unexpected token '{text[at]}' in JSON at position {at}");

    // The type a parsed value has: a whole number an int (a long past an int's reach), any other a double; an object the
    // object type of its keys; an array of what all its items are (numbers mixed a double, else any)
    private static ASLType TypeOf(Node node) => node switch
    {
        Flag => Types.Bool,
        Number { Whole: true, Value: >= int.MinValue and <= int.MaxValue } => Types.Int,
        Number { Whole: true, Value: >= long.MinValue and <= long.MaxValue } => Types.Long,
        Number => Types.Double,
        Text => Types.String,
        Items items => Types.Array(Common(items.Values)),
        Fields fields => TypeOf(fields),
        _ => Types.Any,
    };

    private static ASLType TypeOf(Fields fields)
    {
        var keys = new List<(string Name, ASLType Type)>(fields.Values.Count);
        foreach ((string key, Node value) in fields.Values) keys.Add((key, TypeOf(value)));
        if (ForgeJSONPlans.KnownShape(keys) is { } known) return known;
        ASLType made = Types.Aggregate(ShapeOf(keys));
        ForgeJSONPlans.KeepShape(keys, made);
        return made;
    }

    private static ASLType Common(List<Node> items)
    {
        ASLType? common = null;
        bool nulls = false;
        foreach (Node item in items)
        {
            if (item is Nothing)
            {
                nulls = true;
                continue;
            }

            ASLType type = TypeOf(item);
            if (common is null || ReferenceEquals(common, type)) common = type;
            else if (common.IsNumeric && type.IsNumeric) common = common.Kind == TypeKind.Double || type.Kind == TypeKind.Double ? Types.Double : Types.Long;
            else return Types.Any;
        }

        // A null among numbers or flags: they cannot hold it
        return common is null || nulls && common.IsValueType ? Types.Any : common;
    }

    // A parsed value as the word a place of this type holds (a number in an `any` boxed)
    private static ulong Make(ulong* f, Node node, ASLType type)
    {
        if (type.Kind == TypeKind.Any && node is Items or Fields)
        {
            type = TypeOf(node);
        }

        switch (node)
        {
            case Nothing:
                return 0;
            case Flag flag:
                return type.Kind == TypeKind.Any ? Box(f, flag.Value ? 1UL : 0UL, BytecodeTypeKind.I1) : flag.Value ? 1UL : 0UL;
            case Number number:
                return type.Kind switch
                {
                    TypeKind.Int or TypeKind.Long => (ulong)IntegerConversion.FromReal(number.Value),
                    TypeKind.Double => (ulong)BitConverter.DoubleToInt64Bits(number.Value),
                    _ => TypeOf(number).Kind switch
                    {
                        TypeKind.Int => Box(f, (ulong)IntegerConversion.FromReal(number.Value), BytecodeTypeKind.I32),
                        TypeKind.Long => Box(f, (ulong)IntegerConversion.FromReal(number.Value), BytecodeTypeKind.I64),
                        _ => Box(f, (ulong)BitConverter.DoubleToInt64Bits(number.Value), BytecodeTypeKind.F64),
                    },
                };
            case Text text:
                return (ulong)ForgeStrings.Make(f, text.Value);
            case Items items:
                {
                    ASLType element = ((ArrayType)type).Element;
                    ulong* array = NewArray(f, element, items.Values.Count);
                    ForgeTemporaries.Hold(array);
                    for (int i = 0; i < items.Values.Count; i++)
                    {
                        StoreItem(array, i, Make(f, items.Values[i], element));
                    }

                    ForgeTemporaries.Release(1);
                    return (ulong)array;
                }

            case Fields fields:
                {
                    TypeSymbol shape = ((AggregateType)type).Definition;
                    int id = ForgeTypes.Id(shape);
                    JSONPlan plan = ForgeJSONPlans.Of(id);
                    ulong* made = Sweeper.Allocate(f, 1 + plan.Words, Sweeper.Header(Sweeper.KindObject, (ulong)id));
                    ForgeTemporaries.Hold(made);
                    for (int i = 0; i < plan.Fields.Length; i++)
                    {
                        // Most often where the type has it: the type was made of keys in this order
                        JSONField field = plan.Fields[i];
                        Node value = i < fields.Values.Count && fields.Values[i].Key == field.Name
                            ? fields.Values[i].Value
                            : fields.Get(field.Name);
                        ForgeCells.Write(made, field.Place, Make(f, value, field.Declared));
                    }

                    ForgeTemporaries.Release(1);
                    return (ulong)made;
                }

            default:
                return 0;
        }
    }

    internal static ulong Box(ulong* f, ulong word, BytecodeTypeKind kind)
    {
        ulong* box = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindBox, (uint)ForgeCasts.Tag(kind)));
        box[1] = word;
        return (ulong)box;
    }

    // An array of this element type, as `new T[length]` makes it
    internal static ulong* NewArray(ulong* f, ASLType element, long length)
    {
        if (Layout.StructOf(element) is { } held) return ForgeStructs.MakeArray(f, length, ForgeArrays.Info(element), ForgeTypes.Id(held));
        BytecodeTypeKind kind = BytecodeType.Of(element).Kind;
        int size = kind switch
        {
            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => 1,
            BytecodeTypeKind.I32 or BytecodeTypeKind.F32 => 4,
            _ => 8,
        };
        ulong info = ForgeArrays.Info(element);
        ulong* array = Sweeper.Allocate(f, 2 + (((length * size) + 7) / 8), Sweeper.Header(Sweeper.KindArray, info));
        array[1] = (ulong)length;
        return array;
    }

    private static void StoreItem(ulong* array, long index, ulong word)
    {
        byte* data = (byte*)(array + 2);
        switch (ForgeDynamic.ItemKind(array))
        {
            case BytecodeTypeKind.I1 or BytecodeTypeKind.I8: ByteElement.Store(data, index, word); break;
            case BytecodeTypeKind.I32: IntElement.Store(data, index, word); break;
            case BytecodeTypeKind.F32: SingleElement.Store(data, index, word); break;
            default: LongElement.Store(data, index, word); break;
        }
    }

    // An item's word; a struct in the array's own words (BytecodeTypeKind.Struct) as a pointer to it there
    private static ulong LoadItem(ulong* array, long index, BytecodeTypeKind kind)
    {
        if (kind == BytecodeTypeKind.Struct) return (ulong)ForgeArrays.Place(array, index);
        byte* data = (byte*)(array + 2);
        return kind switch
        {
            BytecodeTypeKind.I1 or BytecodeTypeKind.I8 => ByteElement.Load(data, index),
            BytecodeTypeKind.I32 => IntElement.Load(data, index),
            BytecodeTypeKind.F32 => SingleElement.Load(data, index),
            _ => LongElement.Load(data, index),
        };
    }

    /// <summary>A name as JSON writes it, in its quotes.</summary>
    internal static string Quoted(string name)
    {
        var writer = new Writer();
        writer.Quote(name);
        return writer.Text.ToString();
    }

    private static string IndentOf(ulong* space)
    {
        if (space == null) return string.Empty;
        if (Sweeper.KindOf(*space) == Sweeper.KindString)
        {
            ReadOnlySpan<char> given = ForgeStrings.Span(space);
            return given[..Math.Min(10, given.Length)].ToString();
        }

        return Sweeper.KindOf(*space) == Sweeper.KindBox && ForgeCasts.ValueOf(space) is int or long or double or float
            ? new string(' ', (int)IntegerConversion.FromReal(Math.Clamp(Convert.ToDouble(ForgeCasts.ValueOf(space), CultureInfo.InvariantCulture), 0, 10)))
            : string.Empty;
    }

    /// <summary>A word written as JSON: nothing for what JSON can't say (a function), null when it can't be written (a circle).</summary>
    internal static string? Written(ulong word, BytecodeTypeKind kind, ASLType? type)
    {
        var writer = new Writer();
        bool said = writer.Word(word, kind, type, 0);
        return writer.Fault is not null ? null : said ? writer.Text.ToString() : string.Empty;
    }

    internal static bool Same(ulong* a, ulong* b, int depth)
    {
        if (a == b) return true;
        if (a == null || b == null || depth > Deepest) return false;
        ulong kind = Sweeper.KindOf(*a);
        if (kind != Sweeper.KindOf(*b)) return false;
        switch (kind)
        {
            case Sweeper.KindString:
                return ForgeStrings.Span(a).SequenceEqual(ForgeStrings.Span(b));
            case Sweeper.KindBox:
                return (*a & 0xFFFFFFFF) == (*b & 0xFFFFFFFF) ? a[1] == b[1] : ForgeCasts.ValueOf(a).Equals(ForgeCasts.ValueOf(b));
            case Sweeper.KindArray:
                {
                    if (a[1] != b[1]) return false;
                    BytecodeTypeKind items = ForgeDynamic.ItemKind(a);
                    if (items != ForgeDynamic.ItemKind(b)) return false;
                    if (items == BytecodeTypeKind.Struct)
                    {
                        int held = ForgeArrays.StructOf(*a);
                        if (held != ForgeArrays.StructOf(*b)) return false;
                        for (long i = 0; i < (long)a[1]; i++)
                        {
                            if (!SameWords(ForgeArrays.Place(a, i), ForgeArrays.Place(b, i), held, depth + 1)) return false;
                        }

                        return true;
                    }

                    for (long i = 0; i < (long)a[1]; i++)
                    {
                        ulong x = LoadItem(a, i, items), y = LoadItem(b, i, items);
                        if (items == BytecodeTypeKind.Ptr ? !Same((ulong*)x, (ulong*)y, depth + 1) : x != y) return false;
                    }

                    return true;
                }

            case Sweeper.KindObject:
                {
                    int id = (int)(*a & 0xFFFFFFFF);
                    if (id == 0 || id != (int)(*b & 0xFFFFFFFF) || !ForgeTypes.TypeOf(id).IsShape) return false;
                    return SameWords(a, b, id, depth + 1);
                }

            default:
                return false;
        }
    }

    // The fields of two objects (or plain structs) of a class: references by what they hold
    private static bool SameWords(ulong* a, ulong* b, int id, int depth)
    {
        ForgeTypeInfo* info = ForgeTypes.Infos + id;
        int reference = 0;
        int words = info->Bytes / sizeof(ulong);
        for (int word = 1; word <= words; word++)
        {
            bool isReference = reference < info->ReferenceCount && info->ReferenceWords[reference] == word;
            if (isReference) reference++;
            if (isReference ? !Same((ulong*)a[word], (ulong*)b[word], depth) : a[word] != b[word]) return false;
        }

        // What is left of a struct that does not end at a whole word
        for (int at = (words + 1) * sizeof(ulong); at < sizeof(ulong) + info->Bytes; at++)
        {
            if (((byte*)a)[at] != ((byte*)b)[at]) return false;
        }

        return true;
    }

    // A word of one kind made a place of another type: null, or what it holds that does not fit
    private static string? Fit(ulong* f, ulong word, BytecodeTypeKind kind, ASLType wanted, BytecodeTypeKind wantedKind, out ulong result)
    {
        result = word;

        // A number held as itself goes where a number of another kind is wanted, or into a box
        if (kind != BytecodeTypeKind.Ptr)
        {
            if (wantedKind == BytecodeTypeKind.Ptr && wanted.Kind is not (TypeKind.Any) && !ForgeDynamic.HoldsBoxedNumber(wanted, out _))
            {
                return "a number";
            }

            word = Box(f, word, kind);
            if (wantedKind == BytecodeTypeKind.Ptr && wanted.Kind is TypeKind.Any)
            {
                result = word;
                return null;
            }
        }

        var value = (ulong*)word;
        if (wantedKind != BytecodeTypeKind.Ptr)
        {
            ulong? fitted = ForgeDynamic.FitNumber(value, wantedKind, wanted.Kind == TypeKind.Char);
            if (fitted is null) return ForgeDynamic.Describe(value);
            result = fitted.Value;
            return null;
        }

        if (value == null || wanted.Kind is TypeKind.Any)
        {
            result = word;
            return null;
        }

        // `level?: int` given a number: a box of an int (a JSON number is a double)
        if (ForgeDynamic.HoldsBoxedNumber(wanted, out ASLType element))
        {
            if (ForgeDynamic.FitNullable(f, value, element) is not { } boxed) return ForgeDynamic.Describe(value);
            result = boxed;
            return null;
        }

        ulong valueKind = Sweeper.KindOf(*value);
        switch (wanted)
        {
            case { Kind: TypeKind.String }:
                return valueKind == Sweeper.KindString ? null : ForgeDynamic.Describe(value);
            case NullableType nullable:
                return Fit(f, word, BytecodeTypeKind.Ptr, nullable.Element, BytecodeType.Of(nullable.Element).Kind, out result);
            case ArrayType array:
                {
                    if (valueKind != Sweeper.KindArray) return ForgeDynamic.Describe(value);
                    BytecodeTypeKind itemKind = ForgeDynamic.ItemKind(value);
                    BytecodeTypeKind wantedItem = BytecodeType.Of(array.Element).Kind;

                    // Its items as they are, when they are already what is wanted
                    if ((uint)*value == (uint)ForgeArrays.Info(array.Element)
                        || itemKind == wantedItem && (itemKind is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct) || array.Element.Kind is TypeKind.Any))
                    {
                        return null;
                    }

                    long length = (long)value[1];
                    ForgeTemporaries.Hold(value);
                    ulong* made = NewArray(f, array.Element, length);
                    ForgeTemporaries.Hold(made);
                    string? wrong = null;
                    for (long i = 0; i < length && wrong is null; i++)
                    {
                        bool isStruct = itemKind == BytecodeTypeKind.Struct;
                        ulong given = isStruct ? (ulong)ForgeStructs.ReadElement(f, value, i) : LoadItem(value, i, itemKind);
                        wrong = Fit(f, given, isStruct ? BytecodeTypeKind.Ptr : itemKind, array.Element, wantedItem, out ulong item);
                        if (wrong is null) StoreItem(made, i, item);
                    }

                    ForgeTemporaries.Release(2);
                    result = (ulong)made;
                    return wrong is null ? null : "an item that is " + wrong;
                }

            case AggregateType { Definition: var definition } aggregate:
                {
                    // `Box<int>` is its own class, its `T` an int: the one made with these arguments
                    if (aggregate.TypeArguments.Count > 0 && ForgeTypes.Instantiation(definition, aggregate.TypeArguments) is { } made)
                    {
                        definition = made;
                    }

                    if (valueKind is Sweeper.KindObject or Sweeper.KindDelegate && (*value & 0xFFFFFFFF) is var id and > 0 and < ForgeCasts.BoxTag)
                    {
                        TypeSymbol type = ForgeTypes.TypeOf((int)id);
                        if (RuntimeRules.Derives(type, definition)) return null;
                        if (definition.IsShape && type.IsShape)
                        {
                            ulong* reshaped = Reshape(f, value, definition, out string? fault);
                            result = (ulong)reshaped;
                            return fault is null ? null : "one where " + fault;
                        }
                    }

                    return ForgeDynamic.Describe(value);
                }

            default:
                return null;
        }
    }

    // A document as read, before it is made into objects: what JSON and TOML read into and write from
    internal abstract class Node;

    internal sealed class Nothing : Node
    {
        public static readonly Nothing Value = new();
    }

    internal sealed class Flag(bool value) : Node
    {
        public bool Value { get; } = value;
    }

    internal sealed class Number(double value, bool whole) : Node
    {
        public double Value { get; } = value;

        public bool Whole { get; } = whole;
    }

    // A whole number held exactly: a long's every value, where a double holds only those up to 2^53
    internal sealed class Integer(long value) : Node
    {
        public long Value { get; } = value;
    }

    internal sealed class Text(string value) : Node
    {
        public string Value { get; } = value;
    }

    internal sealed class Items(List<Node> values) : Node
    {
        public List<Node> Values { get; } = values;
    }

    internal sealed class Fields(List<(string Key, Node Value)> values) : Node
    {
        // Small objects use their ordered field list directly. Index larger records once, for
        // duplicate keys while reading and for fields in a different order when materializing.
        private const int IndexThreshold = 24;
        private Dictionary<string, int>? _indices;

        public List<(string Key, Node Value)> Values { get; } = values;

        public void Put(string key, Node value)
        {
            int index = Find(key);
            if (index >= 0)
            {
                Values[index] = (key, value);
                return;
            }

            _indices?.Add(key, Values.Count);
            Values.Add((key, value));
        }

        public Node Get(string key)
        {
            int index = Find(key);
            return index < 0 ? Nothing.Value : Values[index].Value;
        }

        private int Find(string key)
        {
            if (Values.Count < IndexThreshold)
            {
                for (int i = 0; i < Values.Count; i++)
                    if (Values[i].Key == key) return i;
                return -1;
            }

            if (_indices is null)
            {
                _indices = new Dictionary<string, int>(Values.Count, StringComparer.Ordinal);
                for (int i = 0; i < Values.Count; i++) _indices.Add(Values[i].Key, i);
            }

            return _indices.GetValueOrDefault(key, -1);
        }
    }

    private sealed class Malformed(string message) : Exception(message);

    private sealed class Writer(int capacity = 16)
    {
        // One small writer per thread. A nested call always gets independent state.
        [ThreadStatic] private static Writer? _spare;
        private readonly HashSet<nint> _open = [];

        public StringBuilder Text { get; } = new(capacity);

        public string Indent { get; private set; } = string.Empty;

        public HashSet<string>? Keys { get; set; }

        public string? Fault { get; private set; }

        public static Writer Take(string indent)
        {
            Writer writer = _spare ?? new Writer(128);
            _spare = null;
            writer.Indent = indent;
            return writer;
        }

        public void Recycle()
        {
            if (Text.Capacity > 2048 || _open.Count != 0 || Fault is not null) return;
            Text.Clear();
            Keys = null;
            Indent = string.Empty;
            _spare = this;
        }

        // A reference written; false when it is nothing JSON can say (a function)
        public bool Value(ulong* value, int depth)
        {
            if (Fault is not null) return true;
            if (value == null)
            {
                Text.Append("null");
                return true;
            }

            switch (Sweeper.KindOf(*value))
            {
                case Sweeper.KindString:
                    Quote(ForgeStrings.Span(value));
                    return true;
                case Sweeper.KindBox:
                    {
                        uint info = (uint)(*value & 0xFFFFFFFF);
                        if (info == (uint)ForgeCasts.CharTag)
                        {
                            Quote(ForgeCasts.CharText(value[1]));
                            return true;
                        }
                        if ((info & ForgeCasts.BoxTag) != ForgeCasts.BoxTag)
                        {
                            Whole((long)value[1]);
                            return true;
                        }

                        return Word(value[1], (BytecodeTypeKind)(info & 0xFF), null, depth);
                    }

                case Sweeper.KindDelegate:
                    return false;
                case Sweeper.KindArray:
                    return Open(value, depth) && Array(value, depth);
                case Sweeper.KindObject:
                    return Open(value, depth) && Object(value, depth);
                default:
                    Text.Append("null");
                    return true;
            }
        }

        // A field's or an item's word, by the kind it is held as
        public bool Word(ulong word, BytecodeTypeKind kind, ASLType? type, int depth)
        {
            switch (kind)
            {
                case BytecodeTypeKind.Ptr:
                    return Value((ulong*)word, depth);

                // In its owner's words: only its type says what it is, and nothing in it can hold it
                case BytecodeTypeKind.Struct:
                    if (depth >= Deepest) Fault = $"JSON.stringify went deeper than {Deepest}";
                    else Fields((ulong*)word, ForgeJSONPlans.Of(ForgeTypes.Id(Layout.StructOf(type)!)), depth);
                    return true;
                case BytecodeTypeKind.I1:
                    Text.Append(word != 0 ? "true" : "false");
                    return true;
                case BytecodeTypeKind.F32 or BytecodeTypeKind.F64:
                    Real(BitConverter.Int64BitsToDouble((long)word));
                    return true;
                default:
                    // A char is text
                    if (type is { Kind: TypeKind.Char })
                    {
                        Quote(ForgeCasts.CharText(word));
                    }
                    else
                    {
                        Whole((long)word);
                    }

                    return true;
            }
        }

        private void Whole(long value)
        {
            Span<char> digits = stackalloc char[20];
            int start = ForgeStrings.WriteDecimal(digits, value);
            Text.Append(digits[start..]);
        }

        private void Real(double value)
        {
            if (value == 0.0 || !double.IsFinite(value))
            {
                Text.Append(value == 0.0 ? "0" : "null");
                return;
            }

            // A round-trip double fits in 17 significant digits plus the sign, point and exponent.
            Span<char> digits = stackalloc char[32];
            if (!value.TryFormat(digits, out int length, "R", CultureInfo.InvariantCulture))
                throw new InvalidOperationException("Double exceeded the round-trip buffer");
            digits[..length].Replace('E', 'e');
            Text.Append(digits[..length]);
        }

        private bool Open(ulong* value, int depth)
        {
            if (depth >= Deepest)
            {
                Fault = $"JSON.stringify went deeper than {Deepest}";
                return true;
            }

            if (!_open.Add((nint)value))
            {
                Fault = "Converting circular structure to JSON";
                return true;
            }

            return true;
        }

        private bool Array(ulong* array, int depth)
        {
            if (Fault is not null) return true;
            Items(array, (long)array[1], depth);
            _open.Remove((nint)array);
            return true;
        }

        private bool Object(ulong* value, int depth)
        {
            if (Fault is not null) return true;
            int id = (int)(*value & 0xFFFFFFFF);
            if (id == 0)
            {
                Text.Append("{}");
                _open.Remove((nint)value);
                return true;
            }

            JSONPlan plan = ForgeJSONPlans.Of(id);

            // A List is the array of what it holds
            if (plan.Items >= 0 && plan.Count >= 0)
            {
                var array = (ulong*)value[plan.Items];
                long length = array == null ? 0 : (long)value[plan.Count];
                Items(array, length, depth);
                _open.Remove((nint)value);
                return true;
            }

            Fields(value, plan, depth, isObject: true);
            _open.Remove((nint)value);
            return true;
        }

        // An object's fields, then what was added to it; a struct in its owner's words has only fields
        private void Fields(ulong* value, JSONPlan plan, int depth, bool isObject = false)
        {
            Text.Append('{');
            bool first = true;
            foreach (JSONField field in plan.Fields)
            {
                if (Fault is not null) break;
                if (Keys is not null && !Keys.Contains(field.Name)) continue;
                BytecodeTypeKind kind = field.Kind;
                ulong word = kind == BytecodeTypeKind.Struct ? (ulong)ForgeCells.Inside(value, field.Place) : ForgeCells.Read(value, field.Place);

                // Left out: an optional field not given, and a function
                if (kind == BytecodeTypeKind.Ptr && (word == 0 && field.Optional || word != 0 && Sweeper.KindOf(*(ulong*)word) == Sweeper.KindDelegate))
                {
                    continue;
                }

                Text.Append(first ? "" : ",");
                first = false;
                Line(depth + 1);
                Text.Append(field.Quoted);
                Text.Append(Indent.Length > 0 ? ": " : ":");
                Word(word, kind, field.Type, depth + 1);
            }

            ReadOnlySpan<ulong> pairs = isObject ? ForgeProperties.Pairs(value) : [];
            for (int i = 0; i < pairs.Length && pairs[i] != 0 && Fault is null; i += 2)
            {
                ReadOnlySpan<char> name = ForgeStrings.Span((ulong*)pairs[i]);
                if (Keys is not null && !Keys.Contains(name.ToString())) continue;
                var held = (ulong*)pairs[i + 1];
                if (held != null && Sweeper.KindOf(*held) == Sweeper.KindDelegate) continue;
                Text.Append(first ? "" : ",");
                first = false;
                Line(depth + 1);
                Quote(name);
                Text.Append(Indent.Length > 0 ? ": " : ":");
                Value(held, depth + 1);
            }

            if (!first) Line(depth);
            Text.Append('}');
        }

        private void Items(ulong* array, long length, int depth)
        {
            Text.Append('[');
            if (length > 0)
            {
                BytecodeTypeKind kind = ForgeDynamic.ItemKind(array);
                ASLType element = ForgeArrays.Element(array);
                for (long i = 0; i < length && Fault is null; i++)
                {
                    if (i > 0) Text.Append(',');
                    Line(depth + 1);
                    if (!Word(LoadItem(array, i, kind), kind, element, depth + 1)) Text.Append("null");
                }

                Line(depth);
            }

            Text.Append(']');
        }

        private void Line(int depth)
        {
            if (Indent.Length == 0) return;
            Text.Append('\n');
            for (int i = 0; i < depth; i++) Text.Append(Indent);
        }

        public void Quote(ReadOnlySpan<char> value)
        {
            Text.Append('"');
            int plain = value.IndexOfAny(Special);
            Text.Append(plain < 0 ? value : value[..plain]);
            value = plain < 0 ? [] : value[plain..];
            foreach (char c in value)
            {
                switch (c)
                {
                    case '"': Text.Append("\\\""); break;
                    case '\\': Text.Append("\\\\"); break;
                    case '\n': Text.Append("\\n"); break;
                    case '\r': Text.Append("\\r"); break;
                    case '\t': Text.Append("\\t"); break;
                    case '\b': Text.Append("\\b"); break;
                    case '\f': Text.Append("\\f"); break;
                    case < ' ': Text.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture)); break;
                    default: Text.Append(c); break;
                }
            }

            Text.Append('"');
        }
    }
}
