#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Linq;

namespace ASL.Bytecode;

using System.Text;
using ASL.Semantics;
using ASL.Syntax;

/// <summary>Monomorphisation: one function and one type per set of arguments anything asked for.</summary>
/// <remarks>
/// <para>
/// A generic body is generated <b>once per instantiation</b>. <c>Box&lt;int&gt;.Get</c> and
/// <c>Box&lt;string&gt;.Get</c> are two functions from one bound body, and the substitution is what
/// tells them apart — without it a <c>T</c> generates as an untyped pointer and every type-directed
/// operation inside a generic is wrong: a struct read as a reference, a narrow field written eight
/// bytes wide, an array of values traced as an array of addresses.
/// </para>
/// <para>
/// The type is instantiated too, not only its methods. An object records what it was made from, and
/// one <c>Map</c> for every set of arguments means its layout is read from what the generic said
/// rather than from what the object holds.
/// </para>
/// </remarks>
public sealed partial class BytecodeGenerator
{
    private readonly List<PendingInstantiation> _pending = [];
    private readonly HashSet<ASLType> _dispatchTypes = [];
    private readonly Dictionary<MethodSymbol, List<IReadOnlyList<ASLType>>> _genericDispatches = [];

    // The instantiations whose bodies this generator has queued: one made by an earlier script over the
    // same library still needs its bytecode here, the first time this one uses it
    private readonly HashSet<MethodSymbol> _queuedHere = [];

    // The instantiated types this generator asked for, in the order it first did: the library's shared table also holds
    // other live scripts' and earlier compiles', which are not this program's
    private readonly List<TypeSymbol> _instantiatedHere = [];
    private readonly HashSet<TypeSymbol> _instantiatedHereSet = [];

    private Dictionary<TypeParameterSymbol, ASLType> _substitution = [];

    /// <summary>Lowers every instantiation some call site asked for.</summary>
    /// <remarks>
    /// A worklist rather than a loop over a fixed list, because generating one instantiation may ask
    /// for another — <c>Box&lt;Box&lt;int&gt;&gt;</c> does, and so does anything that returns a
    /// collection of itself.
    /// </remarks>
    public void GenerateInstantiations()
    {
        for (int i = 0; i < _pending.Count; i++)
        {
            PendingInstantiation pending = _pending[i];
            if (_compilation.BodyOf(pending.Generic) is not { } body)
            {
                continue;
            }

            _substitution = pending.Substitution;
            GenerateBody(pending.Instantiated, body);
            _substitution = [];
        }

        _pending.Clear();
    }

    /// <summary>The type this generator sees, with its type parameters replaced.</summary>
    private ASLType Concrete(ASLType type)
        => _substitution.Count == 0 ? type : _types.SubstituteMethod(type, _substitution);

    /// <summary>Whether two types are the same type: written alike and made of the very same declarations (two scripts'
    /// own <c>Point</c>s are written alike and are two types; an array or nullable type may be made twice and is one).</summary>
    private static bool SameType(ASLType a, ASLType b)
    {
        if (ReferenceEquals(a, b)) return true;
        return (a, b) switch
        {
            (AggregateType x, AggregateType y) => ReferenceEquals(x.Definition, y.Definition) && SameTypes(x.TypeArguments, y.TypeArguments),
            // Open (a whole library's bodies generated as written): a parameter is the one of its name
            (TypeParameterType x, TypeParameterType y) => x.Symbol.Name == y.Symbol.Name,
            (ArrayType x, ArrayType y) => x.Rank == y.Rank && SameType(x.Element, y.Element)
                && (x.Items is null ? y.Items is null : y.Items is not null && SameTypes(x.Items, y.Items)),
            (NullableType x, NullableType y) => SameType(x.Element, y.Element),
            (LiteralType x, LiteralType y) => x.Text == y.Text && SameType(x.Base, y.Base),
            (UnionType x, UnionType y) => SameTypes(x.Members, y.Members),
            (RecordType x, RecordType y) => SameType(x.Key, y.Key) && SameType(x.Value, y.Value),
            (PrimitiveType, PrimitiveType) => a.ToString() == b.ToString(),
            _ => false,
        };
    }

    private static bool SameTypes(IReadOnlyList<ASLType> a, IReadOnlyList<ASLType> b)
    {
        if (a.Count != b.Count) return false;
        for (int i = 0; i < a.Count; i++)
        {
            if (!SameType(a[i], b[i])) return false;
        }

        return true;
    }

