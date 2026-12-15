//! Its fields (`_typeName`, `_inFunctionParameters`, `_inInterface`) are on the `Parser` struct in `parser.rs`.

use std::cell::Cell;
use std::rc::Rc;

use super::parser::Parser;
use crate::diagnostics::DiagId;
use crate::lexing::token::Token;
use crate::lexing::token_kind::TokenKind;
use crate::lexing::tokens::Tokens;
use crate::source::Span;
use crate::syntax::declarations::*;
use crate::syntax::expressions::*;
use crate::syntax::node::*;
use crate::syntax::statements::*;

/// Declarations: types and their members.
impl<'a> Parser<'a> {
    /// Reads one member and appends whatever it produced.
    ///
    /// Appends rather than returns, because a property is one declaration and two members: its
    /// getter and its setter are ordinary methods once parsed, which is what lets everything
    /// downstream treat them as methods and know nothing about properties at all.
    pub(super) fn parse_member_declaration(&mut self, module_name: &[String], into: &mut Vec<MemberDeclaration>) {
        let start = self.index;
        let attributes = self.parse_attributes();
        let modifiers = self.parse_modifiers();

        if self.starts_property() {
            self.parse_property(module_name, attributes, modifiers, into, start);
            return;
        }

        let member: Option<MemberDeclaration> = if self.starts_shape() {
            Some(self.parse_shape_declaration())
        } else {
            match self.kind() {
                TokenKind::Class => Some(MemberDeclaration::from(self.parse_type_declaration(TypeDeclarationKind::Class))),
                TokenKind::Struct => Some(MemberDeclaration::from(self.parse_type_declaration(TypeDeclarationKind::Struct))),
                TokenKind::Interface => Some(MemberDeclaration::from(self.parse_type_declaration(TypeDeclarationKind::Interface))),
                TokenKind::Enum | TokenKind::Flags => Some(self.parse_enum_declaration()),
                TokenKind::Operator => Some(MemberDeclaration::from(self.parse_operator_declaration())),
                TokenKind::Implicit | TokenKind::Explicit => Some(MemberDeclaration::from(self.parse_conversion_declaration())),
                _ => self.parse_field_or_method(),
            }
        };

        let Some(mut member) = member else {
            self.index = start;
            return;
        };

        member.set_attributes(attributes);
        member.set_modifiers(modifiers);
        member.set_module_name(module_name.to_vec());
        member.set_span(self.from(start));
        into.push(member);
    }

    /// Whether a name and its type are followed by accessors.
    fn starts_property(&mut self) -> bool {
        if self.at(TokenKind::Self_) && self.peek(1).kind == TokenKind::LeftBracket {
            return true;
        }
        if !self.at(TokenKind::Identifier) || self.peek(1).kind != TokenKind::Colon {
            return false;
        }
        let mark = self.index;
        let errors_before = self.diagnostics.count();
        self.advance();
        self.advance();
        self.parse_type();
        let property = self.at(TokenKind::LeftBrace);
        self.index = mark;
        self.diagnostics.truncate_to(errors_before);
        property
    }

    /// Reads a property into its accessors.
    ///
    /// A property is one declaration and two members, and an **automatic** one is those two plus a
    /// field. `public width: int { get; set; }` becomes a private `<width>` and a pair
    /// of accessors that read and write it — angle brackets are not identifier characters, so no
    /// program can name that field and none can collide with it either.
    ///
    /// The bodies are built here rather than left to a later phase: they are ordinary bodies, and
    /// everything downstream then has one kind of accessor to handle instead of two.
    fn parse_property(
        &mut self,
        module_name: &[String],
        attributes: Vec<Rc<AttributeSyntax>>,
        modifiers: Modifier,
        into: &mut Vec<MemberDeclaration>,
        start: usize,
    ) {
        let name = if self.at(TokenKind::Self_) { self.advance() } else { self.expect(TokenKind::Identifier, "a property name") };

        let is_indexer = name.kind == TokenKind::Self_;
        let mut index_parameters: Vec<Rc<ParameterSyntax>> = Vec::new();
        if self.at(TokenKind::LeftBracket) {
            index_parameters = self.parse_indexer_parameters();
        }

        self.expect(TokenKind::Colon, "':'");
        let r#type = self.parse_type();
        self.expect(TokenKind::LeftBrace, "'{'");

        let mut accessors: Vec<AccessorSyntax> = Vec::with_capacity(2);
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let accessor_modifiers = self.parse_modifiers();

            let is_get = self.at(TokenKind::Identifier) && self.text_of(self.current()) == "get";
            let is_set = self.at(TokenKind::Identifier) && self.text_of(self.current()) == "set";

            if !is_get && !is_set {
                self.error("expected 'get' or 'set'");
                self.advance();
                continue;
            }

            self.advance();

            let body = if self.at(TokenKind::LeftBrace) { Some(self.parse_block()) } else { None };
            if body.is_none() {
                self.match_(TokenKind::Semicolon);
            }

            // The accessor's OWN access, not the property's. One that is read by everyone and
            // written only by its own type is the common case, and it is the reason the two halves
            // get separate modifiers at all.
            accessors.push(AccessorSyntax::new(
                is_set,
                if accessor_modifiers == Modifier::None { modifiers } else { accessor_modifiers },
                body,
            ));
        }

        self.expect(TokenKind::RightBrace, "'}'");

        // `{ get; set; } = 3;`: where the field starts
        let mut initial: Option<Expression> = None;
        if self.match_(TokenKind::Equal) {
            initial = Some(self.parse_expression());
            self.expect(TokenKind::Semicolon, "';'");
        }

