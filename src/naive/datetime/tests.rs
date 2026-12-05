use core::cmp::Ordering;

use super::NaiveDateTime;
use crate::Datelike as _;
use crate::Days;
use crate::FixedOffset;
use crate::MappedLocalTime;
use crate::Months;
use crate::NaiveDate;
use crate::TextFailure;
use crate::TimeDelta;
use crate::Utc;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::ArchiveFailure;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::check_archives;
use crate::text_round_trips;

/// Calendar fields expected independently of signed arithmetic.
type CalendarFields = (i32, u32, u32, u32, u32, u32);
/// Source, signed shift, expected calendar fields, and both checked results.
type SignedShifts = Vec<(
  Option<NaiveDateTime>,
  Option<TimeDelta>,
  Option<CalendarFields>,
  [Option<NaiveDateTime>; 2],
)>;

#[test]
fn test_datetime_add() -> Result<(), strict_test_support::PredicateFailure<SignedShifts>> {
  use strict_test_support::ensure_that;
  let instant = |fields| calendar_clock(fields, 0);
  let source = (2014, 5, 6, 7, 8, 9);
  let origin = (0, 1, 1, 0, 0, 0);
  let day_zero = NaiveDate::from_ymd_opt(0, 1, 1);
  let maximum = day_zero.map(|first| NaiveDate::MAX.signed_duration_since(first));
  let minimum = day_zero.map(|first| NaiveDate::MIN.signed_duration_since(first));
  let readings = [
    (source, TimeDelta::try_seconds(3661), Some((2014, 5, 6, 8, 9, 10))),
    (source, TimeDelta::try_seconds(-3661), Some((2014, 5, 6, 6, 7, 8))),
    (source, TimeDelta::try_seconds(86_399), Some((2014, 5, 7, 7, 8, 8))),
    (source, TimeDelta::try_days(10), Some((2014, 5, 16, 7, 8, 9))),
    (source, TimeDelta::try_days(-10), Some((2014, 4, 26, 7, 8, 9))),
    (origin, maximum, Some((NaiveDate::MAX.year(), 12, 31, 0, 0, 0))),
    (
      origin,
      maximum.and_then(|span| span + TimeDelta::try_seconds(86_399)?),
      Some((NaiveDate::MAX.year(), 12, 31, 23, 59, 59)),
    ),
    (origin, maximum.and_then(|span| span + TimeDelta::try_days(1)?), None),
    (origin, Some(TimeDelta::MAX), None),
    (origin, minimum, Some((NaiveDate::MIN.year(), 1, 1, 0, 0, 0))),
    (origin, minimum.and_then(|span| span - TimeDelta::try_seconds(1)?), None),
    (origin, Some(TimeDelta::MIN), None),
  ]
  .map(|(fields, step, expected)| {
    let anchor = instant(fields);
    let actual = [
      anchor.zip(step).and_then(|(start, span)| start.checked_add_signed(span)),
      anchor.zip(step).and_then(|(start, span)| start.checked_sub_signed(-span)),
    ];
    (anchor, step, expected, actual)
  });
  ensure_that(
    Vec::from(readings),
    "signed date-time arithmetic across calendar limits",
    |rows: &SignedShifts| {
      rows.iter().all(|&(anchor, step, fields, actual)| {
        anchor.is_some()
          && step.is_some()
          && fields.is_none_or(|expected| instant(expected).is_some())
          && actual == [fields.and_then(instant); 2]
      })
    },
  )
  .map(drop)
}

/// Construct a civil datetime from its independent fields and fractional seconds.
fn calendar_clock((year, month, day, hour, minute, second): CalendarFields, nanos: u32) -> Option<NaiveDateTime> {
  NaiveDate::from_ymd_opt(year, month, day)?.and_hms_nano_opt(hour, minute, second, nanos)
}

/// Text, format, expected calendar fields and the native parser result.
type PatternReading = (
  &'static str,
  &'static str,
  Option<(CalendarFields, u32)>,
  crate::ParseResult<NaiveDateTime>,
);

/// Compare accepted inputs with independently constructed civil datetimes.
fn check_patterns(
  samples: impl IntoIterator<Item = (&'static str, &'static str, Option<(CalendarFields, u32)>)>,
) -> Result<Vec<PatternReading>, strict_test_support::PredicateFailure<PatternReading>> {
  samples
    .into_iter()
    .map(|(text, pattern, wanted)| {
      strict_test_support::ensure_that(
        (text, pattern, wanted, NaiveDateTime::parse_from_str(text, pattern)),
        "the pattern selects the expected calendar time or rejects the input",
        |&(_, _, fields, ref result)| match (fields, result.as_ref()) {
          (Some((parts, nanos)), Ok(actual)) => Some(*actual) == calendar_clock(parts, nanos),
          (None, Err(_)) => true,
          _ => false,
        },
      )
    })
    .collect()
}

