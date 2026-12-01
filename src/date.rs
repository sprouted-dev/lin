use std::num::IntErrorKind;
use std::ops::RangeInclusive;
use std::sync::OnceLock;

use anyhow::{Result, bail};
use thiserror::Error;
use time::{Duration, OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

static LOCAL_OFFSET: OnceLock<UtcOffset> = OnceLock::new();

/// Years RFC 3339 can write. `time` holds dates back to year -9999, but
/// formatting one before year 0 fails with an error that names neither the
/// input nor the cause, so shorthand that lands outside this range is
/// reported as [`OutOfRange`] first.
const RFC3339_YEARS: RangeInclusive<i32> = 0..=9999;

/// Relative input that is well-formed but lands outside [`RFC3339_YEARS`],
/// including spans too large to compute at all.
#[derive(Debug, Error, PartialEq, Eq)]
enum OutOfRange {
    #[error("Date '{0}' is out of range: too far in the past")]
    Past(String),
    #[error("Due date '{0}' is out of range: too far in the future")]
    DueDate(String),
    #[error("Duration '{duration}' from '{start}' is out of range: too far in the future")]
    Duration { start: String, duration: String },
}

/// Captures the system's UTC offset for the rest of the process.
///
/// Must be called from `main` *before* the async runtime starts: `time`
/// refuses to read the system timezone once the process is multi-threaded, so
/// calling this later silently falls back to UTC. Falls back to UTC if the
/// offset is unavailable (e.g. no timezone configured).
pub fn init_local_offset() {
    let _ = LOCAL_OFFSET.set(UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC));
}

/// Now, in the offset captured by [`init_local_offset`] (UTC if uninitialized).
fn now_local() -> OffsetDateTime {
    let offset = LOCAL_OFFSET.get().copied().unwrap_or(UtcOffset::UTC);
    OffsetDateTime::now_utc().to_offset(offset)
}

/// Parses a date string into an ISO 8601 formatted string for the Linear API.
///
/// Accepts:
/// - ISO 8601 dates: `2026-03-24`, `2026-03-24T10:00:00Z`
/// - Relative shorthand: `3d` (3 days ago), `1w` (1 week ago), `2h` (2 hours ago)
///
/// Shorthand reaching back before year 0000 is an error, not a panic.
pub fn parse_date(input: &str) -> Result<String> {
    parse_date_at(input, OffsetDateTime::now_utc())
}

/// [`parse_date`], counting relative shorthand back from `now`.
fn parse_date_at(input: &str, now: OffsetDateTime) -> Result<String> {
    let input = input.trim();

    // Try relative shorthand first (e.g., 3d, 1w, 2h)
    if let Some(span) = Shorthand::parse_positive(input) {
        let target = span
            .before(now)
            .ok_or_else(|| OutOfRange::Past(input.to_string()))?;
        return Ok(target.format(&Rfc3339)?);
    }

    // Try ISO 8601 date-only format (YYYY-MM-DD)
    if input.len() == 10 && input.chars().nth(4) == Some('-') && input.chars().nth(7) == Some('-') {
        // Validate by parsing
        let parts: Vec<&str> = input.split('-').collect();
        if parts.len() == 3 {
            let year: i32 = parts[0]
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid year"))?;
            let month: u8 = parts[1]
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid month"))?;
            let day: u8 = parts[2]
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid day"))?;

            if !(1..=12).contains(&month) {
                bail!("Invalid month: {}", month);
            }
            if !(1..=31).contains(&day) {
                bail!("Invalid day: {}", day);
            }

            // Return as ISO 8601 with midnight UTC
            return Ok(format!("{:04}-{:02}-{:02}T00:00:00Z", year, month, day));
        }
    }

    // Try full ISO 8601 datetime (already valid for Linear API)
    if input.contains('T') {
        // Validate by attempting to parse as RFC 3339
        match OffsetDateTime::parse(input, &Rfc3339) {
            Ok(dt) => return Ok(dt.format(&Rfc3339)?),
            Err(_) => {
                // Try adding Z if missing timezone
                let with_z =
                    if !input.ends_with('Z') && !input.contains('+') && !input.contains('-') {
                        format!("{}Z", input)
                    } else {
                        input.to_string()
                    };
                if let Ok(dt) = OffsetDateTime::parse(&with_z, &Rfc3339) {
                    return Ok(dt.format(&Rfc3339)?);
                }
            }
        }
    }

    bail!(
        "Invalid date format: '{}'. Expected ISO 8601 (e.g., 2026-03-24) or relative (e.g., 3d, 1w, 2h)",
        input
    )
}

