//! Structural checks on the same fixture and deterministic mutations as ASLXContainerTests.cs.

mod support;

use asl::image::{codec::ASLXCodec, file::ASLXFormat, ASLX};
use support::fact;

const IMAGE: &[u8] = include_bytes!("../../csharp/Tests/fixtures/empty.aslx");
const ENTRY_SIZE: usize = 12;

fn word(at: usize) -> u32 {
    u32::from_le_bytes(IMAGE[at..at + 4].try_into().unwrap())
}

fn refused(mut image: Vec<u8>, reason: &str, description: &str) {
    // Reach the structural checks with a valid checksum. Check never runs initializers.
    let hash = ASLXCodec::content_hash(&image);
    image[48..80].copy_from_slice(&hash);
    let problems = ASLX::check(&image, None);
    assert!(
        problems.len() == 1 && problems[0].contains(reason),
        "{description} expected '{reason}', got {problems:?}"
    );
}

#[test]
fn directory_mutations_are_refused() {
    fact("ASL.Tests.Unit.ASLXContainerTests.DirectoryMutationsAreRefused", || {
        assert!(ASLX::check(IMAGE, None).is_empty());
        let count = word(12) as usize;
        assert_eq!(count, 10); // All section IDs are present, in order, including DEBUG.

        // Cover every ID, offset and length. Any change to one word breaks the contiguous directory.
        let mut state = 0x41534C58u32;
        let start = ASLXFormat::HEADER_SIZE;
        for at in (start..start + count * ENTRY_SIZE).step_by(4) {
            let value = word(at);
            for i in 0..20 {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let replacement = match i {
                    0 => 0,
                    1 => value - 1,
                    2 => value + 1,
                    3 => u32::MAX,
                    _ => value ^ (state | 1),
                };
                let mut image = IMAGE.to_vec();
                image[at..at + 4].copy_from_slice(&replacement.to_le_bytes());
                refused(image, "section", &format!("directory byte {at}, value {replacement}"));
            }
        }
        Ok(())
    });
}

#[test]
fn header_and_directory_must_agree() {
    fact("ASL.Tests.Unit.ASLXContainerTests.HeaderAndDirectoryMustAgree", || {
        let mut flags = IMAGE.to_vec();
        flags[10] ^= ASLXFormat::FLAG_DEBUG as u8;
        refused(flags, "DEBUG", "debug flag cleared");

        let mut count = IMAGE.to_vec();
        count[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        refused(count, "directory", "section count");

        let mut trailing = IMAGE.to_vec();
        trailing.push(0);
        refused(trailing, "after the last section", "trailing byte");
        Ok(())
    });
}

#[test]
fn string_count_must_use_canonical_encoding() {
    fact("ASL.Tests.Unit.ASLXContainerTests.StringCountMustUseCanonicalEncoding", || {
        let strings = word(ASLXFormat::HEADER_SIZE + ENTRY_SIZE + 4) as usize;
        for length in 2..=10 {
            let mut image = IMAGE.to_vec();
            image[strings..strings + length - 1].fill(0x80);
            image[strings + length - 1] = 0;
            refused(image, "overlong", &format!("string count encoded in {length} bytes"));
        }

        let mut overflow = IMAGE.to_vec();
        overflow[strings..strings + 9].fill(0x80);
        overflow[strings + 9] = 2;
        refused(overflow, "64 bits", "overflowing string count");
        Ok(())
    });
}
