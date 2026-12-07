use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::*;

fn utc(rfc3339: &str) -> Result<Zoned, error::Error> {
    Ok(rfc3339.parse::<Timestamp>()?.to_zoned(TimeZone::UTC))
}

#[test]
fn test_format_time() -> Result<(), error::Error> {
    // Create a well-known test date/time.
    let dt = utc("2024-12-25T13:34:56.789Z")?;

    assert_eq!(
        format_time(&dt, &PromptTimeFormat::TwelveHourAM)?,
        "01:34 PM"
    );
    assert_eq!(
        format_time(&dt, &PromptTimeFormat::TwentyFourHourHHMMSS)?,
        "13:34:56"
    );
    assert_eq!(
        format_time(&dt, &PromptTimeFormat::TwelveHourHHMMSS)?,
        "01:34:56"
    );
    Ok(())
}

#[test]
fn test_format_date() -> Result<(), error::Error> {
    // Create a well-known test date/time.
    let dt = utc("2024-12-25T12:34:56.789Z")?;

    assert_eq!(
        format_date(&dt, &PromptDateFormat::WeekdayMonthDate)?,
        "Wed Dec 25"
    );
    assert_eq!(
        format_date(
            &dt,
            &PromptDateFormat::Custom(String::from("%Y-%m-%d %H:%M:%S"))
        )?,
        "2024-12-25 12:34:56"
    );
    Ok(())
}
