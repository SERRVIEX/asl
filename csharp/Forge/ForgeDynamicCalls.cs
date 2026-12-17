#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace ASL.Forge;

using ASL.Bytecode;
using ASL.Runtime;
using ASL.Semantics;

/// <summary>
/// What is done to an <c>any</c> by calling: <c>value.speak(1)</c> and <c>f(1)</c>, worked out on what it holds when it
/// runs, for every kind of value alike.
/// </summary>
/// <remarks>Every call passes the receiver and an array of boxed arguments to a generated entry. That entry binds
/// defaults and rest arguments and uses ordinary assignment conversions before making the typed call.</remarks>
internal static unsafe class ForgeDynamicCalls
{
    // No objects or native callee addresses live here. A hit only selects the same generated adapter; argument
    // conversion, default/rest binding, captures, and the receiver still come from the current call.
    private static readonly CallSite?[] Sites = new CallSite[256];

    // The calls resolved last, by the instruction, what it was called on and what its arguments were: the entry to run.
    // Only calls whose choice rests on those alone: a few arguments, none an array or a function
    private const int HitCount = 512;
    private const int HitArguments = 4;
    private static readonly CallHit* Hits = (CallHit*)NativeMemory.AllocZeroed(HitCount, (nuint)sizeof(CallHit));

    /// <summary>Releases sites that belong to, or resolve functions through, a module being disposed.</summary>
    public static void Forget(int module)
    {
        ForgetHits();
        for (int i = 0; i < Sites.Length; i++)
        {
            if (Sites[i] is not { } site) continue;
            if (site.Module == module || site.Entries.Any(e => e.Module?.Id == module)) Sites[i] = null;
        }
    }

    /// <summary>Forgets shapes before a disposed script's runtime type numbers can be reused.</summary>
    internal static void ForgetTypes()
    {
        ForgetHits();
        Array.Clear(Sites);
    }

    private static void ForgetHits() => new Span<CallHit>(Hits, HitCount).Clear();

