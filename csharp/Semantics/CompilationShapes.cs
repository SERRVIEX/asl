#nullable enable
using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;

using ASL.Syntax;

/// <summary>
/// Object types made of others, as TypeScript's: <c>A &amp; B</c> (every field of both), and its utility types
/// <c>Omit&lt;T, K&gt;</c>, <c>Pick&lt;T, K&gt;</c>, <c>Partial&lt;T&gt;</c>, <c>Required&lt;T&gt;</c>. A shape written with them
/// (<c>type PressableProps = Omit&lt;ViewProps, "style"&gt; &amp; { ... }</c>) has their fields as its own, each still
/// leading to where it was written.
/// </summary>
public sealed partial class Compilation
{
    // The shapes whose members are declared, and those whose included fields are being gathered (a shape that includes
    // itself, through others or not, is reported rather than read half made)
    private readonly HashSet<TypeSymbol> _membersDeclared = [];
    private readonly HashSet<TypeSymbol> _including = [];

    /// <summary>The fields of an object type, or null when it is none (a class, a number...).</summary>
    internal List<ShapeField>? ShapeFields(ASLType type)
    {
        if (type is not AggregateType { Definition: { IsShape: true } shape } aggregate)
        {
            return null;
        }

        if (_typeFiles.TryGetValue(shape, out ParsedFile file))
        {
            if (_including.Contains(shape))
            {
                Diagnostics.Error(DiagId.UnresolvedName, shape.Span, $"'{shape.Name}' is made of itself", shape.File);
                return [];
            }

            DeclareMembers(shape, file);
        }

        var fields = new List<ShapeField>();
        foreach (FieldSymbol field in shape.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic))
        {
            ASLType held = aggregate.IsGenericInstance ? Types.Substitute(field.Type, aggregate.TypeArguments) : field.Type;
            fields.Add(new ShapeField(field.Name, field.IsOptional ? Written(held) : held, field.IsOptional, field));
        }

