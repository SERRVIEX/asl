#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Reflection's externs (<c>System.Types</c>): a <c>Type</c>'s members, attributes, base and interfaces, read
/// from the symbols the module's code was made from, and a method called by its name.</summary>
internal static unsafe partial class ForgeLibrary
{
    // What System.Types asks for (its fieldKind, propertyKind and methodKind)
    private const int FieldKind = 0;
    private const int PropertyKind = 1;
    private const int MethodKind = 2;

    // What a member is (its staticFlag, readFlag and writeFlag)
    private const int StaticFlag = 1;
    private const int ReadFlag = 2;
    private const int WriteFlag = 4;

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> ReflectionNamed(string name) => name switch
    {
        "System.Types.memberNames" => &TypesMemberNames,
        "System.Types.memberType" => &TypesMemberType,
        "System.Types.memberFlags" => &TypesMemberFlags,
        "System.Types.parameterNames" => &TypesParameterNames,
        "System.Types.parameterTypes" => &TypesParameterTypes,
        "System.Types.attributesMade" => &TypesAttributesMade,
        "System.Types.invoke" => &TypesInvoke,
        "System.Types.invokeStatic" => &TypesInvokeStatic,
        "System.Types.classesMade" => &TypesClassesMade,
        "System.Types.created" => &TypesCreated,
        "System.Types.baseTypeOf" => &TypesBaseTypeOf,
        "System.Types.interfacesOf" => &TypesInterfacesOf,
        "System.Types.staticValue" => &TypesStaticValue,
        "System.Types.setStaticValue" => &TypesSetStaticValue,
        _ => null,
    };

    // memberNames(type, kind): B the type, C the kind
    private static ForgeInstruction* TypesMemberNames(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        var names = new List<string>();
        foreach (Symbol member in type is null ? [] : PublicMembers(type, (int)f[ip->C]))
        {
            if (!names.Contains(member.Name)) names.Add(member.Name);
        }

        return Answer(ip, f, (ulong)NewStrings(f, names));
    }

    // memberType(type, kind, name): B the type, C the kind, D the name
    private static ForgeInstruction* TypesMemberType(ForgeInstruction* ip, ulong* f)
    {
        ASLType? held = Member(f, ip->B, (int)f[ip->C], ip->D) switch
        {
            FieldSymbol field => field.Type,
            MethodSymbol { IsPropertySet: true } setter => setter.Parameters.LastOrDefault()?.Type,
            MethodSymbol method => method.ReturnType,
            _ => null,
        };

        return Answer(ip, f, (ulong)HandleOf(f, held));
    }

    // memberFlags(type, kind, name): B the type, C the kind, D the name
    private static ForgeInstruction* TypesMemberFlags(ForgeInstruction* ip, ulong* f)
    {
        int kind = (int)f[ip->C];
        TypeSymbol? type = Reflected(f, ip->B);
        string name = ForgeStrings.Span(Ref(f, ip->D)).ToString();
        Symbol[] named = type is null ? [] : [.. PublicMembers(type, kind).Where(m => m.Name == name)];
        int flags = named.FirstOrDefault()?.IsStatic == true ? StaticFlag : 0;
        if (kind == PropertyKind)
        {
            if (named.Any(m => m is MethodSymbol { IsPropertyGet: true })) flags |= ReadFlag;
            if (named.Any(m => m is MethodSymbol { IsPropertySet: true })) flags |= WriteFlag;
        }

        return Answer(ip, f, (long)flags);
    }

    // parameterNames(type, method): B the type, C the method's name
    private static ForgeInstruction* TypesParameterNames(ForgeInstruction* ip, ulong* f)
    {
        var method = Member(f, ip->B, MethodKind, ip->C) as MethodSymbol;
        return Answer(ip, f, (ulong)NewStrings(f, method?.Parameters.Select(p => p.Name).ToList() ?? []));
    }

    // parameterTypes(type, method): B the type, C the method's name
    private static ForgeInstruction* TypesParameterTypes(ForgeInstruction* ip, ulong* f)
    {
        var method = Member(f, ip->B, MethodKind, ip->C) as MethodSymbol;
        return Answer(ip, f, (ulong)NewHandles(f, method?.Parameters.Select(p => p.Type).ToList() ?? []));
    }

    // attributesMade(type, member): B the type, C the member's name ("" for the type's own); what the declaration's
    // `$attributes` function makes, null when it has none
    private static ForgeInstruction* TypesAttributesMade(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        string member = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        ForgeModule? module = CallerModule(f);
        string function = Compilation.AttributesFunction + (member.Length == 0 ? "" : "$" + member);
        if (type is null || module?.FunctionNamed(type.QualifiedName + "." + function, 0) is not { } made)
        {
            return Answer(ip, f, 0UL);
        }

        ForgeCallee* callee = module.Prepare(made, out string? reason);
        if (callee == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"the attributes of '{type.Name}' cannot be made: {reason}");
        }