        self.build(module_name, attributes, modifiers, into, r#type, name, is_indexer, index_parameters, accessors, initial);
        let _ = start;
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        &mut self,
        module_name: &[String],
        attributes: Vec<Rc<AttributeSyntax>>,
        modifiers: Modifier,
        into: &mut Vec<MemberDeclaration>,
        r#type: TypeSyntax,
        name: Token,
        is_indexer: bool,
        index_parameters: Vec<Rc<ParameterSyntax>>,
        accessors: Vec<AccessorSyntax>,
        initial: Option<Expression>,
    ) {
        let get: Option<AccessorSyntax> = accessors.iter().find(|a| !a.is_set).cloned();
        let mut set: Option<AccessorSyntax> = accessors.iter().find(|a| a.is_set).cloned();

        // In an interface, and on an abstract or extern member, `get;` IS the declaration: there is
        // no body to write and no field to write it over.
        let bodiless = self.in_interface || (modifiers & (Modifier::Abstract | Modifier::Extern)) != Modifier::None;
        let auto_get = matches!(&get, Some(AccessorSyntax { body: None, .. }));
        let auto_set = matches!(&set, Some(AccessorSyntax { body: None, .. }));
        let any_auto = !is_indexer && !bodiless && (auto_get || auto_set);

        if any_auto && (matches!(&get, Some(AccessorSyntax { body: Some(_), .. })) || matches!(&set, Some(AccessorSyntax { body: Some(_), .. }))) {
            self.error_at(
                DiagId::MixedAutoAccessor,
                name.span,
                "a property is written either with bodies or with none, not one of each",
                "give both accessors a body, or end both with ';'",
            );
        }

        // A `set;` with no `get;` writes a field that nothing can ever read: the field has no name a
        // program could use, and there is no accessor to return it. A set-only property with a BODY
        // is fine — the body decides what to do with the value.
        if any_auto && get.is_none() {
            self.error_at(
                DiagId::WriteOnlyAuto,
                name.span,
                "an automatic property needs a 'get' - nothing could ever read what this stores",
                "add 'get;', or give the 'set' a body that does something with the value",
            );
        }

        let mut backing = String::new();
        if any_auto {
            backing = format!("<{}>", self.text_of(name));
            into.push(MemberDeclaration::from(FieldDeclaration {
                modifiers: Cell::new(Modifier::Private | (modifiers & Modifier::Static)),
                r#type: Some(r#type.clone()),
                name: backing.clone(),
                name_span: name.span,
                span: name.span,
                module_name: module_name.to_vec(),
                declarators: vec![VariableDeclarator::new(backing.clone(), name.span, initial)],
                ..Default::default()
            }));
        } else if let Some(initial) = &initial {
            self.error_at(
                DiagId::UnexpectedToken,
                initial.span(),
                "only an automatic property ('{ get; set; }') can start with a value",
                "give the value to the field the accessors use instead",
            );
        }

        // A `get;`-only property still needs someone to fill the field in, and the field has no name
        // anyone could write. A private setter is that someone: the declaring type can assign the
        // property, and nothing outside it can tell the difference from a read-only one.
        if any_auto && auto_get && set.is_none() {
            set = Some(AccessorSyntax::new(true, Modifier::Private, None));
        }

        for accessor in [get, set] {
            let Some(mut written) = accessor else {
                continue;
            };

            let body = match written.body.take() {
                Some(body) => Some(body),
                None if any_auto => Some(self.auto_body(written.is_set, &backing, name, modifiers)),
                None => None,
            };

            // The accessor's own access, and the property's everything else: a `public get` of a static
            // property is static (and of a virtual one virtual) — dropped, a static setter took an object
            // first and wrote the value somewhere else
            let access = Modifier::Public | Modifier::Private | Modifier::Protected | Modifier::Internal;
            written.access = (written.access & access) | (modifiers & !access);

            let made = self.make_accessor(module_name, &attributes, &r#type, name, is_indexer, &index_parameters, written, body);
            into.push(made);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_accessor(
        &self,
        module_name: &[String],
        attributes: &[Rc<AttributeSyntax>],
        r#type: &TypeSyntax,
        name: Token,
        is_indexer: bool,
        index_parameters: &[Rc<ParameterSyntax>],
        accessor: AccessorSyntax,
        body: Option<Rc<BlockStatement>>,
    ) -> MemberDeclaration {
        // The setter takes the index parameters and then the value, in that order, so a
        // one-dimensional indexer's setter reads `Set(index, value)`. The value arrives under the
        // name `value`, which a body refers to without ever declaring.
        let parameters: Vec<Rc<ParameterSyntax>> = if accessor.is_set {
            let mut parameters = index_parameters.to_vec();
            parameters.push(Rc::new(ParameterSyntax { r#type: Some(r#type.clone()), name: "value".to_string(), ..Default::default() }));
            parameters
        } else {
            index_parameters.to_vec()
        };

        let return_type = if accessor.is_set {
            TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Void, span: Span::default() })
        } else {
            r#type.clone()
        };

        if is_indexer {
            // An indexer IS `operator []` — the same pair of accessors reached with brackets instead
            // of a name. Declaring it as one is what makes `a[i]` find it, since indexing looks up an
            // operator and never a property.
            return MemberDeclaration::from(OperatorDeclaration {
                operator: TokenKind::LeftBracket,
                is_indexer: true,
                is_indexer_set: accessor.is_set,
                name: format!("operator[]{}", if accessor.is_set { "=" } else { "" }),
                name_span: name.span,
                span: name.span,
                attributes: attributes.to_vec(),
                modifiers: Cell::new(accessor.access),
                module_name: module_name.to_vec(),
                return_type: Some(return_type),
                parameters,
                body,
                ..Default::default()
            });
        }

        MemberDeclaration::from(MethodDeclaration {
            is_property_get: !accessor.is_set,
            is_property_set: accessor.is_set,
            name: self.text_of(name),
            name_span: name.span,
            span: name.span,
            attributes: attributes.to_vec(),
            modifiers: Cell::new(accessor.access),
            module_name: module_name.to_vec(),
            return_type: Some(return_type),
            parameters,
            body,
            ..Default::default()
        })
    }

    /// `{ return self.<Name>; }` and `{ self.<Name> = value; }`.
    fn auto_body(&self, is_set: bool, backing: &str, name: Token, modifiers: Modifier) -> Rc<BlockStatement> {
        // A static accessor has no `self` to read through, so the field is reached the way any static
        // member is: through the type that declares it.
        let owner = if (modifiers & Modifier::Static) != Modifier::None {
            Expression::from(NameExpression { name: self.type_name.clone(), span: name.span, ..Default::default() })
        } else {
            Expression::from(SelfExpression { span: name.span })
        };

        let access = Expression::from(MemberAccessExpression {
            target: Some(owner),
            name: backing.to_string(),
            name_span: name.span,
            span: name.span,
            ..Default::default()
        });

        let statement = if is_set {
            Statement::from(ExpressionStatement {
                expression: Some(Expression::from(AssignmentExpression {
                    operator: TokenKind::Equal,
                    target: Some(access),
                    value: Some(Expression::from(NameExpression { name: "value".to_string(), span: name.span, ..Default::default() })),
                    span: name.span,
                    ..Default::default()
                })),
                span: name.span,
            })
        } else {
            Statement::from(ReturnStatement { value: Some(access), span: name.span })
        };

        Rc::new(BlockStatement { statements: vec![statement], span: name.span })
    }

    /// Reads any modifiers, in whatever order they were written.
    ///
    /// Order is not enforced. `static public` and `public static` mean the same thing, and
    /// a compiler that rejected one of them would be enforcing a house style rather than a rule of
    /// the language. Whether the combination makes sense is the binder's question.
    pub(super) fn parse_modifiers(&mut self) -> Modifier {
        let mut modifiers = Modifier::None;

        loop {
            let one = match self.kind() {
                TokenKind::Public => Modifier::Public,
                TokenKind::Private => Modifier::Private,
                TokenKind::Protected => Modifier::Protected,
                TokenKind::Internal => Modifier::Internal,
                TokenKind::Static => Modifier::Static,
                TokenKind::Abstract => Modifier::Abstract,
                TokenKind::Virtual => Modifier::Virtual,
                TokenKind::Override => Modifier::Override,
                TokenKind::Final => Modifier::Final,
                TokenKind::Const => Modifier::Const,
                TokenKind::Extern => Modifier::Extern,
                TokenKind::Async => Modifier::Async,
                _ => Modifier::None,
            };

            if one == Modifier::None {
                return modifiers;
            }

            let access = Modifier::Public | Modifier::Private | Modifier::Protected | Modifier::Internal;
            let written = self.text_of(self.current());
            let span = self.current().span;
            if (modifiers & one) != Modifier::None {
                self.error_at(DiagId::DuplicateModifier, span, &format!("'{}' is written twice", written), "write it once");
            } else if (one & access) != Modifier::None && (modifiers & access) != Modifier::None {
                self.error_at(
                    DiagId::ConflictingAccess,
                    span,
                    &format!("'{}' after another access", written),
                    "a member has one access: keep the one it needs",
                );
            }

            self.advance();
            modifiers |= one;
        }
    }

    pub(super) fn parse_attributes(&mut self) -> Vec<Rc<AttributeSyntax>> {
        if !self.at(TokenKind::At) {
            return Vec::new();
        }

        let mut attributes: Vec<Rc<AttributeSyntax>> = Vec::new();
        while self.at(TokenKind::At) {
            let start = self.index;
            self.advance();

            let mut attribute = AttributeSyntax { r#type: Some(self.parse_type()), ..Default::default() };

            if self.match_(TokenKind::LeftParen) {
                let mut arguments: Vec<Rc<AttributeArgumentSyntax>> = Vec::new();
                while !self.at(TokenKind::RightParen) && !self.at_end() {
                    let argument_start = self.index;
                    let mut argument = AttributeArgumentSyntax::default();

                    if self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Colon {
                        let name = self.advance();
                        argument.name = self.text_of(name);
                        argument.name_span = name.span;
                        self.advance();
                    }

                    argument.value = Some(self.parse_expression());
                    arguments.push(Rc::new(self.finish(argument, argument_start)));

                    if !self.match_(TokenKind::Comma) {
                        break;
                    }
                }

                self.expect(TokenKind::RightParen, "')'");
                attribute.arguments = arguments;
            }

            attributes.push(Rc::new(self.finish(attribute, start)));
        }

        attributes
    }

    fn parse_type_declaration(&mut self, kind: TypeDeclarationKind) -> TypeDeclaration {
        let start = self.index;
        self.advance();

        let mut declaration = TypeDeclaration { kind, ..Default::default() };
        let name = self.expect(TokenKind::Identifier, "a type name");
        declaration.name = self.text_of(name);
        declaration.name_span = name.span;
        declaration.type_parameters = self.parse_type_parameters();

        if self.match_(TokenKind::Extends) {
            // On a class this names the base type; on an interface it is a list of interfaces. One
            // keyword either way, because to a reader they are the same idea.
            if kind == TypeDeclarationKind::Interface {
                declaration.interfaces = self.parse_type_list();
            } else {
                declaration.base_type = Some(self.parse_type());
            }
        }

        if self.match_(TokenKind::Implements) {
            declaration.interfaces = self.parse_type_list();
        }

        self.expect(TokenKind::LeftBrace, "'{'");

        let (outer_name, outer_interface) = (std::mem::replace(&mut self.type_name, declaration.name.clone()), self.in_interface);
        self.in_interface = kind == TypeDeclarationKind::Interface;

        let mut members: Vec<MemberDeclaration> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let before = self.index;
            self.parse_member_declaration(&[], &mut members);

            if self.index == before {
                self.error(&format!("expected a member, found {}", Tokens::name_of(self.kind())));
                self.advance();
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
        (self.type_name, self.in_interface) = (outer_name, outer_interface);

        declaration.members = members;
        self.finish(declaration, start)
    }

    fn parse_enum_declaration(&mut self) -> MemberDeclaration {
        let start = self.index;
        let is_flags = self.at(TokenKind::Flags);
        self.advance();

        let mut declaration = EnumDeclaration { is_flags, ..Default::default() };
        let name = self.expect(TokenKind::Identifier, "an enum name");
        declaration.name = self.text_of(name);
        declaration.name_span = name.span;

        if self.match_(TokenKind::Colon) {
            declaration.backing_type = Some(self.parse_type());
        }

        self.expect(TokenKind::LeftBrace, "'{'");

        let mut members: Vec<Rc<EnumMemberSyntax>> = Vec::new();
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let member_start = self.index;
            let mut member = EnumMemberSyntax { attributes: self.parse_attributes(), ..Default::default() };

            let member_name = self.expect(TokenKind::Identifier, "an enum member name");
            member.name = self.text_of(member_name);
            member.name_span = member_name.span;

            if self.match_(TokenKind::Equal) {
                member.value = Some(self.parse_expression());
            }

            members.push(Rc::new(self.finish(member, member_start)));

            if !self.match_(TokenKind::Comma) || self.stuck(member_start) {
                break;
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");

        // `enum Mood { Calm = "calm", Angry = "angry" }`: its values are its texts, as TypeScript's. The type of them
        // (`"calm" | "angry"`, held as a string), each a constant of it: `Mood.Calm` is "calm", a Mood is a string
        fn is_text(m: &Rc<EnumMemberSyntax>) -> bool {
            matches!(&m.value, Some(Expression::LiteralExpression(literal)) if literal.literal == TokenKind::StringLiteral)
        }
        if members.iter().any(is_text) && !members.iter().all(is_text) {
            let span = members.iter().find(|m| !is_text(m)).unwrap().name_span;
            self.error_at(DiagId::NotConstant, span, "an enum's values are all texts or all numbers", "give every member a text (\"calm\"), or none");
        } else if !is_flags && declaration.backing_type.is_none() && !members.is_empty() && members.iter().all(is_text) {
            let union = TypeSyntax::from(UnionTypeSyntax {
                members: members
                    .iter()
                    .map(|m| {
                        let Some(Expression::LiteralExpression(t)) = &m.value else { unreachable!() };
                        TypeSyntax::from(LiteralTypeSyntax { literal: TokenKind::StringLiteral, text: t.text.clone(), span: t.span })
                    })
                    .collect(),
                span: declaration.name_span,
            });
            let enum_name = declaration.name.clone();
            let enum_name_span = declaration.name_span;
            let fields: Vec<MemberDeclaration> = members
                .into_iter()
                .map(|m| {
                    MemberDeclaration::from(FieldDeclaration {
                        name: m.name.clone(),
                        name_span: m.name_span,
                        attributes: m.attributes.clone(),
                        modifiers: Cell::new(Modifier::Public | Modifier::Static | Modifier::Const),
                        r#type: Some(TypeSyntax::from(NamedTypeSyntax {
                            segments: vec![NameSegment::new(enum_name.clone(), enum_name_span, Vec::new())],
                            span: m.name_span,
                        })),
                        declarators: vec![VariableDeclarator::new(m.name.clone(), m.name_span, m.value.clone())],
                        span: m.span,
                        ..Default::default()
                    })
                })
                .collect();
            return MemberDeclaration::from(self.finish(
                TypeDeclaration {
                    kind: TypeDeclarationKind::Class,
                    name: enum_name,
                    name_span: enum_name_span,
                    alias_of: Some(union),
                    members: fields,
                    ..Default::default()
                },
                start,
            ));
        }

        declaration.members = members;
        MemberDeclaration::from(self.finish(declaration, start))
    }

    fn parse_operator_declaration(&mut self) -> OperatorDeclaration {
        let start = self.index;
        self.advance();

        let mut declaration = OperatorDeclaration::default();

        if self.match_(TokenKind::LeftBracket) {
            self.expect(TokenKind::RightBracket, "']'");
            declaration.is_indexer = true;
            // Named by its token like every other operator, so one lookup finds them all. The set
            // side shares the token with the get side and is told apart by IsIndexerSet.
            declaration.operator = TokenKind::LeftBracket;
            declaration.is_indexer_set = self.match_(TokenKind::Equal);
            declaration.name = if declaration.is_indexer_set { "operator[]=" } else { "operator[]" }.to_string();
        } else {
            let op = self.advance();
            declaration.operator = op.kind;
            declaration.name = format!("operator{}", self.text_of(op));
            declaration.name_span = op.span;

            // The in-place form: `operator +=` is a separate member from `operator +`, so a type can
            // make the compound assignment cheaper than building a new value and storing it.
            declaration.is_compound = matches!(
                op.kind,
                TokenKind::PlusEqual
                    | TokenKind::MinusEqual
                    | TokenKind::StarEqual
                    | TokenKind::SlashEqual
                    | TokenKind::PercentEqual
                    | TokenKind::AmpersandEqual
                    | TokenKind::PipeEqual
                    | TokenKind::CaretEqual
            );
        }

        declaration.parameters = self.parse_parameter_list();

        if self.match_(TokenKind::Colon) {
            declaration.return_type = Some(self.parse_type());
        }

        declaration.body = if self.at(TokenKind::LeftBrace) { Some(self.parse_block()) } else { None };
        if declaration.body.is_none() {
            self.match_(TokenKind::Semicolon);
        }

        self.finish(declaration, start)
    }

    fn parse_conversion_declaration(&mut self) -> ConversionDeclaration {
        let start = self.index;
        let is_implicit = self.at(TokenKind::Implicit);
        self.advance();

        let mut declaration = ConversionDeclaration { is_implicit, ..Default::default() };
        self.expect(TokenKind::Operator, "'operator'");
        declaration.name = if is_implicit { "implicit" } else { "explicit" }.to_string();
        declaration.parameters = self.parse_parameter_list();
        self.expect(TokenKind::Colon, "':'");
        declaration.target_type = Some(self.parse_type());
        declaration.body = if self.at(TokenKind::LeftBrace) { Some(self.parse_block()) } else { None };

        if declaration.body.is_none() {
            self.match_(TokenKind::Semicolon);
        }

        self.finish(declaration, start)
    }

    /// Reads whatever a type or a field can start with, once the modifiers are out of the way.
    ///
    /// A constructor is told apart by having a name and then a parenthesis where a type would be. A
    /// method from a field by a parenthesis after the name. Neither needs unbounded lookahead, which
    /// is the reason the grammar is shaped this way.
    fn parse_field_or_method(&mut self) -> Option<MemberDeclaration> {
        let start = self.index;

        // `function name(a: int): Type { }`, a constructor named as its class, and fields `name: Type = value;`, `name = value;`
        // A keyword names a method as well as anything (`promise.catch(...)`, `.finally(...)`)
        if self.at(TokenKind::Identifier)
            && self.text_of(self.current()) == "function"
            && (self.peek(1).kind == TokenKind::Identifier
                || Tokens::is_keyword(self.peek(1).kind) && matches!(self.peek(2).kind, TokenKind::LeftParen | TokenKind::Less))
        {
            self.advance();
            return Some(self.parse_function(start));
        }

        if self.at(TokenKind::Identifier)
            && self.text_of(self.current()) != self.type_name
            && self.text_of(self.current()) != "constructor"
            && (self.peek(1).kind == TokenKind::LeftParen || (self.peek(1).kind == TokenKind::Less && self.generic_call_ahead()))
        {
            // `heal() { }`: a method is written with `function`; read on as one, so what follows is checked
            let name = self.text_of(self.current());
            let span = self.current().span;
            self.error_at(DiagId::UnexpectedToken, span, "a method is written with 'function'", &format!("write 'function {name}(...)'"));
            return Some(self.parse_function(start));
        }

        if self.at(TokenKind::Identifier)
            && (self.peek(1).kind == TokenKind::Colon || self.peek(1).kind == TokenKind::Question && self.peek(2).kind == TokenKind::Colon)
            || self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Equal && self.text_of(self.current()) != self.type_name
        {
            return Some(self.parse_class_field(start));
        }

        // The enclosing type's name followed by its parameters is a constructor, as in C#; `constructor(...)` is
        // refused, and read on as one
        if self.at(TokenKind::Identifier)
            && (self.text_of(self.current()) == self.type_name || self.text_of(self.current()) == "constructor")
            && self.peek(1).kind == TokenKind::LeftParen
        {
            if self.text_of(self.current()) != self.type_name {
                let span = self.current().span;
                let advice = format!("write '{}(...)'", self.type_name);
                self.error_at(DiagId::UnexpectedToken, span, "a constructor is named as its type, as in C#", &advice);
            }

            let mut constructor = ConstructorDeclaration::default();
            let name = self.advance();
            constructor.name = self.text_of(name);
            constructor.name_span = name.span;
            constructor.parameters = self.parse_parameter_list();

            constructor.body = if self.at(TokenKind::LeftBrace) { Some(self.parse_block()) } else { None };

            if constructor.body.is_none() {
                self.match_(TokenKind::Semicolon);
            }

            return Some(MemberDeclaration::from(self.finish(constructor, start)));
        }

        None
    }

    /// `name<T>(params): Type { }`; the return type, left out, is what it returns.
    fn parse_function(&mut self, start: usize) -> MemberDeclaration {
        let name = self.advance();
        let type_parameters = self.parse_type_parameters();
        let mut method = MethodDeclaration { name: self.text_of(name), name_span: name.span, type_parameters, ..Default::default() };

        method.parameters = self.parse_parameter_list();
        if self.match_(TokenKind::Colon) {
            method.return_type = Some(self.parse_return_type());
        } else {
            method.infers_return = true;
        }

        method.body = if self.at(TokenKind::LeftBrace) { Some(self.parse_block()) } else { None };
        if method.body.is_none() {
            // A body-less one (an interface's, an extern) says what it returns or returns nothing
            method.infers_return = false;
            self.match_(TokenKind::Semicolon);
        }

        MemberDeclaration::from(self.finish(method, start))
    }

    /// A class's field: `name: Type = value;`, `name?: Type;`, `name = value;`.
    fn parse_class_field(&mut self, start: usize) -> MemberDeclaration {
        let name = self.advance();
        let optional = self.match_(TokenKind::Question);
        let mut r#type = if self.match_(TokenKind::Colon) { Some(self.parse_type()) } else { None };
        let initializer = if self.match_(TokenKind::Equal) { Some(self.parse_expression()) } else { None };
        self.match_(TokenKind::Semicolon);
        if optional {
            if let Some(written) = r#type.take() {
                r#type = Some(match written {
                    TypeSyntax::NullableTypeSyntax(nullable) => TypeSyntax::NullableTypeSyntax(nullable),
                    other => {
                        let span = other.span();
                        TypeSyntax::from(NullableTypeSyntax { element: Some(other), span })
                    }
                });
            }
        }

        MemberDeclaration::from(self.finish(
            FieldDeclaration {
                inferred: r#type.is_none(),
                r#type,
                optional,
                name: self.text_of(name),
                name_span: name.span,
                declarators: vec![VariableDeclarator::new(self.text_of(name), name.span, initializer)],
                ..Default::default()
            },
            start,
        ))
    }

    // `name<A, B>(`: a generic function's name, not a type's
    fn generic_call_ahead(&self) -> bool {
        let mut depth = 0;
        for i in self.index + 1..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if kind == TokenKind::Less {
                depth += 1;
            } else if kind == TokenKind::Greater {
                depth -= 1;
                if depth == 0 {
                    return self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind == TokenKind::LeftParen;
                }
            } else if matches!(kind, TokenKind::Semicolon | TokenKind::LeftBrace | TokenKind::Equal | TokenKind::EndOfFile) {
                return false;
            }
        }

        false
    }

