#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

/// <summary>The classes one script declared, and whether a type is made of any of them.</summary>
/// <remarks>
/// Compiled over a shared library, a script leaves its classes in tables that outlive it: the type
/// system's interned <c>List&lt;Item&gt;</c>, the instantiations made for it, the runtime's type ids.
/// When it is gone, everything that mentions one of its classes is forgotten, so reloading a script
/// again and again does not keep every earlier copy of it.
/// </remarks>
public sealed class Owned(IEnumerable<TypeSymbol> types)
{
    private readonly HashSet<TypeSymbol> _types = [.. types];

    /// <summary>Whether nothing was declared.</summary>
    public bool IsEmpty => _types.Count == 0;

    /// <summary>Whether a class is one of these, or an instantiation of one, or made with one.</summary>
    public bool Owns(TypeSymbol type)
        => _types.Contains(type.InstantiatedFrom ?? type) || type.TypeArguments.Any(Mentions);

    /// <summary>Whether a type is, or is made of, one of these classes.</summary>
    public bool Mentions(ASLType? type) => type switch
    {
        null => false,
        AggregateType aggregate => Owns(aggregate.Definition) || aggregate.TypeArguments.Any(Mentions),
        ArrayType array => Mentions(array.Element) || (array.Items?.Any(Mentions) ?? false),
        NullableType nullable => Mentions(nullable.Element),
        UnionType union => union.Members.Any(Mentions),
        RecordType record => Mentions(record.Key) || Mentions(record.Value),
        TypeParameterType parameter => parameter.Symbol.Container switch
        {
            TypeSymbol owner => Owns(owner),
            MethodSymbol { Container: TypeSymbol owner } => Owns(owner),
            _ => false,
        },
        _ => false,
    };
}
