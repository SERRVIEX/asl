//! The abstract `MemberDeclaration` is the enum [`MemberDeclaration`], one variant per class
//! holding `Rc<Class>`; each class carries the inherited fields first (`span`, then `modifiers`,
//! `name`, `name_span`, `attributes`, `module_name`), and the enum gives them as methods. The
//! other nodes here are held as `Rc<..>` where they are used. See the top of `node.rs` for the
//! whole scheme; `modifiers` is a `Cell` because the compilation rewrites a loose function's
//! modifiers after parsing.

use std::cell::Cell;
use std::rc::Rc;

use crate::lexing::token_kind::TokenKind;
use crate::source::Span;
use crate::syntax::expressions::Expression;
use crate::syntax::node::{Modifier, ParameterMode, TypeSyntax};
use crate::syntax::statements::{BlockStatement, VariableDeclarator};

/// One argument to an attribute.
#[derive(Clone, Debug, Default)]
pub struct AttributeArgumentSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The name, or empty when positional.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// The value.
    pub value: Option<Expression>,
}

/// An attribute on a declaration.
#[derive(Clone, Debug, Default)]
pub struct AttributeSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Which attribute.
    pub r#type: Option<TypeSyntax>,

    /// Its arguments.
    pub arguments: Vec<Rc<AttributeArgumentSyntax>>,
}

/// One parameter of a method, constructor, operator or delegate.
#[derive(Clone, Debug, Default)]
pub struct ParameterSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Attributes on the parameter.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// How it is passed.
    pub mode: ParameterMode,

    /// Whether it takes the rest of the arguments.
    pub is_varargs: bool,

    /// Whether it must be given by name.
    pub is_named: bool,

    /// Which labelled group it belongs to.
    pub group: u8,

    /// The group's label.
    pub group_label: String,

    /// Its value when the caller gives none.
    pub default_value: Option<Expression>,

    /// Its type.
    pub r#type: Option<TypeSyntax>,

    /// For one taken out of a destructured parameter (`{ label, disabled = false }: Props`): the type it is
    /// a field of, its own type that field's.
    pub field_of: Option<TypeSyntax>,

    /// Its name.
    pub name: String,

    /// For a field taken out of destructured props under another name (`{ "aria-label": ariaLabel }: ViewProps`): the
    /// name the body knows it by, the field's being [`ParameterSyntax::name`]; empty when they are the same.
    pub local_name: String,

    /// The rest of destructured props (`{ style, ...rest }: ViewProps`): an object of every field given that no other
    /// member of the group takes.
    pub is_props_rest: bool,

    /// Where the name sits.
    pub name_span: Span,
}

/// One type parameter, with whatever it is constrained to.
#[derive(Clone, Debug, Default)]
pub struct TypeParameterSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// The type it must extend, if any.
    pub base_constraint: Option<TypeSyntax>,

    /// The interfaces it must implement.
    pub interface_constraints: Vec<TypeSyntax>,
}

crate::asl_syntax_enum! {
    /// Anything declared inside a module or a type.
    pub enum MemberDeclaration {
        /// One or more fields sharing a type.
        FieldDeclaration,

        /// A method, or one half of a property.
        MethodDeclaration,

        /// A constructor.
        ConstructorDeclaration,

        /// An operator overload.
        OperatorDeclaration,

        /// A user-defined conversion.
        ConversionDeclaration,

        /// A class, struct or interface.
        TypeDeclaration,

        /// An enumeration.
        EnumDeclaration,

        /// A named function type.
        DelegateDeclaration,
    }
}

// The base class's properties, on the enum
macro_rules! member_declaration_base {
    ($($variant:ident),* $(,)?) => {
        impl MemberDeclaration {
            /// Its modifiers.
            pub fn modifiers(&self) -> Modifier {
                match self {
                    $( MemberDeclaration::$variant(node) => node.modifiers.get(), )*
                }
            }

            /// Sets its modifiers (a `Cell`: possible once it is shared).
            pub fn set_modifiers(&self, modifiers: Modifier) {
                match self {
                    $( MemberDeclaration::$variant(node) => node.modifiers.set(modifiers), )*
                }
            }

            /// Its name.
            pub fn name(&self) -> &str {
                match self {
                    $( MemberDeclaration::$variant(node) => &node.name, )*
                }
            }

            /// Where the name sits.
            pub fn name_span(&self) -> Span {
                match self {
                    $( MemberDeclaration::$variant(node) => node.name_span, )*
                }
            }

            /// Attributes on it.
            pub fn attributes(&self) -> &[Rc<AttributeSyntax>] {
                match self {
                    $( MemberDeclaration::$variant(node) => &node.attributes, )*
                }
            }

            /// The module it was declared in.
            pub fn module_name(&self) -> &[String] {
                match self {
                    $( MemberDeclaration::$variant(node) => &node.module_name, )*
                }
            }

            /// Sets its name, while it is not yet shared.
            pub fn set_name(&mut self, name: impl Into<String>) {
                let name = name.into();
                match self {
                    $( MemberDeclaration::$variant(node) => Rc::get_mut(node).expect(SHARED).name = name, )*
                }
            }

            /// Sets where its name sits, while it is not yet shared.
            pub fn set_name_span(&mut self, name_span: Span) {
                match self {
                    $( MemberDeclaration::$variant(node) => Rc::get_mut(node).expect(SHARED).name_span = name_span, )*
                }
            }

            /// Sets its attributes, while it is not yet shared.
            pub fn set_attributes(&mut self, attributes: Vec<Rc<AttributeSyntax>>) {
                match self {
                    $( MemberDeclaration::$variant(node) => Rc::get_mut(node).expect(SHARED).attributes = attributes, )*
                }
            }

            /// Sets the module it was declared in, while it is not yet shared.
            pub fn set_module_name(&mut self, module_name: Vec<String>) {
                match self {
                    $( MemberDeclaration::$variant(node) => Rc::get_mut(node).expect(SHARED).module_name = module_name, )*
                }
            }
        }
    };
}

