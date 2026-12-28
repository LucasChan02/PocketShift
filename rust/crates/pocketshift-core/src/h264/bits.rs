//! Bit-level reading of NAL unit payloads.

use super::H264Error;

/// Removes the emulation prevention byte from every `00 00 03` sequence,
/// turning a NAL payload back into its raw byte sequence payload (§7.4.1).
pub(super) fn unescape(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len());
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

/// Most-significant-bit-first reader.
pub(super) struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> BitReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// `u(1)`.
    pub(super) fn flag(&mut self) -> Result<bool, H264Error> {
        let byte = self
            .data
            .get(self.position / 8)
            .ok_or(H264Error::Truncated)?;
        let bit = byte >> (7 - self.position % 8) & 1;
        self.position += 1;
        Ok(bit == 1)
    }

    /// `u(n)` for `n` up to 32.
    pub(super) fn bits(&mut self, count: u32) -> Result<u32, H264Error> {
        debug_assert!(count <= 32);
        (0..count).try_fold(0_u32, |value, _| Ok((value << 1) | u32::from(self.flag()?)))
    }

    /// Unsigned Exp-Golomb, `ue(v)` (§9.1).
    pub(super) fn ue(&mut self) -> Result<u32, H264Error> {
        let mut leading_zeros = 0;
        while !self.flag()? {
            leading_zeros += 1;
            if leading_zeros > 31 {
                return Err(H264Error::Invalid("Exp-Golomb code"));
            }
        }
        Ok((1_u32 << leading_zeros) - 1 + self.bits(leading_zeros)?)
    }

    /// `ue(v)` that must not exceed `max`.
    pub(super) fn ue_max(&mut self, max: u32, field: &'static str) -> Result<u32, H264Error> {
        let value = self.ue()?;
        if value > max {
            return Err(H264Error::Invalid(field));
        }
        Ok(value)
    }

    /// Signed Exp-Golomb, `se(v)`: 0, 1, -1, 2, -2, …
    pub(super) fn se(&mut self) -> Result<i32, H264Error> {
        let code = i64::from(self.ue()?);
        let magnitude = (code + 1) / 2;
        let value = if code % 2 == 1 { magnitude } else { -magnitude };
        i32::try_from(value).map_err(|_| H264Error::Invalid("Exp-Golomb code"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_exp_golomb() {
        // 1 | 010 | 011 | 00100 | 00111
        let data = [0b1010_0110, 0b0100_0011, 0b1000_0000];
        let mut reader = BitReader::new(&data);
        for expected in [0, 1, 2, 3, 6] {
            assert_eq!(reader.ue().unwrap(), expected);
        }

        let mut reader = BitReader::new(&data);
        for expected in [0, 1, -1, 2, -3] {
            assert_eq!(reader.se().unwrap(), expected);
        }
    }

    #[test]
    fn rejects_overlong_and_truncated_codes() {
        assert_eq!(
            BitReader::new(&[0; 8]).ue(),
            Err(H264Error::Invalid("Exp-Golomb code"))
        );
        assert_eq!(BitReader::new(&[0x01]).ue(), Err(H264Error::Truncated));
        assert_eq!(BitReader::new(&[]).flag(), Err(H264Error::Truncated));
    }

    #[test]
    fn removes_only_emulation_prevention_bytes() {
        assert_eq!(unescape(&[0, 0, 3, 1]), [0, 0, 1]);
        assert_eq!(unescape(&[0, 0, 3, 0, 0, 3, 0]), [0, 0, 0, 0, 0]);
        assert_eq!(unescape(&[0, 3, 0, 0, 3, 3]), [0, 3, 0, 0, 3]);
        assert_eq!(unescape(&[3, 0, 0]), [3, 0, 0]);
    }
}