        ulong* outer = ForgeStack.Calling;
        ForgeStack.Calling = f;
        ulong* thrown;
        ulong attributes;
        try
        {
            thrown = ForgeCalls.Invoke(callee, [], out attributes);
        }
        finally
        {
            ForgeStack.Calling = outer;
        }

        return thrown == null ? Answer(ip, f, attributes) : ForgeExceptions.Throw(ip, f, thrown);
    }

    // invoke(target, name, arguments): B the object, C the method's name, D its arguments (an any[])
    private static ForgeInstruction* TypesInvoke(ForgeInstruction* ip, ulong* f)
        => ForgeDynamicCalls.CallNamed(ip, f, Ref(f, ip->B), Ref(f, ip->D), ForgeStrings.Span(Ref(f, ip->C)).ToString());

    // invokeStatic(type, name, arguments): B the type, C the static method's name, D its arguments (an any[]); the
    // method of that name taking as many, each argument read as its parameter's type
    private static ForgeInstruction* TypesInvokeStatic(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        string name = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        ulong* given = Ref(f, ip->D);
        int count = given == null ? 0 : (int)given[1];
        MethodSymbol? method = type is null ? null : PublicMembers(type, MethodKind).OfType<MethodSymbol>()
            .FirstOrDefault(m => m.IsStatic && m.Name == name && m.Parameters.Count == count);
        if (method is null)
        {
            return ForgeExceptions.Raise(ip, f, "System.MissingMethodException",
                $"'{type?.Name ?? "?"}' has no public static '{name}' taking {count}");
        }

        var arguments = new ulong[count];
        for (int i = 0; i < count; i++)
        {
            ASLType parameter = method.Parameters[i].Type;
            if (Unboxed((ulong*)given[2 + i], parameter) is not { } value)
            {
                return ForgeExceptions.Raise(ip, f, "System.InvalidCastException",
                    $"'{name}' takes {parameter} for '{method.Parameters[i].Name}', and the value given is not one");
            }

            arguments[i] = value;
        }

        ForgeInstruction* thrown = CallStatic(ip, f, method, arguments, out ulong result);
        return thrown != null ? thrown : Answer(ip, f, method.ReturnType.IsVoid ? 0UL : Boxed(f, result, method.ReturnType));
    }

    // classesMade(): the classes whose `$create` the module has
    private static ForgeInstruction* TypesClassesMade(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, (ulong)NewHandles(f, [.. CallerModule(f)?.Creatable().Select(type => type.QualifiedName) ?? []]));

    // created(type, arguments): B the class, C its constructor's arguments (an any[]); what its `$create` makes
    private static ForgeInstruction* TypesCreated(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        ulong* arguments = Ref(f, ip->C);
        int count = arguments == null ? 0 : (int)arguments[1];
        ForgeModule? module = CallerModule(f);
        string name = type?.Name ?? ForgeHandles.NameOf(Ref(f, ip->B)) ?? "?";
        BytecodeFunction? creator = type is null ? null : module?.FunctionNamed(type.QualifiedName + "." + Binder.CreateFunction, 1);
        ForgeCallee* callee = creator is null ? null : module!.Prepare(creator, out _);
        if (callee == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.MissingMethodException",
                $"'{name}' cannot be made by reflection: it is abstract, static or generic, or has no public constructor");
        }

        ulong* outer = ForgeStack.Calling;
        ForgeStack.Calling = f;
        ulong* thrown;
        ulong made;
        try
        {
            thrown = ForgeCalls.Invoke(callee, [(ulong)arguments], out made);
        }
        finally
        {
            ForgeStack.Calling = outer;
        }

        if (thrown != null)
        {
            return ForgeExceptions.Throw(ip, f, thrown);
        }

        return made != 0 ? Answer(ip, f, made)
            : ForgeExceptions.Raise(ip, f, "System.MissingMethodException", $"no public constructor of '{name}' takes {count}");
    }

    // baseTypeOf(type): B the type; null for none
    private static ForgeInstruction* TypesBaseTypeOf(ForgeInstruction* ip, ulong* f)
    {
        ASLType? parent = Reflected(f, ip->B)?.BaseType;
        return Answer(ip, f, parent is null ? 0UL : (ulong)HandleOf(f, parent));
    }

    // interfacesOf(type): B the type; its own and its bases', each once
    private static ForgeInstruction* TypesInterfacesOf(ForgeInstruction* ip, ulong* f)
    {
        var contracts = new List<ASLType>();
        for (TypeSymbol? at = Reflected(f, ip->B); at is not null; at = at.BaseSymbol)
        {
            foreach (ASLType contract in at.Interfaces)
            {
                if (!contracts.Any(known => Named(known) == Named(contract))) contracts.Add(contract);
            }
        }

        return Answer(ip, f, (ulong)NewHandles(f, contracts));
    }

    // staticValue(type, name): B the type, C the static field's or property's name; its value as an any
    private static ForgeInstruction* TypesStaticValue(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        string name = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        Symbol? member = type is null ? null : StaticMember(type, name, setter: false);
        if (member is FieldSymbol field)
        {
            ulong* word = CallerModule(f)!.StaticWord(field, out FieldShape shape);
            return Answer(ip, f, word == null ? 0UL : Boxed(f, Read(word, shape), field.Type));
        }

        if (member is MethodSymbol getter)
        {
            ForgeInstruction* thrown = CallStatic(ip, f, getter, [], out ulong value);
            return thrown != null ? thrown : Answer(ip, f, Boxed(f, value, getter.ReturnType));
        }

        return NoStatic(ip, f, type, name);
    }

    // setStaticValue(type, name, value): B the type, C the static field's or property's name, D the value (an any)
    private static ForgeInstruction* TypesSetStaticValue(ForgeInstruction* ip, ulong* f)
    {
        TypeSymbol? type = Reflected(f, ip->B);
        string name = ForgeStrings.Span(Ref(f, ip->C)).ToString();
        Symbol? member = type is null ? null : StaticMember(type, name, setter: true);
        ASLType? held = member switch
        {
            FieldSymbol field => field.Type,
            MethodSymbol setter => setter.Parameters[0].Type,
            _ => null,
        };

        if (held is null)
        {
            return NoStatic(ip, f, type, name);
        }

        if (Unboxed(Ref(f, ip->D), held) is not { } value)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidCastException", $"'{name}' holds {held}, and the value given is not one");
        }

        if (member is FieldSymbol written)
        {
            ulong* word = CallerModule(f)!.StaticWord(written, out FieldShape shape);
            if (word != null) Write(word, shape, value);
            return Answer(ip, f, 0UL);
        }

        ForgeInstruction* failed = CallStatic(ip, f, (MethodSymbol)member!, [value], out _);
        return failed != null ? failed : Answer(ip, f, 0UL);
    }

    // A public static field of a name, or else its static property's getter (setter)
    private static Symbol? StaticMember(TypeSymbol type, string name, bool setter)
        => (Symbol?)PublicMembers(type, FieldKind).FirstOrDefault(m => m.IsStatic && m.Name == name)
            ?? PublicMembers(type, PropertyKind).OfType<MethodSymbol>()
                .FirstOrDefault(m => m.IsStatic && m.Name == name && (setter ? m.IsPropertySet : m.IsPropertyGet));

    private static ForgeInstruction* NoStatic(ForgeInstruction* ip, ulong* f, TypeSymbol? type, string name)
        => ForgeExceptions.Raise(ip, f, "System.MissingMemberException", $"'{type?.Name ?? "?"}' has no public static '{name}'");

    // A static method called with its arguments' words: null with its answer, or where what it threw goes
    private static ForgeInstruction* CallStatic(ForgeInstruction* ip, ulong* f, MethodSymbol method, ulong[] arguments, out ulong result)
    {
        result = 0;
        ForgeModule module = CallerModule(f)!;
        BytecodeFunction? function = module.FunctionNamed(method.QualifiedName, arguments.Length);
        ForgeCallee* callee = function is null ? null : module.Prepare(function, out _);
        if (callee == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{method.Name}' cannot be called here");
        }

        ulong* outer = ForgeStack.Calling;
        ForgeStack.Calling = f;
        ulong* thrown;
        try
        {
            thrown = ForgeCalls.Invoke(callee, arguments, out result);
        }
        finally
        {
            ForgeStack.Calling = outer;
        }

        return thrown == null ? null : ForgeExceptions.Throw(ip, f, thrown);
    }

    // A stored value's word, as wide as its shape (a float widened to the double a word holds)
    private static ulong Read(ulong* word, FieldShape shape) => shape switch
    {
        { Width: 1 } => *(byte*)word,
        { Width: 4, IsFloat: true } => BitConverter.DoubleToUInt64Bits(*(float*)word),
        { Width: 4 } => (ulong)(long)*(int*)word,
        _ => *word,
    };

    private static void Write(ulong* word, FieldShape shape, ulong value)
    {
        switch (shape)
        {
            case { Width: 1 }: *(byte*)word = (byte)value; break;
            case { Width: 4, IsFloat: true }: *(float*)word = (float)BitConverter.UInt64BitsToDouble(value); break;
            case { Width: 4 }: *(int*)word = (int)value; break;
            default: *word = value; break;
        }
    }

    // A value of a type as an any: a reference as it is, a struct copied, a number boxed
    private static ulong Boxed(ulong* f, ulong word, ASLType type)
    {
        BytecodeTypeKind kind = BytecodeType.Of(type).Kind;
        return kind switch
        {
            BytecodeTypeKind.Ptr => word,
            BytecodeTypeKind.Struct => word == 0 ? 0 : (ulong)ForgeStructs.Copied(f, (ulong*)word),
            _ => ForgeJSONObjects.Box(f, word, kind),
        };
    }

    // An any as a value of a type: a number fitted to its kind, a reference as it is; null when it is not one
    private static ulong? Unboxed(ulong* value, ASLType type)
    {
        BytecodeTypeKind kind = BytecodeType.Of(type).Kind;
        return kind switch
        {
            BytecodeTypeKind.Ptr => (ulong)value,
            BytecodeTypeKind.Struct => null,
            _ => ForgeDynamic.FitNumber(value, kind, type.Kind == TypeKind.Char),
        };
    }

    // ---- what they share ------------------------------------------------------------------------------

    // The module of the function running the extern
    private static ForgeModule? CallerModule(ulong* f) => ForgeModule.Of(((ForgeCallee*)f[ForgeStack.CalleeWord])->Module);

    // The type a Type handle names, as the module knows it; null for a primitive, an array, or one it does not know
    private static TypeSymbol? Reflected(ulong* f, int word)
        => ForgeHandles.QualifiedNameOf(Ref(f, word)) is { } name ? CallerModule(f)?.TypeNamed(name) : null;

    // The public members of a kind, declared first, then inherited (one a subclass overrides, its own)
    private static IEnumerable<Symbol> PublicMembers(TypeSymbol type, int kind)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        for (TypeSymbol? at = type; at is not null && !at.IsBuiltIn; at = at.BaseSymbol)
        {
            var own = at.Members.Where(member => IsPublic(member) && IsOfKind(member, kind) && !seen.Contains(member.Name)).ToList();
            foreach (Symbol member in own)
            {
                yield return member;
            }

            seen.UnionWith(own.Select(member => member.Name));
        }
    }

    // A member a program wrote public (not one the compiler made: `$init`, `$attributes`, a property's `<hp>`)
    private static bool IsPublic(Symbol member)
        => (member.Modifiers & Modifier.Public) != 0 && !member.Name.StartsWith('$') && !member.Name.Contains('<');

    private static bool IsOfKind(Symbol member, int kind) => kind switch
    {
        FieldKind => member is FieldSymbol,
        PropertyKind => member is MethodSymbol { IsPropertyGet: true } or MethodSymbol { IsPropertySet: true },
        MethodKind => member is MethodSymbol { Kind: SymbolKind.Method, IsPropertyGet: false, IsPropertySet: false },
        _ => false,
    };

    // A public member of a kind by its name (D or C a string); a property's getter before its setter
    private static Symbol? Member(ulong* f, int typeWord, int kind, int nameWord)
    {
        TypeSymbol? type = Reflected(f, typeWord);
        string name = ForgeStrings.Span(Ref(f, nameWord)).ToString();
        return type is null ? null : PublicMembers(type, kind)
            .Where(member => member.Name == name)
            .OrderBy(member => member is MethodSymbol { IsPropertySet: true } ? 1 : 0)
            .FirstOrDefault();
    }

    // A type's name as `typeof` gives it: a declared type's qualified name, a primitive's or an array's own
    private static string Named(ASLType type) => type is AggregateType aggregate ? aggregate.Definition.QualifiedName : type.ToString();

    // A type's handle in the caller's module; `void` for none
    private static ulong* HandleOf(ulong* f, ASLType? type)
        => ForgeHandles.For(((ForgeCallee*)f[ForgeStack.CalleeWord])->Module, type is null ? "void" : Named(type));

    // A Type[] of handles
    private static ulong* NewHandles(ulong* f, IReadOnlyList<ASLType> types) => NewHandles(f, [.. types.Select(Named)]);

    // A Type[] of the handles of types by their qualified names
    private static ulong* NewHandles(ulong* f, IReadOnlyList<string> names)
    {
        int module = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
        ulong info = ForgeHandles.HandleType(module) is { } handle ? ForgeArrays.Info(handle) : ForgeArrays.Info(TypeKind.Any);
        ulong* array = Sweeper.Allocate(f, 2 + names.Count, Sweeper.Header(Sweeper.KindArray, info));
        array[1] = (ulong)names.Count;
        for (int i = 0; i < names.Count; i++)
        {
            array[2 + i] = (ulong)ForgeHandles.For(module, names[i]);
        }

        return array;
    }

    // An empty any[] (or one of a length, nulls)
    private static ulong* NewAnys(ulong* f, int length)
    {
        ulong* array = Sweeper.Allocate(f, 2 + length, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
        array[1] = (ulong)length;
        return array;
    }
}