    /// <summary>The closed form of a constructed generic, made the first time it is asked for.</summary>
    private TypeSymbol? InstantiatedType(ASLType? type)
    {
        if (Concrete(type ?? _types.Error) is not AggregateType aggregate)
        {
            return null;
        }

        TypeSymbol definition = aggregate.Definition;
        if (aggregate.TypeArguments.Count == 0 || definition.IsBuiltIn)
        {
            return definition;
        }

        var arguments = new List<ASLType>(aggregate.TypeArguments.Count);
        var name = new StringBuilder(definition.Name);

        foreach (ASLType argument in aggregate.TypeArguments)
        {
            ASLType concrete = Concrete(argument);
            arguments.Add(concrete);
            name.Append('<').Append(concrete).Append('>');
        }

        // A generic struct among them is laid out with this one, so its type is made too
        foreach (ASLType argument in arguments)
        {
            if (argument is AggregateType { Definition.AggregateKind: AggregateKind.Struct, TypeArguments.Count: > 0 }) InstantiatedType(argument);
        }

        string key = definition.QualifiedName + "|" + name;

        // The very same arguments: another live script's `Point` is written alike and is another type
        if (_compilation.Instantiations.Types.TryGetValue(key, out TypeSymbol? existing)
            && ReferenceEquals(existing.InstantiatedFrom, definition)
            && existing.TypeArguments.Count == arguments.Count
            && existing.TypeArguments.Zip(arguments).All(pair => SameType(pair.First, pair.Second)))
        {
            if (_instantiatedHereSet.Add(existing)) _instantiatedHere.Add(existing);
            return existing;
        }

        var instantiated = new TypeSymbol(name.ToString(), definition.AggregateKind)
        {
            Container = definition.Container,
            Modifiers = definition.Modifiers,
            Span = definition.Span,
            File = definition.File,
            InstantiatedFrom = definition,
            IsShape = definition.IsShape,
            TypeArguments = arguments,
            TypeParameters = definition.TypeParameters,
            ConstructedSelf = _types.Aggregate(definition, arguments),
        };

        // Recorded before the members are shared, because sharing them can reach back here — a field
        // typed as the type that declares it does exactly that.
        _compilation.Instantiations.Types[key] = instantiated;
        if (_instantiatedHereSet.Add(instantiated)) _instantiatedHere.Add(instantiated);

        foreach (Symbol member in definition.Members)
        {
            // Not the storage a static has for other arguments (made later, it joins the generic's members): which of
            // those the generic holds depends on what the process compiled before, and the type is the same whatever
            // that was
            if (member is FieldSymbol field && _compilation.Instantiations.Statics.ContainsValue(field)) continue;
            instantiated.ShareMember(member);
        }

        // The base and the interfaces with the arguments put in, so the chain a layout and a type
        // test walk is the concrete one.
        if (definition.BaseType is { } baseType)
        {
            instantiated.BaseType = _types.Substitute(baseType, arguments);
        }

        instantiated.Interfaces =
            [.. definition.Interfaces.Select(i => _types.Substitute(i, arguments))];

        // Declared in the module, so anything walking a module's types finds it. Its name has angle
        // brackets in it, which no source name does, so nothing can reach it by accident.
        // (Not a library's module shared by every script: that one stays as the library declared it.)
        if (definition.Container is ModuleSymbol module
            && !(_compilation.Library?.Modules.TryGetValue(module.Name, out ModuleSymbol? shared) == true && ReferenceEquals(shared, module)))
        {
            module.Declare(instantiated);
        }

        return instantiated;
    }

    /// <summary>Makes the members of a constructed generic that dispatch can reach by name.</summary>
    /// <remarks>
    /// <para>
    /// Up the chain too: a derived type inherits its base's bodies, and a call through the base names
    /// one of those. Each step carries the arguments with it, and each level's methods are
    /// instantiated against <em>that</em> level's constructed type, because that is the name a call
    /// through it will look for.
    /// </para>
    /// <para>
    /// Only the signatures reached by dispatch sites are instantiated, with the method's own type
    /// arguments from each site. Root methods used by text, equality and ordering are always reachable.
    /// New types and new dispatch sites both revisit the worklist, regardless of which was found first.
    /// </para>
    /// </remarks>
    private void InstantiateMembers(ASLType? type)
    {
        if (type is not AggregateType) return;
        _dispatchTypes.Add(type);
        InstantiateDispatches(type);
    }

    private void InstantiateDispatches(ASLType type)
    {
        var seen = new HashSet<TypeSymbol>();
        for (ASLType? current = type; current is AggregateType level;)
        {
            TypeSymbol definition = level.Definition;
            if (definition.IsBuiltIn || !seen.Add(definition)) return;
            foreach (MethodSymbol method in definition.Members.OfType<MethodSymbol>().ToArray())
            {
                if (method.IsInstantiation || (method.Modifiers & (Modifier.Abstract | Modifier.Extern)) != 0) continue;
                if (method.TypeParameters.Count == 0 && method.Name is "toString" or "equals" or "getHashCode" or "compareTo")
                    Instantiated(method, level, []);
                foreach (var dispatch in _genericDispatches.ToArray())
                {
                    MethodSymbol declared = dispatch.Key;
                    if (method.Name != declared.Name || !Implementations.Writes(method, declared, definition)
                        || method.TypeParameters.Count != declared.TypeParameters.Count) continue;
                    foreach (IReadOnlyList<ASLType> arguments in dispatch.Value.ToArray()) Instantiated(method, level, arguments);
                }
            }
            current = definition.BaseType is { } parent ? _types.Substitute(parent, level.TypeArguments) : null;
        }
    }

