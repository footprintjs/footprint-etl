//! A short number for a text: FNV-1a. It finds a page that was cut off, and it gives the same message the same name. It does not stop
//! anybody who wants to cheat.

pub(crate) fn checksum<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    parts.into_iter().flatten().fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::checksum;

    #[test]
    fn it_gives_the_numbers_that_everybody_knows() {
        assert_eq!([checksum([]), checksum([&b"a"[..]]), checksum([&b"foo"[..], b"bar"])], [0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c, 0x8594_4171_f739_67e8]);
    }
}