/// Parses a date string and returns it as YYYY-MM-DD (TimelessDate).
///
/// Accepts the same inputs as [`parse_date`] but discards the time portion.
/// Use this for Linear API fields typed as `TimelessDate` (e.g., project
/// `startDate` / `targetDate`).
pub fn parse_date_only(input: &str) -> Result<String> {
    let full = parse_date(input)?;
    Ok(full[..10].to_string())
}

/// Parses a *deadline* date string and returns it as YYYY-MM-DD (TimelessDate).
///
/// Same inputs as [`parse_date_only`], with three differences, all because a
/// deadline names a calendar day the user is looking forward to rather than a
/// timestamp in the past:
/// - relative shorthand counts **forward**: `1w` is a week from today
/// - it counts from the *local* day (see [`init_local_offset`]), so `1d` is
///   tomorrow by the user's calendar, not by UTC's
/// - zero is valid: `0d` means today
///
/// Note `1m` is 30 days, not a calendar month — inherited from the shorthand
/// the list filters use. Shorthand reaching past year 9999 is an error, not a
/// panic.
pub fn parse_future_date_only(input: &str) -> Result<String> {
    let input = input.trim();

    // Not relative shorthand at all — try the absolute formats.
    let Some(span) = Shorthand::parse(input) else {
        return parse_date_only(input);
    };
    if span.count < 0 {
        bail!(
            "Due date '{}' is negative; a due date must not be in the past",
            input
        );
    }
    let target = span
        .after(now_local())
        .ok_or_else(|| OutOfRange::DueDate(input.to_string()))?;
    Ok(target.format(&Rfc3339)?[..10].to_string())
}

/// Adds a relative duration (e.g., "1w", "10d") to an ISO 8601 date string.
///
/// Errors if the duration is not positive shorthand or the end date lands
/// past year 9999.
pub fn add_duration_to_date(date_str: &str, duration_str: &str) -> Result<String> {
    let span = Shorthand::parse_positive(duration_str).ok_or_else(|| {
        anyhow::anyhow!(
            "Invalid duration: '{}'. Expected format like 1w, 2w, 10d",
            duration_str
        )
    })?;
    let start = parse_date(date_str)?;
    let start_dt = OffsetDateTime::parse(&start, &Rfc3339)?;
    let end = span.after(start_dt).ok_or_else(|| OutOfRange::Duration {
        start: date_str.to_string(),
        duration: duration_str.to_string(),
    })?;
    Ok(end.format(&Rfc3339)?)
}

/// Relative shorthand: a signed count of hours (`h`), days (`d`), weeks (`w`)
/// or months (`m`, a flat 30 days rather than a calendar month).
struct Shorthand {
    count: i64,
    unit_seconds: i64,
}

impl Shorthand {
    /// Splits `input` into count and unit, or `None` if it is not shorthand.
    ///
    /// A count too long for `i64` saturates, and every unit overflows at that
    /// count, so it reports as out of range rather than as an unknown format.
    fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        let unit_seconds = match input.chars().last()? {
            'h' => 3_600,
            'd' => 86_400,
            'w' => 7 * 86_400,
            'm' => 30 * 86_400,
            _ => return None,
        };
        // Every unit is one ASCII byte, so this cut falls on a char boundary.
        let count = match input[..input.len() - 1].parse::<i64>() {
            Ok(count) => count,
            Err(e) => match e.kind() {
                IntErrorKind::PosOverflow => i64::MAX,
                IntErrorKind::NegOverflow => i64::MIN,
                _ => return None,
            },
        };
        Some(Self {
            count,
            unit_seconds,
        })
    }

    /// Shorthand with a count of at least one, as a span into the past or a
    /// duration requires. Zero and negative counts are `None`, left for the
    /// caller to reject along with any other unrecognised input.
    fn parse_positive(input: &str) -> Option<Self> {
        Self::parse(input).filter(|span| span.count > 0)
    }

    /// `from` moved back by this span, or `None` if that leaves
    /// [`RFC3339_YEARS`].
    fn before(&self, from: OffsetDateTime) -> Option<OffsetDateTime> {
        from.checked_sub(self.duration()?).filter(is_rfc3339_year)
    }

    /// `from` moved forward by this span, or `None` if that leaves
    /// [`RFC3339_YEARS`].
    fn after(&self, from: OffsetDateTime) -> Option<OffsetDateTime> {
        from.checked_add(self.duration()?).filter(is_rfc3339_year)
    }

    /// The span as a [`Duration`], or `None` if it overflows `i64` seconds.
    fn duration(&self) -> Option<Duration> {
        self.count
            .checked_mul(self.unit_seconds)
            .map(Duration::seconds)
    }
}