    /// Reads an indexer's bracketed parameter list.
    fn parse_indexer_parameters(&mut self) -> Vec<Rc<ParameterSyntax>> {
        self.expect(TokenKind::LeftBracket, "'['");
        let mut parameters: Vec<Rc<ParameterSyntax>> = Vec::new();

        while !self.at(TokenKind::RightBracket) && !self.at_end() {
            let start = self.index;
            parameters.push(self.parse_one_parameter(false, 0));

            if !self.match_(TokenKind::Comma) || self.stuck(start) {
                break;
            }
        }

        self.expect(TokenKind::RightBracket, "']'");
        parameters
    }

    pub(super) fn parse_type_parameters(&mut self) -> Vec<Rc<TypeParameterSyntax>> {
        if !self.at(TokenKind::Less) {
            return Vec::new();
        }

        self.advance();
        let mut parameters: Vec<Rc<TypeParameterSyntax>> = Vec::new();

        while !self.at(TokenKind::Greater) && !self.at_end() {
            let start = self.index;
            let mut parameter = TypeParameterSyntax::default();
            let name = self.expect(TokenKind::Identifier, "a type parameter name");
            parameter.name = self.text_of(name);
            parameter.name_span = name.span;

            // Constraints reuse the type declaration's own words rather than a punctuation mark, so
            // `<T implements IShaped>` reads the same way `class C implements IShaped` does.
            if self.match_(TokenKind::Extends) {
                parameter.base_constraint = Some(self.parse_type());
            }

            if self.match_(TokenKind::Implements) {
                parameter.interface_constraints = self.parse_type_list();
            }

            parameters.push(Rc::new(self.finish(parameter, start)));

            if !self.match_(TokenKind::Comma) || self.stuck(start) {
                break;
            }
        }

        self.expect(TokenKind::Greater, "'>'");
        parameters
    }

