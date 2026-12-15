#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Lexing;
using ASL.Syntax;

/// <summary>Finding members, deciding who may name them, and reading them through a receiver.</summary>
public sealed partial class Binder
{
    /// <summary>Every member of this name reachable on a type.</summary>
    /// <param name="type">The receiver's type.</param>
    /// <param name="name">The member's name.</param>
    /// <returns>The candidates, most derived first.</returns>
    /// <remarks>
    /// <para>
    /// A method already found on a more derived type <b>hides</b> the one it overrides. Both are in
    /// the chain and both have the same signature, so without that every call to an overridden method
    /// would be ambiguous between the override and the thing it overrode — which is not a choice, it
    /// is the same method twice. A base member of a <em>different</em> signature is still a candidate:
    /// an overload set spans the chain, and a derived method that does not match must not hide a base
    /// one that does.
    /// </para>
    /// <para>
    /// The four members of the root are reachable from everything, including the types with no base
    /// to inherit them through — a struct is a value, an enum is a number, and <c>any</c> itself is a
    /// primitive. Looked at last, so a type declaring its own <c>ToString</c> wins.
    /// </para>
    /// </remarks>
    public IReadOnlyList<Symbol> LookupMembers(ASLType? type, string name)
    {
        var found = new List<Symbol>();
        Collect(type, name, found);

        if (found.Count == 0 && type is not null && !type.IsVoid && !type.IsError)
        {
            AddRoot(name, found);
        }

        return found;
    }

    /// <summary>Finds an operator a type declares.</summary>
    /// <param name="type">The type.</param>
    /// <param name="op">Which operator.</param>
    /// <param name="arity">How many operands.</param>
    /// <returns>The operator, or null.</returns>
    public static MethodSymbol? FindOperator(ASLType? type, TokenKind op, int arity)
    {
        if (type is not AggregateType aggregate)
        {
            return null;
        }

        foreach (Symbol member in aggregate.Definition.Members)
        {
            if (member is MethodSymbol { Kind: SymbolKind.Operator, IsCompoundOperator: false } candidate
                && candidate.Operator == op
                && candidate.Parameters.Count == arity)
            {
                return candidate;
            }
        }

        return null;
    }

    /// <summary>Whether the code being bound may name a member.</summary>
    /// <param name="member">The member.</param>
    /// <returns>Whether it is in reach.</returns>
    /// <remarks>
    /// <c>private</c> reaches across a nesting boundary, which is what lets a nested helper touch the
    /// state of the type that declares it. A modifier the compiler does not check is a comment.
    /// </remarks>
    public bool IsAccessible(Symbol? member)
    {
        if (member is null)
        {
            return true;
        }

        if ((member.Modifiers & Modifier.Public) != 0)
        {
            return true;
        }

        // Not a member of a type — a local, a parameter, a top-level type. Nothing to be private to.
        if (OwnerOf(member) is not { } owner)
        {
            return true;
        }

        // A module's own function or field: private to the module, internal to its family
        if (Compilation.IsLooseHolder(owner))
        {
            string theirs = ModuleOf(owner)?.QualifiedName ?? string.Empty;
            string ours = _type is null ? string.Empty : ModuleOf(_type)?.QualifiedName ?? string.Empty;
            if ((member.Modifiers & Modifier.Internal) != 0)
            {
                return string.Equals(Root(theirs), Root(ours), StringComparison.Ordinal);
            }

            return string.Equals(theirs, ours, StringComparison.Ordinal);
        }

        if ((member.Modifiers & Modifier.Private) != 0)
        {
            return WithinType(_type, owner);
        }

        if ((member.Modifiers & Modifier.Protected) != 0)
        {
            return WithinType(_type, owner) || DerivesFromType(_type, owner);
        }

        if ((member.Modifiers & Modifier.Internal) != 0)
        {
            return _type is not null && ReferenceEquals(ModuleOf(_type), ModuleOf(owner));
        }

        // No access modifier at all: a generated member, which the language never names.
        return true;
    }

