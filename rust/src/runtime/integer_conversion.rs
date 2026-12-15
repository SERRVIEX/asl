/// A real truncated toward zero and wrapped to its low 64 bits. Narrower integers keep their low bits.
pub struct IntegerConversion;

impl IntegerConversion {
    #[inline(always)]
    pub fn from_real(value: f64) -> i64 {
        if (-9223372036854775808.0..9223372036854775808.0).contains(&value) {
            value as i64
        } else {
            IntegerConversion::wrapped(value)
        }
    }

    fn wrapped(value: f64) -> i64 {
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7FF) as i32 - 1023;
        // Outside the signed range, all remaining integer bits come from the significand shifted left.
        // At 2^116 even its lowest bit is beyond 64 bits; this includes NaN and both infinities.
        if exponent >= 116 {
            return 0;
        }

        // C# masks a shift count to six bits; past 63 every significand bit is beyond 64 bits anyway
        let shift = (exponent - 52) as u32;
        let integer = if shift >= 64 { 0 } else { ((bits & 0xF_FFFF_FFFF_FFFF) | 0x10_0000_0000_0000) << (shift & 63) };
        (if bits >> 63 == 0 { integer } else { 0u64.wrapping_sub(integer) }) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::IntegerConversion;

    #[test]
    fn wraps_like_csharp() {
        assert_eq!(IntegerConversion::from_real(1.9), 1);
        assert_eq!(IntegerConversion::from_real(-1.9), -1);
        assert_eq!(IntegerConversion::from_real(f64::NAN), 0);
        assert_eq!(IntegerConversion::from_real(f64::INFINITY), 0);
        // 2^63 wraps to i64::MIN; 2^64 keeps no low bits
        assert_eq!(IntegerConversion::from_real(9223372036854775808.0), i64::MIN);
        assert_eq!(IntegerConversion::from_real(18446744073709551616.0), 0);
        assert_eq!(IntegerConversion::from_real(18446744073709551616.0 + 4096.0), 4096);
    }
}
