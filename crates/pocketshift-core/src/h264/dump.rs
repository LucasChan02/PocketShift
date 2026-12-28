//! The text ffprobe prints for `-show_data`. Ports `hexdump_bytes()`.

/// Width of the hex column: eight groups of four digits and a space.
const HEX_COLUMN: usize = 40;

/// Decodes lines such as `00000000: 0164 001e ...  .d..`; `None` if a line is
/// not in that form.
pub fn decode_hexdump(dump: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for line in dump.lines().filter(|line| !line.trim().is_empty()) {
        let (_, rest) = line.split_once(": ")?;
        let digits: Vec<u8> = rest
            .bytes()
            .take(HEX_COLUMN)
            .filter(|byte| !byte.is_ascii_whitespace())
            .collect();
        for pair in digits.chunks(2) {
            let [high, low] = pair else { return None };
            let nibble = |digit: &u8| char::from(*digit).to_digit(16);
            bytes.push((nibble(high)? * 16 + nibble(low)?) as u8);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_full_and_partial_lines() {
        let dump = "\n00000000: 014d 401e ffe1 0017 674d 401e da07 823b  .M@.....gM@....;\n00000010: 0110 00                                  ...\n";
        let bytes = decode_hexdump(dump).unwrap();
        assert_eq!(bytes.len(), 19);
        assert_eq!(&bytes[..4], [0x01, 0x4d, 0x40, 0x1e]);
        assert_eq!(&bytes[16..], [0x01, 0x10, 0x00]);
        assert_eq!(decode_hexdump("garbage"), None);
    }
}
