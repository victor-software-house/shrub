use std::str;

use proptest::prelude::*;

use super::parse_count;

proptest! {
    #[test]
    fn a_count_parses_with_or_without_its_newline(count: u64) {
        prop_assert_eq!(parse_count(count.to_string().as_bytes()), Some(count));
        prop_assert_eq!(parse_count(format!("{count}\n").as_bytes()), Some(count));
    }

    #[test]
    fn anything_parsed_is_the_decimal_it_reads(bytes: Vec<u8>) {
        if let Some(count) = parse_count(&bytes) {
            let digits = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
            prop_assert!(digits.iter().all(u8::is_ascii_digit));
            let text = str::from_utf8(digits).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(text.parse::<u64>().ok(), Some(count));
        }
    }

    #[test]
    fn a_count_with_anything_else_does_not_parse(
        count: u64,
        junk in "[^0-9]{1,4}",
    ) {
        prop_assume!(junk != "\n");
        let text = format!("{count}{junk}");
        prop_assert_eq!(parse_count(text.as_bytes()), None);
    }
}

#[test]
fn empty_and_overflowing_counts_do_not_parse() {
    assert_eq!(parse_count(b""), None);
    assert_eq!(parse_count(b"\n"), None);
    assert_eq!(parse_count(b"18446744073709551616"), None);
    assert_eq!(parse_count(b"max\n"), None);
}
