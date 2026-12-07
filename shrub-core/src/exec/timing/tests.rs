use super::*;

#[test]
fn test_format_time() {
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(0)),
        "0m0.000s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(1)),
        "0m0.001s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(123)),
        "0m0.123s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(1234)),
        "0m1.234s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(12345)),
        "0m12.345s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(123_456)),
        "2m3.456s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_millis(1_234_567)),
        "20m34.567s"
    );

    assert_eq!(
        format_duration_non_posixly(&Duration::from_micros(1)),
        "0m0.000s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_micros(999)),
        "0m0.000s"
    );
    assert_eq!(
        format_duration_non_posixly(&Duration::from_micros(1001)),
        "0m0.001s"
    );
}
