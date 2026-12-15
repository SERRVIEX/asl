#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>Type handles in Forge: what <c>typeof</c> and <c>GetType</c> give.</summary>
/// <remarks>
/// One handle per type and module, kept as long as the module (the interpreter interns them too, so two
/// handles of a type compare equal as references): an object of the built-in <c>Type</c> class, its
/// <c>name</c> and <c>qualifiedName</c> set, in the module's own memory and never collected.
/// </remarks>
internal static unsafe class ForgeHandles
{
    private static readonly Dictionary<int, (ForgeModule Module, TypeSymbol Handle, Dictionary<string, nint> Made)> Modules = [];

    /// <summary>Makes a module's handles possible: the built-in class they are objects of.</summary>
    public static void Register(ForgeModule module, TypeSymbol handle) => Modules[module.Id] = (module, handle, new(StringComparer.Ordinal));

    /// <summary>Forgets a module's handles (it is gone, and its memory with them).</summary>
    public static void Forget(int module)
    {
        if (Modules.Remove(module, out var known))
            foreach (nint handle in known.Made.Values) ForgeProperties.Forget((ulong*)handle);
    }

    /// <summary>A type's handle in a module; null when the module has no <c>Type</c> class.</summary>
    public static ulong* For(int module, string qualifiedName)
    {
        if (!Modules.TryGetValue(module, out var known))
        {
            return null;
        }

        if (known.Made.TryGetValue(qualifiedName, out nint existing))
        {
            return (ulong*)existing;
        }

        RuntimeLayout layout = RuntimeLayout.Of(known.Handle);
        var made = (ulong*)known.Module.Allocate((1 + layout.Shapes.Length) * sizeof(ulong));
        made[0] = Sweeper.ImmortalBit | Sweeper.Header(Sweeper.KindObject, (ulong)known.Module.TypeId(known.Handle));
        int prefix = 0;
        while (prefix < qualifiedName.Length && (char.IsLetterOrDigit(qualifiedName[prefix]) || qualifiedName[prefix] is '_' or '.')) prefix++;
        int dot = prefix == 0 ? -1 : qualifiedName.LastIndexOf('.', prefix - 1, prefix);
        Write(made, known, "name", dot < 0 ? qualifiedName : qualifiedName[(dot + 1)..]);
        Write(made, known, "qualifiedName", qualifiedName);
        WriteKind(made, known, qualifiedName);
        known.Made[qualifiedName] = (nint)made;
        return made;
    }

    // x.getType(): the handle of the object's class, of what a box holds (a number boxed where it went into an `any` is
    // tagged with its kind, not a class), "string" for text, "any" for anything else
    public static ForgeInstruction* OfObject(ForgeInstruction* ip, ulong* f)
    {
        var block = (ulong*)f[ip->B];
        uint id = block == null ? 0 : (uint)(*block & 0xFFFFFFFF);
        ulong kind = block == null ? 0 : Sweeper.KindOf(*block);
        string name = kind == Sweeper.KindString ? "string"
            : kind == Sweeper.KindArray ? new ArrayType(ForgeArrays.Element(block), 1).ToString()
            : kind == Sweeper.KindBox && id == (uint)ForgeCasts.CharTag ? "char"
            : kind == Sweeper.KindBox && (id & ForgeCasts.BoxTag) == ForgeCasts.BoxTag ? (Bytecode.BytecodeTypeKind)(id & 0xFF) switch
            {
                Bytecode.BytecodeTypeKind.I1 => "bool",
                Bytecode.BytecodeTypeKind.I8 => "byte",
                Bytecode.BytecodeTypeKind.I32 => "int",
                Bytecode.BytecodeTypeKind.I64 => "long",
                Bytecode.BytecodeTypeKind.F32 => "float",
                Bytecode.BytecodeTypeKind.F64 => "double",
                _ => "any",
            }
            : (kind == Sweeper.KindObject || kind == Sweeper.KindBox) && id > 0 ? ForgeTypes.TypeOf((int)id).QualifiedName
            : "any";
        f[ip->A] = (ulong)For(((ForgeCallee*)f[ForgeStack.CalleeWord])->Module, name);
        return ip + 1;
    }

    /// <summary>The built-in <c>Type</c> class of a module's handles; null when it has none.</summary>
    internal static TypeSymbol? HandleType(int module) => Modules.TryGetValue(module, out var known) ? known.Handle : null;

    /// <summary>A handle's <c>qualifiedName</c>; null when the value is no handle.</summary>
    internal static string? QualifiedNameOf(ulong* value) => FieldOf(value, "qualifiedName");

    internal static string? NameOf(ulong* value) => FieldOf(value, "name");

    // One of a handle's text fields
    private static string? FieldOf(ulong* value, string field)
    {
        if (value == null) return null;
        uint id = (uint)*value;
        if (Sweeper.KindOf(*value) != Sweeper.KindObject || id == 0 || id >= ForgeCasts.BoxTag) return null;
        TypeSymbol type = ForgeTypes.TypeOf((int)id);
        if (!type.IsBuiltIn || type.Name != Builtins.TypeHandleName) return null;
        FieldSymbol symbol = type.Members.OfType<FieldSymbol>().First(f => f.Name == field);
        return ForgeStrings.Span((ulong*)value[1 + RuntimeLayout.IndexOf(type, symbol)]).ToString();
    }

    // Its kind, as flags: a declared type's from its declaration, the primitives' and arrays' from their names
    private static void WriteKind(ulong* made, (ForgeModule Module, TypeSymbol Handle, Dictionary<string, nint> Made) known, string qualifiedName)
    {
        bool isArray = qualifiedName.EndsWith(']');
        bool isPrimitive = qualifiedName is "bool" or "byte" or "char" or "int" or "long" or "float" or "double";
        TypeSymbol? declared = isArray || isPrimitive ? null : known.Module.TypeNamed(qualifiedName);
        AggregateKind? kind = declared?.AggregateKind;
        Flag(made, known, "isClass", kind == AggregateKind.Class);
        Flag(made, known, "isStruct", kind == AggregateKind.Struct);
        Flag(made, known, "isEnum", kind == AggregateKind.Enum);
        Flag(made, known, "isInterface", kind == AggregateKind.Interface);
        Flag(made, known, "isArray", isArray);
        Flag(made, known, "isPrimitive", isPrimitive);
        Flag(made, known, "isValueType", isPrimitive || kind is AggregateKind.Struct or AggregateKind.Enum);
        Flag(made, known, "isGeneric", declared?.TypeParameters.Count > 0);
    }

    private static void Flag(ulong* made, (ForgeModule Module, TypeSymbol Handle, Dictionary<string, nint> Made) known, string field, bool value)
    {
        if (FieldIndex(known, field) is int index)
        {
            made[1 + index] = value ? 1UL : 0UL;
        }
    }

    private static int? FieldIndex((ForgeModule Module, TypeSymbol Handle, Dictionary<string, nint> Made) known, string field)
        => known.Handle.Members.OfType<FieldSymbol>().FirstOrDefault(f => string.Equals(f.Name, field, StringComparison.Ordinal)) is { } symbol
            ? RuntimeLayout.IndexOf(known.Handle, symbol)
            : null;

    private static void Write(ulong* made, (ForgeModule Module, TypeSymbol Handle, Dictionary<string, nint> Made) known, string field, string text)
    {
        if (FieldIndex(known, field) is int index)
        {
            made[1 + index] = (ulong)ForgeStrings.Constant(known.Module, text);
        }
    }
}
