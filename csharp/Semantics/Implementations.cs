namespace ASL.Semantics;

using System;
using System.Collections.Generic;

/// <summary>
/// Which method of a type a virtual or interface method runs as: the same name and signature, or a generic
/// interface's method written with the arguments the type gave it (`same(string, string)` writes `ICmp&lt;T&gt;.same(T, T)`
/// in a class that implements `ICmp&lt;string&gt;`).
/// </summary>
public static class Implementations
{
    private const int MaxDepth = 16;

    /// <summary>Whether a method of a type writes a declared one.</summary>
    /// <param name="candidate">The type's method (its definition's, for a generic type).</param>
    /// <param name="declared">The virtual or interface method (its definition).</param>
    /// <param name="owner">The type the candidate is declared in (its definition).</param>
    /// <returns>Whether a call to the declared method runs the candidate on the owner's objects.</returns>
    public static bool Writes(MethodSymbol candidate, MethodSymbol declared, TypeSymbol owner)
    {
        if (string.Equals(candidate.Signature, declared.Signature, StringComparison.Ordinal))
        {
            return true;
        }

        if (candidate.IsStatic || candidate.Parameters.Count != declared.Parameters.Count
            || !string.Equals(candidate.Name, declared.Name, StringComparison.Ordinal)
            || declared.Container is not TypeSymbol { AggregateKind: AggregateKind.Interface } face
            || InterfaceArguments(owner, face, 0) is not { } arguments)
        {
            return false;
        }

        for (int i = 0; i < declared.Parameters.Count; i++)
        {
            string expected = ArgumentFor(declared.Parameters[i].Type, arguments).ToString();
            if (!string.Equals(expected, candidate.Parameters[i].Type.ToString(), StringComparison.Ordinal))
            {
                return false;
            }
        }

        return true;
    }

    // The arguments a type gives an interface it implements (directly, or through the interfaces it names), in the
    // type's own terms; null when it does not implement it
    private static IReadOnlyList<ASLType>? InterfaceArguments(TypeSymbol type, TypeSymbol face, int depth)
    {
        if (depth > MaxDepth)
        {
            return null;
        }

        foreach (ASLType named in type.Interfaces)
        {
            if (named is not AggregateType aggregate)
            {
                continue;
            }

            if (aggregate.Definition == face)
            {
                return aggregate.TypeArguments;
            }

            if (InterfaceArguments(aggregate.Definition, face, depth + 1) is { } inner)
            {
                var mapped = new ASLType[inner.Count];
                for (int i = 0; i < inner.Count; i++)
                {
                    mapped[i] = ArgumentFor(inner[i], aggregate.TypeArguments);
                }

                return mapped;
            }
        }

        return null;
    }

    // A type parameter of an interface read as the argument it was given (any other type as it is)
    private static ASLType ArgumentFor(ASLType type, IReadOnlyList<ASLType> arguments) => type switch
    {
        TypeParameterType { Symbol.Container: not MethodSymbol } parameter
            when parameter.Symbol.Ordinal >= 0 && parameter.Symbol.Ordinal < arguments.Count => arguments[parameter.Symbol.Ordinal],
        _ => type,
    };
}