    fn parse_type_list(&mut self) -> Vec<TypeSyntax> {
        let mut types = vec![self.parse_type()];
        while self.match_(TokenKind::Comma) {
            types.push(self.parse_type());
        }

        types
    }

    pub(super) fn parse_parameter_list(&mut self) -> Vec<Rc<ParameterSyntax>> {
        if !self.match_(TokenKind::LeftParen) {
            return Vec::new();
        }

        let mut parameters: Vec<Rc<ParameterSyntax>> = Vec::new();

        let mut group: u8 = 0;

        while !self.at(TokenKind::RightParen) && !self.at_end() {
            // A braced run is a named group: every parameter in it must be given by name, which is
            // what lets a call read `Format(text, width: 8)` without the reader counting positions.
            let mut label = String::new();
            if self.at(TokenKind::Identifier)
                && self.peek(1).kind == TokenKind::Colon
                && self.peek(2).kind == TokenKind::LeftBrace
                && self.labelled_group_ahead()
            {
                let written = self.advance();
                label = self.text_of(written);
                self.advance();
            }

            // Destructured props: `{ label, disabled = false }: Props` - a named group whose members are the
            // type's fields (their types read from it when the function is declared)
            if self.at(TokenKind::LeftBrace) {
                group += 1;
                self.advance();
                let mut taken: Vec<ParameterSyntax> = Vec::new();
                while !self.at(TokenKind::RightBrace) && !self.at_end() {
                    let member_start = self.index;

                    // `...rest`: an object of every field given that no other member takes
                    if self.match_(TokenKind::Ellipsis) {
                        let rest_name = self.expect(TokenKind::Identifier, "the rest's name");
                        let rest = ParameterSyntax {
                            name: self.text_of(rest_name),
                            name_span: rest_name.span,
                            is_named: true,
                            is_props_rest: true,
                            group,
                            group_label: label.clone(),
                            ..Default::default()
                        };
                        taken.push(self.finish(rest, member_start));
                        if !self.at(TokenKind::RightBrace) {
                            self.error("the rest ('...') is the last of destructured props");
                        }

                        break;
                    }

                    // A field, or a field under a name of the body's own: `{ "aria-label": ariaLabel = null, style: given }`
                    let quoted = self.at(TokenKind::StringLiteral);
                    let name = if quoted { self.advance() } else { self.expect(TokenKind::Identifier, "a field's name") };
                    let mut member = ParameterSyntax {
                        name: if quoted { Self::unquote(&self.text_of(name)) } else { self.text_of(name) },
                        name_span: name.span,
                        is_named: true,
                        group,
                        group_label: label.clone(),
                        ..Default::default()
                    };
                    if self.match_(TokenKind::Colon) {
                        let local = self.expect(TokenKind::Identifier, "the name it is known by here");
                        member.local_name = self.text_of(local);
                        member.name_span = local.span;
                    } else if quoted {
                        let field = member.name.clone();
                        self.error_at(
                            DiagId::UnexpectedToken,
                            name.span,
                            &format!("'{}' is no name a body can use", field),
                            &format!("give it one: `\"{}\": name`", field),
                        );
                    }

                    if self.match_(TokenKind::Equal) {
                        member.default_value = Some(self.parse_expression());
                    }

                    taken.push(self.finish(member, member_start));
                    if !self.match_(TokenKind::Comma) || self.stuck(member_start) {
                        break;
                    }
                }

                self.expect(TokenKind::RightBrace, "'}'");
                self.expect(TokenKind::Colon, "':' and the type it is taken from");
                let from = self.parse_type();
                for mut member in taken {
                    member.field_of = Some(from.clone());
                    parameters.push(Rc::new(member));
                }

                if !self.match_(TokenKind::Comma) {
                    break;
                }

                continue;
            }

            let parameter_start = self.index;
            parameters.push(self.parse_one_parameter(false, 0));

            if !self.match_(TokenKind::Comma) || self.stuck(parameter_start) {
                break;
            }
        }

        self.expect(TokenKind::RightParen, "')'");
        parameters
    }

