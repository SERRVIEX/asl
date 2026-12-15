//! The second part of [`Compilation`], whose fields
//! (`members_declared`, `including`) are in `compilation.rs` with the rest.

use std::rc::Rc;

use crate::diagnostics::DiagId;
use crate::semantics::compilation::Compilation;
use crate::semantics::conversion::Conversions;
use crate::semantics::r#type::ASLType;
use crate::semantics::symbol::{FieldSymbol, Symbol, TypeSymbol};
use crate::semantics::type_scope::TypeScope;
use crate::source::{SourceFile, Span};
use crate::syntax::declarations::TypeDeclaration;
use crate::syntax::node::{Modifier, TypeSyntax};

/// One field of an object type: its type as written (an optional one not made nullable), and where it came from.
#[derive(Clone, Debug)]
pub(crate) struct ShapeField {
    pub name: String,
    pub r#type: ASLType,
    pub optional: bool,
    pub from: Option<FieldSymbol>,
}

impl ShapeField {
    /// One field of an object type.
    pub fn new(name: impl Into<String>, r#type: ASLType, optional: bool, from: Option<FieldSymbol>) -> ShapeField {
        ShapeField { name: name.into(), r#type, optional, from }
    }
}

/// Object types made of others, as TypeScript's: `A & B` (every field of both), and its utility types
/// `Omit<T, K>`, `Pick<T, K>`, `Partial<T>`, `Required<T>`. A shape written with them
/// (`type PressableProps = Omit<ViewProps, "style"> & { ... }`) has their fields as its own, each still
/// leading to where it was written.
impl Compilation {
    /// The fields of an object type, or null when it is none (a class, a number...).
    pub(crate) fn shape_fields(&self, r#type: &ASLType) -> Option<Vec<ShapeField>> {
        let aggregate = r#type.as_aggregate()?;
        let shape = aggregate.definition();
        if !shape.is_shape() {
            return None;
        }

        let file = self.type_files.borrow().get(&shape).cloned();
        if let Some(file) = file {
            if self.including.borrow().contains(&shape) {
                self.diagnostics_mut().error(
                    DiagId::UnresolvedName,
                    shape.span(),
                    format!("'{}' is made of itself", shape.name()),
                    shape.file().as_ref(),
                );
                return Some(Vec::new());
            }

            self.declare_members(&shape, &file);
        }

        let own: Vec<FieldSymbol> = shape
            .members_ref()
            .iter()
            .filter_map(|m| match m {
                Symbol::Field(f) if !f.is_static() => Some(f.clone()),
                _ => None,
            })
            .collect();

        let mut fields = Vec::with_capacity(own.len());
        for field in own {
            let held = if aggregate.is_generic_instance() {
                self.types().substitute(&field.r#type(), aggregate.type_arguments())
            } else {
                field.r#type()
            };
            let written = if field.is_optional() { Self::written(&held) } else { held };
            let (name, optional) = (field.name().to_string(), field.is_optional());
            fields.push(ShapeField::new(name, written, optional, Some(field)));
        }

        Some(fields)
    }

    /// The fields a type written with `&` brings (an object type, an `Omit`, a `Pick`...), or null when it is no object type.
    pub(crate) fn fields_of(&self, syntax: &TypeSyntax, scope: &TypeScope) -> Option<Vec<ShapeField>> {
        match syntax {
            TypeSyntax::IntersectionTypeSyntax(both) => {
                self.intersect(both.members.iter().map(|m| (self.fields_of(m, scope), m.span())), Some(scope.file()))
            }

            TypeSyntax::NamedTypeSyntax(named) if named.segments.len() == 1 && scope.is_utility_type(syntax) => {
                let name = named.segments[0].name.as_str();
                let arguments = &named.segments[0].type_arguments;
                let Some(of) = self.fields_of(&arguments[0], scope) else {
                    let written = scope.resolve_type(&arguments[0]);
                    self.diagnostics_mut().error(
                        DiagId::CannotConvert,
                        arguments[0].span(),
                        format!("{name} takes an object type, and '{written}' is none"),
                        Some(&scope.file()),
                    );
                    return Some(Vec::new());
                };

                match name {
                    "Partial" => return Some(of.into_iter().map(|f| ShapeField { optional: true, ..f }).collect()),
                    "Required" => return Some(of.into_iter().map(|f| ShapeField { optional: false, ..f }).collect()),
                    _ => {}
                }

                // A key Pick names is one of the type's (TypeScript's `K extends keyof T`); Omit's may be any
                // (`K extends keyof any`)
                let keys = self.keys_of(&arguments[1], scope);
                for key in keys.iter().filter(|k| name == "Pick" && !of.iter().any(|f| f.name == **k)) {
                    let written = scope.resolve_type(&arguments[0]);
                    self.diagnostics_mut().error(
                        DiagId::UnknownMember,
                        arguments[1].span(),
                        format!("'{written}' has no field '{key}'"),
                        Some(&scope.file()),
                    );
                }

                Some(of.into_iter().filter(|f| keys.contains(&f.name) == (name == "Pick")).collect())
            }

            TypeSyntax::ObjectTypeSyntax(written) => Some(
                written
                    .fields
                    .iter()
                    .map(|(name, optional, r#type)| ShapeField::new(name.clone(), scope.resolve_type(r#type), *optional, None))
                    .collect(),
            ),

            _ => self.shape_fields(&scope.resolve_type(syntax)),
        }
    }

    /// The object type an `A & B`, an `Omit`... written where a type goes is.
    pub(crate) fn object_type_of(&self, syntax: &TypeSyntax, scope: &TypeScope, container: Option<TypeSymbol>) -> ASLType {
        let Some(fields) = self.fields_of(syntax, scope) else {
            self.diagnostics_mut().error(DiagId::CannotConvert, syntax.span(), "'&' joins object types", Some(&scope.file()));
            return self.types().error();
        };

        let fields: Vec<(String, bool, ASLType)> = fields.into_iter().map(|f| (f.name, f.optional, f.r#type)).collect();
        let shape = self.object_type(&fields, container, Some(scope.file()));
        self.types().aggregate(&shape, &[]).into()
    }

    // An optional field's type as written: `level?: int` is held as an `int?`, written as an `int`
    fn written(held: &ASLType) -> ASLType {
        match held.as_nullable() {
            Some(nullable) if nullable.element().is_value_type() => nullable.element(),
            _ => held.clone(),
        }
    }

    // The names a key type gives: "style", or "style" | "children" (a set, kept in the order given)
    fn keys_of(&self, syntax: &TypeSyntax, scope: &TypeScope) -> Vec<String> {
        fn take(compilation: &Compilation, r#type: &ASLType, keys: &mut Vec<String>, syntax: &TypeSyntax, scope: &TypeScope) {
            if let Some(crate::semantics::r#type::LiteralValue::String(key)) = r#type.as_literal().map(|l| l.value().clone()) {
                if !keys.contains(&key) {
                    keys.push(key);
                }

                return;
            }

            if let Some(union) = r#type.as_union() {
                for member in union.members() {
                    take(compilation, member, keys, syntax, scope);
                }

                return;
            }

            if !r#type.is_error() {
                compilation.diagnostics_mut().error(
                    DiagId::CannotConvert,
                    syntax.span(),
                    format!("a field's name is a string (\"style\", \"a\" | \"b\"), and '{}' is none", r#type),
                    Some(&scope.file()),
                );
            }
        }

        let mut keys = Vec::new();
        take(self, &scope.resolve_type(syntax), &mut keys, syntax, scope);
        keys
    }

    // Every field of each, as TypeScript's intersection: one in both is in it once, needed if either needs it, of the
    // narrower type when one type goes into the other (TypeScript's would be `never` where neither does: here an error)
    fn intersect(&self, parts: impl IntoIterator<Item = (Option<Vec<ShapeField>>, Span)>, file: Option<Rc<SourceFile>>) -> Option<Vec<ShapeField>> {
        let mut merged: Vec<ShapeField> = Vec::new();
        let conversions = Conversions::new(self.types());
        for (fields, span) in parts {
            let Some(fields) = fields else {
                self.diagnostics_mut().error(DiagId::CannotConvert, span, "'&' joins object types", file.as_ref());
                return None;
            };

            for field in fields {
                let Some(at) = merged.iter().position(|f| f.name == field.name) else {
                    merged.push(field);
                    continue;
                };

                let known = merged[at].clone();
                let mut r#type = known.r#type.clone();
                if !Self::same_type(&known.r#type, &field.r#type) {
                    if conversions.has_implicit(&field.r#type, &known.r#type) {
                        r#type = field.r#type.clone();
                    } else if !conversions.has_implicit(&known.r#type, &field.r#type) {
                        self.diagnostics_mut().error(
                            DiagId::CannotConvert,
                            span,
                            format!(
                                "'{}' is '{}' in one and '{}' in the other: nothing is both (Omit it from one)",
                                field.name, known.r#type, field.r#type
                            ),
                            file.as_ref(),
                        );
                        continue;
                    }
                }

                merged[at] = ShapeField { r#type, optional: known.optional && field.optional, ..known };
            }
        }

        Some(merged)
    }

    fn same_type(a: &ASLType, b: &ASLType) -> bool {
        a == b || a.to_string() == b.to_string()
    }

    // A shape written with others: their fields, after its own (the same field in both is TypeScript's intersection of the two)
    pub(crate) fn include_fields(&self, r#type: &TypeSymbol, declaration: &TypeDeclaration, scope: &TypeScope) {
        self.including.borrow_mut().insert(r#type.clone());
        let own: Vec<ShapeField> = r#type
            .members_ref()
            .iter()
            .filter_map(|m| match m {
                Symbol::Field(f) if !f.is_static() => Some(ShapeField::new(
                    f.name(),
                    if f.is_optional() { Self::written(&f.r#type()) } else { f.r#type() },
                    f.is_optional(),
                    Some(f.clone()),
                )),
                _ => None,
            })
            .collect();

        let mut parts: Vec<(Option<Vec<ShapeField>>, Span)> = vec![(Some(own), declaration.name_span)];
        for include in &declaration.includes {
            parts.push((self.fields_of(include, scope), include.span()));
        }

        let all = self.intersect(parts, Some(scope.file()));
        self.including.borrow_mut().remove(r#type);
        let Some(all) = all else {
            return;
        };

        r#type.members_mut().retain(|m| !matches!(m, Symbol::Field(f) if !f.is_static()));
        for field in all {
            let held = if field.optional && !field.r#type.is_error() { self.types().nullable(&field.r#type) } else { field.r#type.clone() };
            let symbol = FieldSymbol::new(field.name.clone(), held);
            symbol.set_container(Some(Symbol::Type(r#type.clone())));
            symbol.set_span(field.from.as_ref().map_or(declaration.name_span, |f| f.span()));
            symbol.set_file(field.from.as_ref().and_then(|f| f.file()).or_else(|| Some(scope.file())));
            symbol.set_modifiers(Modifier::Public);
            symbol.set_is_optional(field.optional);
            r#type.members_mut().push(Symbol::Field(symbol));
        }
    }
}
