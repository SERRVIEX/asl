use std::sync::LazyLock;

use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::forge::forge_strings::ForgeStrings;

static CRC_TABLE: LazyLock<[u32; 256]> = LazyLock::new(ForgeLibrary::make_crc_table);

/// Security's externs: `Bytes`, `CRC32`, `MD5`, `SHA1`, `SHA256`.
impl ForgeLibrary {
    pub(crate) fn security_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.Security.Bytes.utf8" => Self::bytes_utf8,
            "System.Security.Bytes.hex" => Self::bytes_hex,
            "System.Security.Bytes.shift" => Self::bytes_shift,
            "System.Security.Bytes.rotate" => Self::bytes_rotate,
            "System.Security.CRC32.ofBytes" => Self::crc32_of_bytes,
            "System.Security.CRC32.ofText" => Self::crc32_of_text,
            "System.Security.CRC32.hexOfText" => Self::crc32_hex_of_text,
            "System.Security.MD5.ofBytes" => Self::md5_of_bytes,
            "System.Security.MD5.ofText" => Self::md5_of_text,
            "System.Security.SHA1.ofBytes" => Self::sha1_of_bytes,
            "System.Security.SHA1.ofText" => Self::sha1_of_text,
            "System.Security.SHA256.ofBytes" => Self::sha256_of_bytes,
            "System.Security.SHA256.ofText" => Self::sha256_of_text,
            _ => return None,
        };
        Some(handler)
    }

    // UTF-8 of each code point, a lone surrogate as the three bytes of its own value (the script's own UTF-8)
    pub(crate) fn utf8(units: &[u16]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(units.len());
        for c in Self::code_points(units) {
            if c < 0x80 {
                bytes.push(c as u8);
            } else if c < 0x800 {
                bytes.push((0xC0 | (c >> 6)) as u8);
                bytes.push((0x80 | (c & 0x3F)) as u8);
            } else if c < 0x10000 {
                bytes.push((0xE0 | (c >> 12)) as u8);
                bytes.push((0x80 | ((c >> 6) & 0x3F)) as u8);
                bytes.push((0x80 | (c & 0x3F)) as u8);
            } else {
                bytes.push((0xF0 | (c >> 18)) as u8);
                bytes.push((0x80 | ((c >> 12) & 0x3F)) as u8);
                bytes.push((0x80 | ((c >> 6) & 0x3F)) as u8);
                bytes.push((0x80 | (c & 0x3F)) as u8);
            }
        }

        bytes
    }

    pub(crate) fn hex(bytes: &[u8]) -> String {
        let mut text = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            text.push_str(&format!("{:02x}", b));
        }

        text
    }

    #[inline(never)]
    unsafe fn bytes_utf8(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            let bytes = Self::utf8(ForgeStrings::span(text));
            Self::answer(ip, f, Self::new_bytes(f, &bytes) as u64)
        }
    }

    // An int's four bytes as hex, the high byte first or the low byte first
    #[inline(never)]
    unsafe fn bytes_hex(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = Self::word(f, (*ip).b) as i64 as i32;
        let bytes = if Self::word(f, (*ip).c) != 0 { value.to_be_bytes() } else { value.to_le_bytes() };
        Self::answer_str(ip, f, &Self::hex(&bytes))
    }

    // Right shift with no sign; by 0 is the value itself
    #[inline(never)]
    unsafe fn bytes_shift(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = Self::word(f, (*ip).b) as i64 as i32;
        let by = Self::word(f, (*ip).c) as i64 as i32;
        // C# masks a 32-bit shift's count to its low five bits
        Self::answer_long(ip, f, (if by == 0 { value } else { ((value as u32) >> (by & 31)) as i32 }) as i64)
    }

    // Left rotation
    #[inline(never)]
    unsafe fn bytes_rotate(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let value = Self::word(f, (*ip).b) as i64 as i32 as u32;
        let by = Self::word(f, (*ip).c) as i64 as i32;
        Self::answer_long(ip, f, value.rotate_left((by & 31) as u32) as i32 as i64)
    }

    // The reversed polynomial, which is what makes this the CRC zip, png and gzip mean
    pub(crate) fn make_crc_table() -> [u32; 256] {
        let mut table = [0u32; 256];
        for i in 0..256u32 {
            let mut c = i;
            for _ in 0..8 {
                c = if (c & 1) != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
            }

            table[i as usize] = c;
        }

        table
    }

    pub(crate) fn crc32(bytes: &[u8]) -> i32 {
        let table = &*CRC_TABLE;
        let mut crc = 0xFFFFFFFFu32;
        for &b in bytes {
            crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
        }

        (crc ^ 0xFFFFFFFF) as i32
    }

    #[inline(never)]
    unsafe fn crc32_of_bytes(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = Self::r#ref(f, (*ip).b);
        if array.is_null() { Self::no_array(ip, f) } else { Self::answer_long(ip, f, Self::crc32(Self::bytes(array)) as i64) }
    }

    #[inline(never)]
    unsafe fn crc32_of_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_long(ip, f, Self::crc32(&Self::utf8(ForgeStrings::span(text))) as i64)
        }
    }

    #[inline(never)]
    unsafe fn crc32_hex_of_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            return Self::no_string(ip, f);
        }

        let bytes = Self::crc32(&Self::utf8(ForgeStrings::span(text))).to_be_bytes();
        Self::answer_str(ip, f, &Self::hex(&bytes))
    }

    // A digest as the library's words: SHA's big-endian, MD5's little-endian
    unsafe fn words(ip: *mut ForgeInstruction, f: *mut u64, digest: &[u8], big_endian: bool) -> *mut ForgeInstruction {
        let mut words = vec![0i32; digest.len() / 4];
        for (i, word) in words.iter_mut().enumerate() {
            let four = [digest[i * 4], digest[i * 4 + 1], digest[i * 4 + 2], digest[i * 4 + 3]];
            *word = if big_endian { i32::from_be_bytes(four) } else { i32::from_le_bytes(four) };
        }

        Self::answer(ip, f, Self::new_ints(f, &words) as u64)
    }

    #[inline(never)]
    unsafe fn md5_of_bytes(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = Self::r#ref(f, (*ip).b);
        if array.is_null() { Self::no_array(ip, f) } else { Self::words(ip, f, &md5_hash_data(Self::bytes(array)), false) }
    }

    #[inline(never)]
    unsafe fn md5_of_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_str(ip, f, &Self::hex(&md5_hash_data(&Self::utf8(ForgeStrings::span(text)))))
        }
    }

    #[inline(never)]
    unsafe fn sha1_of_bytes(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = Self::r#ref(f, (*ip).b);
        if array.is_null() { Self::no_array(ip, f) } else { Self::words(ip, f, &sha1_hash_data(Self::bytes(array)), true) }
    }

    #[inline(never)]
    unsafe fn sha1_of_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_str(ip, f, &Self::hex(&sha1_hash_data(&Self::utf8(ForgeStrings::span(text)))))
        }
    }

    #[inline(never)]
    unsafe fn sha256_of_bytes(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let array = Self::r#ref(f, (*ip).b);
        if array.is_null() { Self::no_array(ip, f) } else { Self::words(ip, f, &sha256_hash_data(Self::bytes(array)), true) }
    }

    #[inline(never)]
    unsafe fn sha256_of_text(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let text = Self::r#ref(f, (*ip).b);
        if text.is_null() {
            Self::no_string(ip, f)
        } else {
            Self::answer_str(ip, f, &Self::hex(&sha256_hash_data(&Self::utf8(ForgeStrings::span(text)))))
        }
    }
}

