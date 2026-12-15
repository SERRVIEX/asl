use crate::diagnostics::DiagId;
use crate::semantics::binder::{bound, note, Binder};
use crate::semantics::bound_tree::*;
use crate::semantics::r#type::*;
use crate::source::Span;

/// `Record<string, V>` (and `{ [key: string]: V }`), as TypeScript's: a loose object, an `any` when it
/// runs, its fields named when it runs and each a V. Read by a key it gives a V, written it takes one; an object written
/// in place is one when each of its fields is a V, and an `any` (JSON's) is one as it is.
impl Binder {
    // `r[key]`, `r.key`: the field read as a V, or (where it is written) the field as an any, to take one
    pub(crate) fn record_item(&mut self, target: BoundExpression, record: &RecordType, key: BoundExpression, written: bool, span: Span) -> BoundExpression {
        let key_span = if key.span().length() == 0 { span } else { key.span() };
        let named = self.convert(key, &record.key(), key_span);
        if named.is_error() {
            return self.make_error(span);
        }

        let any = self.types.any();
        let target = self.convert(target, &any, span);
        let index = self.any_array(vec![named], span);
        let item: BoundExpression = bound!(BoundDynamicIndex {
            set_target: target,
            set_index: index,
            set_type: any.clone(),
            set_category: ValueCategory::Variable,
            set_span: span,
        })
        .into();

        if written {
            self.record_items.insert(item.clone(), record.value());
            return item;
        }

        if record.value() == any {
            item
        } else {
            self.convert_explicit(item, &record.value(), span)
        }
    }

    // Into a record: an object written in place whose every field is a V (and named by the key), an any, null, the same
    // record, or an object type whose every field is a V. Out of one: an any (what it is held as) and nothing else
    pub(crate) fn convert_record(&mut self, value: BoundExpression, target: &ASLType, span: Span) -> BoundExpression {
        let Some(record) = target.as_record() else {
            if *target == self.types.any() || *target == self.types.object() {
                return bound!(BoundConversion { set_operand: value, set_type: target.clone(), set_span: span }).into();
            }

            if target.as_union().is_some_and(|u| u.members().contains(&value.r#type())) {
                return bound!(BoundConversion { set_operand: value, set_type: target.clone(), set_span: span }).into();
            }

            self.report(DiagId::CannotConvert, span, format!("cannot convert '{}' to '{}'", value.r#type(), target));
            return self.make_error(span);
        };
        let record_type: ASLType = record.clone().into();

        if value.r#type().is_null() || value.r#type() == self.types.any() {
            return bound!(BoundConversion { set_operand: value, set_type: record_type, set_span: span }).into();
        }

        if let BoundExpression::ObjectLiteral(literal) = &value {
            let written = literal.members();
            let mut members: Vec<(String, BoundExpression)> = Vec::with_capacity(written.len());
            for (key, member) in written {
                if !Self::key_fits(&key, &record) {
                    self.report(DiagId::CannotConvert, member.span(), format!("'{}' is not a key of '{}'", key, record_type));
                    return self.make_error(span);
                }

                let member_span = member.span();
                let field = self.convert(member, &record.value(), member_span);
                if field.is_error() {
                    return self.make_error(span);
                }
                members.push((key, field));
            }

            let made: BoundExpression = bound!(BoundObjectLiteral { set_members: members, set_type: literal.r#type(), set_span: literal.span() }).into();
            let any = self.types.any();
            let loose = self.convert(made, &any, span);
            return if loose.is_error() { loose } else { bound!(BoundConversion { set_operand: loose, set_type: record_type, set_span: span }).into() };
        }

        // An object of an object type, every field of it a V
        if let (Some(_), Some(shaped)) = (Self::shape_of(&value.r#type()), value.r#type().as_aggregate()) {
            let shaped_type: ASLType = shaped.clone().into();
            for field in shaped.definition().members().iter().filter_map(|m| m.as_field().cloned()).filter(|f| !f.is_static()) {
                let r#type = self.substituted(&field.r#type(), Some(&shaped_type));
                if !Self::key_fits(field.name(), &record) || !self.type_fits(&r#type, &record.value()) {
                    self.report(DiagId::CannotConvert, span, format!("'{}' is not a '{}': its '{}' is a '{}'", value.r#type(), record_type, field.name(), r#type));
                    return self.make_error(span);
                }
            }

            let any = self.types.any();
            let operand = self.convert(value, &any, span);
            return bound!(BoundConversion { set_operand: operand, set_type: record_type, set_span: span }).into();
        }

        self.report(DiagId::CannotConvert, span, format!("cannot convert '{}' to '{}'", value.r#type(), record_type))
            .push(note(format!("an object written in place is one, each field of it a {}; so is an any", record.value())));
        self.make_error(span)
    }

    // Whether a field of that name may be in the record: any, keyed by string; one of the texts, keyed by a union of them
    pub(crate) fn key_fits(key: &str, record: &RecordType) -> bool {
        let keyed = record.key();
        if keyed.as_literal().is_none() && keyed.as_union().is_none() {
            return true;
        }

        let members = match keyed.as_union() {
            Some(union) => union.members().to_vec(),
            None => vec![keyed.clone()],
        };
        members.iter().any(|m| m.as_literal().is_some_and(|l| matches!(l.value(), LiteralValue::String(text) if text == key)))
    }
}