        return fields;
    }

    /// <summary>The fields a type written with <c>&amp;</c> brings (an object type, an <c>Omit</c>, a <c>Pick</c>...), or null when it is no object type.</summary>
    internal List<ShapeField>? FieldsOf(TypeSyntax syntax, TypeScope scope)
    {
        switch (syntax)
        {
            case IntersectionTypeSyntax both:
                return Intersect(both.Members.Select(m => (FieldsOf(m, scope), m.Span)), scope.File);

            case NamedTypeSyntax { Segments: [{ Name: var name, TypeArguments: var arguments }] } when scope.IsUtilityType(syntax):
            {
                List<ShapeField>? of = FieldsOf(arguments[0], scope);
                if (of is null)
                {
                    Diagnostics.Error(DiagId.CannotConvert, arguments[0].Span, $"{name} takes an object type, and '{scope.ResolveType(arguments[0])}' is none", scope.File);
                    return [];
                }

                switch (name)
                {
                    case "Partial": return [.. of.Select(f => f with { Optional = true })];
                    case "Required": return [.. of.Select(f => f with { Optional = false })];
                }

                // A key Pick names is one of the type's (TypeScript's `K extends keyof T`); Omit's may be any
                // (`K extends keyof any`)
                HashSet<string> keys = KeysOf(arguments[1], scope);
                foreach (string key in keys.Where(k => name == "Pick" && !of.Any(f => f.Name == k)))
                {
                    Diagnostics.Error(DiagId.UnknownMember, arguments[1].Span, $"'{scope.ResolveType(arguments[0])}' has no field '{key}'", scope.File);
                }

                return [.. of.Where(f => keys.Contains(f.Name) == (name == "Pick"))];
            }

            case ObjectTypeSyntax written:
                return [.. written.Fields.Select(f => new ShapeField(f.Name, scope.ResolveType(f.Type), f.Optional, null))];

            default:
                return ShapeFields(scope.ResolveType(syntax));
        }
    }

    /// <summary>The object type an <c>A &amp; B</c>, an <c>Omit</c>... written where a type goes is.</summary>
    internal ASLType ObjectTypeOf(TypeSyntax syntax, TypeScope scope, TypeSymbol? container)
    {
        List<ShapeField>? fields = FieldsOf(syntax, scope);
        if (fields is null)
        {
            Diagnostics.Error(DiagId.CannotConvert, syntax.Span, "'&' joins object types", scope.File);
            return Types.Error;
        }

        return Types.Aggregate(ObjectType([.. fields.Select(f => (f.Name, f.Optional, f.Type))], container, scope.File));
    }

    // An optional field's type as written: `level?: int` is held as an `int?`, written as an `int`
    private static ASLType Written(ASLType held) => held is NullableType { Element: { IsValueType: true } element } ? element : held;

    // The names a key type gives: "style", or "style" | "children"
    private HashSet<string> KeysOf(TypeSyntax syntax, TypeScope scope)
    {
        var keys = new HashSet<string>(System.StringComparer.Ordinal);
        void Take(ASLType type)
        {
            switch (type)
            {
                case LiteralType { Value: string key }: keys.Add(key); break;
                case UnionType union: foreach (ASLType member in union.Members) Take(member); break;
                default:
                    if (!type.IsError) Diagnostics.Error(DiagId.CannotConvert, syntax.Span, $"a field's name is a string (\"style\", \"a\" | \"b\"), and '{type}' is none", scope.File);
                    break;
            }
        }

        Take(scope.ResolveType(syntax));
        return keys;
    }

    // Every field of each, as TypeScript's intersection: one in both is in it once, needed if either needs it, of the
    // narrower type when one type goes into the other (TypeScript's would be `never` where neither does: here an error)
    private List<ShapeField>? Intersect(IEnumerable<(List<ShapeField>? Fields, Span Span)> parts, SourceFile? file)
    {
        var merged = new List<ShapeField>();
        var conversions = new Conversions(Types);
        foreach ((List<ShapeField>? fields, Span span) in parts)
        {
            if (fields is null)
            {
                Diagnostics.Error(DiagId.CannotConvert, span, "'&' joins object types", file);
                return null;
            }

            foreach (ShapeField field in fields)
            {
                int at = merged.FindIndex(f => f.Name == field.Name);
                if (at < 0)
                {
                    merged.Add(field);
                    continue;
                }

                ShapeField known = merged[at];
                ASLType type = known.Type;
                if (!SameType(known.Type, field.Type))
                {
                    if (conversions.HasImplicit(field.Type, known.Type)) type = field.Type;
                    else if (!conversions.HasImplicit(known.Type, field.Type))
                    {
                        Diagnostics.Error(DiagId.CannotConvert, span,
                            $"'{field.Name}' is '{known.Type}' in one and '{field.Type}' in the other: nothing is both (Omit it from one)", file);
                        continue;
                    }
                }

                merged[at] = known with { Type = type, Optional = known.Optional && field.Optional };
            }
        }

        return merged;
    }

    private static bool SameType(ASLType a, ASLType b) => ReferenceEquals(a, b) || a.Equals(b) || a.ToString() == b.ToString();

    // A shape written with others: their fields, after its own (the same field in both is TypeScript's intersection of the two)
    private void IncludeFields(TypeSymbol type, TypeDeclaration declaration, TypeScope scope)
    {
        _including.Add(type);
        List<ShapeField> own = [.. type.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic)
            .Select(f => new ShapeField(f.Name, f.IsOptional ? Written(f.Type) : f.Type, f.IsOptional, f))];
        List<ShapeField>? all = Intersect(
            [(own, declaration.NameSpan), .. declaration.Includes.Select(i => (FieldsOf(i, scope), i.Span))], scope.File);
        _including.Remove(type);
        if (all is null)
        {
            return;
        }

        type.Members.RemoveAll(m => m is FieldSymbol { IsStatic: false });
        foreach (ShapeField field in all)
        {
            ASLType held = field.Optional && !field.Type.IsError ? Types.Nullable(field.Type) : field.Type;
            type.Members.Add(new FieldSymbol(field.Name, held)
            {
                Container = type,
                Span = field.From?.Span ?? declaration.NameSpan,
                File = field.From?.File ?? scope.File,
                Modifiers = Modifier.Public,
                IsOptional = field.Optional,
            });
        }
    }

    /// <summary>One field of an object type: its type as written (an optional one not made nullable), and where it came from.</summary>
    internal readonly record struct ShapeField(string Name, ASLType Type, bool Optional, FieldSymbol? From);
}