fn is_rfc3339_year(dt: &OffsetDateTime) -> bool {
    RFC3339_YEARS.contains(&dt.year())
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::*;

    /// Well-formed shorthand that no date reaches in either direction, for
    /// each unit: spans that overflow `i64` seconds, spans that fit but pass
    /// year ±9999, and a count too long for `i64` at all.
    const OUT_OF_RANGE_SHORTHAND: [&str; 9] = [
        "3000000000000000h",
        "200000000000000d",
        "100000000000000w",
        // An unchecked `* 30` wraps this to -1000 days: a date the other way.
        "6148914691236517172m",
        "9999999999h",
        "9999999999d",
        "9999999999w",
        "9999999999m",
        "99999999999999999999d",
    ];

    /// The [`OutOfRange`] a parse failed with; panics showing the actual
    /// outcome if it succeeded or failed some other way.
    fn expect_out_of_range(result: Result<String>) -> OutOfRange {
        match result {
            Ok(date) => panic!("expected out of range, got {date}"),
            Err(err) => err
                .downcast()
                .unwrap_or_else(|err| panic!("expected out of range, got: {err}")),
        }
    }

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).unwrap()
    }

    #[test]
    fn parse_iso_date() {
        let result = parse_date("2026-03-24").unwrap();
        assert_eq!(result, "2026-03-24T00:00:00Z");
    }

    #[test]
    fn parse_iso_datetime() {
        let result = parse_date("2026-03-24T10:30:00Z").unwrap();
        assert!(result.contains("2026-03-24"));
        assert!(result.contains("10:30:00"));
    }

    #[test]
    fn parse_relative_days() {
        let result = parse_date("3d").unwrap();
        // Should be a valid RFC3339 timestamp
        assert!(result.contains("T"));
        assert!(result.ends_with("Z"));
    }

    #[test]
    fn parse_relative_weeks() {
        let result = parse_date("1w").unwrap();
        assert!(result.contains("T"));
        assert!(result.ends_with("Z"));
    }

    #[test]
    fn parse_relative_hours() {
        let result = parse_date("2h").unwrap();
        assert!(result.contains("T"));
        assert!(result.ends_with("Z"));
    }

    #[test]
    fn invalid_date_errors() {
        assert!(parse_date("invalid").is_err());
        assert!(parse_date("2026-13-01").is_err()); // Invalid month
        assert!(parse_date("2026-01-32").is_err()); // Invalid day
    }

    #[test]
    fn parse_relative_months() {
        let result = parse_date("2m").unwrap();
        assert!(result.contains("T"));
        assert!(result.ends_with("Z"));
    }

    #[test]
    fn zero_relative_fails() {
        assert!(parse_date("0d").is_err());
    }

    #[test]
    fn negative_relative_fails() {
        assert!(parse_date("-3d").is_err());
    }

    #[test]
    fn relative_beyond_any_date_is_out_of_range() {
        for input in OUT_OF_RANGE_SHORTHAND {
            assert_eq!(
                expect_out_of_range(parse_date(input)),
                OutOfRange::Past(input.to_string()),
                "{input}"
            );
        }
    }

    #[test]
    fn relative_reaches_back_to_year_zero_and_no_further() {
        let now = date(2026, Month::December, 1).midnight().assume_utc();
        let days_to_year_zero = (now.date() - date(0, Month::January, 1)).whole_days();

        let year_zero = format!("{days_to_year_zero}d");
        assert_eq!(
            parse_date_at(&year_zero, now).unwrap(),
            "0000-01-01T00:00:00Z"
        );

        let year_minus_one = format!("{}d", days_to_year_zero + 1);
        assert_eq!(
            expect_out_of_range(parse_date_at(&year_minus_one, now)),
            OutOfRange::Past(year_minus_one)
        );
    }

    #[test]
    fn relative_ending_in_multibyte_char_is_rejected_without_panicking() {
        // Cutting the last *byte* off "3é" would split the 'é'.
        assert!(parse_date("3é").is_err());
        assert!(parse_future_date_only("3é").is_err());
    }

    #[test]
    fn add_duration_one_week() {
        let result = add_duration_to_date("2026-04-07", "1w").unwrap();
        assert!(result.starts_with("2026-04-14"));
    }

    #[test]
    fn add_duration_ten_days() {
        let result = add_duration_to_date("2026-04-01", "10d").unwrap();
        assert!(result.starts_with("2026-04-11"));
    }

    #[test]
    fn add_duration_invalid() {
        assert!(add_duration_to_date("2026-04-01", "abc").is_err());
    }

    #[test]
    fn add_duration_zero_or_negative_is_invalid() {
        assert!(add_duration_to_date("2026-04-01", "0w").is_err());
        assert!(add_duration_to_date("2026-04-01", "-1w").is_err());
    }

    #[test]
    fn add_duration_beyond_any_date_is_out_of_range() {
        for duration in OUT_OF_RANGE_SHORTHAND {
            assert_eq!(
                expect_out_of_range(add_duration_to_date("2026-01-01", duration)),
                OutOfRange::Duration {
                    start: "2026-01-01".to_string(),
                    duration: duration.to_string(),
                },
                "{duration}"
            );
        }
    }

    #[test]
    fn add_duration_reaches_year_9999_and_no_further() {
        assert_eq!(
            add_duration_to_date("9999-12-01", "30d").unwrap(),
            "9999-12-31T00:00:00Z"
        );
        assert_eq!(
            expect_out_of_range(add_duration_to_date("9999-12-01", "31d")),
            OutOfRange::Duration {
                start: "9999-12-01".to_string(),
                duration: "31d".to_string(),
            }
        );
    }

    #[test]
    fn parse_date_only_iso() {
        assert_eq!(parse_date_only("2026-03-24").unwrap(), "2026-03-24");
    }

    #[test]
    fn parse_date_only_iso_datetime() {
        assert_eq!(
            parse_date_only("2026-03-24T10:30:00Z").unwrap(),
            "2026-03-24"
        );
    }

    #[test]
    fn parse_date_only_relative() {
        let result = parse_date_only("3d").unwrap();
        assert_eq!(result.len(), 10);
        assert_eq!(result.chars().nth(4), Some('-'));
        assert_eq!(result.chars().nth(7), Some('-'));
    }

    #[test]
    fn parse_date_only_invalid() {
        assert!(parse_date_only("not-a-date").is_err());
    }

    #[test]
    fn parse_date_only_relative_beyond_any_date_is_out_of_range() {
        for input in OUT_OF_RANGE_SHORTHAND {
            assert_eq!(
                expect_out_of_range(parse_date_only(input)),
                OutOfRange::Past(input.to_string()),
                "{input}"
            );
        }
    }

    #[test]
    fn future_date_only_iso_is_verbatim() {
        assert_eq!(parse_future_date_only("2026-09-30").unwrap(), "2026-09-30");
    }

    #[test]
    fn future_date_only_relative_counts_forward() {
        let today = OffsetDateTime::now_utc().format(&Rfc3339).unwrap()[..10].to_string();
        let future = parse_future_date_only("1w").unwrap();
        let past = parse_date_only("1w").unwrap();
        assert!(future > today, "{} should be after {}", future, today);
        assert!(past < today, "{} should be before {}", past, today);
    }

    #[test]
    fn future_date_only_invalid() {
        assert!(parse_future_date_only("not-a-date").is_err());
    }

    #[test]
    fn future_date_only_zero_is_today() {
        let today = now_local().format(&Rfc3339).unwrap()[..10].to_string();
        assert_eq!(parse_future_date_only("0d").unwrap(), today);
        assert_eq!(parse_future_date_only("0w").unwrap(), today);
    }

    #[test]
    fn future_date_only_rejects_negative() {
        assert!(parse_future_date_only("-1w").is_err());
    }

    #[test]
    fn future_date_only_beyond_any_date_is_out_of_range() {
        for input in OUT_OF_RANGE_SHORTHAND {
            assert_eq!(
                expect_out_of_range(parse_future_date_only(input)),
                OutOfRange::DueDate(input.to_string()),
                "{input}"
            );
        }
    }

    #[test]
    fn future_date_only_counts_from_local_day() {
        // Whatever offset was captured, the anchor is that day — not UTC's,
        // unless they happen to coincide.
        let local_today = now_local().format(&Rfc3339).unwrap()[..10].to_string();
        assert_eq!(parse_future_date_only("0d").unwrap(), local_today);
    }
}