    private void GenericDispatch(MethodSymbol method, IReadOnlyList<ASLType> arguments)
    {
        ASLType[] concrete = [.. arguments.Select(Concrete)];
        if (!_genericDispatches.TryGetValue(method, out var known)) _genericDispatches[method] = known = [];
        if (known.Any(a => a.SequenceEqual(concrete))) return;
        known.Add(concrete);
        foreach (ASLType type in _dispatchTypes.ToArray()) InstantiateDispatches(type);
    }

    /// <summary>The instantiated form of a method called on a receiver.</summary>
    /// <param name="method">The method the call named.</param>
    /// <param name="receiver">What it was called through, or the static owner.</param>
    /// <param name="methodArguments">What the call site wrote for the method's own parameters.</param>
    /// <returns>The instantiation, or the method itself when there is nothing to specialise.</returns>
    [return: NotNullIfNotNull(nameof(method))]
    private MethodSymbol? Instantiated(
        MethodSymbol? method, ASLType? receiver, IReadOnlyList<ASLType> methodArguments)
    {
        if (method is null)
        {
            return null;
        }

        // Never instantiate an instantiation. The key below is built from the method's NAME, and an
        // instantiation's name already carries its arguments — so asking again produces a key that
        // has never been seen, which makes a fresh method, which is asked again. That loop allocates
        // one method per round and never ends.
        while (method.InstantiatedFrom is { } generic)
        {
            method = generic;
        }

        // Dispatch needs no body for an abstract declaration, but a generic method's call site keeps
        // its method arguments so the receiver's implementation is instantiated with those too.
        if ((method.Modifiers & Modifier.Extern) != 0
            || ((method.Modifiers & Modifier.Abstract) != 0 || method.Container is TypeSymbol { AggregateKind: AggregateKind.Interface })
                && methodArguments.Count == 0)
        {
            return method;
        }

        // What this call's parameters stand for: the receiver's, then the method's own. Collected in
        // DECLARATION order, because the key is built from them and one that depended on hash order
        // would name the same instantiation differently from one run to the next.
        var ordered = new List<(TypeParameterSymbol Parameter, ASLType Argument)>();

        receiver = Binder.OwnerOfMember(method, Concrete(receiver ?? _types.Error), _types);
        if (receiver is AggregateType aggregate)
        {
            TypeSymbol definition = aggregate.Definition;
            int count = System.Math.Min(definition.TypeParameters.Count, aggregate.TypeArguments.Count);
            for (int i = 0; i < count; i++)
            {
                ordered.Add((definition.TypeParameters[i], Concrete(aggregate.TypeArguments[i])));
            }
        }

        for (int i = 0; i < method.TypeParameters.Count && i < methodArguments.Count; i++)
        {
            if (!methodArguments[i].IsError)
            {
                ordered.Add((method.TypeParameters[i], Concrete(methodArguments[i])));
            }
        }

        if (ordered.Count == 0)
        {
            return method;
        }

        var suffix = new StringBuilder(method.Name);
        foreach ((_, ASLType argument) in ordered)
        {
            suffix.Append('<').Append(argument).Append('>');
        }

        // The arity is part of the key. A property's get and set share a name, and so do an indexer's
        // — so keying by name alone makes the setter reuse the getter's instantiation and call it
        // with one argument too many.
        // And so are the parameter types: `Sum(Func<T, int>)` and `Sum(Func<T, long>)` share both
        string key = $"{method.QualifiedName}|{suffix}|{method.Parameters.Count}|{method.Signature}"
            + (method.IsPropertySet || method.IsIndexerSet ? "=" : string.Empty);

        // Only this very generic's: a script's own generic (its module's) has the same name as another live script's
        // of the same module, and that one's instantiation has no body here
        var substitution = new Dictionary<TypeParameterSymbol, ASLType>();
        foreach ((TypeParameterSymbol parameter, ASLType argument) in ordered)
        {
            substitution[parameter] = argument;
        }

        if (_compilation.Instantiations.Methods.TryGetValue(key, out var made) && ReferenceEquals(made.Generic, method)
            && substitution.All(s => made.Substitution.TryGetValue(s.Key, out ASLType? had) && SameType(had, s.Value)))
        {
            if (_compilation.BodyOf(made.Generic) is not null && _queuedHere.Add(made.Instantiated))
            {
                _pending.Add(new PendingInstantiation(made.Instantiated, made.Generic, made.Substitution));
            }

            return made.Instantiated;
        }

        var instantiated = new MethodSymbol(method.Kind, suffix.ToString())
        {
            Container = method.Container,
            Modifiers = method.Modifiers,
            Span = method.Span,
            File = method.File,
            Attributes = method.Attributes,
            Intrinsic = method.Intrinsic,
            IsInstantiation = true,
            InstantiatedFrom = method,
            TypeArguments = [.. methodArguments.Select(Concrete)],
            IsPropertyGet = method.IsPropertyGet,
            IsPropertySet = method.IsPropertySet,
            IsIndexer = method.IsIndexer,
            IsIndexerSet = method.IsIndexerSet,
            IsCompoundOperator = method.IsCompoundOperator,
            Operator = method.Operator,

            // The generic's OWN parameter and return symbols, not copies. The bound body names those
            // symbols, so a clone would leave every reference to a parameter pointing at something
            // nothing fills. The types still come out concrete, because the generator substitutes
            // whenever it asks for a bytecode type.
            ReturnType = method.ReturnType,
            Parameters = method.Parameters,
            TypeParameters = method.TypeParameters,
            Body = method.Body,
        };

        _compilation.Instantiations.Methods[key] = (instantiated, method, substitution);

        if (method.Container is TypeSymbol)
        {
            // To the type at THESE arguments, which is where a dispatch on an object of that type
            // looks. Not to the generic itself: its members are what every script compiled over the
            // same library binds against, and an instantiation one script made would be an overload
            // the next one's calls find ambiguous.
            if (InstantiatedType(receiver) is { InstantiatedFrom: not null } closed)
            {
                closed.ShareMember(instantiated);
            }
        }

        if (_compilation.BodyOf(method) is not null && _queuedHere.Add(instantiated))
        {
            _pending.Add(new PendingInstantiation(instantiated, method, substitution));
        }

        return instantiated;
    }