    /// <summary>Reports when a member is out of reach.</summary>
    /// <param name="member">The member.</param>
    /// <param name="span">Where it was named.</param>
    /// <returns>Whether the access was allowed.</returns>
    public bool CheckAccessible(Symbol? member, Span span)
    {
        if (IsAccessible(member) || member is null)
        {
            return true;
        }

        string access = (member.Modifiers & Modifier.Private) != 0 ? "private"
            : (member.Modifiers & Modifier.Protected) != 0 ? "protected"
            : "internal";

        if (OwnerOf(member) is { } holder && Compilation.IsLooseHolder(holder))
        {
            Report(
                DiagId.Inaccessible,
                span,
                $"'{member.Name}' is {access} in module '{ModuleOf(holder)?.QualifiedName}'")
                .Add(new Note(default, access == "private"
                    ? "only that module's files can name it; make it 'public' to import it"
                    : "only its module's family can name it; make it 'public' to import it"));
            return false;
        }

        Report(
            DiagId.Inaccessible,
            span,
            $"'{member.Name}' is {access} in '{OwnerOf(member)?.Name}'")
            .Add(new Note(default, "only code inside that type can name it"));
        return false;
    }

    /// <summary>A member's declared type as seen through a particular receiver.</summary>
    /// <param name="memberType">What the member was declared as.</param>
    /// <param name="receiver">The receiver's type.</param>
    /// <returns><c>T</c> becomes <c>int</c> when the receiver is <c>Box&lt;int&gt;</c>.</returns>
    public ASLType Substituted(ASLType memberType, ASLType? receiver)
        => receiver is AggregateType { TypeArguments.Count: > 0 } aggregate
            ? _types.Substitute(memberType, aggregate.TypeArguments)
            : memberType;

    /// <summary>The form a member's declaring type takes when reached through a receiver.</summary>
    /// <param name="member">The member.</param>
    /// <param name="receiver">What it was reached through.</param>
    /// <returns>The declaring type, with the receiver's arguments carried down to it.</returns>
    /// <remarks>
    /// Walking to a base loses the arguments unless they are carried at each step, and a member typed
    /// <c>T</c> then means nothing: that <c>T</c> belongs to the base's parameter list, and only the
    /// derived type knows what was put there.
    /// </remarks>
    public ASLType? OwnerOfMember(Symbol member, ASLType? receiver)
        => OwnerOfMember(member, receiver, _types);

    internal static ASLType? OwnerOfMember(Symbol member, ASLType? receiver, TypeSystem types)
    {
        if (member.Container is not TypeSymbol declaring)
        {
            return receiver;
        }
        if (receiver is AggregateType owner && ReferenceEquals(owner.Definition, declaring)) return receiver;

        // A cyclic base is reported and left in place, so the visited set is what makes this
        // terminate rather than hang. The breadth of a hierarchy is small enough for a list.
        var pending = new Queue<ASLType?>();
        var seen = new HashSet<TypeSymbol>();
        pending.Enqueue(receiver);

        var constrained = new HashSet<TypeParameterSymbol>();
        while (pending.Count > 0)
        {
            ASLType? next = pending.Dequeue();

            // A type parameter's members are its constraints': `T extends IEquatable<T>` has `equals(other: T)`
            if (next is TypeParameterType { Symbol: var parameter } && constrained.Add(parameter))
            {
                if (parameter.BaseConstraint is { } baseConstraint)
                {
                    pending.Enqueue(baseConstraint);
                }

                foreach (ASLType face in parameter.InterfaceConstraints)
                {
                    pending.Enqueue(face);
                }

                continue;
            }

            if (next is not AggregateType aggregate)
            {
                continue;
            }

            TypeSymbol definition = aggregate.Definition;
            if (ReferenceEquals(definition, declaring))
            {
                return aggregate;
            }

            if (!seen.Add(definition))
            {
                continue;
            }

            if (definition.BaseType is { } baseType)
            {
                pending.Enqueue(types.Substitute(baseType, aggregate.TypeArguments));
            }

            foreach (ASLType implemented in definition.Interfaces)
            {
                pending.Enqueue(types.Substitute(implemented, aggregate.TypeArguments));
            }
        }

        return receiver;
    }

    // A module's first segment: Game for Game.Shop
    private static string Root(string module)
    {
        int dot = module.IndexOf('.', StringComparison.Ordinal);
        return dot < 0 ? module : module[..dot];
    }

    /// <summary>A base or interface written in terms of the arguments a type was given.</summary>
    private ASLType Through(ASLType declared, AggregateType aggregate)
        => aggregate.TypeArguments.Count == 0
            ? declared
            : _types.Substitute(declared, aggregate.TypeArguments);

    private static TypeSymbol? OwnerOf(Symbol member) => member.Container as TypeSymbol;