// ---- the digests (.NET's System.Security.Cryptography; std has none) ---------------------------------------------

// The message padded as MD5 and SHA pad it: a one bit, zeros, and the length in bits in the last eight bytes
fn padded(bytes: &[u8], big_endian: bool) -> Vec<u8> {
    let mut message = bytes.to_vec();
    let bits = (bytes.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }

    message.extend_from_slice(&if big_endian { bits.to_be_bytes() } else { bits.to_le_bytes() });
    message
}

/// `MD5.HashData` (RFC 1321).
pub(crate) fn md5_hash_data(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in padded(bytes, false).chunks(64) {
        let m: Vec<u32> = (0..16).map(|i| u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (mut f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());
    digest
}

/// `SHA1.HashData` (FIPS 180-4).
pub(crate) fn sha1_hash_data(bytes: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    for chunk in padded(bytes, true).chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }

        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5A827999u32),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut digest = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }

    digest
}

/// `SHA256.HashData` (FIPS 180-4).
pub(crate) fn sha256_hash_data(bytes: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
        0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
        0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
        0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    for chunk in padded(bytes, true).chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }

        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }

        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let temp1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let temp2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(temp1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = temp1.wrapping_add(temp2);
        }

        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }

    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_match_the_known_answers() {
        assert_eq!(ForgeLibrary::hex(&md5_hash_data(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(ForgeLibrary::hex(&md5_hash_data(b"The quick brown fox jumps over the lazy dog")), "9e107d9d372bb6826bd81d3542a419d6");
        assert_eq!(ForgeLibrary::hex(&sha1_hash_data(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            ForgeLibrary::hex(&sha256_hash_data(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(ForgeLibrary::crc32(b"123456789") as u32, 0xCBF43926);
    }
}