    // DynamicCall: A the answer, B the value, C the arguments (an any[]); the name the instruction's
    public static ForgeInstruction* Call(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        var given = (ulong*)f[ip->C];
        if (given != null && !ForgeDynamic.IsList(given)) return ForgeDynamic.NotAList(ip, f);
        if (target != null && Sweeper.KindOf(*target) == Sweeper.KindObject)
        {
            // Fields given to the object since could be what is called: those are looked for first
            if ((*target & Sweeper.PropertiesBit) == 0)
            {
                ulong receiver = *target & ForgeDynamic.ReceiverBits;
                CallHit* hit = HitOf(ip, receiver, given);
                if (hit != null) return Run(ip, f, hit->Callee, (ulong)target, given);
                return CallNamed(ip, f, target, given, ForgeExceptions.NameOf((int)(nint)ip->Table), receiver);
            }
        }

        return CallNamed(ip, f, target, given, ForgeExceptions.NameOf((int)(nint)ip->Table));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static CallHit* HitOf(ForgeInstruction* ip, ulong receiver, ulong* given)
    {
        CallHit* hit = Hits + ForgeDynamic.HitAt(ip, receiver);
        if (hit->Address != ip || hit->Receiver != receiver) return null;
        int count = given == null ? 0 : (int)given[1];
        if (hit->Count != count) return null;
        for (int i = 0; i < count; i++)
            if (hit->Arguments[i] != FastShape((ulong*)given[2 + i])) return null;
        return hit;
    }

    // Remembers what an instruction's call came to, when its receiver and arguments' shapes are all it rests on
    private static void Remember(ForgeInstruction* ip, ulong receiver, ulong* given, ForgeCallee* callee)
    {
        int count = given == null ? 0 : (int)given[1];
        if (count > HitArguments) return;
        CallHit hit = default;
        hit.Address = ip;
        hit.Receiver = receiver;
        hit.Callee = callee;
        hit.Count = count;
        for (int i = 0; i < count; i++)
        {
            hit.Arguments[i] = FastShape((ulong*)given[2 + i]);
            if (hit.Arguments[i] == Unknown) return;
        }

        Hits[ForgeDynamic.HitAt(ip, receiver)] = hit;
    }

    // Tells a function's callee from an object's kind and class
    private const ulong FunctionBit = 1UL << 63;

    private const ulong Unknown = ulong.MaxValue;

    // What an overload is chosen by, in a word (what ShapeOf tells apart); Unknown for an array or a function
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static ulong FastShape(ulong* value)
    {
        if (value == null) return 0;
        ulong header = *value & ForgeDynamic.ReceiverBits;
        switch (header >> 32)
        {
            case Sweeper.KindBox:
                return (uint)header == LongTag && (long)value[1] == (int)(long)value[1] ? header | Sweeper.MarkBit : header;
            case Sweeper.KindObject or Sweeper.KindForeign:
                return header;
            case Sweeper.KindString:
                return Sweeper.KindString << 32;
            default:
                return Unknown;
        }
    }

    private static readonly uint LongTag = (uint)ForgeCasts.Tag(BytecodeTypeKind.I64);

    /// <summary>Calls a value's method by its name, its arguments an <c>any[]</c> (or null for none): what a call on an
    /// <c>any</c> does, and reflection's <c>invoke</c>. The answer goes to A.</summary>
    /// <remarks>With its receiver's bits, the name is the instruction's own, and what is found is remembered for it.</remarks>
    public static ForgeInstruction* CallNamed(ForgeInstruction* ip, ulong* f, ulong* target, ulong* given, string name, ulong receiver = 0)
    {
        if (target == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", $"'{name}' was called on a null");
        }

        if (Sweeper.KindOf(*target) == Sweeper.KindDelegate && name == "invoke") return Invoke(ip, f, target, given, "invoke");

        // An own field shadows inherited methods, as a JavaScript member access does
        if (ForgeDynamic.Member(ip, f, target, name, out ulong field))
        {
            ForgeTemporaries.Hold(target);
            try
            {
                return Invoke(ip, f, (ulong*)field, given, name);
            }
            finally
            {
                ForgeTemporaries.Release(1);
            }
        }

        int count = given == null ? 0 : (int)given[1];
        var caller = (ForgeCallee*)f[ForgeStack.CalleeWord];
        ForgeModule? module = ForgeModule.Of(caller->Module);
        if (module is not null && Resolved(ip, f, module, Selection.Method, target, name, null, given) is { } method)
        {
            ForgeCallee* callee = module.Prepare(method, out string? reason);
            if (callee == null)
            {
                return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{name}' cannot run: {reason}");
            }

            if (receiver != 0) Remember(ip, receiver, given, callee);
            return Run(ip, f, callee, (ulong)target, given);
        }

        // An array: what a typed array has, System.Arrays's, the array its first argument
        if (Sweeper.KindOf(*target) == Sweeper.KindArray && module is { } arrays)
        {
            ForgeTemporaries.Hold(target);
            if (given != null) ForgeTemporaries.Hold(given);
            try
            {
                // Numbers boxed, as System.Arrays's functions take an any[] here (a copy: what changes an array in place
                // changes the copy)
                target = ForgeDynamic.BoxedItems(f, target);
                ForgeTemporaries.Hold(target);
                ulong* withArray = Sweeper.Allocate(f, 3 + count, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
                withArray[1] = (ulong)(count + 1);
                withArray[2] = (ulong)target;
                for (int i = 0; i < count; i++) withArray[3 + i] = given[2 + i];
                if (Resolved(ip, f, arrays, Selection.Array, target, name, null, withArray) is { } function)
                {
                    ForgeCallee* callee = arrays.Prepare(function, out string? reason);
                    return callee == null
                        ? ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{name}' cannot run: {reason}")
                        : Run(ip, f, callee, 0, withArray);
                }
            }
            finally { ForgeTemporaries.Release(given != null ? 3 : 2); }
        }

        // A Type: what reflection gives one, System.Types's, the type its first argument
        if (ForgeHandles.QualifiedNameOf(target) is not null && module is { } reflection)
        {
            ForgeTemporaries.Hold(target);
            if (given != null) ForgeTemporaries.Hold(given);
            try
            {
                ulong* withType = Sweeper.Allocate(f, 3 + count, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
                withType[1] = (ulong)(count + 1);
                withType[2] = (ulong)target;
                for (int i = 0; i < count; i++) withType[3 + i] = given[2 + i];
                if (Resolved(ip, f, reflection, Selection.Type, target, name, null, withType) is { } function)
                {
                    ForgeCallee* callee = reflection.Prepare(function, out string? reason);
                    return callee == null
                        ? ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{name}' cannot run: {reason}")
                        : Run(ip, f, callee, 0, withType);
                }
            }
            finally { ForgeTemporaries.Release(given != null ? 2 : 1); }
        }

        return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException",
            $"{ForgeDynamic.Describe(target)} has no method '{name}' taking {count} argument{(count == 1 ? "" : "s")}");
    }

    // DynamicInvoke: A the answer, B the function, C the arguments (an any[]); the name (what was called) the instruction's
    public static ForgeInstruction* Invoke(ForgeInstruction* ip, ulong* f)
    {
        var given = (ulong*)f[ip->C];
        if (given != null && !ForgeDynamic.IsList(given)) return ForgeDynamic.NotAList(ip, f);
        return Invoke(ip, f, (ulong*)f[ip->B], given, ForgeExceptions.NameOf((int)(nint)ip->Table));
    }

    public static ForgeInstruction* CloseIterator(ForgeInstruction* ip, ulong* f)
    {
        var target = (ulong*)f[ip->B];
        var caller = (ForgeCallee*)f[ForgeStack.CalleeWord];
        if (target == null) return ip + 1;
        ForgeModule module = ForgeModule.Of(caller->Module)!;
        TypeSymbol type = ForgeTypes.TypeOf((int)(uint)*target);
        string qualified = type.InstantiatedFrom is { } generic && type.QualifiedName.StartsWith(generic.QualifiedName, System.StringComparison.Ordinal)
            ? generic.QualifiedName + ".$close" + type.QualifiedName[generic.QualifiedName.Length..]
            : type.QualifiedName + ".$close";
        BytecodeFunction? method = module.FunctionNamed(qualified, 1);
        if (method is null) return ip + 1;
        ForgeCallee* callee = module.Prepare(method, out string? reason);
        if (callee == null) return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"iterator cannot close: {reason}");
        ulong* outer = ForgeStack.Calling;
        ForgeStack.Calling = f;
        ulong* thrown;
        try { thrown = ForgeCalls.Invoke(callee, [(ulong)target], out _); }
        finally { ForgeStack.Calling = outer; }
        return thrown == null ? ip + 1 : ForgeExceptions.Throw(ip, f, thrown);
    }

    internal static ulong* FunctionValue(ulong* value)
    {
        while (value != null && Sweeper.KindOf(*value) == Sweeper.KindDelegate)
        {
            var callee = (ForgeCallee*)value[2];
            if (ForgeModule.Of(callee->Module) is not { } module || module.FunctionOf(callee) is not { } function
                || !module.IsDynamicDelegate(function)) break;
            value = (ulong*)value[1];
        }
        return value;
    }

    internal static bool Access(ForgeInstruction* ip, ulong* f, ulong* target, string name,
        ReadOnlySpan<ulong> arguments, out ForgeInstruction* next)
    {
        next = null;
        if (target == null) return false;
        ForgeTemporaries.Hold(target);
        foreach (ulong value in arguments) ForgeTemporaries.Hold((ulong*)value);
        try
        {
            ulong* given = Sweeper.Allocate(f, 2 + arguments.Length, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
            given[1] = (ulong)arguments.Length;
            for (int i = 0; i < arguments.Length; i++) given[2 + i] = arguments[i];
            ForgeTemporaries.Hold(given);
            try
            {
                int id = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
                if (ForgeModule.Of(id) is not { } module
                    || Resolved(ip, f, module, Selection.Method, target, name, null, given) is not { } method) return false;
                ForgeCallee* callee = module.Prepare(method, out string? reason);
                next = callee == null
                    ? ForgeExceptions.Raise(ip, f, "System.NotSupportedException", reason ?? name)
                    : Run(ip, f, callee, (ulong)target, given);
                return true;
            }
            finally { ForgeTemporaries.Release(1); }
        }
        finally { ForgeTemporaries.Release(1 + arguments.Length); }
    }

    internal static int Applicability(IReadOnlyList<ParameterSymbol> parameters, ulong* given)
    {
        int count = given == null ? 0 : (int)given[1];
        bool rest = parameters.Count > 0 && parameters[^1].IsVarargs;
        int fixedCount = parameters.Count - (rest ? 1 : 0);
        int score = rest ? 1 : System.Math.Max(0, count - fixedCount) * 8;
        for (int i = 0; i < fixedCount; i++)
            if (i >= count && parameters[i].DefaultValue is null) score += 4;
        for (int i = 0; i < count && (rest || i < fixedCount); i++)
        {
            ASLType type = i < fixedCount ? parameters[i].Type : ((ArrayType)parameters[^1].Type).Element;
            var value = (ulong*)given[2 + i];
            if (value == null) { score++; continue; }
            if (type.Kind == TypeKind.Any) { score += 2; continue; }
            ulong kind = Sweeper.KindOf(*value);
            BytecodeTypeKind storage = BytecodeType.Of(type).Kind;
            if (storage is not (BytecodeTypeKind.Ptr or BytecodeTypeKind.Struct))
            {
                if (ForgeDynamic.FitNumber(value, storage) is null) return int.MaxValue;
                if ((uint)*value != (uint)ForgeCasts.Tag(storage)) score++;
                continue;
            }
            bool fits = type switch
            {
                { Kind: TypeKind.String } => kind == Sweeper.KindString,
                ArrayType => ForgeCasts.FitsReference(value, type),
                NullableType => kind == Sweeper.KindBox,
                AggregateType { Definition.AggregateKind: AggregateKind.Delegate } => kind == Sweeper.KindDelegate,
                AggregateType aggregate => kind is Sweeper.KindObject or Sweeper.KindForeign && (uint)*value is > 0 and < ForgeCasts.BoxTag
                    && RuntimeRules.Derives(ForgeTypes.TypeOf((int)(uint)*value), aggregate.Definition),
                _ => true,
            };
            if (!fits) return int.MaxValue;
            // A function given where a function is wanted: the overload whose function takes as many parameters as it
            // does first (a map's `item => ...` and `(item, index) => ...`)
            if (type is AggregateType { Definition.AggregateKind: AggregateKind.Delegate } wanted && Arity(value) is { } has
                && wanted.Definition.Members.OfType<MethodSymbol>().FirstOrDefault(m => m.Name == "invoke") is { } invoke
                && invoke.Parameters.Count != has) score += 3;
        }
        return score;
    }

    private static ForgeInstruction* Invoke(ForgeInstruction* ip, ulong* f, ulong* made, ulong* given, string name)
    {
        if (made != null && Sweeper.KindOf(*made) == Sweeper.KindDelegate)
        {
            CallHit* hit = HitOf(ip, made[2] | FunctionBit, given);
            if (hit != null) return Run(ip, f, hit->Callee, made[1], given);
        }

        ulong* held = made;
        made = FunctionValue(made);
        if (made == null)
        {
            return ForgeExceptions.Raise(ip, f, "System.NullReferenceException", $"'{name}' is null, not a function, and cannot be called");
        }

        if (Sweeper.KindOf(*made) != Sweeper.KindDelegate)
        {
            return ForgeExceptions.Raise(ip, f, "System.InvalidOperationException",
                $"'{name}' is {ForgeDynamic.Describe(made)}, not a function, and cannot be called");
        }

        var callee = (ForgeCallee*)made[2];
        if (ForgeModule.Of(callee->Module)?.FunctionOf(callee) is not { } function)
        {
            return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{name}' is a function whose parameters cannot be read");
        }

        ForgeModule module = ForgeModule.Of(callee->Module)!;
        BytecodeFunction? entry = function.Symbol is { } symbol
            ? Resolved(ip, f, module, Selection.Function, null, name, symbol, given) : null;
        ForgeCallee* adapted = entry is null ? null : module.Prepare(entry, out _);
        if (adapted == null) return ForgeExceptions.Raise(ip, f, "System.NotSupportedException", $"'{name}' has no dynamic entry");
        if (held == made) Remember(ip, made[2] | FunctionBit, given, adapted);
        return Run(ip, f, adapted, made[1], given);
    }

    private static BytecodeFunction? MethodOf(ForgeModule owner, ulong* target, string name, ulong* given)
    {
        if (owner.Context is not { } context) return null;
        ulong kind = Sweeper.KindOf(*target);
        uint id = (uint)*target;
        TypeSymbol? type = kind == Sweeper.KindString ? context.Compilation.BuiltInTypes[Builtins.StringName]
            : kind is Sweeper.KindObject or Sweeper.KindDelegate or Sweeper.KindForeign && id > 0 && id < ForgeCasts.BoxTag
                ? ForgeTypes.TypeOf((int)id) : null;
        for (TypeSymbol? at = type; at is not null; at = at.BaseSymbol)
        {
            if (owner.DynamicMethod(at, name, given) is { } method) return method;
        }
        return owner.DynamicMethod(context.Compilation.BuiltInTypes[Builtins.RootName], name, given);
    }

    private static BytecodeFunction? Resolved(ForgeInstruction* ip, ulong* f, ForgeModule module, Selection selection,
        ulong* target, string name, MethodSymbol? function, ulong* given)
    {
        int count = given == null ? 0 : (int)given[1];
        // Reference-array applicability inspects mutable contents, not just an element type tag. Leave those calls
        // on the ordinary resolver, including nested arrays. Large spread calls also need no permanent shape copy.
        bool cacheable = count <= 16;
        for (int i = 0; cacheable && i < count; i++)
        {
            var value = (ulong*)given[2 + i];
            if (value != null && Sweeper.KindOf(*value) == Sweeper.KindArray
                && (*value & Sweeper.ArrayOfReferences) != 0) cacheable = false;
        }

        CallSite? site = null;
        ValueShape receiver = default;
        if (cacheable)
        {
            int owner = ((ForgeCallee*)f[ForgeStack.CalleeWord])->Module;
            nuint address = (nuint)ip;
            int index = (int)((address >> 3 ^ address >> 11) & (nuint)(Sites.Length - 1));
            site = Sites[index] ??= new CallSite();
            if (site.Address != (nint)ip || site.Module != owner)
            {
                site.Address = (nint)ip;
                site.Module = owner;
                site.Next = 0;
                Array.Clear(site.Entries);
            }
            receiver = ShapeOf(target);
            foreach (CallEntry entry in site.Entries)
            {
                if (!ReferenceEquals(entry.Module, module) || !ReferenceEquals(entry.Context, module.Context)
                    || entry.Selection != selection || entry.Name != name || !ReferenceEquals(entry.Function, function)
                    || entry.Receiver != receiver || entry.Arguments?.Length != count) continue;
                int matched = 0;
                while (matched < count && entry.Arguments[matched] == ShapeOf((ulong*)given[2 + matched])) matched++;
                if (matched == count) return entry.Result;
            }
        }

        BytecodeFunction? result = selection switch
        {
            Selection.Method => MethodOf(module, target, name, given),
            Selection.Function => module.DynamicFunction(function!, given),
            Selection.Type => module.DynamicTypeMethod(name, given),
            _ => module.DynamicArrayMethod(name, given),
        };
        if (site is not null)
        {
            ValueShape[]? shapes = site.Entries[site.Next].Arguments;
            if (shapes?.Length != count) shapes = new ValueShape[count];
            for (int i = 0; i < count; i++) shapes[i] = ShapeOf((ulong*)given[2 + i]);
            site.Entries[site.Next] = new CallEntry(module, module.Context, selection, name, function, receiver, shapes, result);
            site.Next = (site.Next + 1) & (site.Entries.Length - 1);
        }
        return result;
    }

    private static ValueShape ShapeOf(ulong* value)
    {
        if (value == null) return default;
        ulong kind = Sweeper.KindOf(*value);
        uint info = (uint)*value;
        // A string's low header bits may cache its code-point count; text length never affects overload selection.
        if (kind == Sweeper.KindString) return new ValueShape(kind, 0, null, 0);
        object? type = kind == Sweeper.KindArray ? ForgeArrays.Element(value)
            : kind is Sweeper.KindObject or Sweeper.KindForeign or Sweeper.KindDelegate or Sweeper.KindBox
                && info is > 0 and < ForgeCasts.BoxTag ? ForgeTypes.TypeOf((int)info) : null;
        // FitNumber accepts a boxed long as an int only inside the int range. Values on either side of that
        // boundary can select different overloads despite having exactly the same boxed runtime type.
        int detail = kind == Sweeper.KindDelegate ? Arity(value) ?? -1
            : kind == Sweeper.KindBox && info == (uint)ForgeCasts.Tag(BytecodeTypeKind.I64)
                && (long)value[1] is >= int.MinValue and <= int.MaxValue ? 1 : 0;
        return new ValueShape(kind, info, type, detail);
    }

    // How many parameters the function a value holds takes, when that is known
    private static int? Arity(ulong* value)
    {
        value = FunctionValue(value);
        if (value == null || Sweeper.KindOf(*value) != Sweeper.KindDelegate) return null;
        var callee = (ForgeCallee*)value[2];
        return ForgeModule.Of(callee->Module)?.FunctionOf(callee)?.Symbol?.Parameters.Count;
    }

    private static ForgeInstruction* Run(ForgeInstruction* ip, ulong* f, ForgeCallee* callee, ulong first, ulong* given)
    {
        if (given == null)
        {
            given = Sweeper.Allocate(f, 2, Sweeper.Header(Sweeper.KindArray, ForgeArrays.Info(TypeKind.Any)));
            given[1] = 0;
        }

        // A frame right after the caller's, as any call from a script: it holds the receiver and the arguments
        var caller = (ForgeCallee*)f[ForgeStack.CalleeWord];
        var context = (ForgeContext*)f[ForgeStack.ContextWord];
        ulong* g = f + caller->FrameWords;
        if (g + callee->FrameWords > context->End) return TooDeep(ip, f);
        int depth = ++context->Depth;
        if (depth > ForgeStack.MostDepth || (depth & 31) == 0 && !RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            context->Depth--;
            return TooDeep(ip, f);
        }

        ForgeStack.Enter(callee, g);
        g[ForgeStack.ContextWord] = (ulong)context;
        g[ForgeStack.FirstParameter] = first;
        g[ForgeStack.FirstParameter + 1] = (ulong)given;
        ForgeStack.Run(callee, g);
        context->Depth--;
        if (g[1] != 0) return ForgeExceptions.Throw(ip, f, (ulong*)g[1]);
        f[ip->A] = g[0];
        return ip + 1;
    }

    private static ForgeInstruction* TooDeep(ForgeInstruction* ip, ulong* f)
        => ForgeExceptions.Raise(ip, f, "System.StackOverflowException", "calls nested too deep");

    private enum Selection { Method, Function, Array, Type }

    private readonly record struct ValueShape(ulong Kind, uint Info, object? Type, int Detail);

    private readonly record struct CallEntry(ForgeModule? Module, ScriptContext? Context, Selection Selection,
        string? Name, MethodSymbol? Function, ValueShape Receiver, ValueShape[]? Arguments, BytecodeFunction? Result);

    private struct CallHit
    {
        public ForgeInstruction* Address;

        // An object's kind and class, or the function's callee
        public ulong Receiver;
        public ForgeCallee* Callee;
        public int Count;
        public fixed ulong Arguments[HitArguments];
    }

    private sealed class CallSite
    {
        public nint Address;
        public int Module;
        public int Next;
        public readonly CallEntry[] Entries = new CallEntry[4];
    }
}