    private static bool WithinType(TypeSymbol? inner, TypeSymbol outer)
    {
        for (Symbol? current = inner; current is TypeSymbol; current = current.Container)
        {
            if (ReferenceEquals(current, outer))
            {
                return true;
            }
        }

        return false;
    }

    private static bool DerivesFromType(TypeSymbol? derived, TypeSymbol baseType)
    {
        for (TypeSymbol? current = derived; current is not null; current = current.BaseSymbol)
        {
            if (ReferenceEquals(current, baseType))
            {
                return true;
            }
        }

        return false;
    }

    private static Symbol? ModuleOf(Symbol symbol)
    {
        for (Symbol? current = symbol; current is not null; current = current.Container)
        {
            if (current is ModuleSymbol)
            {
                return current;
            }
        }

        return null;
    }

    private static IEnumerable<Symbol> Declared(TypeSymbol type, string name)
        => type.Members.Where(m => string.Equals(m.Name, name, StringComparison.Ordinal));

    private void AddRoot(string name, List<Symbol> into)
    {
        if (_compilation.BuiltInTypes.TryGetValue(Builtins.RootName, out TypeSymbol? root))
        {
            into.AddRange(Declared(root, name));
        }
    }

    private void Collect(ASLType? type, string name, List<Symbol> found)
    {
        switch (type)
        {
            case null:
                return;

            // A constrained type parameter carries its constraints' members. `T implements IShaped`
            // says every T has `Sides()`, and a body that could not call it would make the constraint
            // decorative — the whole point of writing one is to use what it promises.
            case TypeParameterType parameter:
                if (parameter.Symbol.BaseConstraint is { } constraint)
                {
                    Collect(constraint, name, found);
                }

                foreach (ASLType implemented in parameter.Symbol.InterfaceConstraints)
                {
                    Collect(implemented, name, found);
                }

                return;

            // `string` is the keyword; `String` is the class its members live on. One type either way, so a
            // member is found whichever spelling was written.
            case { Kind: TypeKind.String }:
                {
                    string owner = Builtins.StringName;
                    if (_compilation.BuiltInTypes.TryGetValue(owner, out TypeSymbol? definition))
                    {
                        found.AddRange(Declared(definition, name));
                    }

                    return;
                }

            case not AggregateType:
                return;
        }

        for (ASLType? current = type; current is AggregateType aggregate;)
        {
            TypeSymbol definition = aggregate.Definition;

            foreach (Symbol member in Declared(definition, name))
            {
                if (!Hidden(member, found))
                {
                    found.Add(member);
                }
            }

            CollectInterfaces(aggregate, name, found);
            current = definition.BaseType is { } baseType ? Through(baseType, aggregate) : null;
        }
    }

    /// <summary>
    /// Every interface in reach, not only the ones named directly.
    /// </summary>
    /// <remarks>
    /// <c>IReadOnlyList&lt;T&gt; extends IReadOnlyCollection&lt;T&gt; extends Iterable&lt;T&gt;</c>
    /// means a list has <c>GetIterator</c>, and stopping at the first level says it does not.
    /// </remarks>
    private void CollectInterfaces(AggregateType aggregate, string name, List<Symbol> found)
    {
        var pending = new Stack<ASLType>();
        var seen = new HashSet<TypeSymbol>();

        foreach (ASLType implemented in aggregate.Definition.Interfaces)
        {
            pending.Push(Through(implemented, aggregate));
        }

        while (pending.Count > 0)
        {
            if (pending.Pop() is not AggregateType level || !seen.Add(level.Definition))
            {
                continue;
            }

            foreach (Symbol member in Declared(level.Definition, name))
            {
                if (!Hidden(member, found))
                {
                    found.Add(member);
                }
            }

            foreach (ASLType baseInterface in level.Definition.Interfaces)
            {
                pending.Push(Through(baseInterface, level));
            }
        }
    }

    private static bool Hidden(Symbol member, List<Symbol> found)
    {
        if (member is not MethodSymbol method)
        {
            // A field of the same name shadows rather than overloads, so the first one found — the
            // most derived — is the only one.
            return found.Count > 0;
        }

        foreach (Symbol existing in found)
        {
            if (existing is MethodSymbol other
                && other.Kind == method.Kind
                && string.Equals(other.Signature, method.Signature, StringComparison.Ordinal))
            {
                return true;
            }
        }

        return false;
    }
}