    fn parse_one_parameter(&mut self, named: bool, group: u8) -> Rc<ParameterSyntax> {
        let start = self.index;
        let attributes = self.parse_attributes();
        let mut parameter = ParameterSyntax { attributes, is_named: named, group, ..Default::default() };

        if self.match_(TokenKind::Ref) {
            parameter.mode = ParameterMode::Ref;
        } else if self.match_(TokenKind::Out) {
            parameter.mode = ParameterMode::Out;
        } else if self.match_(TokenKind::In) {
            parameter.mode = ParameterMode::In;
        }

        let rest = self.match_(TokenKind::Ellipsis);
        let word = self.expect(TokenKind::Identifier, "a parameter name");
        parameter.name = self.text_of(word);
        parameter.name_span = word.span;
        let optional = self.match_(TokenKind::Question);
        let mut written: Option<TypeSyntax> = if self.match_(TokenKind::Colon) { Some(self.parse_type()) } else { None };
        parameter.default_value = if self.match_(TokenKind::Equal) { Some(self.parse_expression()) } else { None };
        if rest {
            parameter.is_varargs = true;
            written = match written {
                Some(TypeSyntax::ArrayTypeSyntax(array)) if array.element.is_some() => array.element.clone(),
                other => other,
            };
        }

        if written.is_none() {
            if let Some(Expression::LiteralExpression(literal)) = &parameter.default_value {
                written = Self::literal_type_of(literal);
            }
        }
        if written.is_none() && !self.in_function_parameters {
            written = Some(TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: word.span }));
        }

        if optional && parameter.default_value.is_none() {
            written = match written {
                None => None,
                Some(TypeSyntax::NullableTypeSyntax(nullable)) => Some(TypeSyntax::NullableTypeSyntax(nullable)),
                Some(other) => {
                    let span = other.span();
                    Some(TypeSyntax::from(NullableTypeSyntax { element: Some(other), span }))
                }
            };
            parameter.default_value =
                Some(Expression::from(LiteralExpression { literal: TokenKind::Null, text: "null".to_string(), span: word.span }));
        }

        parameter.r#type = written;
        Rc::new(self.finish(parameter, start))
    }

    // A parameter's type from the value it defaults to (`width = 4` is a number)
    fn literal_type_of(literal: &LiteralExpression) -> Option<TypeSyntax> {
        let keyword = match literal.literal {
            TokenKind::IntLiteral => TokenKind::Int,
            TokenKind::DoubleLiteral => TokenKind::Double,
            TokenKind::FloatLiteral => TokenKind::Float,
            TokenKind::StringLiteral => TokenKind::String,
            TokenKind::True | TokenKind::False => TokenKind::Bool,
            _ => return None,
        };
        Some(TypeSyntax::from(PredefinedTypeSyntax { keyword, span: literal.span }))
    }

    // `name: { ... }` at a parameter: a group of named parameters under a label when one of them has a value of its own
    // (`border: { width = 1 }`) or no type (`{ width }`); otherwise the braces are the parameter's object type
    // (`p: { x: int, y?: int }`)
    fn labelled_group_ahead(&self) -> bool {
        let mut depth = 0;
        for i in self.index + 2..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if matches!(kind, TokenKind::LeftBrace | TokenKind::LeftParen | TokenKind::LeftBracket) {
                depth += 1;
            } else if matches!(kind, TokenKind::RightBrace | TokenKind::RightParen | TokenKind::RightBracket) {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            } else if kind == TokenKind::EndOfFile {
                return false;
            } else if depth == 1 && kind == TokenKind::Equal {
                return true;
            } else if depth == 1
                && kind == TokenKind::Identifier
                && matches!(self.tokens[i - 1].kind, TokenKind::LeftBrace | TokenKind::Comma)
                && matches!(self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind, TokenKind::Comma | TokenKind::RightBrace)
            {
                return true;
            }
        }

        false
    }

    /// Whether what follows is a type declaration: `type Name =` (a shape, or an alias).
    pub(super) fn starts_shape(&self) -> bool {
        self.at(TokenKind::Identifier)
            && self.text_of(self.current()) == "type"
            && self.peek(1).kind == TokenKind::Identifier
            && (self.peek(2).kind == TokenKind::Equal || self.peek(2).kind == TokenKind::Less && self.type_parameters_then_equal())
    }

    // `type Func<T, R> =`: the name's type parameters, then the `=`
    fn type_parameters_then_equal(&self) -> bool {
        let mut depth = 0;
        for i in self.index + 2..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if kind == TokenKind::Less {
                depth += 1;
            } else if kind == TokenKind::Greater && {
                depth -= 1;
                depth == 0
            } {
                return self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind == TokenKind::Equal;
            } else if matches!(kind, TokenKind::Semicolon | TokenKind::LeftBrace | TokenKind::EndOfFile) {
                return false;
            }
        }

        false
    }

    // A shape's fields in braces, each a name (or a string: `"aria-label"`), a `?` when it may be left out, a `:` and its type
    fn parse_shape_fields(&mut self, fields: &mut Vec<MemberDeclaration>) {
        self.expect(TokenKind::LeftBrace, "'{'");
        while !self.at(TokenKind::RightBrace) && !self.at_end() {
            let start = self.index;
            let (field_name, field) = self.field_name();
            let optional = self.match_(TokenKind::Question);

            // A field with no type (`{ style?, title: string }`) is an implicit any
            let r#type = if self.match_(TokenKind::Colon) {
                self.parse_type()
            } else {
                TypeSyntax::from(PredefinedTypeSyntax { keyword: TokenKind::Any, span: field.span })
            };
            fields.push(MemberDeclaration::from(self.finish(
                FieldDeclaration {
                    name: field_name.clone(),
                    name_span: field.span,
                    r#type: Some(r#type),
                    optional,
                    modifiers: Cell::new(Modifier::Public),
                    declarators: vec![VariableDeclarator::new(field_name, field.span, None)],
                    ..Default::default()
                },
                start,
            )));
            if !self.match_(TokenKind::Comma) && !self.match_(TokenKind::Semicolon) {
                break;
            }
        }

        self.expect(TokenKind::RightBrace, "'}'");
    }

    // `A & { ... }` or `{ ... } & A` up to the `;`: a `&` outside every bracket, and no `|` there
    fn intersection_ahead(&self) -> bool {
        let mut depth = 0;
        let mut found = false;
        for i in self.index..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if matches!(kind, TokenKind::LeftParen | TokenKind::LeftBrace | TokenKind::LeftBracket | TokenKind::Less) {
                depth += 1;
            } else if matches!(kind, TokenKind::RightParen | TokenKind::RightBrace | TokenKind::RightBracket | TokenKind::Greater) {
                depth -= 1;
            } else if depth == 0 && kind == TokenKind::Ampersand {
                found = true;
            } else if depth == 0 && kind == TokenKind::Pipe {
                return false;
            } else if depth <= 0 && matches!(kind, TokenKind::Semicolon | TokenKind::EndOfFile) {
                break;
            }
            if depth < 0 {
                break;
            }
        }

        found
    }

    // An object type in braces with a `|` after it: one member of a union, not a shape of its own
    fn braces_then_bar(&self) -> bool {
        let mut depth = 0;
        for i in self.index..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if matches!(kind, TokenKind::LeftParen | TokenKind::LeftBrace | TokenKind::LeftBracket) {
                depth += 1;
            } else if matches!(kind, TokenKind::RightParen | TokenKind::RightBrace | TokenKind::RightBracket) {
                depth -= 1;
                if depth == 0 {
                    return self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind == TokenKind::Pipe;
                }
            } else if kind == TokenKind::EndOfFile {
                return false;
            }
        }

        false
    }

    // A function type after the `=`: `(params) =>`
    pub(super) fn function_type_ahead(&self) -> bool {
        if !self.at(TokenKind::LeftParen) {
            return false;
        }
        let mut depth = 0;
        for i in self.index..self.tokens.len() {
            let kind = self.tokens[i].kind;
            if matches!(kind, TokenKind::LeftParen | TokenKind::LeftBrace | TokenKind::LeftBracket) {
                depth += 1;
            } else if matches!(kind, TokenKind::RightParen | TokenKind::RightBrace | TokenKind::RightBracket) {
                depth -= 1;
                if depth == 0 {
                    return self.tokens[std::cmp::min(i + 1, self.tokens.len() - 1)].kind == TokenKind::EqualGreater;
                }
            } else if kind == TokenKind::EndOfFile {
                return false;
            }
        }

        false
    }

    /// A shape: `type Card = { title: string, price?: int };` — its fields public, each a name, a
    /// `?` when it may be left out, a `:` and its type, separated by commas or semicolons.
    fn parse_shape_declaration(&mut self) -> MemberDeclaration {
        let at = self.index;
        self.advance();
        let name = self.expect(TokenKind::Identifier, "the shape's name");
        let type_parameters = self.parse_type_parameters();
        self.expect(TokenKind::Equal, "'='");

        // A function type: `type Handler = () => void;`, `type Func<T, R> = (a: T) => R;` (a delegate)
        if self.function_type_ahead() {
            let mut function = DelegateDeclaration { name: self.text_of(name), name_span: name.span, type_parameters, ..Default::default() };
            let outer = self.in_function_parameters;
            function.parameters = self.parse_parameter_list();
            self.in_function_parameters = outer;
            self.expect(TokenKind::EqualGreater, "'=>' and what it returns");
            function.return_type = Some(self.parse_type());
            self.match_(TokenKind::Semicolon);
            return MemberDeclaration::from(self.finish(function, at));
        }

        // A shape with the fields of others too: `type PressableProps = Omit<ViewProps, "style"> & { onPress?: Handler };`
        if self.intersection_ahead() {
            let mut included: Vec<TypeSyntax> = Vec::new();
            let mut own: Vec<MemberDeclaration> = Vec::new();
            loop {
                if self.at(TokenKind::LeftBrace) {
                    self.parse_shape_fields(&mut own);
                } else {
                    included.push(self.parse_type_core(false));
                }
                if !self.match_(TokenKind::Ampersand) {
                    break;
                }
            }

            self.match_(TokenKind::Semicolon);
            return MemberDeclaration::from(TypeDeclaration {
                kind: TypeDeclarationKind::Class,
                name: self.text_of(name),
                name_span: name.span,
                members: own,
                includes: included,
                is_shape: true,
                type_parameters,
                ..Default::default()
            });
        }

        // Not a shape: another name for a type (`type Direction = "row" | "column";`, and a union of object types,
        // `type Shape = { kind: "circle", r: double } | { kind: "square", s: double };`)
        if !self.at(TokenKind::LeftBrace) || self.braces_then_bar() {
            let aliased = self.parse_type();
            self.match_(TokenKind::Semicolon);
            return MemberDeclaration::from(TypeDeclaration {
                kind: TypeDeclarationKind::Class,
                name: self.text_of(name),
                name_span: name.span,
                alias_of: Some(aliased),
                type_parameters,
                ..Default::default()
            });
        }

        let mut fields: Vec<MemberDeclaration> = Vec::new();
        self.parse_shape_fields(&mut fields);
        self.match_(TokenKind::Semicolon);
        MemberDeclaration::from(TypeDeclaration {
            kind: TypeDeclarationKind::Class,
            name: self.text_of(name),
            name_span: name.span,
            members: fields,
            is_shape: true,
            type_parameters,
            ..Default::default()
        })
    }

    // A function's return type, or what it says of a parameter when it returns true: `x is Card`
    fn parse_return_type(&mut self) -> TypeSyntax {
        if self.at(TokenKind::Identifier) && self.peek(1).kind == TokenKind::Is {
            let start = self.index;
            let parameter = self.advance();
            self.advance();
            let r#type = self.parse_type();
            return TypeSyntax::from(self.finish(
                PredicateTypeSyntax {
                    parameter: self.text_of(parameter),
                    parameter_span: parameter.span,
                    r#type: Some(r#type),
                    span: Span::default(),
                },
                start,
            ));
        }

        self.parse_type()
    }
}

/// One accessor as written, before it becomes a method.
///
/// * `is_set` - Whether it writes.
/// * `access` - Its own access modifiers, or the property's when it wrote none.
/// * `body` - Its body, or null for the `get;` form.
#[derive(Clone)]
struct AccessorSyntax {
    is_set: bool,
    access: Modifier,
    body: Option<Rc<BlockStatement>>,
}

impl AccessorSyntax {
    fn new(is_set: bool, access: Modifier, body: Option<Rc<BlockStatement>>) -> AccessorSyntax {
        AccessorSyntax { is_set, access, body }
    }
}