    /// <summary>The storage one static field has for one closed type.</summary>
    /// <remarks>
    /// A static belongs to a <b>closed</b> type: <c>Counter&lt;int&gt;</c> and
    /// <c>Counter&lt;string&gt;</c> are two types and count two things, so the storage is per
    /// instantiation exactly as the bodies are. Sharing one slot makes every <c>Counter</c> the same
    /// counter.
    /// </remarks>
    private FieldSymbol? Instantiated(FieldSymbol? field, ASLType? receiver)
    {
        if (field is null || !field.IsStatic || field.Container is not TypeSymbol owner
            || owner.TypeParameters.Count == 0)
        {
            return field;
        }

        var arguments = new List<ASLType>();
        if (Concrete(receiver ?? _types.Error) is AggregateType aggregate)
        {
            arguments.AddRange(aggregate.TypeArguments.Select(Concrete));
        }

        // Written from inside the type's own body, where the receiver is the open type: the arguments
        // are whatever this instantiation is being generated for.
        if (arguments.Count != owner.TypeParameters.Count)
        {
            arguments.Clear();
            foreach (TypeParameterSymbol parameter in owner.TypeParameters)
            {
                if (!_substitution.TryGetValue(parameter, out ASLType? argument))
                {
                    return field;
                }

                arguments.Add(argument);
            }
        }

        // The generic's static initialiser, made for these arguments and run when the module starts: a static of
        // `Box<string>` holds what its declaration says, not its zero
        if (_compilation.StaticInitializerFor(owner) is { } initializer
            && Instantiated(initializer, _types.Aggregate(owner, arguments), []) is { } made
            && !_module.GenericStaticInitializers.Contains(made))
        {
            _module.GenericStaticInitializers.Add(made);
        }

        var suffix = new StringBuilder(field.Name);
        foreach (ASLType argument in arguments)
        {
            suffix.Append('<').Append(argument).Append('>');
        }

        string key = field.QualifiedName + "|" + suffix;
        if (_compilation.Instantiations.Statics.TryGetValue(key, out FieldSymbol? existing))
        {
            return existing;
        }

        var instantiated = new FieldSymbol(suffix.ToString(), Concrete(field.Type))
        {
            Container = owner,
            Modifiers = field.Modifiers,
            Span = field.Span,
            File = field.File,
        };

        owner.Members.Add(instantiated);
        _compilation.Instantiations.Statics[key] = instantiated;
        return instantiated;
    }

    /// <summary>A body still to lower, and what its parameters stand for.</summary>
    /// <param name="Instantiated">The method being made.</param>
    /// <param name="Generic">The one whose body it runs.</param>
    /// <param name="Substitution">What each parameter turns into.</param>
    private readonly record struct PendingInstantiation(
        MethodSymbol Instantiated,
        MethodSymbol Generic,
        Dictionary<TypeParameterSymbol, ASLType> Substitution);
}