const SHARED: &str = "a declaration is filled in before it is shared";

member_declaration_base!(
    FieldDeclaration,
    MethodDeclaration,
    ConstructorDeclaration,
    OperatorDeclaration,
    ConversionDeclaration,
    TypeDeclaration,
    EnumDeclaration,
    DelegateDeclaration,
);

/// One or more fields sharing a type.
#[derive(Clone, Debug, Default)]
pub struct FieldDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Their type.
    pub r#type: Option<TypeSyntax>,

    /// Whether its type is its initializer's (no type written: `const Styles = StyleSheet.Create(...)`).
    pub inferred: bool,

    /// A script's own `let`: its value only says its type, the script sets it where the line stands.
    pub set_by_script: bool,

    /// A shape's field that may be left out of an object literal (`price?: int`): its default then.
    pub optional: bool,

    /// The names being declared.
    pub declarators: Vec<VariableDeclarator>,
}

/// A method, or one half of a property.
#[derive(Clone, Debug, Default)]
pub struct MethodDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Whether this is the generated body of a file's top-level statements.
    pub is_script_body: bool,

    /// Whether this is a property's getter.
    pub is_property_get: bool,

    /// Whether this is a property's setter.
    pub is_property_set: bool,

    /// What it returns.
    pub return_type: Option<TypeSyntax>,

    /// Whether its return type was left out to be taken from what it returns.
    pub infers_return: bool,

    /// Its type parameters.
    pub type_parameters: Vec<Rc<TypeParameterSyntax>>,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,

    /// Its body, or null when abstract or on an interface.
    pub body: Option<Rc<BlockStatement>>,
}

/// A constructor.
#[derive(Clone, Debug, Default)]
pub struct ConstructorDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,

    /// Its body.
    pub body: Option<Rc<BlockStatement>>,
}

/// An operator overload.
#[derive(Clone, Debug)]
pub struct OperatorDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Which operator.
    pub operator: TokenKind,

    /// Whether it is the indexer.
    pub is_indexer: bool,

    /// Whether it is the indexer's setter.
    pub is_indexer_set: bool,

    /// Whether it is the in-place form, such as `+=`.
    pub is_compound: bool,

    /// What it returns.
    pub return_type: Option<TypeSyntax>,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,

    /// Its body.
    pub body: Option<Rc<BlockStatement>>,
}

impl Default for OperatorDeclaration {
    fn default() -> OperatorDeclaration {
        OperatorDeclaration {
            span: Span::default(),
            modifiers: Cell::default(),
            name: String::new(),
            name_span: Span::default(),
            attributes: Vec::new(),
            module_name: Vec::new(),
            operator: TokenKind::Plus,
            is_indexer: false,
            is_indexer_set: false,
            is_compound: false,
            return_type: None,
            parameters: Vec::new(),
            body: None,
        }
    }
}

/// A user-defined conversion.
#[derive(Clone, Debug)]
pub struct ConversionDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Whether it applies without being asked for.
    pub is_implicit: bool,

    /// What it converts to.
    pub target_type: Option<TypeSyntax>,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,

    /// Its body.
    pub body: Option<Rc<BlockStatement>>,
}

impl Default for ConversionDeclaration {
    fn default() -> ConversionDeclaration {
        ConversionDeclaration {
            span: Span::default(),
            modifiers: Cell::default(),
            name: String::new(),
            name_span: Span::default(),
            attributes: Vec::new(),
            module_name: Vec::new(),
            is_implicit: true,
            target_type: None,
            parameters: Vec::new(),
            body: None,
        }
    }
}

