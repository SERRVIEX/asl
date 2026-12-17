//! Scripts compiled ahead of time into the program that ships them ([`ForgeAOT`]).

mod flow;
mod forge_aot;
mod method;

pub use forge_aot::{ForgeAOT, GeneratedCode};