/// Both sets of calendar coordinates, expected elapsed seconds, and both subtraction results.
type CalendarDifference = (CalendarFields, CalendarFields, i64, Option<[TimeDelta; 2]>);

#[test]
fn test_datetime_sub() -> crate::PredicateTest<Vec<CalendarDifference>> {
  let start = (2014, 5, 6, 7, 8, 9);
  let later = (2014, 5, 6, 7, 8, 10);
  let samples = [
    (start, start, 0),
    (later, start, 1),
    (start, later, -1),
    ((2014, 5, 7, 7, 8, 9), later, 86_399),
    ((2001, 9, 9, 1, 46, 39), (1970, 1, 1, 0, 0, 0), 999_999_999),
  ];
  let readings = samples.map(|(end, begin, seconds)| {
    (
      end,
      begin,
      seconds,
      calendar_clock(end, 0)
        .zip(calendar_clock(begin, 0))
        .map(|(last, first)| [last.signed_duration_since(first), last - first]),
    )
  });
  strict_test_support::ensure_that(
    Vec::from(readings),
    "calendar differences preserve integral seconds in both directions",
    |rows| {
      rows
        .iter()
        .all(|&(_, _, seconds, spans)| spans.is_some() && spans == TimeDelta::try_seconds(seconds).map(|span| [span; 2]))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Date and clock after each civil shift, including shifts outside either calendar endpoint.
type CivilShifts = [Option<NaiveDateTime>; 8];

#[test]
fn civil_day_and_month_operators_clamp_or_report_overflow() -> crate::ComparisonTest<Option<CivilShifts>> {
  let nanos = 123_456_789;
  let day = Days::new(1);
  let month = Months::new(1);
  let observed = calendar_clock((2024, 1, 31, 23, 59, 59), nanos).map(|anchor| {
    [
      anchor + day,
      anchor - day,
      anchor + month,
      anchor - month,
      NaiveDateTime::MAX + day,
      NaiveDateTime::MIN - day,
      NaiveDateTime::MAX + month,
      NaiveDateTime::MIN - month,
    ]
  });
  let expected = [
    calendar_clock((2024, 2, 1, 23, 59, 59), nanos),
    calendar_clock((2024, 1, 30, 23, 59, 59), nanos),
    calendar_clock((2024, 2, 29, 23, 59, 59), nanos),
    calendar_clock((2023, 12, 31, 23, 59, 59), nanos),
    None,
    None,
    None,
    None,
  ];
  strict_test_support::ensure_eq(
    observed,
    Some(expected),
    "civil shifts preserve the clock, clamp February, and check both limits",
  )
  .map(drop)
  .map_err(Box::new)
}

/// A parsed civil prefix and the original UTF-8 suffix, or the native parse error.
type CivilPrefix = crate::ParseResult<(NaiveDateTime, &'static str)>;

#[test]
fn civil_prefix_parsing_leaves_the_suffix_and_checks_the_prefix() -> crate::PredicateTest<[CivilPrefix; 3]> {
  use crate::format::ParseErrorKind;

  let parsed = [
    ("2024-02-29 01:02:03.123\u{202f}\u{65e5}", "%F %T%.3f"),
    ("2023-02-29 01:02:03.123 trailing", "%F %T%.3f"),
    ("2024-02-29 01 incomplete", "%F %H"),
  ]
  .map(|(source, pattern)| NaiveDateTime::parse_and_remainder(source, pattern));
  let expected = calendar_clock((2024, 2, 29, 1, 2, 3), 123_000_000);
  strict_test_support::ensure_that(
    parsed,
    "the complete datetime leaves the suffix, an impossible day fails, and missing minutes are reported",
    |&[complete, invalid, incomplete]| {
      complete.ok() == expected.map(|instant| (instant, "\u{202f}\u{65e5}"))
        && complete.is_ok()
        && invalid.is_err_and(|error| error.kind() == ParseErrorKind::OutOfRange)
        && incomplete.is_err_and(|error| error.kind() == ParseErrorKind::NotEnough)
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn consecutive_signed_shifts_keep_each_intermediate_datetime() -> crate::PredicateTest<Option<[Option<NaiveDateTime>; 4]>> {
  let readings = (|| {
    let origin = NaiveDate::from_ymd_opt(2016, 10, 1)?.and_hms_opt(10, 10, 10)?;
    let first = TimeDelta::try_minutes(10_000_000)?;
    let second = TimeDelta::try_days(10)?;
    let later = origin + first;
    let earlier = origin - first;
    Some([
      later,
      later.and_then(|date| date + second),
      earlier,
      earlier.and_then(|date| date - second),
    ])
  })();
  let expected = [
    "2035-10-06T20:50:10", "2035-10-16T20:50:10", "1997-09-26T23:30:10", "1997-09-16T23:30:10",
  ];
  strict_test_support::ensure_that(readings, "both steps are representable in each direction", |cases| {
    cases.as_ref().is_some_and(|actual| {
      actual
        .iter()
        .zip(expected)
        .all(|(value, text)| value.is_some_and(|datetime| text.parse::<NaiveDateTime>() == Ok(datetime)))
    })
  })
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn standard_durations_shift_naive_datetimes_with_checked_limits() -> crate::PredicateTest<Option<[Option<NaiveDateTime>; 7]>> {
  use core::time::Duration;
  let source = NaiveDate::from_ymd_opt(2023, 8, 29).and_then(|date| date.and_hms_opt(11, 34, 12));
  let hourly = Duration::from_secs(3600);
  let nanos = Duration::from_nanos(1);
  let observations = source.map(|start| {
    [
      start + Duration::ZERO,
      start + hourly,
      start - hourly,
      start + Duration::MAX,
      start - Duration::MAX,
      NaiveDateTime::MIN - nanos,
      NaiveDateTime::MAX + nanos,
    ]
  });
  let expected = NaiveDate::from_ymd_opt(2023, 8, 29).map(|date| {
    [
      date.and_hms_opt(11, 34, 12),
      date.and_hms_opt(12, 34, 12),
      date.and_hms_opt(10, 34, 12),
      None,
      None,
      None,
      None,
    ]
  });
  strict_test_support::ensure_that(
    observations,
    "standard durations preserve time or report conversion and calendar overflow",
    |actual| actual.is_some() && *actual == expected,
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_from_str() -> Result<(), TextFailure<NaiveDateTime>> {
  let valid = [
    "2001-02-03T04:05:06",
    "2012-12-12T12:12:12",
    "2015-02-18T23:16:09.153",
    "2015-2-18T23:16:09.153",
    "-77-02-18T23:16:09",
    "+82701-05-6T15:9:60.898989898989",
    "  +82701  -  05  -  6  T  15  :  9  : 60.898989898989   ",
  ];
  let invalid = [
    "",                              // empty
    "x",                             // invalid / missing data
    "15",                            // missing data
    "15:8:9",                        // looks like a time (invalid date)
    "15-8-9",                        // looks like a date (invalid)
    "Fri, 09 Aug 2013 23:54:35 GMT", // valid date, wrong format
    "Sat Jun 30 23:59:60 2012",      // valid date, wrong format
    "1441497364.649",                // valid date, wrong format
    "+1441497364.649",               // valid date, wrong format
    "+1441497364",                   // valid date, wrong format
    "2014/02/03 04:05:06",           // valid date, wrong format
    "2015-15-15T15:15:15",           // invalid date
    "2012-12-12T12:12:12x",          // bad timezone / trailing literal
    "2012-12-12T12:12:12+00:00",     // unexpected timezone / trailing literal
    "2012-12-12T12:12:12 +00:00",    // unexpected timezone / trailing literal
    "2012-12-12T12:12:12 GMT",       // unexpected timezone / trailing literal
    "2012-123-12T12:12:12",          // invalid month
    "2012-12-12t12:12:12",           // bad divider 't'
    "2012-12-12 12:12:12",           // missing divider 'T'
    "2012-12-12T12:12:12Z",          // trailing char 'Z'
    "+ 82701-123-12T12:12:12",       // strange year, invalid month
    "+802701-123-12T12:12:12",       // out-of-bound year, invalid month
  ];
  text_round_trips::<NaiveDateTime>(&valid, &invalid).map(drop)
}

#[test]
fn midnight_conversion_keeps_the_date_at_both_calendar_limits() -> crate::ComparisonTest<[(NaiveDate, crate::NaiveTime); 3]> {
  let epoch_date = NaiveDateTime::default().date();
  let bounds = [NaiveDate::MIN, epoch_date, NaiveDate::MAX];
  let readings = bounds.map(|day| {
    let midnight = NaiveDateTime::from(day);
    (midnight.date(), midnight.time())
  });
  strict_test_support::ensure_eq(
    readings,
    bounds.map(|day| (day, crate::NaiveTime::MIN)),
    "converting a date to a naive datetime preserves the date and starts at midnight",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_parse_from_str() -> Result<(), strict_test_support::PredicateFailure<PatternReading>> {
  check_patterns([
    (
      "2014-5-7T12:34:56+09:30",
      "%Y-%m-%dT%H:%M:%S%z",
      Some(((2014, 5, 7, 12, 34, 56), 0)),
    ),
    ("2015-W06-1 000000", "%G-W%V-%u%H%M%S", Some(((2015, 2, 2, 0, 0, 0), 0))),
    (
      "Fri, 09 Aug 2013 23:54:35 GMT",
      "%a, %d %b %Y %H:%M:%S GMT",
      Some(((2013, 8, 9, 23, 54, 35), 0)),
    ),
    ("Sat, 09 Aug 2013 23:54:35 GMT", "%a, %d %b %Y %H:%M:%S GMT", None),
    ("2014-5-7 Q2 12:3456", "%Y-%m-%d Q%q %H:%M:%S", None),
    ("12:34:56", "%H:%M:%S", None),
    ("1441497364", "%s", Some(((2015, 9, 5, 23, 56, 4), 0))),
    ("1283929614.1234", "%s.%f", Some(((2010, 9, 8, 7, 6, 54), 1234))),
    ("1441497364.649", "%s%.3f", Some(((2015, 9, 5, 23, 56, 4), 649_000_000))),
    ("1497854303.087654", "%s%.6f", Some(((2017, 6, 19, 6, 38, 23), 87_654_000))),
    ("1437742189.918273645", "%s%.9f", Some(((2015, 7, 24, 12, 49, 49), 918_273_645))),
  ])
  .map(drop)
}

#[test]
fn test_datetime_parse_from_str_with_spaces() -> Result<(), strict_test_support::PredicateFailure<PatternReading>> {
  let reference = ((2013, 8, 9, 23, 54, 35), 0);
  check_patterns([
    (" Aug 09 2013 23:54:35", " %b %d %Y %H:%M:%S", Some(reference)),
    ("Aug 09 2013 23:54:35 ", "%b %d %Y %H:%M:%S ", Some(reference)),
    (" Aug 09 2013  23:54:35 ", " %b %d %Y  %H:%M:%S ", Some(reference)),
    ("  Aug 09 2013 23:54:35", "  %b %d %Y %H:%M:%S", Some(reference)),
    ("   Aug 09 2013 23:54:35", "   %b %d %Y %H:%M:%S", Some(reference)),
    ("\n\tAug 09 2013 23:54:35  ", "\n\t%b %d %Y %H:%M:%S  ", Some(reference)),
    ("\tAug 09 2013 23:54:35\t", "\t%b %d %Y %H:%M:%S\t", Some(reference)),
    ("Aug  09 2013 23:54:35", "%b  %d %Y %H:%M:%S", Some(reference)),
    ("Aug    09 2013 23:54:35", "%b    %d %Y %H:%M:%S", Some(reference)),
    ("Aug  09 2013\t23:54:35", "%b  %d %Y\t%H:%M:%S", Some(reference)),
    ("Aug  09 2013\t\t23:54:35", "%b  %d %Y\t\t%H:%M:%S", Some(reference)),
    ("Aug 09 2013 23:54:35 ", "%b %d %Y %H:%M:%S\n", Some(reference)),
    ("Aug 09 2013 23:54:35", "%b %d %Y\t%H:%M:%S", Some(reference)),
    ("Aug 09 2013 23:54:35", "%b %d %Y %H:%M:%S ", Some(reference)),
    ("Aug 09 2013 23:54:35", " %b %d %Y %H:%M:%S", Some(reference)),
    ("Aug 09 2013 23:54:35", "%b %d %Y %H:%M:%S\n", Some(reference)),
    (" Aug 09 2013 23:54:35", "%b %d %Y %H:%M:%S", None),
    ("Aug 09 2013 23:54:35 ", "%b %d %Y %H:%M:%S", None),
    ("Aug 09 2013 23:54:35\t", "%b %d %Y %H:%M:%S", None),
    ("\nAug 09 2013 23:54:35", "%b %d %Y %H:%M:%S\n", None),
    ("Aug 09 2013 23:54:35 !!!", "%b %d %Y %H:%M:%S ", None),
  ])
  .map(drop)
}

/// The source instant and its checked signed shift.
type CalendarShift = (NaiveDateTime, Option<NaiveDateTime>);

#[test]
fn test_datetime_add_sub_invariant() -> crate::PredicateTest<Option<CalendarShift>> {
  let micros = -946_684_799_990_000;
  let sample = NaiveDate::from_ymd_opt(2000, 1, 1)
    .and_then(|day| day.and_hms_opt(0, 0, 0))
    .map(|base| (base, base + TimeDelta::microseconds(micros)));
  strict_test_support::ensure_that(
    sample,
    "subtracting the original datetime recovers every signed microsecond",
    |reading| matches!(reading, Some((base, Some(shifted))) if shifted.signed_duration_since(*base).num_microseconds() == Some(micros)),
  )
  .map(drop)
  .map_err(Box::new)
}

/// Naive wall time lifted into the requested timezones.
type ZonedWallTime = (
  NaiveDateTime,
  FixedOffset,
  crate::DateTime<Utc>,
  MappedLocalTime<crate::DateTime<FixedOffset>>,
);

#[test]
fn test_and_local_timezone() -> Result<(), strict_test_support::PredicateFailure<Option<ZonedWallTime>>> {
  let sample = NaiveDate::from_ymd_opt(2022, 6, 15).and_then(|date| {
    let wall = date.and_hms_opt(18, 59, 36)?;
    let zone = FixedOffset::west_opt(14_400)?;
    Some((wall, zone, wall.and_utc(), wall.and_local_timezone(&zone)))
  });
  strict_test_support::ensure_that(
    sample,
    "attaching a timezone retains the local fields and the chosen zone",
    |read| {
      matches!(read, Some((wall, zone, utc, MappedLocalTime::Single(offset))) if utc.naive_local() == Some(*wall)
      && utc.timezone() == Utc && offset.naive_local() == Some(*wall) && offset.timezone() == *zone)
    },
  )
  .map(drop)
}

/// An independently constructed civil reading and its UTC projection.
type UtcProjection = (NaiveDateTime, crate::DateTime<Utc>);

#[test]
fn test_and_utc() -> crate::PredicateTest<Option<UtcProjection>> {
  let sample = NaiveDate::from_ymd_opt(2023, 1, 30)
    .and_then(|date| date.and_hms_opt(19, 32, 33))
    .map(|wall| (wall, wall.and_utc()));
  strict_test_support::ensure_that(sample, "UTC preserves the naive reading in both projections", |read| {
    read.is_some_and(|(wall, utc)| utc.naive_local() == Some(wall) && utc.naive_utc() == wall && utc.timezone() == Utc)
  })
  .map(drop)
  .map_err(Box::new)
}

/// Expected east and west shifts followed by the equivalent operators and checked methods.
type OffsetShifts = ([Option<NaiveDateTime>; 2], [[Option<NaiveDateTime>; 2]; 4]);

#[test]
fn offsets_preserve_leap_seconds_and_reject_overflow() -> crate::PredicateTest<Option<[OffsetShifts; 4]>> {
  let samples = (|| {
    let east = FixedOffset::east_opt(7200)?;
    let west = FixedOffset::west_opt(7200)?;
    let may = NaiveDate::from_ymd_opt(2023, 5, 5)?;
    let june = NaiveDate::from_ymd_opt(2023, 6, 30)?;
    let july = NaiveDate::from_ymd_opt(2023, 7, 1)?;
    let minimum = NaiveDateTime::MIN;
    let maximum = NaiveDateTime::MAX;
    let cases = [
      (may.and_hms_opt(20, 10, 0)?, [
        Some(may.and_hms_opt(22, 10, 0)?),
        Some(may.and_hms_opt(18, 10, 0)?),
      ]),
      (june.and_hms_milli_opt(23, 59, 59, 1000)?, [
        Some(july.and_hms_milli_opt(1, 59, 59, 1000)?),
        Some(june.and_hms_milli_opt(21, 59, 59, 1000)?),
      ]),
      (minimum, [Some(minimum.date().and_hms_opt(2, 0, 0)?), None]),
      (maximum, [None, Some(maximum.date().and_hms_nano_opt(21, 59, 59, 999_999_999)?)]),
    ];
    Some(cases.map(|(wall, expected)| {
      (expected, [
        [wall + east, wall + west],
        [wall - west, wall - east],
        [wall.checked_add_offset(east), wall.checked_add_offset(west)],
        [wall.checked_sub_offset(west), wall.checked_sub_offset(east)],
      ])
    }))
  })();
  strict_test_support::ensure_that(
    samples,
    "each offset operation preserves leap seconds and reports calendar overflow",
    |readings| {
      readings.as_ref().is_some_and(|cases| {
        cases
          .iter()
          .all(|&(expected, results)| results.iter().all(|actual| *actual == expected))
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Offset, expected value and position of the shifted clock relative to the calendar.
type BufferedShift = (
  Option<NaiveDateTime>,
  Option<FixedOffset>,
  Ordering,
  Option<NaiveDateTime>,
  Option<NaiveDateTime>,
);

#[test]
fn test_overflowing_add_offset() -> crate::PredicateTest<Vec<BufferedShift>> {
  let normal = calendar_clock((2023, 5, 5, 20, 10, 0), 0);
  let leap = calendar_clock((2023, 6, 30, 23, 59, 59), 1_000_000_000);
  let samples = [
    (normal, 7200, Some(((2023, 5, 5, 22, 10, 0), 0)), Ordering::Equal),
    (normal, -7200, Some(((2023, 5, 5, 18, 10, 0), 0)), Ordering::Equal),
    (leap, 7200, Some(((2023, 7, 1, 1, 59, 59), 1_000_000_000)), Ordering::Equal),
    (leap, -7200, Some(((2023, 6, 30, 21, 59, 59), 1_000_000_000)), Ordering::Equal),
    (Some(NaiveDateTime::MAX), 7200, None, Ordering::Greater),
    (Some(NaiveDateTime::MIN), -7200, None, Ordering::Less),
  ];
  let readings = samples.map(|(original, seconds, fields, position)| {
    let offset = FixedOffset::east_opt(seconds);
    let expected = fields.and_then(|(parts, nanos)| calendar_clock(parts, nanos));
    let shifted = original
      .zip(offset)
      .map(|(clock, displacement)| clock.overflowing_add_offset(displacement));
    (original, offset, position, expected, shifted)
  });
  strict_test_support::ensure_that(
    Vec::from(readings),
    "offset shifts preserve readings inside the calendar and enter the adjacent buffer beyond each endpoint",
    |rows| {
      rows.iter().all(|&(_, _, position, ref expected, ref shifted)| {
        shifted.is_some_and(|actual| match position {
          Ordering::Less => actual < NaiveDateTime::MIN,
          Ordering::Greater => actual > NaiveDateTime::MAX,
          Ordering::Equal => Some(actual) == *expected,
        })
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// An offset and both endpoint mappings returned by the naive datetime.
type ZonedEndpoints = (FixedOffset, [MappedLocalTime<crate::DateTime<FixedOffset>>; 2]);

#[test]
fn test_and_timezone_min_max_dates() -> crate::PredicateTest<Vec<Option<ZonedEndpoints>>> {
  let samples = (-82_800..=82_800)
    .step_by(3600)
    .map(|seconds| {
      let zone = FixedOffset::east_opt(seconds)?;
      Some((
        zone,
        [NaiveDateTime::MIN, NaiveDateTime::MAX].map(|wall| wall.and_local_timezone(&zone)),
      ))
    })
    .collect();
  let maps_endpoints = |&(zone, ref mappings): &ZonedEndpoints| {
    let seconds = zone.local_minus_utc();
    [(NaiveDateTime::MIN, seconds > 0), (NaiveDateTime::MAX, seconds < 0)]
      .into_iter()
      .zip(mappings)
      .all(|((wall, overflows), &mapping)| match mapping {
        MappedLocalTime::Single(instant) => !overflows && instant.naive_local() == Some(wall) && *instant.offset() == zone,
        MappedLocalTime::None => overflows,
        MappedLocalTime::Ambiguous(..) => false,
      })
  };
  strict_test_support::ensure_that(
    samples,
    "attaching a fixed offset rejects only the endpoint outside UTC's range",
    |cases: &Vec<Option<ZonedEndpoints>>| cases.iter().all(|case| case.as_ref().is_some_and(maps_endpoints)),
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
#[cfg(feature = "rkyv-validation")]
fn test_rkyv_validation() -> Result<(), ArchiveFailure<NaiveDateTime, 2>> {
  check_archives([NaiveDateTime::MIN, NaiveDateTime::MAX], PartialEq::eq).map(drop)
}
