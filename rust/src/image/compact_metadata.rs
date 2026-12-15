//! Fully verified library metadata kept as its packed ASLX bytes and
//! integer offsets. A definition asked for is decoded for the moment; unused definitions never become symbols.
//! Ordinary program files go on through the complete reader and linker.

use std::rc::Rc;

use super::codec::{ASLXCodec, ASLXException, ASLXResult, ReaderSpan};
use super::file::*;
use super::verifier::ASLXVerifier;

/// Where each record starts, noted while the catalog is read and verified.
#[derive(Default)]
pub(crate) struct ASLXMetadataOffsets {
    pub definitions: Vec<usize>,
    pub types: Vec<usize>,
}

/// A verified catalog: its bytes, where its records are, and the rest of its tables.
pub struct ASLXCompactMetadata {
    bytes: Box<[u8]>,
    offsets: ASLXMetadataOffsets,

    /// The catalog's header, strings, imports and files; its record lists are empty.
    file: Rc<ASLXFile>,
}

impl ASLXCompactMetadata {
    /// Reads and verifies a catalog, keeping its own copy of the bytes checked (what the caller does with its bytes
    /// later cannot change a record decoded after).
    pub fn read_verified(bytes: &[u8]) -> ASLXResult<ASLXCompactMetadata> {
        ASLXCompactMetadata::take_verified(bytes.to_vec())
    }

    /// Reads and verifies a catalog, taking its bytes: only a loader that made them for this passes them.
    pub fn take_verified(owned: Vec<u8>) -> ASLXResult<ASLXCompactMetadata> {
        let mut offsets = ASLXMetadataOffsets::default();
        let mut file = ASLXCodec::read_with_offsets(&owned, true, Some(&mut offsets))?;
        let problems = ASLXVerifier::verify(&file);
        if !problems.is_empty() {
            return Err(ASLXException::new(problems));
        }

        if file.flags & ASLXFormat::FLAG_NO_STANDARD_LIBRARY == 0 || !file.functions.is_empty() {
            return Err(ASLXException::one("a compact runtime catalog must contain only self-contained metadata"));
        }

        // The rich records, and what held them, go once they are verified
        file.definitions = Vec::new();
        file.types = Vec::new();
        Ok(ASLXCompactMetadata { bytes: owned.into_boxed_slice(), offsets, file: Rc::new(file) })
    }

    /// The catalog's header, strings, imports and files (no records).
    pub fn file(&self) -> &Rc<ASLXFile> {
        &self.file
    }

    /// How many definitions it has.
    pub fn definition_count(&self) -> usize {
        self.offsets.definitions.len()
    }

    /// How many types it has.
    pub fn type_count(&self) -> usize {
        self.offsets.types.len()
    }

    /// A definition, decoded now.
    pub fn definition(&self, index: usize) -> ASLXDefinition {
        let mut reader = ReaderSpan::new(&self.bytes[self.offsets.definitions[index]..], "catalog TYPES");
        ASLXCodec::read_definition(&mut reader, &self.file.strings).expect("a verified catalog's definition decodes")
    }

    /// A definition's kind, name, container, own arity and file, without decoding the rest (what names are indexed
    /// by).
    pub fn definition_header(&self, index: usize) -> (u8, &str, i32, i32, i32) {
        let mut reader = ReaderSpan::new(&self.bytes[self.offsets.definitions[index]..], "catalog TYPES");
        let header = (|| -> ASLXResult<(u8, &str, i32, i32, i32)> {
            let kind = reader.byte()?;
            let name = self.file.strings[reader.uvar()? as usize].as_str();
            let container = reader.r#ref()?;
            reader.uvar()?; // modifiers
            let file = reader.uvar()?;
            let mut arity = 0;
            if kind == ASLXDefinition::TYPE_KIND {
                reader.byte()?; // aggregate kind
                arity = reader.uvar()?;
            }

            Ok((kind, name, container, arity, file))
        })();
        header.expect("a verified catalog's definition decodes")
    }

    /// A type, decoded now.
    pub fn r#type(&self, index: usize) -> ASLXTypeRef {
        let mut reader = ReaderSpan::new(&self.bytes[self.offsets.types[index]..], "catalog TYPEREFS");
        ASLXCodec::read_type(&mut reader, &self.file.strings).expect("a verified catalog's type decodes")
    }
}
