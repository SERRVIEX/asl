#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace ASL.Forge;

using ASL.Bytecode;
using static ASL.Forge.ForgeData;
using static ASL.Forge.ForgeJSONObjects;

/// <summary>
/// <c>TOML</c>, <c>TomlTable</c> and <c>TomlArray</c>: <c>TOML.parse(text)</c> reads a document into tables
/// (<c>TomlTable</c>: its keys in order and their values) and arrays (<c>TomlArray</c>); a string is a <c>string</c>,
/// an integer an <c>int</c> (a <c>long</c> when it does not fit), a float a <c>double</c>, a date or time its text.
/// <c>TOML.stringify(table)</c> writes a table as a document, its plain values first, then its tables as
/// <c>[headers]</c> and its arrays of tables as <c>[[headers]]</c>. A table's members reach values by a path: keys
/// parted by <c>.</c>, bare or quoted, each followed by any <c>[index]</c>.
/// </summary>
internal static unsafe class ForgeTOML
{
    private const string TableClass = "System.TomlTable";
    private const string ArrayClass = "System.TomlArray";

    // The fields of the two classes
    private const string Names = "names";
    private const string Items = "items";
    private const string Size = "size";

    // ---- TOML ----------------------------------------------------------------------------------

    // TOML.parse: A the root table, B the text
    public static ForgeInstruction* Parse(ForgeInstruction* ip, ulong* f)
    {
        var text = (ulong*)f[ip->B];
        if (text == null) return NoObject(ip, f, "the text");
        Fields root;
        try
        {
            root = new Reader(ForgeStrings.Span(text).ToString()).Document();
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        return Answer(ip, f, Make(f, root, ShapeOf(f, TableClass), ShapeOf(f, ArrayClass)));
    }

    // TOML.stringify: A the text, B the table
    public static ForgeInstruction* Stringify(ForgeInstruction* ip, ulong* f)
    {
        var table = (ulong*)f[ip->B];
        if (table == null) return NoObject(ip, f, "the table");
        var writer = new Writer();
        try
        {
            writer.Table((Fields)Capture(f, table, 0), "");
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        return Answer(ip, f, writer.Text.ToString());
    }

    // ---- TomlTable: B the table, C the path ----------------------------------------------------

    // get(path): A the value, null when the path leads nowhere
    public static ForgeInstruction* Get(ForgeInstruction* ip, ulong* f)
        => Found(ip, f, out ulong value, out ForgeInstruction* fault) ? Answer(ip, f, value) : fault;

    // getString(path, otherwise): D what is answered when there is nothing there
    public static ForgeInstruction* GetString(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        if (value == 0) return Answer(ip, f, f[ip->D]);
        return ForgeStrings.IsString((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "a string");
    }

    // getInt(path, otherwise)
    public static ForgeInstruction* GetInt(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 ? Answer(ip, f, f[ip->D]) : AsInt(ip, f, value);
    }

    // getLong(path, otherwise)
    public static ForgeInstruction* GetLong(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 ? Answer(ip, f, f[ip->D]) : AsLong(ip, f, value);
    }

    // getDouble(path, otherwise)
    public static ForgeInstruction* GetDouble(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 ? Answer(ip, f, f[ip->D]) : AsDouble(ip, f, value);
    }

    // getBool(path, otherwise)
    public static ForgeInstruction* GetBool(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 ? Answer(ip, f, f[ip->D]) : AsBool(ip, f, value);
    }

    // getTable(path): null when there is nothing there
    public static ForgeInstruction* GetTable(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 || ShapeOf(f, TableClass).Holds((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "a table");
    }

    // getArray(path): null when there is nothing there
    public static ForgeInstruction* GetArray(ForgeInstruction* ip, ulong* f)
    {
        if (!Found(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return value == 0 || ShapeOf(f, ArrayClass).Holds((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "an array");
    }

    // has(path)
    public static ForgeInstruction* Has(ForgeInstruction* ip, ulong* f)
        => Found(ip, f, out ulong value, out ForgeInstruction* fault) ? Answer(ip, f, value != 0 ? 1UL : 0UL) : fault;

    // set(path, value): A the table, D the value (null takes the key away). The tables missing on the way are made
    public static ForgeInstruction* Set(ForgeInstruction* ip, ulong* f)
    {
        var table = (ulong*)f[ip->B];
        if (table == null) return NoObject(ip, f, "the table");
        if (!Steps(ip, f, out List<object>? steps, out ForgeInstruction* fault)) return fault;
        if (steps!.Count == 0) return ForgeExceptions.Raise(ip, f, "System.ArgumentException", "an empty path names the table itself");
        var value = (ulong*)f[ip->D];
        Shape tables = ShapeOf(f, TableClass), arrays = ShapeOf(f, ArrayClass);
        if (value != null && !Fits(value, tables, arrays))
        {
            return ForgeExceptions.Raise(ip, f, "System.ArgumentException", "TOML holds strings, numbers, bools, tables and arrays");
        }

        ulong* at = table;
        ForgeTemporaries.Hold(value);
        try
        {
            for (int i = 0; i < steps.Count - 1; i++)
            {
                ulong next = Step(at, steps[i], tables, arrays, out string? wrong);
                if (wrong is not null) return Wrong(ip, f, steps, i, wrong);
                if (next == 0)
                {
                    if (steps[i] is not string key || steps[i + 1] is not string)
                    {
                        return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", $"{Path(steps, i + 1)} is not there, and a path makes tables, not arrays");
                    }

                    ForgeTemporaries.Hold(at);
                    ulong* made = NewTable(f, tables, 0);
                    ForgeTemporaries.Hold(made);
                    Put(f, at, tables, key, (ulong)made);
                    ForgeTemporaries.Release(2);
                    next = (ulong)made;
                }

                at = (ulong*)next;
            }

            if (steps[^1] is string last)
            {
                if (!tables.Holds(at)) return Wrong(ip, f, steps, steps.Count - 1, "a table");
                if (value == null) Take(at, tables, IndexOf(at, tables, last));
                else Put(f, at, tables, last, (ulong)value);
            }
            else
            {
                long index = (long)steps[^1];
                if (!arrays.Holds(at)) return Wrong(ip, f, steps, steps.Count - 1, "an array");
                if (index >= (int)at[arrays[Size]]) return ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", $"{Path(steps, steps.Count)} is past the array's end");
                if (value == null) return ForgeExceptions.Raise(ip, f, "System.ArgumentException", "an array's item cannot be null (TOML has no null): remove it");
                SetItem((ulong*)at[arrays[Items]], index, (ulong)value);
            }
        }
        finally
        {
            ForgeTemporaries.Release(1);
        }

        return Answer(ip, f, (ulong)table);
    }

    // remove(path): A whether there was a value; a key taken out of its table, an item out of its array
    public static ForgeInstruction* Remove(ForgeInstruction* ip, ulong* f)
    {
        var table = (ulong*)f[ip->B];
        if (table == null) return NoObject(ip, f, "the table");
        if (!Steps(ip, f, out List<object>? steps, out ForgeInstruction* fault)) return fault;
        Shape tables = ShapeOf(f, TableClass), arrays = ShapeOf(f, ArrayClass);
        ulong at = (ulong)table;
        for (int i = 0; i < steps!.Count - 1 && at != 0; i++)
        {
            at = Step((ulong*)at, steps[i], tables, arrays, out string? wrong);
            if (wrong is not null) return Wrong(ip, f, steps, i, wrong);
        }

        if (at == 0 || steps.Count == 0) return Answer(ip, f, 0);
        var parent = (ulong*)at;
        if (steps[^1] is string last)
        {
            if (!tables.Holds(parent)) return Wrong(ip, f, steps, steps.Count - 1, "a table");
            int index = IndexOf(parent, tables, last);
            Take(parent, tables, index);
            return Answer(ip, f, index >= 0 ? 1UL : 0UL);
        }

        if (!arrays.Holds(parent)) return Wrong(ip, f, steps, steps.Count - 1, "an array");
        long item = (long)steps[^1];
        if (item >= (int)parent[arrays[Size]]) return Answer(ip, f, 0);
        Cut(parent, arrays, Items, Size, item);
        return Answer(ip, f, 1);
    }

    // keys(): A its keys, in order
    public static ForgeInstruction* Keys(ForgeInstruction* ip, ulong* f)
    {
        var table = (ulong*)f[ip->B];
        if (table == null) return NoObject(ip, f, "the table");
        Shape tables = ShapeOf(f, TableClass);
        int count = (int)table[tables[Size]];
        ulong* keys = NewArray(f, tables, Names, count);
        var names = (ulong*)table[tables[Names]];
        for (int i = 0; i < count; i++) SetItem(keys, i, Item(names, i));
        return Answer(ip, f, (ulong)keys);
    }

    // ---- TomlArray: B the array, C the index ---------------------------------------------------

    // get(index)
    public static ForgeInstruction* ItemAt(ForgeInstruction* ip, ulong* f)
        => At(ip, f, out ulong value, out ForgeInstruction* fault) ? Answer(ip, f, value) : fault;

    public static ForgeInstruction* StringAt(ForgeInstruction* ip, ulong* f)
    {
        if (!At(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return ForgeStrings.IsString((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "a string");
    }

    public static ForgeInstruction* IntAt(ForgeInstruction* ip, ulong* f)
        => At(ip, f, out ulong value, out ForgeInstruction* fault) ? AsInt(ip, f, value) : fault;

    public static ForgeInstruction* LongAt(ForgeInstruction* ip, ulong* f)
        => At(ip, f, out ulong value, out ForgeInstruction* fault) ? AsLong(ip, f, value) : fault;

    public static ForgeInstruction* DoubleAt(ForgeInstruction* ip, ulong* f)
        => At(ip, f, out ulong value, out ForgeInstruction* fault) ? AsDouble(ip, f, value) : fault;

    public static ForgeInstruction* BoolAt(ForgeInstruction* ip, ulong* f)
        => At(ip, f, out ulong value, out ForgeInstruction* fault) ? AsBool(ip, f, value) : fault;

    public static ForgeInstruction* TableAt(ForgeInstruction* ip, ulong* f)
    {
        if (!At(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return ShapeOf(f, TableClass).Holds((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "a table");
    }

    public static ForgeInstruction* ArrayAt(ForgeInstruction* ip, ulong* f)
    {
        if (!At(ip, f, out ulong value, out ForgeInstruction* fault)) return fault;
        return ShapeOf(f, ArrayClass).Holds((ulong*)value) ? Answer(ip, f, value) : NotA(ip, f, value, "an array");
    }

    // set(index, value): A the array, D the value
    public static ForgeInstruction* SetAt(ForgeInstruction* ip, ulong* f)
    {
        if (!At(ip, f, out ulong _, out ForgeInstruction* fault)) return fault;
        var array = (ulong*)f[ip->B];
        if (Unfit(ip, f, (ulong*)f[ip->D], out fault)) return fault;
        Shape arrays = ShapeOf(f, ArrayClass);
        SetItem((ulong*)array[arrays[Items]], (int)f[ip->C], f[ip->D]);
        return Answer(ip, f, (ulong)array);
    }

    // add(value): A the array, C the value
    public static ForgeInstruction* Add(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        if (array == null) return NoObject(ip, f, "the array");
        var value = (ulong*)f[ip->C];
        if (Unfit(ip, f, value, out ForgeInstruction* fault)) return fault;
        Shape arrays = ShapeOf(f, ArrayClass);
        ForgeTemporaries.Hold(array);
        ForgeTemporaries.Hold(value);
        Append(f, array, arrays, (ulong)value);
        ForgeTemporaries.Release(2);
        return Answer(ip, f, (ulong)array);
    }

    // removeAt(index)
    public static ForgeInstruction* RemoveAt(ForgeInstruction* ip, ulong* f)
    {
        if (!At(ip, f, out ulong _, out ForgeInstruction* fault)) return fault;
        Cut((ulong*)f[ip->B], ShapeOf(f, ArrayClass), Items, Size, (int)f[ip->C]);
        return ip + 1;
    }

    // values(): A its items, a new array
    public static ForgeInstruction* Values(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        if (array == null) return NoObject(ip, f, "the array");
        Shape arrays = ShapeOf(f, ArrayClass);
        int count = (int)array[arrays[Size]];
        ulong* made = NewArray(f, arrays, Items, count);
        var items = (ulong*)array[arrays[Items]];
        for (int i = 0; i < count; i++) SetItem(made, i, Item(items, i));
        return Answer(ip, f, (ulong)made);
    }

    // inline(): A the array as TOML writes it in a line
    public static ForgeInstruction* Inline(ForgeInstruction* ip, ulong* f)
    {
        var array = (ulong*)f[ip->B];
        if (array == null) return NoObject(ip, f, "the array");
        var writer = new Writer();
        try
        {
            writer.Inline(Capture(f, array, 0));
        }
        catch (Malformed malformed)
        {
            return ForgeExceptions.Raise(ip, f, "System.FormatException", malformed.Message);
        }

        return Answer(ip, f, writer.Text.ToString());
    }

    // ---- the objects -----------------------------------------------------------------------------

    // A document read made into tables and arrays
    private static ulong Make(ulong* f, Node node, Shape tables, Shape arrays)
    {
        switch (node)
        {
            case Text text:
                return (ulong)ForgeStrings.Make(f, text.Value);
            case Integer integer:
                return Box(f, (ulong)integer.Value, integer.Value is >= int.MinValue and <= int.MaxValue ? BytecodeTypeKind.I32 : BytecodeTypeKind.I64);
            case Number number:
                return Box(f, (ulong)BitConverter.DoubleToInt64Bits(number.Value), BytecodeTypeKind.F64);
            case Flag flag:
                return Box(f, flag.Value ? 1UL : 0UL, BytecodeTypeKind.I1);
            case Fields fields:
                {
                    ulong* table = NewTable(f, tables, fields.Values.Count);
                    ForgeTemporaries.Hold(table);
                    var names = (ulong*)table[tables[Names]];
                    for (int i = 0; i < fields.Values.Count; i++)
                    {
                        SetItem(names, i, (ulong)ForgeStrings.Make(f, fields.Values[i].Key));
                        SetInt(table, tables[Size], i + 1);
                        SetItem((ulong*)table[tables[Items]], i, Make(f, fields.Values[i].Value, tables, arrays));
                    }

                    ForgeTemporaries.Release(1);
                    return (ulong)table;
                }

            case ForgeJSONObjects.Items list:
                {
                    ulong* array = arrays.New(f);
                    ForgeTemporaries.Hold(array);
                    array[arrays[Items]] = (ulong)NewArray(f, arrays, Items, list.Values.Count);
                    for (int i = 0; i < list.Values.Count; i++)
                    {
                        SetInt(array, arrays[Size], i + 1);
                        SetItem((ulong*)array[arrays[Items]], i, Make(f, list.Values[i], tables, arrays));
                    }

                    ForgeTemporaries.Release(1);
                    return (ulong)array;
                }

            default:
                return 0;
        }
    }

    // A table with room for this many keys, none in it yet
    private static ulong* NewTable(ulong* f, Shape tables, int room)
    {
        ulong* table = tables.New(f);
        ForgeTemporaries.Hold(table);
        table[tables[Names]] = (ulong)NewArray(f, tables, Names, room);
        table[tables[Items]] = (ulong)NewArray(f, tables, Items, room);
        ForgeTemporaries.Release(1);
        return table;
    }

    // A table or an array as a document, for the writer
    private static Node Capture(ulong* f, ulong* value, int depth)
    {
        if (depth > Deepest) throw new Malformed($"TOML.stringify went deeper than {Deepest} (a table holding itself?)");
        Shape tables = ShapeOf(f, TableClass), arrays = ShapeOf(f, ArrayClass);
        if (tables.Holds(value))
        {
            int count = (int)value[tables[Size]];
            var names = (ulong*)value[tables[Names]];
            var items = (ulong*)value[tables[Items]];
            var fields = new List<(string, Node)>(count);
            for (int i = 0; i < count; i++) fields.Add((ForgeStrings.Span((ulong*)Item(names, i)).ToString(), Capture(f, (ulong*)Item(items, i), depth + 1)));
            return new Fields(fields);
        }

        if (arrays.Holds(value))
        {
            int count = (int)value[arrays[Size]];
            var items = (ulong*)value[arrays[Items]];
            var list = new List<Node>(count);
            for (int i = 0; i < count; i++) list.Add(Capture(f, (ulong*)Item(items, i), depth + 1));
            return new ForgeJSONObjects.Items(list);
        }

        if (ForgeStrings.IsString(value)) return new Text(ForgeStrings.Span(value).ToString());
        BytecodeTypeKind kind = Boxed(value);
        if (kind == BytecodeTypeKind.I1) return new Flag(value[1] != 0);
        if (Whole(kind)) return new Integer(ForgeData.Integer(value, kind));
        if (kind is BytecodeTypeKind.F64 or BytecodeTypeKind.F32) return new Number(Real(value, kind), false);
        throw new Malformed("TOML holds strings, numbers, bools, tables and arrays");
    }

    // A key's value put in a table: replaced where it has the key, added last where not. The table must be held
    private static void Put(ulong* f, ulong* table, Shape tables, string key, ulong value)
    {
        int index = IndexOf(table, tables, key);
        if (index >= 0)
        {
            SetItem((ulong*)table[tables[Items]], index, value);
            return;
        }

        ForgeTemporaries.Hold((ulong*)value);
        ulong* name = ForgeStrings.Make(f, key);
        ForgeTemporaries.Hold(name);
        int count = (int)table[tables[Size]];
        SetItem(Room(f, table, tables, Names, Size), count, (ulong)name);
        SetItem(Room(f, table, tables, Items, Size), count, value);
        SetInt(table, tables[Size], count + 1);
        ForgeTemporaries.Release(2);
    }

    // A key taken out of a table (nothing done for -1)
    private static void Take(ulong* table, Shape tables, int index)
    {
        if (index < 0) return;
        int count = (int)table[tables[Size]];
        Cut(table, tables, Names, Size, index);
        SetInt(table, tables[Size], count);
        Cut(table, tables, Items, Size, index);
    }

    // An item put last in an array. The array must be held
    private static void Append(ulong* f, ulong* array, Shape arrays, ulong value)
    {
        int count = (int)array[arrays[Size]];
        SetItem(Room(f, array, arrays, Items, Size), count, value);
        SetInt(array, arrays[Size], count + 1);
    }

    private static int IndexOf(ulong* table, Shape tables, string key)
    {
        int count = (int)table[tables[Size]];
        var names = (ulong*)table[tables[Names]];
        for (int i = 0; i < count; i++)
        {
            if (Same((ulong*)Item(names, i), key)) return i;
        }

        return -1;
    }

    // One step down: a key of a table, an item of an array. 0 when it is not there; wrong says what the step needed
    private static ulong Step(ulong* at, object step, Shape tables, Shape arrays, out string? wrong)
    {
        wrong = null;
        if (step is string key)
        {
            if (!tables.Holds(at))
            {
                wrong = "a table";
                return 0;
            }

            int index = IndexOf(at, tables, key);
            return index < 0 ? 0 : Item((ulong*)at[tables[Items]], index);
        }

        if (!arrays.Holds(at))
        {
            wrong = "an array";
            return 0;
        }

        long item = (long)step;
        return item < (int)at[arrays[Size]] ? Item((ulong*)at[arrays[Items]], item) : 0;
    }

    // The value at the path in C from the table in B: 0 when the path leads nowhere
    private static bool Found(ForgeInstruction* ip, ulong* f, out ulong value, out ForgeInstruction* fault)
    {
        value = 0;
        var table = (ulong*)f[ip->B];
        if (table == null)
        {
            fault = NoObject(ip, f, "the table");
            return false;
        }

        if (!Steps(ip, f, out List<object>? steps, out fault)) return false;
        Shape tables = ShapeOf(f, TableClass), arrays = ShapeOf(f, ArrayClass);
        value = (ulong)table;
        for (int i = 0; i < steps!.Count && value != 0; i++)
        {
            value = Step((ulong*)value, steps[i], tables, arrays, out string? wrong);
            if (wrong is not null)
            {
                fault = Wrong(ip, f, steps, i, wrong);
                return false;
            }
        }

        return true;
    }

    // The item at the index in C of the array in B
    private static bool At(ForgeInstruction* ip, ulong* f, out ulong value, out ForgeInstruction* fault)
    {
        value = 0;
        fault = null;
        var array = (ulong*)f[ip->B];
        if (array == null)
        {
            fault = NoObject(ip, f, "the array");
            return false;
        }

        Shape arrays = ShapeOf(f, ArrayClass);
        int index = (int)f[ip->C], count = (int)array[arrays[Size]];
        if (index < 0 || index >= count)
        {
            fault = ForgeExceptions.Raise(ip, f, "System.OutOfRangeException", $"index {index} is outside the array (its length {count})");
            return false;
        }

        value = Item((ulong*)array[arrays[Items]], index);
        return true;
    }

    private static bool Fits(ulong* value, Shape tables, Shape arrays)
        => ForgeStrings.IsString(value) || tables.Holds(value) || arrays.Holds(value) || Boxed(value) is not BytecodeTypeKind.Void;

    // An array's item: not null, and one of TOML's values
    private static bool Unfit(ForgeInstruction* ip, ulong* f, ulong* value, out ForgeInstruction* fault)
    {
        fault = null;
        if (value == null) fault = ForgeExceptions.Raise(ip, f, "System.ArgumentException", "an array's item cannot be null (TOML has no null)");
        else if (!Fits(value, ShapeOf(f, TableClass), ShapeOf(f, ArrayClass))) fault = ForgeExceptions.Raise(ip, f, "System.ArgumentException", "TOML holds strings, numbers, bools, tables and arrays");
        return fault != null;
    }

    private static ForgeInstruction* AsInt(ForgeInstruction* ip, ulong* f, ulong value)
    {
        BytecodeTypeKind kind = Boxed((ulong*)value);
        if (!Whole(kind)) return NotA(ip, f, value, "an int");
        long whole = ForgeData.Integer((ulong*)value, kind);
        if (whole is < int.MinValue or > int.MaxValue) return NotA(ip, f, value, "an int");
        return Answer(ip, f, unchecked((ulong)whole));
    }

    private static ForgeInstruction* AsLong(ForgeInstruction* ip, ulong* f, ulong value)
    {
        BytecodeTypeKind kind = Boxed((ulong*)value);
        return Whole(kind) ? Answer(ip, f, unchecked((ulong)ForgeData.Integer((ulong*)value, kind))) : NotA(ip, f, value, "a long");
    }

    private static ForgeInstruction* AsDouble(ForgeInstruction* ip, ulong* f, ulong value)
    {
        BytecodeTypeKind kind = Boxed((ulong*)value);
        return kind is BytecodeTypeKind.Void or BytecodeTypeKind.I1 ? NotA(ip, f, value, "a number")
            : Answer(ip, f, (ulong)BitConverter.DoubleToInt64Bits(Real((ulong*)value, kind)));
    }

    private static ForgeInstruction* AsBool(ForgeInstruction* ip, ulong* f, ulong value)
        => Boxed((ulong*)value) == BytecodeTypeKind.I1 ? Answer(ip, f, ((ulong*)value)[1] != 0 ? 1UL : 0UL) : NotA(ip, f, value, "a bool");

    // The value at C (a path, or an array's index) is not what was asked for
    private static ForgeInstruction* NotA(ForgeInstruction* ip, ulong* f, ulong value, string wanted)
    {
        string where = ForgeStrings.IsString((ulong*)f[ip->C]) ? "'" + ForgeStrings.Span((ulong*)f[ip->C]).ToString() + "'" : $"item [{(int)f[ip->C]}]";
        return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"TOML: {where} is {KindOf(f, value)}, not {wanted}");
    }

    private static ForgeInstruction* Wrong(ForgeInstruction* ip, ulong* f, List<object> steps, int at, string wanted)
        => ForgeExceptions.Raise(ip, f, "System.InvalidOperationException", $"{Path(steps, at)} is not {wanted}");

    // What a value is, for a message
    private static string KindOf(ulong* f, ulong value)
    {
        var block = (ulong*)value;
        if (block == null) return "null";
        if (ForgeStrings.IsString(block)) return "a string";
        if (ShapeOf(f, TableClass).Holds(block)) return "a table";
        if (ShapeOf(f, ArrayClass).Holds(block)) return "an array";
        return Boxed(block) switch
        {
            BytecodeTypeKind.I1 => "a bool",
            BytecodeTypeKind.I32 or BytecodeTypeKind.I8 => "an int",
            BytecodeTypeKind.I64 => "a long",
            BytecodeTypeKind.F64 or BytecodeTypeKind.F32 => "a double",
            _ => "not a TOML value",
        };
    }

    // The path's first steps, as written
    private static string Path(List<object> steps, int count)
    {
        var path = new StringBuilder();
        for (int i = 0; i < count && i < steps.Count; i++)
        {
            if (steps[i] is string key) path.Append(path.Length > 0 ? "." : "").Append(Writer.Key(key));
            else path.Append('[').Append(steps[i]).Append(']');
        }

        return path.Length == 0 ? "the table" : "'" + path + "'";
    }

    // The path in C: keys parted by '.', each bare or quoted ("a.b" or 'a.b'), each followed by any [index]
    private static bool Steps(ForgeInstruction* ip, ulong* f, out List<object>? steps, out ForgeInstruction* fault)
    {
        fault = null;
        steps = null;
        var text = (ulong*)f[ip->C];
        if (text == null)
        {
            fault = NoObject(ip, f, "the path");
            return false;
        }

        string path = ForgeStrings.Span(text).ToString();
        steps = [];
        int at = 0;
        while (at < path.Length)
        {
            if (path[at] != '[')
            {
                if (path[at] is '"' or '\'')
                {
                    char quote = path[at++];
                    var key = new StringBuilder();
                    while (at < path.Length && path[at] != quote)
                    {
                        if (quote == '"' && path[at] == '\\' && at + 1 < path.Length) at++;
                        key.Append(path[at++]);
                    }

                    if (at >= path.Length) return Bad(ip, f, path, "a quoted key is not closed", out fault);
                    at++;
                    steps.Add(key.ToString());
                }
                else
                {
                    int start = at;
                    while (at < path.Length && path[at] is not ('.' or '[' or ']')) at++;
                    if (at == start) return Bad(ip, f, path, "a key is empty", out fault);
                    steps.Add(path[start..at]);
                }
            }

            while (at < path.Length && path[at] == '[')
            {
                int start = ++at;
                while (at < path.Length && char.IsAsciiDigit(path[at])) at++;
                if (at == start || at >= path.Length || path[at] != ']'
                    || !long.TryParse(path.AsSpan(start, at - start), NumberStyles.None, CultureInfo.InvariantCulture, out long index))
                {
                    return Bad(ip, f, path, "an index is not [digits]", out fault);
                }

                at++;
                steps.Add(index);
            }

            if (at < path.Length)
            {
                if (path[at] != '.' || at + 1 >= path.Length) return Bad(ip, f, path, "expected '.' and a key", out fault);
                at++;
            }
        }

        return true;
    }

    private static bool Bad(ForgeInstruction* ip, ulong* f, string path, string why, out ForgeInstruction* fault)
    {
        fault = ForgeExceptions.Raise(ip, f, "System.FormatException", $"the path '{path}': {why}");
        return false;
    }

    private sealed class Malformed(string message) : Exception(message);

    private sealed class Reader(string text)
    {
        private readonly string _text = text;
        private int _at;
        private int _line = 1;
        private readonly Fields _root = new([]);
        private Fields _current = null!;

        // Each table's keys, for finding one without walking them all
        private readonly Dictionary<Fields, Dictionary<string, int>> _keys = new(ReferenceEqualityComparer.Instance);

        // Tables a [header] made, which no second header may name; arrays [[headers]] made, which only they grow
        private readonly HashSet<Fields> _headers = new(ReferenceEqualityComparer.Instance);
        private readonly HashSet<Items> _tableArrays = new(ReferenceEqualityComparer.Instance);

        private bool Done => _at >= _text.Length;

        public Fields Document()
        {
            _current = _root;
            if (Peek() == '﻿') _at++;
            while (true)
            {
                SkipBlank();
                if (Done) break;
                if (Peek() == '[') Header();
                else KeyValue(_current);
                EndLine();
            }

            return _root;
        }

        private char Peek(int offset = 0) => _at + offset < _text.Length ? _text[_at + offset] : '\0';

        private char Next()
        {
            char c = _text[_at++];
            if (c == '\n') _line++;
            return c;
        }

        private Malformed Fail(string message) => new($"TOML line {_line}: {message}");

        private string Found()
        {
            if (Done) return " at the end";
            char c = Peek();
            if (c is '\n' or '\r') return " at the line's end";
            return $", found '{(char.IsHighSurrogate(c) && _at + 1 < _text.Length ? _text.Substring(_at, 2) : c.ToString())}'";
        }

        private void Expect(char c)
        {
            if (Peek() != c || Done) throw Fail($"expected '{c}'{Found()}");
            Next();
        }

        private void SkipSpaces()
        {
            while (Peek() is ' ' or '\t' && !Done) _at++;
        }

        private void SkipComment()
        {
            if (Peek() != '#' || Done) return;
            while (!Done && Peek() != '\n') _at++;
        }

        // Spaces, line ends and comments: between lines and inside arrays
        private void SkipBlank()
        {
            while (!Done)
            {
                char c = Peek();
                if (c is ' ' or '\t' or '\r' or '\n') Next();
                else if (c == '#') SkipComment();
                else break;
            }
        }

        private void EndLine()
        {
            SkipSpaces();
            SkipComment();
            if (Done) return;
            if (Peek() == '\r' && Peek(1) == '\n') _at++;
            if (Peek() != '\n') throw Fail("expected the line to end" + Found());
            Next();
        }

        private Dictionary<string, int> KeysOf(Fields table)
        {
            if (!_keys.TryGetValue(table, out Dictionary<string, int>? keys))
            {
                _keys[table] = keys = new Dictionary<string, int>(StringComparer.Ordinal);
                for (int i = 0; i < table.Values.Count; i++) keys[table.Values[i].Key] = i;
            }

            return keys;
        }

        private Node? Get(Fields table, string key)
            => KeysOf(table).TryGetValue(key, out int at) ? table.Values[at].Value : null;

        private void Put(Fields table, string key, Node value)
        {
            Dictionary<string, int> keys = KeysOf(table);
            if (keys.TryGetValue(key, out int at))
            {
                table.Values[at] = (key, value);
                return;
            }

            keys[key] = table.Values.Count;
            table.Values.Add((key, value));
        }

        // [a.b] or [[a.b]]
        private void Header()
        {
            Expect('[');
            bool many = Peek() == '[';
            if (many) Next();
            SkipSpaces();
            List<string> keys = Keys();
            SkipSpaces();
            Expect(']');
            if (many) Expect(']');

            Fields table = _root;
            for (int i = 0; i < keys.Count - 1; i++) table = Descend(table, keys[i]);
            string last = keys[^1];
            Node? existing = Get(table, last);
            if (many)
            {
                var made = new Fields([]);
                if (existing is null)
                {
                    var items = new Items([made]);
                    _tableArrays.Add(items);
                    Put(table, last, items);
                }
                else if (existing is Items items && _tableArrays.Contains(items))
                {
                    items.Values.Add(made);
                }
                else
                {
                    throw Fail($"'{last}' is already defined");
                }

                _current = made;
                return;
            }

            if (existing is not null)
            {
                if (existing is not Fields open || !_headers.Add(open)) throw Fail($"table '{last}' is already defined");
                _current = open;
                return;
            }

            var table2 = new Fields([]);
            Put(table, last, table2);
            _headers.Add(table2);
            _current = table2;
        }

        // Into a table's key, made when missing; through an array of tables, its last table
        private Fields Descend(Fields table, string key)
        {
            switch (Get(table, key))
            {
                case null:
                    var made = new Fields([]);
                    Put(table, key, made);
                    return made;
                case Fields fields:
                    return fields;
                case Items { Values.Count: > 0 } items when items.Values[^1] is Fields last:
                    return last;
                default:
                    throw Fail($"'{key}' is not a table");
            }
        }

        private void KeyValue(Fields table)
        {
            List<string> keys = Keys();
            SkipSpaces();
            Expect('=');
            SkipSpaces();
            Node value = Value(0);
            Fields target = table;
            for (int i = 0; i < keys.Count - 1; i++) target = Descend(target, keys[i]);
            string last = keys[^1];
            if (Get(target, last) is not null) throw Fail($"'{last}' is already defined");
            Put(target, last, value);
        }

        // a, "a b", 'a', a.b.c
        private List<string> Keys()
        {
            var made = new List<string>();
            while (true)
            {
                char c = Peek();
                if (c == '"' && !Done) made.Add(BasicString());
                else if (c == '\'' && !Done) made.Add(LiteralString());
                else
                {
                    int start = _at;
                    while (!Done && Bare(Peek())) _at++;
                    if (_at == start) throw Fail("expected a key" + Found());
                    made.Add(_text[start.._at]);
                }

                SkipSpaces();
                if (Peek() != '.' || Done) break;
                Next();
                SkipSpaces();
            }

            return made;
        }

        private static bool Bare(char c) => char.IsAsciiLetterOrDigit(c) || c is '_' or '-';

        private Node Value(int depth)
        {
            if (depth > Deepest) throw Fail($"values nest deeper than {Deepest}");
            if (Done) throw Fail("expected a value" + Found());
            return Peek() switch
            {
                '"' => new Text(BasicString()),
                '\'' => new Text(LiteralString()),
                '[' => Array(depth),
                '{' => InlineTable(depth),
                _ => Scalar(),
            };
        }

        private Items Array(int depth)
        {
            Expect('[');
            var items = new List<Node>();
            while (true)
            {
                SkipBlank();
                if (Peek() == ']' && !Done) break;
                items.Add(Value(depth + 1));
                SkipBlank();
                if (Peek() == ',' && !Done)
                {
                    Next();
                    continue;
                }

                if (Peek() != ']' || Done) throw Fail("expected ',' or ']' in an array" + Found());
            }

            Next();
            return new Items(items);
        }

        private Fields InlineTable(int depth)
        {
            Expect('{');
            var made = new Fields([]);
            SkipBlank();
            bool open = Peek() != '}';
            while (open)
            {
                SkipBlank();
                List<string> keys = Keys();
                SkipSpaces();
                Expect('=');
                SkipSpaces();
                Node value = Value(depth + 1);
                Fields target = made;
                for (int i = 0; i < keys.Count - 1; i++) target = Descend(target, keys[i]);
                if (Get(target, keys[^1]) is not null) throw Fail($"'{keys[^1]}' is already defined");
                Put(target, keys[^1], value);
                SkipBlank();
                if (Peek() == ',' && !Done) Next();
                else if (Peek() == '}' && !Done) open = false;
                else throw Fail("expected ',' or '}' in an inline table" + Found());
            }

            Expect('}');
            return made;
        }

        // A line end just after the opening quotes is not the text's
        private void SkipFirstNewline()
        {
            if (Peek() == '\r' && Peek(1) == '\n') _at++;
            if (Peek() == '\n') Next();
        }

        private string BasicString()
        {
            Expect('"');
            bool multi = Peek() == '"' && Peek(1) == '"';
            if (multi)
            {
                _at += 2;
                SkipFirstNewline();
            }
            else if (Peek() == '"')
            {
                Next();
                return "";
            }

            var b = new StringBuilder();
            while (true)
            {
                if (Done) throw Fail("a string is not closed");
                char c = Peek();
                if (c == '"')
                {
                    if (!multi)
                    {
                        Next();
                        break;
                    }

                    if (Peek(1) == '"' && Peek(2) == '"')
                    {
                        // Up to two quotes may stand just inside the closing three
                        int quotes = 3;
                        while (quotes < 5 && Peek(quotes) == '"') quotes++;
                        b.Append('"', quotes - 3);
                        _at += quotes;
                        break;
                    }

                    b.Append(Next());
                    continue;
                }

                if (c == '\n' && !multi) throw Fail("a string is not closed");
                if (c != '\\')
                {
                    b.Append(Next());
                    continue;
                }

                Next();
                if (Done) throw Fail("a string is not closed");
                char e = Next();
                switch (e)
                {
                    case 'n': b.Append('\n'); break;
                    case 't': b.Append('\t'); break;
                    case 'r': b.Append('\r'); break;
                    case '"': b.Append('"'); break;
                    case '\\': b.Append('\\'); break;
                    case 'b': b.Append('\b'); break;
                    case 'f': b.Append('\f'); break;
                    case 'e': b.Append('\u001B'); break;
                    case 'u': b.Append(Unicode(4)); break;
                    case 'U': b.Append(Unicode(8)); break;
                    case ' ' or '\t' or '\r' or '\n' when multi:
                        // A backslash at a line's end joins the next line, its leading blanks dropped
                        _at--;
                        if (e == '\n') _line--;
                        SkipSpaces();
                        if (Peek() == '\r') Next();
                        if (Peek() != '\n') throw Fail("only blanks may follow a line-ending backslash");
                        while (!Done && Peek() is ' ' or '\t' or '\r' or '\n') Next();
                        break;
                    default:
                        throw Fail($"unknown escape '\\{e}'");
                }
            }

            return b.ToString();
        }

        private string Unicode(int digits)
        {
            int code = 0;
            for (int i = 0; i < digits; i++)
            {
                int d = HexDigit(Peek());
                if (d < 0 || Done) throw Fail($"expected {digits} hex digits in a \\u escape");
                Next();
                code = (code * 16) + d;
                if (code > 0x10FFFF) throw Fail("\\u escape is not a character");
            }

            if (code is >= 0xD800 and <= 0xDFFF) throw Fail("\\u escape is not a character");
            return char.ConvertFromUtf32(code);
        }

        private static int HexDigit(char c) => c switch
        {
            >= '0' and <= '9' => c - '0',
            >= 'a' and <= 'f' => c - 'a' + 10,
            >= 'A' and <= 'F' => c - 'A' + 10,
            _ => -1,
        };

        private string LiteralString()
        {
            Expect('\'');
            bool multi = Peek() == '\'' && Peek(1) == '\'';
            if (multi)
            {
                _at += 2;
                SkipFirstNewline();
            }
            else if (Peek() == '\'')
            {
                Next();
                return "";
            }

            var b = new StringBuilder();
            while (true)
            {
                if (Done) throw Fail("a string is not closed");
                char c = Peek();
                if (c == '\'')
                {
                    if (!multi)
                    {
                        Next();
                        break;
                    }

                    if (Peek(1) == '\'' && Peek(2) == '\'')
                    {
                        int quotes = 3;
                        while (quotes < 5 && Peek(quotes) == '\'') quotes++;
                        b.Append('\'', quotes - 3);
                        _at += quotes;
                        break;
                    }
                }

                if (c == '\n' && !multi) throw Fail("a string is not closed");
                b.Append(Next());
            }

            return b.ToString();
        }

        // true, false, numbers, dates and times
        private Node Scalar()
        {
            int start = _at;
            while (!Done)
            {
                char c = Peek();

                // 1979-05-27 07:32:00: a date, a space and a time are one value
                if (c == ' ' && _at - start == 10 && _text[start + 4] == '-' && _text[start + 7] == '-' && char.IsAsciiDigit(Peek(1)))
                {
                    _at++;
                    continue;
                }

                if (c is ' ' or '\t' or '\r' or '\n' or ',' or ']' or '}' or '#') break;
                _at++;
            }

            string text = _text[start.._at];
            switch (text)
            {
                case "": throw Fail("expected a value" + Found());
                case "true": return new Flag(true);
                case "false": return new Flag(false);
                case "inf" or "+inf": return new Number(double.PositiveInfinity, false);
                case "-inf": return new Number(double.NegativeInfinity, false);
                case "nan" or "+nan" or "-nan": return new Number(double.NaN, false);
            }

            if (DateOrTime(text)) return new Text(text);
            return Number(text);
        }

        private static bool DateOrTime(string text)
            => (text.Length >= 10 && text[4] == '-' && text[7] == '-' && char.IsAsciiDigit(text[0]))
                || (text.Length >= 8 && text[2] == ':' && text[5] == ':' && char.IsAsciiDigit(text[0]));

        private Node Number(string text)
        {
            var digits = new StringBuilder(text.Length);
            char previous = ' ';
            foreach (char c in text)
            {
                if (c == '_')
                {
                    if (!char.IsAsciiLetterOrDigit(previous)) throw NotANumber(text);
                }
                else
                {
                    digits.Append(c);
                }

                previous = c;
            }

            if (previous == '_') throw NotANumber(text);
            string clean = digits.ToString();
            if (clean.StartsWith("0x", StringComparison.Ordinal)) return Based(text, clean[2..], 16);
            if (clean.StartsWith("0o", StringComparison.Ordinal)) return Based(text, clean[2..], 8);
            if (clean.StartsWith("0b", StringComparison.Ordinal)) return Based(text, clean[2..], 2);

            string unsigned = clean.StartsWith('+') || clean.StartsWith('-') ? clean[1..] : clean;
            if (unsigned.Length == 0 || !char.IsAsciiDigit(unsigned[0])) throw NotANumber(text);
            if (unsigned.Length > 1 && unsigned[0] == '0' && char.IsAsciiDigit(unsigned[1])) throw Fail($"'{text}' has a leading zero");
            string signed = clean.StartsWith('+') ? unsigned : clean;
            if (unsigned.AsSpan().IndexOfAny('.', 'e', 'E') >= 0)
            {
                // A point stands between digits
                int point = unsigned.IndexOf('.');
                if (point >= 0 && (point + 1 >= unsigned.Length || !char.IsAsciiDigit(unsigned[point + 1]))) throw NotANumber(text);
                if (!double.TryParse(signed, NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint | NumberStyles.AllowExponent,
                        CultureInfo.InvariantCulture, out double real)) throw NotANumber(text);
                return new Number(real, false);
            }

            foreach (char c in unsigned)
            {
                if (!char.IsAsciiDigit(c)) throw NotANumber(text);
            }

            if (!long.TryParse(signed, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out long whole)) throw Fail($"'{text}' does not fit in a long");
            return new Integer(whole);
        }

        private Integer Based(string text, string digits, int radix)
        {
            if (digits.Length == 0) throw NotANumber(text);
            long value = 0;
            foreach (char c in digits)
            {
                int d = HexDigit(c);
                if (d < 0 || d >= radix) throw NotANumber(text);
                if (value > (long.MaxValue - d) / radix) throw Fail($"'{text}' does not fit in a long");
                value = (value * radix) + d;
            }

            return new Integer(value);
        }

        private Malformed NotANumber(string text) => Fail($"'{text}' is not a number");
    }

    private sealed class Writer
    {
        public StringBuilder Text { get; } = new();

        private static bool IsTableArray(Node node)
        {
            if (node is not Items { Values.Count: > 0 } items) return false;
            foreach (Node item in items.Values)
            {
                if (item is not Fields) return false;
            }

            return true;
        }

        private static bool Plain(Node node) => node is not (Nothing or Fields) && !IsTableArray(node);

        public void Table(Fields table, string path)
        {
            foreach ((string key, Node value) in table.Values)
            {
                if (!Plain(value)) continue;
                Text.Append(Key(key)).Append(" = ");
                Inline(value);
                Text.Append('\n');
            }

            foreach ((string key, Node value) in table.Values)
            {
                if (value is not Fields inner) continue;
                string name = path.Length == 0 ? Key(key) : path + "." + Key(key);

                // A table of only tables needs no header of its own: theirs make it
                if (inner.Values.Count == 0 || inner.Values.Exists(p => Plain(p.Value)))
                {
                    if (Text.Length > 0) Text.Append('\n');
                    Text.Append('[').Append(name).Append("]\n");
                }

                Table(inner, name);
            }

            foreach ((string key, Node value) in table.Values)
            {
                if (!IsTableArray(value)) continue;
                string name = path.Length == 0 ? Key(key) : path + "." + Key(key);
                foreach (Node item in ((Items)value).Values)
                {
                    if (Text.Length > 0) Text.Append('\n');
                    Text.Append("[[").Append(name).Append("]]\n");
                    Table((Fields)item, name);
                }
            }
        }

        internal static string Key(string key)
        {
            if (key.Length == 0) return "\"\"";
            foreach (char c in key)
            {
                if (!Bare(c)) return Quoted(key);
            }

            return key;
        }

        private static bool Bare(char c) => char.IsAsciiLetterOrDigit(c) || c is '_' or '-';

        private static string Quoted(string text)
        {
            var b = new StringBuilder(text.Length + 2).Append('"');
            foreach (char c in text)
            {
                switch (c)
                {
                    case '"': b.Append("\\\""); break;
                    case '\\': b.Append("\\\\"); break;
                    case '\n': b.Append("\\n"); break;
                    case '\r': b.Append("\\r"); break;
                    case '\t': b.Append("\\t"); break;
                    case < ' ' or '\u007F': b.Append("\\u").Append(((int)c).ToString("X4", CultureInfo.InvariantCulture)); break;
                    default: b.Append(c); break;
                }
            }

            return b.Append('"').ToString();
        }

        public void Inline(Node node)
        {
            switch (node)
            {
                case Nothing:
                    throw new Malformed("TOML has no null");
                case Text text:
                    Text.Append(Quoted(text.Value));
                    break;
                case Flag flag:
                    Text.Append(flag.Value ? "true" : "false");
                    break;
                case Integer integer:
                    Text.Append(integer.Value.ToString(CultureInfo.InvariantCulture));
                    break;
                case Number number:
                    Text.Append(Real(number.Value));
                    break;
                case Items items:
                    Text.Append('[');
                    for (int i = 0; i < items.Values.Count; i++)
                    {
                        if (i > 0) Text.Append(", ");
                        Inline(items.Values[i]);
                    }

                    Text.Append(']');
                    break;
                case Fields fields:
                    bool first = true;
                    foreach ((string key, Node value) in fields.Values)
                    {
                        if (value is Nothing) continue;
                        Text.Append(first ? "{ " : ", ").Append(Key(key)).Append(" = ");
                        Inline(value);
                        first = false;
                    }

                    Text.Append(first ? "{}" : " }");
                    break;
            }
        }

        // Always with a point or an exponent, or it would read back as an integer
        private static string Real(double value)
        {
            if (double.IsNaN(value)) return "nan";
            if (double.IsPositiveInfinity(value)) return "inf";
            if (double.IsNegativeInfinity(value)) return "-inf";
            string text = value.ToString("R", CultureInfo.InvariantCulture);
            return text.AsSpan().IndexOfAny('.', 'E', 'e') >= 0 ? text : text + ".0";
        }
    }
}
