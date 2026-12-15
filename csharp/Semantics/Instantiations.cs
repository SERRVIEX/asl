#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

/// <summary>Every generic instantiation made so far, shared by everything compiled over one library.</summary>
/// <remarks>
/// <c>List&lt;int&gt;</c> is one type however many scripts use it: made once, its methods added to the
/// generic's members once. Kept per generator, every script compiled over a shared library would add
/// its own copy to the library's symbols, and they would pile up for as long as the library lives.
/// </remarks>
public sealed class Instantiations
{
    /// <summary>The instantiated methods, by key: each with the generic it was made from and what its
    /// parameters stand for, which is what a script generating its body needs.</summary>
    public Dictionary<string, (MethodSymbol Instantiated, MethodSymbol Generic, Dictionary<TypeParameterSymbol, ASLType> Substitution)> Methods { get; }
        = new(StringComparer.Ordinal);

    /// <summary>The instantiated types, by key.</summary>
    public Dictionary<string, TypeSymbol> Types { get; } = new(StringComparer.Ordinal);

    /// <summary>The instantiated static fields, by key.</summary>
    public Dictionary<string, FieldSymbol> Statics { get; } = new(StringComparer.Ordinal);

    /// <summary>Forgets every instantiation made of a script's classes, once the script is gone.</summary>
    /// <param name="owned">The script's classes.</param>
    public void Forget(Owned owned)
    {
        ArgumentNullException.ThrowIfNull(owned);
        foreach (string key in Methods.Where(e => e.Value.Generic.Container is TypeSymbol owner && owned.Owns(owner)
                || (e.Value.Instantiated.Container is TypeSymbol closed && owned.Owns(closed))
                || e.Value.Substitution.Values.Any(owned.Mentions)).Select(e => e.Key).ToList())
        {
            Methods.Remove(key);
        }

        foreach (string key in Types.Where(e => owned.Owns(e.Value)).Select(e => e.Key).ToList())
        {
            Types.Remove(key);
        }

        foreach (string key in Statics.Where(e => (e.Value.Container is TypeSymbol owner && owned.Owns(owner))
                || owned.Mentions(e.Value.Type)).Select(e => e.Key).ToList())
        {
            // Off the generic's members too: a library generic would otherwise keep every gone script's storage
            if (Statics[key].Container is TypeSymbol generic)
            {
                generic.Members.Remove(Statics[key]);
            }

            Statics.Remove(key);
        }
    }
}