crate::asl_named_enum! {
    /// What kind of type a declaration introduces.
    pub enum TypeDeclarationKind: u8 {
        /// A reference type.
        Class,

        /// A value type.
        Struct,

        /// A contract.
        Interface,
    }
}

/// A class, struct or interface.
#[derive(Clone, Debug, Default)]
pub struct TypeDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Which of the three it is.
    pub kind: TypeDeclarationKind,

    /// Its type parameters.
    pub type_parameters: Vec<Rc<TypeParameterSyntax>>,

    /// What it extends; classes only.
    pub base_type: Option<TypeSyntax>,

    /// What it implements, or what an interface extends.
    pub interfaces: Vec<TypeSyntax>,

    /// Its members, in source order.
    pub members: Vec<MemberDeclaration>,

    /// Written as a shape: `type Card = { title: string, price?: int };` — a class of public fields that
    /// an object literal written where one is wanted becomes (`const card: Card = { title: "Wheat" };`).
    pub is_shape: bool,

    /// For a type alias, `type Direction = "row" | "column";`: the type it names. It declares nothing of
    /// its own; its name means that type.
    pub alias_of: Option<TypeSyntax>,

    /// For a shape written with others (`type PressableProps = Omit<ViewProps, "style"> & { onPress?: Handler };`):
    /// the types whose fields it has as well as its own (its own winning over theirs).
    pub includes: Vec<TypeSyntax>,
}

/// One name in an enumeration.
#[derive(Clone, Debug, Default)]
pub struct EnumMemberSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Its value, or null to follow on from the one before.
    pub value: Option<Expression>,
}

/// An enumeration.
#[derive(Clone, Debug, Default)]
pub struct EnumDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// Whether its members combine as a set of bits.
    pub is_flags: bool,

    /// What its values are stored as.
    pub backing_type: Option<TypeSyntax>,

    /// Its members, in source order.
    pub members: Vec<Rc<EnumMemberSyntax>>,
}

/// A named function type.
#[derive(Clone, Debug, Default)]
pub struct DelegateDeclaration {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// Its modifiers.
    pub modifiers: Cell<Modifier>,

    /// Its name.
    pub name: String,

    /// Where the name sits.
    pub name_span: Span,

    /// Attributes on it.
    pub attributes: Vec<Rc<AttributeSyntax>>,

    /// The module it was declared in.
    pub module_name: Vec<String>,

    /// What it returns.
    pub return_type: Option<TypeSyntax>,

    /// Its type parameters.
    pub type_parameters: Vec<Rc<TypeParameterSyntax>>,

    /// Its parameters.
    pub parameters: Vec<Rc<ParameterSyntax>>,
}

/// Bringing another module's names into scope.
#[derive(Clone, Debug, Default)]
pub struct ImportSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The module's dotted name.
    pub parts: Vec<String>,

    /// The specific names imported, or empty for all of them.
    pub names: Vec<String>,

    /// Where the name list sits.
    pub names_span: Span,
}

/// One source file, parsed.
#[derive(Clone, Debug, Default)]
pub struct CompilationUnitSyntax {
    /// Where this node's text sits in the file.
    pub span: Span,

    /// The module it declares.
    pub module_name: Vec<String>,

    /// Where the module name sits.
    pub module_span: Span,

    /// Its imports.
    pub imports: Vec<Rc<ImportSyntax>>,

    /// The types it declares.
    pub types: Vec<MemberDeclaration>,
}

crate::asl_node!(
    AttributeArgumentSyntax,
    AttributeSyntax,
    ParameterSyntax,
    TypeParameterSyntax,
    FieldDeclaration,
    MethodDeclaration,
    ConstructorDeclaration,
    OperatorDeclaration,
    ConversionDeclaration,
    TypeDeclaration,
    EnumMemberSyntax,
    EnumDeclaration,
    DelegateDeclaration,
    ImportSyntax,
    CompilationUnitSyntax,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::node::HasSpan;

    #[test]
    fn a_declarations_modifiers_change_after_it_is_shared() {
        let mut member = MemberDeclaration::from(MethodDeclaration { name: "f".into(), ..MethodDeclaration::new() });
        member.set_span(Span::new(1, 9));
        member.set_module_name(vec!["Game".into()]);
        member.set_modifiers(Modifier::Async);
        let held = member.clone();
        held.set_modifiers(held.modifiers() | Modifier::Static | Modifier::Private);
        assert_eq!(member.modifiers(), Modifier::Async | Modifier::Static | Modifier::Private);
        assert_eq!(member.name(), "f");
        assert_eq!(member.module_name(), ["Game"]);
        assert_eq!(HasSpan::span(&member), Span::new(1, 9));
        assert!(ConversionDeclaration::new().is_implicit);
        assert_eq!(OperatorDeclaration::new().operator, TokenKind::Plus);
    }
}
