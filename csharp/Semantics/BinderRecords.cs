using System.Collections.Generic;
using System.Linq;

namespace ASL.Semantics;


/// <summary>
/// <c>Record&lt;string, V&gt;</c> (and <c>{ [key: string]: V }</c>), as TypeScript's: a loose object, an <c>any</c> when it
/// runs, its fields named when it runs and each a V. Read by a key it gives a V, written it takes one; an object written
/// in place is one when each of its fields is a V, and an <c>any</c> (JSON's) is one as it is.
/// </summary>
public sealed partial class Binder
{
    // The fields of records being written (`counts[k] = n`), each with what the record holds
    private readonly Dictionary<BoundExpression, ASLType> _recordItems = new(ReferenceEqualityComparer.Instance);

    // `r[key]`, `r.key`: the field read as a V, or (where it is written) the field as an any, to take one
    private BoundExpression RecordItem(BoundExpression target, RecordType record, BoundExpression key, bool written, Span span)
    {
        BoundExpression named = Convert(key, record.Key, key.Span.Length == 0 ? span : key.Span);
        if (named.IsError) return MakeError(span);

        var item = new BoundDynamicIndex
        {
            Target = Convert(target, _types.Any, span),
            Index = AnyArray([named], span),
            Type = _types.Any,
            Category = ValueCategory.Variable,
            Span = span,
        };

        if (written)
        {
            _recordItems[item] = record.Value;
            return item;
        }

        return ReferenceEquals(record.Value, _types.Any) ? item : ConvertExplicit(item, record.Value, span);
    }

    // Into a record: an object written in place whose every field is a V (and named by the key), an any, null, the same
    // record, or an object type whose every field is a V. Out of one: an any (what it is held as) and nothing else
    private BoundExpression ConvertRecord(BoundExpression value, ASLType target, Span span)
    {
        if (target is not RecordType record)
        {
            if (ReferenceEquals(target, _types.Any) || ReferenceEquals(target, _types.Object))
            {
                return new BoundConversion { Operand = value, Type = target, Span = span };
            }

            if (target is UnionType union && union.Members.Contains(value.Type))
            {
                return new BoundConversion { Operand = value, Type = target, Span = span };
            }

            Report(DiagId.CannotConvert, span, $"cannot convert '{value.Type}' to '{target}'");
            return MakeError(span);
        }

        if (value.Type.IsNull || ReferenceEquals(value.Type, _types.Any))
        {
            return new BoundConversion { Operand = value, Type = record, Span = span };
        }

        if (value is BoundObjectLiteral literal)
        {
            var members = new List<(string Key, BoundExpression Value)>(literal.Members.Count);
            foreach ((string key, BoundExpression member) in literal.Members)
            {
                if (!KeyFits(key, record))
                {
                    Report(DiagId.CannotConvert, member.Span, $"'{key}' is not a key of '{record}'");
                    return MakeError(span);
                }

                BoundExpression field = Convert(member, record.Value, member.Span);
                if (field.IsError) return MakeError(span);
                members.Add((key, field));
            }

            var made = new BoundObjectLiteral { Members = members, Type = literal.Type, Span = literal.Span };
            BoundExpression loose = Convert(made, _types.Any, span);
            return loose.IsError ? loose : new BoundConversion { Operand = loose, Type = record, Span = span };
        }

        // An object of an object type, every field of it a V
        if (ShapeOf(value.Type) is not null && value.Type is AggregateType shaped)
        {
            foreach (FieldSymbol field in shaped.Definition.Members.OfType<FieldSymbol>().Where(f => !f.IsStatic))
            {
                ASLType type = Substituted(field.Type, shaped);
                if (!KeyFits(field.Name, record) || !TypeFits(type, record.Value))
                {
                    Report(DiagId.CannotConvert, span, $"'{value.Type}' is not a '{record}': its '{field.Name}' is a '{type}'");
                    return MakeError(span);
                }
            }

            return new BoundConversion { Operand = Convert(value, _types.Any, span), Type = record, Span = span };
        }

        Report(DiagId.CannotConvert, span, $"cannot convert '{value.Type}' to '{record}'")
            .Add(new Note(default, "an object written in place is one, each field of it a " + record.Value + "; so is an any"));
        return MakeError(span);
    }

    // Whether a field of that name may be in the record: any, keyed by string; one of the texts, keyed by a union of them
    private static bool KeyFits(string key, RecordType record)
        => record.Key is not (LiteralType or UnionType)
           || (record.Key is UnionType union ? union.Members : [record.Key]).Any(m => m is LiteralType { Value: string text } && text == key);
}
