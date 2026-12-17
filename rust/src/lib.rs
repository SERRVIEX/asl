#![allow(non_snake_case, non_camel_case_types)]
// Forge is C#'s unsafe interpreter step for step: its handlers take the frame as a raw pointer, as the C#'s
// `ulong*`, and symbols are identity-hashed handles over cells, as C#'s objects are hashed by reference
#![allow(clippy::missing_safety_doc, clippy::not_unsafe_ptr_arg_deref, clippy::mutable_key_type)]

pub mod aot;
pub mod asl_expose_attribute;
pub mod bytecode;
pub mod diagnostics;
pub mod forge;
pub mod image;
pub mod lexing;
pub mod memory_guard;
pub mod parsing;
pub mod runtime;
pub mod scripting;
pub mod semantics;
pub mod source;
pub mod syntax;
