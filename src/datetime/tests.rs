use core::fmt;
#[cfg(feature = "std")]
use std::time::SystemTime;

use super::DateTime;
use crate::Datelike as _;
use crate::Days;
use crate::DstTester;
use crate::EpochRules;
use crate::MappedLocalTime;
use crate::Months;
use crate::NaiveDateTime;
use crate::NaiveTime;
use crate::RulesUnavailable;
use crate::TextFailure;
use crate::TimeDelta;
use crate::Timelike as _;
use crate::Weekday;
use crate::format::DisplayReading;
use crate::naive::NaiveDate;
use crate::offset::FixedOffset;
#[cfg(feature = "clock")]
use crate::offset::Local;
use crate::offset::Offset as _;
use crate::offset::TimeZone;
use crate::offset::Utc;
use crate::text_round_trips;
use crate::zoned_reading;

/// An input tick count, its reconstructed clock, and the independent expected calendar spelling.
#[derive(Debug)]
struct TimestampReading {
  /// Tick count in the selected unit.
  ticks:     i64,
  /// Canonical text from the known calendar instant.
  #[cfg(feature = "alloc")]
  text:      &'static str,
  /// UTC reading produced by the timestamp constructor.
  clock:     Option<DateTime<Utc>>,
  /// Tick count read back from the resulting UTC clock.
  recovered: Option<i64>,
  /// Independent datetime parsed from the reference spelling.
  expected:  crate::ParseResult<NaiveDateTime>,
  /// Output of the public fractional-second formatter.
  #[cfg(feature = "alloc")]
  rendered:  Option<DisplayReading>,
}

/// Check signed counts and their nine-digit calendar spellings in one timestamp unit.
fn check_timestamp_counts(
  samples: impl IntoIterator<Item = (i64, &'static str)>,
  construct: impl Fn(i64) -> Option<DateTime<Utc>>,
  project: impl Fn(&DateTime<Utc>) -> Option<i64>,
) -> Result<Vec<TimestampReading>, strict_test_support::PredicateFailure<TimestampReading>> {
  samples
    .into_iter()
    .map(|(ticks, text)| {
      let clock = construct(ticks);
      let reading = TimestampReading {
        ticks,
        #[cfg(feature = "alloc")]
        text,
        clock,
        recovered: clock.as_ref().and_then(&project),
        expected: NaiveDateTime::parse_from_str(text, "%F %T%.9f"),
        #[cfg(feature = "alloc")]
        rendered: clock.map(|instant| DisplayReading::record(&instant.format_with_pattern("%F %T%.9f"))),
      };
      strict_test_support::ensure_that(reading, "signed ticks preserve their instant and fractional precision", |row| {
        #[cfg(feature = "alloc")]
        if !row.rendered.as_ref().is_some_and(|written| written.matches(row.text)) {
          return false;
        }
        row.recovered == Some(row.ticks)
          && row
            .expected
            .as_ref()
            .is_ok_and(|expected| row.clock.is_some_and(|instant| instant.naive_utc() == *expected))
      })
    })
    .collect()
}

/// One signed count and an independently specified UTC calendar reading.
type TimestampSample = (i64, &'static str);

/// Millisecond and microsecond versions of the same calendar fixtures.
const SUBSECOND_COUNTS: [[TimestampSample; 2]; 8] = [
  [
    (1_662_921_288_000, "2022-09-11 18:34:48.000000000"),
    (1_662_921_288_000_000, "2022-09-11 18:34:48.000000000"),
  ],
  [
    (1_662_921_288_123, "2022-09-11 18:34:48.123000000"),
    (1_662_921_288_123_456, "2022-09-11 18:34:48.123456000"),
  ],
  [
    (1_662_921_287_890, "2022-09-11 18:34:47.890000000"),
    (1_662_921_287_890_000, "2022-09-11 18:34:47.890000000"),
  ],
  [
    (-2_208_936_075_000, "1900-01-01 14:38:45.000000000"),
    (-2_208_936_075_000_000, "1900-01-01 14:38:45.000000000"),
  ],
  [(0, "1970-01-01 00:00:00.000000000"), (0, "1970-01-01 00:00:00.000000000")],
  [
    (119_731_017_000, "1973-10-17 18:36:57.000000000"),
    (119_731_017_000_000, "1973-10-17 18:36:57.000000000"),
  ],
  [
    (1_234_567_890_000, "2009-02-13 23:31:30.000000000"),
    (1_234_567_890_000_000, "2009-02-13 23:31:30.000000000"),
  ],
  [
    (2_034_061_609_000, "2034-06-16 09:06:49.000000000"),
    (2_034_061_609_000_000, "2034-06-16 09:06:49.000000000"),
  ],
];

#[test]
fn test_datetime_from_timestamp_millis() -> Result<(), strict_test_support::PredicateFailure<TimestampReading>> {
  let samples = SUBSECOND_COUNTS.map(|[millis, _]| millis);
  check_timestamp_counts(samples, DateTime::from_timestamp_millis, |clock| Some(clock.timestamp_millis())).map(drop)
}

#[test]
fn test_datetime_from_timestamp_micros() -> Result<(), strict_test_support::PredicateFailure<TimestampReading>> {
  let samples = SUBSECOND_COUNTS.map(|[_, micros]| micros);
  check_timestamp_counts(samples, DateTime::from_timestamp_micros, |clock| Some(clock.timestamp_micros())).map(drop)
}

#[test]
fn test_datetime_from_timestamp_nanos() -> Result<(), strict_test_support::PredicateFailure<TimestampReading>> {
  let samples = [
    (1_662_921_288_000_000_000, "2022-09-11 18:34:48.000000000"),
    (1_662_921_288_123_456_000, "2022-09-11 18:34:48.123456000"),
    (1_662_921_288_123_456_789, "2022-09-11 18:34:48.123456789"),
    (1_662_921_287_890_000_000, "2022-09-11 18:34:47.890000000"),
    (-2_208_936_075_000_000_000, "1900-01-01 14:38:45.000000000"),
    (-5_337_182_663_000_000_000, "1800-11-15 01:15:37.000000000"),
    (0, "1970-01-01 00:00:00.000000000"),
    (119_731_017_000_000_000, "1973-10-17 18:36:57.000000000"),
    (1_234_567_890_000_000_000, "2009-02-13 23:31:30.000000000"),
    (2_034_061_609_000_000_000, "2034-06-16 09:06:49.000000000"),
  ];
  check_timestamp_counts(
    samples,
    |count| Some(DateTime::from_timestamp_nanos(count)),
    DateTime::timestamp_nanos_opt,
  )
  .map(drop)
}

/// UTC results for the same instant at four resolutions.
type SecondsReading = (i64, Option<DateTime<Utc>>, [Option<DateTime<Utc>>; 4]);

#[test]
fn timestamp_scales_agree_at_integral_seconds() -> crate::PredicateTest<Vec<SecondsReading>> {
  let actual = [
    -2_208_936_075_i64, 0, 119_731_017, 1_234_567_890, 2_034_061_609, 1, 2, 1000, 1234, 12_345_678, -1, -2, -1000, -12_345_678,
  ]
  .map(|seconds| {
    let expected = DateTime::from_timestamp_secs(seconds);
    let scales = [
      DateTime::from_timestamp(seconds, 0),
      seconds.checked_mul(1000).and_then(DateTime::from_timestamp_millis),
      seconds.checked_mul(1_000_000).and_then(DateTime::from_timestamp_micros),
      seconds.checked_mul(1_000_000_000).map(DateTime::from_timestamp_nanos),
    ];
    (seconds, expected, scales)
  });
  strict_test_support::ensure_that(
    Vec::from(actual),
    "all unit constructors select the same whole UTC second",
    |rows| {
      rows.iter().all(|&(seconds, expected, scales)| {
        expected.is_some_and(|clock| clock.timestamp() == seconds) && scales.iter().all(|clock| *clock == expected)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// The three constructors whose signed counters extend beyond the civil calendar.
type TimestampScales = [Option<DateTime<Utc>>; 3];

#[test]
fn seconds_milliseconds_and_microseconds_reject_unrepresentable_limits() -> crate::ComparisonTest<[TimestampScales; 2]> {
  let limits = [i64::MIN, i64::MAX].map(|count| {
    [
      DateTime::from_timestamp_secs(count),
      DateTime::from_timestamp_millis(count),
      DateTime::from_timestamp_micros(count),
    ]
  });
  strict_test_support::ensure_eq(
    limits,
    [[None; 3]; 2],
    "the calendar cannot represent the full i64 seconds, milliseconds or microseconds range",
  )
  .map(drop)
  .map_err(Box::new)
}

/// Parsed reference and both reconstructions near the signed nanosecond boundaries.
type NanosReconstruction = (
  &'static str,
  crate::ParseResult<DateTime<Utc>>,
  Option<i64>,
  Option<DateTime<Utc>>,
  Option<DateTime<Utc>>,
);

#[test]
fn signed_nanoseconds_reconstruct_with_euclidean_seconds() -> crate::PredicateTest<Vec<NanosReconstruction>> {
  let limits = [
    "2262-04-11T23:47:16.854775804UTC",
    "1677-09-21T00:12:44.000000000UTC",
    "1677-09-21T00:12:43.145224192UTC",
    "2262-04-11T23:47:16.854775807UTC",
  ];
  let readings = limits.map(|input| {
    let parsed = input.parse::<DateTime<Utc>>();
    let count = parsed.as_ref().ok().and_then(DateTime::timestamp_nanos_opt);
    let pieces = count.and_then(|nanos| {
      DateTime::from_timestamp(
        nanos.div_euclid(1_000_000_000),
        u32::try_from(nanos.rem_euclid(1_000_000_000)).ok()?,
      )
    });
    (input, parsed, count, count.map(DateTime::from_timestamp_nanos), pieces)
  });
  strict_test_support::ensure_that(
    Vec::from(readings),
    "signed nanoseconds agree with the independently parsed instant and Euclidean split",
    |rows| {
      rows.iter().all(|&(_, parsed, count, direct, split)| {
        parsed
          .as_ref()
          .is_ok_and(|clock| count.is_some() && direct.as_ref() == Some(clock) && split == direct)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Seconds since the epoch and the UTC values built from seconds and civil coordinates.
type UnixSecondRoundTrip = (i64, MappedLocalTime<DateTime<Utc>>, Option<DateTime<Utc>>);

#[test]
fn calendar_seconds_round_trip_across_the_epoch() -> crate::PredicateTest<Vec<UnixSecondRoundTrip>> {
  let readings = [
    (-1, (1969, 12, 31), (23, 59, 59, 0)),
    (0, (1970, 1, 1), (0, 0, 0, 0)),
    (1, (1970, 1, 1), (0, 0, 1, 0)),
    (1_000_000_000, (2001, 9, 9), (1, 46, 40, 0)),
    (0x7fff_ffff, (2038, 1, 19), (3, 14, 7, 0)),
  ]
  .map(|(seconds, calendar, clock)| {
    (
      seconds,
      zoned_reading(&Utc, calendar, clock),
      DateTime::from_timestamp_secs(seconds),
    )
  });
  strict_test_support::ensure_that(
    Vec::from(readings),
    "UTC calendar and Unix-second counts convert in both directions",
    |rows| {
      rows.iter().all(|&(seconds, civil, timestamp)| {
        civil
          .single()
          .is_some_and(|clock| clock.timestamp() == seconds && Some(clock) == timestamp)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Parsed instant, reconstruction from signed nanoseconds, and the two later readings.
type NanoRange = Result<(DateTime<Utc>, Option<DateTime<Utc>>, [Option<DateTime<Utc>>; 2]), crate::ParseError>;

#[test]
fn test_nanosecond_range() -> Result<(), strict_test_support::PredicateFailure<[NanoRange; 2]>> {
  let observations = ["2262-04-11T23:47:16.854775804UTC", "1677-09-21T00:12:44.000000000UTC"].map(|text| {
    text.parse::<DateTime<Utc>>().map(|instant| {
      let roundtrip = instant.timestamp_nanos_opt().and_then(|nanos| {
        DateTime::from_timestamp(
          nanos.div_euclid(1_000_000_000),
          u32::try_from(nanos.rem_euclid(1_000_000_000)).ok()?,
        )
      });
      (instant, roundtrip, [
        instant.checked_add_signed(TimeDelta::microseconds(300_000)),
        instant + Days::new(365),
      ])
    })
  });
  strict_test_support::ensure_that(
    observations,
    "both nanosecond endpoints round trip and later calendar values may exceed the numeric range",
    |samples| {
      samples.iter().all(|sample| {
        sample.as_ref().is_ok_and(|&(original, rebuilt, later)| {
          let fits = original.timestamp() < 0;
          rebuilt == Some(original)
            && later
              .iter()
              .all(|shifted| shifted.is_some_and(|instant| instant.timestamp_nanos_opt().is_some() == fits))
        })
      })
    },
  )
  .map(drop)
}

#[test]
fn fixed_offset_calendar_shifts_preserve_wall_time() -> crate::PredicateTest<[Option<FixedCalendar>; 2]> {
  let observations = [(-18_000, "-05:00"), (32_400, "+09:00")].map(|(seconds, suffix)| {
    let zone = FixedOffset::east_opt(seconds)?;
    let origin = zone.with_ymd_and_hms(2014, 5, 6, 7, 8, 9).single()?;
    let shifted = [
      origin + Days::new(5),
      origin + Days::new(35),
      origin - Days::new(5),
      origin - Days::new(35),
      origin + Months::new(1),
      origin + Months::new(5),
      origin - Months::new(1),
      origin - Months::new(5),
    ];
    Some((zone, suffix, shifted))
  });
  let dates = [
    "2014-05-11", "2014-06-10", "2014-05-01", "2014-04-01", "2014-06-06", "2014-10-06", "2014-04-06", "2013-12-06",
  ];
  let matches_dates = |&(ref zone, suffix, ref shifts): &FixedCalendar| {
    shifts.iter().zip(dates).all(|(shift, date)| {
      shift
        .as_ref()
        .is_some_and(|actual| actual.offset() == zone && actual.to_string() == format!("{date} 07:08:09 {suffix}"))
    })
  };
  strict_test_support::ensure_that(
    observations,
    "day and month shifts preserve local time and offset on both sides of UTC",
    |samples| samples.iter().all(|sample| sample.as_ref().is_some_and(matches_dates)),
  )
  .map(drop)
  .map_err(Box::new)
}

/// Two fixed zones exercise the same eight day and month shifts.
type FixedCalendar = (FixedOffset, &'static str, [Option<DateTime<FixedOffset>>; 8]);

/// A calendar operation across a local timezone transition and its expected wall reading.
type SeasonalShift = (Option<DateTime<DstTester>>, Option<&'static str>);

#[test]
fn calendar_shifts_resolve_the_new_season_and_reject_folds_and_gaps() -> crate::PredicateTest<Option<[Option<SeasonalShift>; 6]>> {
  let readings = DstTester::new().map(|zone| {
    [
      (4, 6, 7, 5, Some("2014-04-11 07:08:09 +09:00")),
      (4, 6, 7, 10, Some("2014-04-16 07:08:09 +08:00")),
      (9, 6, 7, 5, Some("2014-09-11 07:08:09 +08:00")),
      (9, 6, 7, 10, Some("2014-09-16 07:08:09 +09:00")),
      (4, 14, 1, 1, None),
      (9, 14, 2, 1, None),
    ]
    .map(|(month, day, hour, distance, expected)| {
      let origin = zone.with_ymd_and_hms(2014, month, day, hour, 8, 9).single()?;
      Some((origin + Days::new(distance), expected))
    })
  });
  let agrees = |&(ref shift, expected): &SeasonalShift| shift.as_ref().map(ToString::to_string).as_deref() == expected;
  strict_test_support::ensure_that(
    readings,
    "crossing a transition resolves its offset and landing in a fold or gap has no unique result",
    |samples| {
      samples
        .as_ref()
        .is_some_and(|cases| cases.iter().all(|case| case.as_ref().is_some_and(agrees)))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_offset() -> crate::PredicateTest<Option<[OffsetText; 3]>> {
  let eastern = FixedOffset::west_opt(14_400);
  let korean = FixedOffset::east_opt(32_400);
  let readings = eastern.zip(korean).map(|(west, east)| {
    [
      offset_spelling(&Utc, "UTC", "Z"),
      offset_spelling(&west, "-04:00", "-04:00"),
      offset_spelling(&east, "+09:00", "+09:00"),
    ]
  });
  strict_test_support::ensure_that(
    readings,
    "Display and Debug retain the local fields and the selected timezone at either end of the day",
    |zones| zones.as_ref().is_some_and(|rows| rows.iter().all(OffsetText::matches)),
  )
  .map(drop)
  .map_err(Box::new)
}

/// Expected zone names in each format and the actual text at three local times.
#[derive(Debug)]
struct OffsetText {
  /// Offset suffix in user-facing text.
  display:  &'static str,
  /// Offset suffix in the debug spelling.
  debug:    &'static str,
  /// Both rendered forms for morning, midnight, and the last second of the day.
  readings: [Option<(String, String)>; 3],
}

impl OffsetText {
  /// Compare every rendered reading against its independent wall time and the zone's suffixes.
  #[allow(
    clippy::single_call_fn,
    reason = "compares the paired Display and Debug output against independent wall times and the selected timezone suffixes"
  )]
  fn matches(&self) -> bool {
    self
      .readings
      .iter()
      .zip(["07:08:09", "00:00:00", "23:59:59"])
      .all(|(text, time)| {
        text.as_ref().is_some_and(|reading| {
          reading.0 == format!("2014-05-06 {time} {}", self.display) && reading.1 == format!("2014-05-06T{time}{}", self.debug)
        })
      })
  }
}

/// Render the same three wall times using the timezone's own offset type.
fn offset_spelling<Zone: TimeZone>(zone: &Zone, display: &'static str, debug: &'static str) -> OffsetText
where
  Zone::Offset: fmt::Display,
{
  let readings = [(7, 8, 9), (0, 0, 0), (23, 59, 59)].map(|(hour, minute, second)| {
    zone
      .with_ymd_and_hms(2014, 5, 6, hour, minute, second)
      .single()
      .map(|value| (value.to_string(), format!("{value:?}")))
  });
  OffsetText {
    display,
    debug,
    readings,
  }
}

/// UTC reading, its two fixed-offset comparisons, and a signed shift.
type OffsetComparison = (
  DateTime<Utc>,
  DateTime<FixedOffset>,
  DateTime<FixedOffset>,
  Option<DateTime<Utc>>,
  DateTime<Utc>,
  FixedOffset,
  FixedOffset,
);

#[test]
fn compares_offsets_using_elapsed_utc_time() -> Result<(), strict_test_support::PredicateFailure<Option<OffsetComparison>>> {
  let readings = (|| {
    let eastern = FixedOffset::west_opt(14_400)?;
    let standard = FixedOffset::west_opt(18_000)?;
    let utc = Utc.with_ymd_and_hms(2014, 5, 6, 7, 8, 9).single()?;
    let same = eastern.with_ymd_and_hms(2014, 5, 6, 3, 8, 9).single()?;
    let later = eastern.with_ymd_and_hms(2014, 5, 6, 10, 11, 12).single()?;
    Some((
      utc,
      same,
      later,
      utc + TimeDelta::try_seconds(3661)?,
      Utc.with_ymd_and_hms(2014, 5, 6, 8, 9, 10).single()?,
      eastern,
      standard,
    ))
  })();
  strict_test_support::ensure_that(
    readings,
    "elapsed time uses UTC while every reading retains the requested offset",
    |observation| {
      observation
        .as_ref()
        .is_some_and(|&(utc, same, later, shifted, expected, eastern, standard)| {
          utc == same
            && shifted == Some(expected)
            && utc.signed_duration_since(later).num_seconds() == -25_383
            && *utc.offset() == Utc
            && *same.offset() == eastern
            && *same.offset() != standard
        })
    },
  )
  .map(drop)
}

#[test]
fn signed_duration_since_autoref() -> crate::PredicateTest<Option<[TimeDelta; 4]>> {
  use core::borrow::Borrow;
  use core::ops::Sub;
  fn differences<Rhs: Copy + Borrow<DateTime<Utc>>>(start: DateTime<Utc>, end: Rhs) -> [TimeDelta; 2]
  where
    DateTime<Utc>: Sub<Rhs, Output = TimeDelta>,
  {
    [start.signed_duration_since(end), start.sub(end)]
  }
  let readings = Utc
    .with_ymd_and_hms(2014, 5, 6, 7, 8, 9)
    .single()
    .zip(Utc.with_ymd_and_hms(2014, 3, 4, 5, 6, 7).single())
    .map(|(later, early)| {
      let [direct, operator] = differences(later, early);
      let [borrowed, reverse] = differences::<&DateTime<Utc>>(early, &later);
      [direct, operator, borrowed, reverse]
    });
  strict_test_support::ensure_that(
    readings,
    "owned and borrowed operands preserve the signed time difference",
    |samples| samples.is_some_and(|[direct, operator, borrowed, reverse]| direct == operator && direct == -borrowed && direct == -reverse),
  )
  .map(drop)
  .map_err(Box::new)
}

/// A wall time, its displacement from UTC, and its complete timezone mapping.
type CalendarReading = Option<(NaiveDateTime, FixedOffset, MappedLocalTime<DateTime<FixedOffset>>)>;

#[test]
fn test_datetime_date_and_time() -> crate::PredicateTest<[CalendarReading; 3]> {
  let readings = [
    (18_000, 2014, 5, 6, 7, 8, 9),
    (14_400, 2016, 5, 4, 3, 2, 1),
    (-46_800, 2017, 8, 9, 12, 34, 56),
  ]
  .map(|(seconds, year, month, day, hour, minute, second)| {
    let offset = FixedOffset::east_opt(seconds)?;
    let wall = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second)?;
    Some((wall, offset, offset.resolve_local_datetime(wall)))
  });
  strict_test_support::ensure_that(
    readings,
    "local date and time retain the original fields on both sides of UTC",
    |samples| {
      samples.iter().all(|sample| {
        matches!(sample, Some((wall, offset, MappedLocalTime::Single(instant)))
      if instant.date_naive() == Some(wall.date()) && instant.time() == wall.time()
      && instant.offset() == offset && instant.signed_duration_since(wall.and_utc()).num_seconds() == i64::from(offset.utc_minus_local()))
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// A system-clock sample, both UTC conversions, and every local conversion result.
#[cfg(feature = "clock")]
type ZoneRoundTrip = Result<(DateTime<Local>, [DateTime<Utc>; 2], [LocalLookup; 3]), crate::ClockError>;

#[test]
#[cfg(feature = "clock")]
fn test_datetime_with_timezone() -> crate::PredicateTest<ZoneRoundTrip> {
  let round_trip = Local::try_now().map(|local| {
    let Ok(utc) = local.with_timezone(&Utc);
    let fixed = DateTime::<FixedOffset>::from(local);
    (local, [utc, DateTime::<Utc>::from(local)], [
      utc.with_timezone(&Local),
      DateTime::<Local>::try_from(utc),
      DateTime::<Local>::try_from(fixed),
    ])
  });
  strict_test_support::ensure_that(
    round_trip,
    "converting through UTC restores the instant and the local offset",
    |sample| {
      sample.as_ref().is_ok_and(|&(local, utc, ref restored)| {
        utc.into_iter().all(|reading| local == reading)
          && restored.iter().all(|reading| {
            reading
              .as_ref()
              .is_ok_and(|converted| local == *converted && local.offset() == converted.offset())
          })
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
#[cfg(feature = "alloc")]
fn rfc2822_writes_four_digit_years_offsets_and_whole_leap_seconds() -> crate::PredicateTest<[MailRendering; 8]> {
  let readings = [
    ("2015-02-18T23:16:09Z", 0, Some("Wed, 18 Feb 2015 23:16:09 +0000")),
    ("2015-02-01T23:16:09Z", 0, Some("Sun, 1 Feb 2015 23:16:09 +0000")),
    (
      "2015-02-18T23:16:09.150+05:00",
      150_000_000,
      Some("Wed, 18 Feb 2015 23:16:09 +0500"),
    ),
    (
      "2015-02-18T23:59:60.234567+05:00",
      1_234_567_000,
      Some("Wed, 18 Feb 2015 23:59:60 +0500"),
    ),
    ("0000-01-01T00:00:00Z", 0, Some("Sat, 1 Jan 0000 00:00:00 +0000")),
    ("9999-12-31T23:59:59Z", 0, Some("Fri, 31 Dec 9999 23:59:59 +0000")),
    ("-0001-12-31T23:59:59Z", 0, None),
    ("+10000-01-01T00:00:00Z", 0, None),
  ]
  .map(|(input, nanos, expected)| {
    let parsed = if expected.is_some() {
      DateTime::parse_from_rfc3339(input)
    } else {
      input.parse::<DateTime<FixedOffset>>()
    };
    let rendered = parsed.map(|instant| (instant, instant.to_rfc2822()));
    (nanos, expected, rendered)
  });
  strict_test_support::ensure_that(
    readings,
    "mail dates preserve their numeric offset and reject years outside four digits",
    |samples| {
      samples.iter().all(|&(nanos, expected, ref read)| {
        read
          .as_ref()
          .is_ok_and(|&(instant, ref output)| instant.nanosecond() == nanos && output.as_deref().ok() == expected)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Mail rendering keeps the original parsed instant and its formatting result.
#[cfg(feature = "alloc")]
type MailRendering = (
  u32,
  Option<&'static str>,
  Result<(DateTime<FixedOffset>, Result<String, fmt::Error>), crate::ParseError>,
);

/// A complete decoded mail timestamp, its independent civil fields, and the expected offset in
/// seconds.
type MailReading = (
  Result<DateTime<FixedOffset>, crate::ParseError>,
  Result<NaiveDateTime, crate::ParseError>,
  i32,
);

#[test]
fn rfc2822_parses_whitespace_comments_signed_zero_and_leap_seconds() -> crate::PredicateTest<[MailReading; 7]> {
  let readings = [
    ("Wed, 18 Feb 2015 23:59:60 +0500", "2015-02-18T23:59:60", 18_000),
    ("Wed, 18 Feb 2015 23:16:09 +0000", "2015-02-18T23:16:09", 0),
    ("Wed, 18 Feb 2015 23:16:09 -0000", "2015-02-18T23:16:09", 0),
    ("Wed, 18 Feb 2015 23:59:58 +0500", "2015-02-18T23:59:58", 18_000),
    (
      "\t\t\tWed,\n\t\t18 \r\n\t\tFeb \u{3000} 2015\r\n\t\t\t23:59:58    \t+0500",
      "2015-02-18T23:59:58",
      18_000,
    ),
    (
      "Thu,\n\t13\n      Feb\n        1969\n    23:32\n             -0330 (Newfoundland Time)",
      "1969-02-13T23:32:00",
      -12_600,
    ),
    (
      "Thu,\n\t13\n      Feb\n        1969\n    23:32\n             -0330",
      "1969-02-13T23:32:00",
      -12_600,
    ),
  ]
  .map(|(text, wall, offset)| (DateTime::parse_from_rfc2822(text), wall.parse::<NaiveDateTime>(), offset));
  strict_test_support::ensure_that(
    readings,
    "mail syntax preserves the wall reading, complete fractional second and signed offset",
    |samples| {
      samples.iter().all(|&(decoded, wall, offset)| {
        decoded.as_ref().is_ok_and(|instant| {
          wall.as_ref().is_ok_and(|expected| instant.naive_local() == Some(*expected)) && instant.offset().local_minus_utc() == offset
        })
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Complete RFC parser result retaining the decoded offset.
type ParsedOffsetTime = crate::ParseResult<DateTime<FixedOffset>>;

#[test]
fn rfc2822_rejects_invalid_years_offsets_names_and_trailing_input() -> crate::PredicateTest<[ParsedOffsetTime; 6]> {
  let rejected = [
    "31 DEC 262143 23:59 -2359",
    "Wed, 18 Feb 2015 23:16:09 +00:00",
    "Wednesday, 18 Feb 2015 23:16:09 +0000",
    "Wednesday 18 Feb 2015 23:16:09 +0000",
    "Wed. 18 Feb 2015 23:16:09 +0000",
    "Wed, 18 Feb 2015 23:16:09 +0000   ",
  ]
  .map(DateTime::parse_from_rfc2822);
  strict_test_support::ensure_that(rejected, "invalid mail dates return the native parse errors", |samples| {
    samples.iter().all(Result::is_err)
  })
  .map(drop)
  .map_err(Box::new)
}

/// Valid RFC readings and rejected inputs with the parser's original errors.
#[cfg(feature = "alloc")]
type RfcReadings = (Vec<RfcReading>, Vec<(&'static str, ParsedOffsetTime)>);

#[test]
#[cfg(feature = "alloc")]
fn test_datetime_rfc3339() -> crate::PredicateTest<RfcReadings> {
  let examples = [
    ("2015-02-18T23:16:09Z", (23, 16, 9, 0), 0, "2015-02-18T23:16:09+00:00"),
    (
      "2015-02-18T23:16:09.150+05:00",
      (23, 16, 9, 150_000_000),
      18_000,
      "2015-02-18T23:16:09.150+05:00",
    ),
    (
      "2015-02-18T23:59:60.234567+05:00",
      (23, 59, 59, 1_234_567_000),
      18_000,
      "2015-02-18T23:59:60.234567+05:00",
    ),
    (
      "2015-02-18T23:59:59.123+05:00",
      (23, 59, 59, 123_000_000),
      18_000,
      "2015-02-18T23:59:59.123+05:00",
    ),
    (
      "2015-02-18T23:59:59.123456+05:00",
      (23, 59, 59, 123_456_000),
      18_000,
      "2015-02-18T23:59:59.123456+05:00",
    ),
    (
      "2015-02-18T23:59:59.123456789+05:00",
      (23, 59, 59, 123_456_789),
      18_000,
      "2015-02-18T23:59:59.123456789+05:00",
    ),
    (
      "2015-02-18T00:00:00.234567+05:00",
      (0, 0, 0, 234_567_000),
      18_000,
      "2015-02-18T00:00:00.234567+05:00",
    ),
    (
      "2015-02-18 23:59:60.234567+05:00",
      (23, 59, 59, 1_234_567_000),
      18_000,
      "2015-02-18T23:59:60.234567+05:00",
    ),
  ];
  let valid = examples
    .into_iter()
    .map(|(input, clock, seconds, wire)| {
      let expected = FixedOffset::east_opt(seconds).and_then(|offset| zoned_reading(&offset, (2015, 2, 18), clock).single());
      (input, expected, DateTime::parse_from_rfc3339(input), wire)
    })
    .collect();
  let invalid = [
    "2015-02-18T23:59:60.234567 +05:00",
    "2015-02-18T23:059:60.234567+05:00",
    "2015-02-18T23:59:60.234567+05:00PST",
    "2015-02-18T23:59:60.234567+PST",
    "2015-02-18T23:59:60.234567PST",
    "2015-02-18T23:59:60.234567+0500",
    "2015-02-18T23:59:60.234567+05:00:00",
    "2015-02-18T23:59:60.234567:+05:00",
    "2015-02-18T23:59:60.234567+05:00 ",
    " 2015-02-18T23:59:60.234567+05:00",
    "2015- 02-18T23:59:60.234567+05:00",
    "2015-02-18T23:59:60.234567A+05:00",
  ]
  .into_iter()
  .map(|input| (input, DateTime::parse_from_rfc3339(input)))
  .collect();
  strict_test_support::ensure_that(
    (valid, invalid),
    "RFC 3339 preserves the instant, offset and encoded precision and rejects malformed input",
    |samples: &RfcReadings| {
      samples.0.iter().all(|&(_, reference, parsed, canonical)| {
        reference.as_ref().is_some_and(|expected| {
          expected.to_rfc3339() == canonical
            && parsed
              .as_ref()
              .is_ok_and(|actual| actual == expected && actual.offset() == expected.offset())
        })
      }) && samples.1.iter().all(|sample| sample.1.is_err())
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Wire input and expected output together with independent calendar fields and the decoded
/// instant.
#[cfg(feature = "alloc")]
type RfcReading = (
  &'static str,
  Option<DateTime<FixedOffset>>,
  crate::ParseResult<DateTime<FixedOffset>>,
  &'static str,
);

/// Observed and expected RFC 3339 output for one formatting option.
#[cfg(feature = "alloc")]
type RfcSpelling = (String, &'static str);

#[test]
#[cfg(feature = "alloc")]
fn test_rfc3339_opts() -> crate::PredicateTest<Option<Vec<RfcSpelling>>> {
  use crate::SecondsFormat::AutoSi;
  use crate::SecondsFormat::Micros;
  use crate::SecondsFormat::Millis;
  use crate::SecondsFormat::Nanos;
  use crate::SecondsFormat::Secs;
  let sample = FixedOffset::east_opt(28_800).and_then(|offset| zoned_reading(&offset, (2018, 1, 11), (10, 5, 13, 84_660_000)).single());
  let output = sample.map(|instant| {
    let local = [
      (Secs, false, "2018-01-11T10:05:13+08:00"),
      (Secs, true, "2018-01-11T10:05:13+08:00"),
      (Millis, false, "2018-01-11T10:05:13.084+08:00"),
      (Micros, false, "2018-01-11T10:05:13.084660+08:00"),
      (Nanos, false, "2018-01-11T10:05:13.084660000+08:00"),
      (AutoSi, false, "2018-01-11T10:05:13.084660+08:00"),
    ];
    let utc = [
      (Secs, false, "2018-01-11T02:05:13+00:00"),
      (Secs, true, "2018-01-11T02:05:13Z"),
      (Millis, false, "2018-01-11T02:05:13.084+00:00"),
      (Millis, true, "2018-01-11T02:05:13.084Z"),
      (Micros, true, "2018-01-11T02:05:13.084660Z"),
      (Nanos, true, "2018-01-11T02:05:13.084660000Z"),
      (AutoSi, true, "2018-01-11T02:05:13.084660Z"),
    ];
    local
      .into_iter()
      .map(|(precision, zulu, expected)| (instant.to_rfc3339_opts(precision, zulu), expected))
      .chain(
        utc
          .into_iter()
          .map(|(precision, zulu, expected)| (instant.to_utc().to_rfc3339_opts(precision, zulu), expected)),
      )
      .collect::<Vec<_>>()
  });
  strict_test_support::ensure_that(output, "precision and Z notation follow the selected options", |rows| {
    rows
      .as_ref()
      .is_some_and(|samples| samples.iter().all(|&(ref actual, expected)| actual == expected))
  })
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_from_str() -> Result<(), strict_test_support::PredicateFailure<Vec<RelaxedReading>>> {
  let expected = zoned_reading(&Utc, (2015, 2, 18), (23, 16, 9, 150_000_000)).single();
  let examples = [
    ("2015-02-18T23:16:9.15Z", Some(0)),
    ("2015-02-18T23:16:9.15 UTC", Some(0)),
    ("2015-02-18T23:16:9.15UTC", Some(0)),
    ("2015-02-18T23:16:9.15Utc", Some(0)),
    ("2015-2-18T23:16:9.15Z", Some(0)),
    ("2015-2-18T13:16:9.15-10:00", Some(-36_000)),
    ("2015-2-18T23:16:9.15", None),
    ("2015-02-18T23:16:9.15\u{f8}\u{f8}\u{f8}", None),
  ];
  let results = examples
    .into_iter()
    .map(|(input, offset)| {
      (
        input,
        expected,
        offset,
        input.parse::<DateTime<Utc>>(),
        input.parse::<DateTime<FixedOffset>>(),
      )
    })
    .collect::<Vec<_>>();
  strict_test_support::ensure_that(
    results,
    "relaxed spellings normalize to UTC while fixed-offset parsing keeps the supplied displacement",
    |rows| {
      rows.iter().all(|&(_, reference, displacement, ref utc, ref fixed)| {
        let Some(instant) = reference else { return false };
        let Some(seconds) = displacement else {
          return utc.is_err() && fixed.is_err();
        };
        utc.as_ref() == Ok(&instant)
          && fixed
            .as_ref()
            .is_ok_and(|reading| *reading == instant && reading.offset().local_minus_utc() == seconds)
      })
    },
  )
  .map(drop)
}

/// Relaxed input, expected UTC instant and offset, and the two public parse results.
type RelaxedReading = (
  &'static str,
  Option<DateTime<Utc>>,
  Option<i32>,
  crate::ParseResult<DateTime<Utc>>,
  crate::ParseResult<DateTime<FixedOffset>>,
);

#[test]
fn test_parse_datetime_utc() -> Result<(), TextFailure<DateTime<Utc>>> {
  let valid = [
    "2001-02-03T04:05:06Z",
    "2001-02-03T04:05:06+0000",
    "2001-02-03T04:05:06-00:00",
    "2001-02-03T04:05:06-01:00",
    "2012-12-12 12:12:12Z",
    "2012-12-12t12:12:12Z",
    "2012-12-12T12:12:12Z",
    "2012 -12-12T12:12:12Z",
    "2012  -12-12T12:12:12Z",
    "2012- 12-12T12:12:12Z",
    "2012-  12-12T12:12:12Z",
    "2012-12-12T 12:12:12Z",
    "2012-12-12T12 :12:12Z",
    "2012-12-12T12  :12:12Z",
    "2012-12-12T12: 12:12Z",
    "2012-12-12T12:  12:12Z",
    "2012-12-12T12 : 12:12Z",
    "2012-12-12T12:12:12Z ",
    " 2012-12-12T12:12:12Z",
    "2015-02-18T23:16:09.153Z",
    "2015-2-18T23:16:09.153Z",
    "+2015-2-18T23:16:09.153Z",
    "-77-02-18T23:16:09Z",
    "+82701-05-6T15:9:60.898989898989Z",
  ];
  let invalid = [
    "",                                                          // empty
    "Z",                                                         // missing data
    "15Z",                                                       // missing data
    "15:8:9Z",                                                   // missing date
    "15-8-9Z",                                                   // missing time or date
    "Fri, 09 Aug 2013 23:54:35 GMT",                             // valid datetime, wrong format
    "Sat Jun 30 23:59:60 2012",                                  // valid datetime, wrong format
    "1441497364.649",                                            // valid datetime, wrong format
    "+1441497364.649",                                           // valid datetime, wrong format
    "+1441497364",                                               // valid datetime, wrong format
    "+1441497364Z",                                              // valid datetime, wrong format
    "2014/02/03 04:05:06Z",                                      // valid datetime, wrong format
    "2001-02-03T04:05:0600:00",                                  // valid datetime, timezone too close
    "2015-15-15T15:15:15Z",                                      // invalid datetime
    "2012-12-12T12:12:12x",                                      // invalid timezone
    "2012-123-12T12:12:12Z",                                     // invalid month
    "2012-12-77T12:12:12Z",                                      // invalid day
    "2012-12-12T26:12:12Z",                                      // invalid hour
    "2012-12-12T12:61:12Z",                                      // invalid minute
    "2012-12-12T12:12:62Z",                                      // invalid second
    "2012-12-12 T12:12:12Z",                                     // space after date
    "2012-12-12T12:12:12ZZ",                                     // trailing literal 'Z'
    "+802701-12-12T12:12:12Z",                                   // invalid year (out of bounds)
    "+ 2012-12-12T12:12:12Z",                                    // invalid space before year
    "  +82701  -  05  -  6  T  15  :  9  : 60.898989898989   Z", // valid datetime, wrong format
  ];
  text_round_trips::<DateTime<Utc>>(&valid, &invalid).map(drop)
}

#[test]
fn test_parse_from_str() -> Result<(), strict_test_support::PredicateFailure<Vec<FormatReading>>> {
  let local = FixedOffset::east_opt(34_200).and_then(|offset| zoned_reading(&offset, (2014, 5, 7), (12, 34, 56, 0)).single());
  let cases = [
    ("2014-5-7T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z", FormatExpectation::Accept(local)),
    ("20140507000000", "%Y%m%d%H%M%S", FormatExpectation::Reject),
    (
      "Fri, 09 Aug 2013 23:54:35 GMT",
      "%a, %d %b %Y %H:%M:%S GMT",
      FormatExpectation::Reject,
    ),
    ("0", "%s", FormatExpectation::Accept(Some(DateTime::UNIX_EPOCH.fixed_offset()))),
  ];
  let results = cases
    .into_iter()
    .map(|(input, pattern, expected)| (input, pattern, expected, DateTime::parse_from_str(input, pattern)))
    .collect::<Vec<_>>();
  strict_test_support::ensure_that(results, "a format must supply an offset or a timestamp", |rows| {
    rows.iter().all(|&(_, _, ref expected, actual)| match *expected {
      FormatExpectation::Accept(Some(ref instant)) => actual
        .as_ref()
        .is_ok_and(|reading| reading == instant && reading.offset() == instant.offset()),
      FormatExpectation::Accept(None) => false,
      FormatExpectation::Reject => actual.is_err(),
    })
  })
  .map(drop)
}

/// Formatted input and its expected uniquely constructed instant or required rejection.
type FormatReading = (&'static str, &'static str, FormatExpectation, ParsedOffsetTime);

/// Separate an expected parser error from an unavailable reference instant in a valid test case.
#[derive(Debug)]
enum FormatExpectation {
  /// This format must produce the independently constructed instant.
  Accept(Option<DateTime<FixedOffset>>),
  /// The input lacks a representation the parser can accept.
  Reject,
}

/// Offset spellings accepted by their accompanying directives.
const ACCEPTED_OFFSET_PATTERNS: &[(&str, &str)] = &[
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09 00", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09:00", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09 : 00", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 --0900", "%b %d %Y %H:%M:%S -%z"),
  ("Aug 09 2013 23:54:35 +-0900", "%b %d %Y %H:%M:%S +%z"),
  ("Aug 09 2013 23:54:35 -09:00 ", "%b %d %Y %H:%M:%S %z "),
  ("Aug 09 2013 23:54:35 -09:00\n", "%b %d %Y %H:%M:%S %z "),
  ("Aug 09 2013 23:54:35 -09::00", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -0900::", "%b %d %Y %H:%M:%S %z::"),
  ("Aug 09 2013 23:54:35 -09:00:00", "%b %d %Y %H:%M:%S %z:00"),
  ("Aug 09 2013 23:54:35 -09:00:00 ", "%b %d %Y %H:%M:%S %z:00 "),
  ("Aug 09 2013 23:54:35  -09:00", "%b %d %Y %H:%M:%S  %:z"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09 00", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09 : 00", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09 : 00:", "%b %d %Y %H:%M:%S %:z:"),
  ("Aug 09 2013 23:54:35 -09::00", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09:00::", "%b %d %Y %H:%M:%S %:z::"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 -09:00", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 -09 : 00", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 -09::00", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 -09::00", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09001234", "%b %d %Y %H:%M:%S %::z1234"),
  ("Aug 09 2013 23:54:35 -09:001234", "%b %d %Y %H:%M:%S %::z1234"),
  ("Aug 09 2013 23:54:35 -0900 ", "%b %d %Y %H:%M:%S %::z "),
  ("Aug 09 2013 23:54:35 -0900\t\n", "%b %d %Y %H:%M:%S %::z\t\n"),
  ("Aug 09 2013 23:54:35 -0900:", "%b %d %Y %H:%M:%S %::z:"),
  ("Aug 09 2013 23:54:35 :-0900:0", "%b %d %Y %H:%M:%S :%::z:0"),
  ("Aug 09 2013 -0900: 23:54:35", "%b %d %Y %::z: %H:%M:%S"),
  ("Aug 09 2013 :-0900:0 23:54:35", "%b %d %Y :%::z:0 %H:%M:%S"),
  ("Aug 09 2013 23:54:35 -09:00", "%b %d %Y %H:%M:%S %:::z"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %:::z"),
  ("Aug 09 2013 23:54:35 -0900  ", "%b %d %Y %H:%M:%S %:::z  "),
  ("Aug 09 2013 23:54:35 -09:00", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35  -09:00  ", "%b %d %Y %H:%M:%S  %#z  "),
  ("Aug 09 2013 23:54:35  -0900  ", "%b %d %Y %H:%M:%S  %#z  "),
  ("Aug 09 2013 23:54:35 -09", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -09:", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -09: ", "%b %d %Y %H:%M:%S %#z "),
  ("Aug 09 2013 23:54:35+-09", "%b %d %Y %H:%M:%S+%#z"),
  ("Aug 09 2013 23:54:35--09", "%b %d %Y %H:%M:%S-%#z"),
  ("Aug 09 2013 -09:00 23:54:35", "%b %d %Y %#z%H:%M:%S"),
  ("Aug 09 2013 -0900 23:54:35", "%b %d %Y %#z%H:%M:%S"),
  ("Aug 09 2013 -090023:54:35", "%b %d %Y %#z%H:%M:%S"),
  ("Aug 09 2013 -09:0023:54:35", "%b %d %Y %#z%H:%M:%S"),
];

/// Offset spellings that leave trailing input or violate their directive's grammar.
const REJECTED_OFFSET_PATTERNS: &[(&str, &str)] = &[
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %Z"),
  ("Aug 09 2013 23:54:35 PST", "%b %d %Y %H:%M:%S %Z"),
  ("Aug 09 2013 23:54:35 XXXXX", "%b %d %Y %H:%M:%S %Z"),
  ("Aug 09 2013 23:54:35 -09:00\n", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09:00:", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09:00: ", "%b %d %Y %H:%M:%S %z "),
  ("Aug 09 2013 23:54:35 -09:00:", "%b %d %Y %H:%M:%S %z "),
  ("Aug 09 2013 23:54:35 -09", "%b %d %Y %H:%M:%S %z"),
  ("Aug 09 2013 23:54:35 -09", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09:00:", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09:00::", "%b %d %Y %H:%M:%S %:z"),
  ("Aug 09 2013 23:54:35 -09:00:00", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 -09", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 23:54:35 :-0900: ", "%b %d %Y %H:%M:%S :%::z::"),
  ("Aug 09 2013 23:54:35 -09:00:00", "%b %d %Y %H:%M:%S %::z"),
  ("Aug 09 2013 :-0900: 23:54:35", "%b %d %Y :%::z  %H:%M:%S"),
  ("Aug 09 2013 23:54:35 -09:00:00 ", "%b %d %Y %H:%M:%S %::z "),
  ("Aug 09 2013 23:54:35 -09", "%b %d %Y %H:%M:%S %:::z"),
  ("Aug 09 2013 23:54:35 -0900", "%b %d %Y %H:%M:%S %::::z"),
  ("Aug 09 2013 23:54:35 -09:00", "%b %d %Y %H:%M:%S %::::z"),
  ("Aug 09 2013 23:54:35 -09:00:", "%b %d %Y %H:%M:%S %::::z"),
  ("Aug 09 2013 23:54:35 -09:00:00", "%b %d %Y %H:%M:%S %::::z"),
  ("Aug 09 2013 23:54:35 -09:00:00", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -090", "%b %d %Y %H:%M:%S %#z"),
  ("Aug 09 2013 23:54:35 -090 ", "%b %d %Y %H:%M:%S %#z "),
  ("Aug 09 2013 -090 23:54:35", "%b %d %Y %#z %H:%M:%S"),
  ("Aug 09 2013 -09:00:00 23:54:35", "%b %d %Y %#z %H:%M:%S"),
  ("Aug 09 2013 -09:00:23:54:35", "%b %d %Y %#z%H:%M:%S"),
];

#[test]
fn test_datetime_parse_from_str() -> crate::PredicateTest<Option<OffsetSpellings>> {
  let sample = FixedOffset::west_opt(32_400)
    .and_then(|zone| zone.with_ymd_and_hms(2013, 8, 9, 23, 54, 35).single())
    .map(|reference| {
      let read = |(input, pattern)| (input, pattern, DateTime::parse_from_str(input, pattern));
      let accepted = ACCEPTED_OFFSET_PATTERNS.iter().copied().map(read).collect();
      let rejected = REJECTED_OFFSET_PATTERNS.iter().copied().map(read).collect();
      // A partial offset adjacent to the hour cannot denote the reference instant.
      let partial = read(("Aug 09 2013 -09023:54:35", "%b %d %Y %#z%H:%M:%S"));
      (reference, accepted, rejected, partial)
    });
  strict_test_support::ensure_that(
    sample,
    "offset directives consume their own delimiters and preserve the reference instant",
    |rows: &Option<OffsetSpellings>| {
      rows.as_ref().is_some_and(|&(reference, ref valid, ref invalid, ref partial)| {
        valid.iter().all(|&(_, _, result)| {
          result
            .as_ref()
            .is_ok_and(|instant| *instant == reference && instant.offset() == reference.offset())
        }) && invalid.iter().all(|&(_, _, result)| result.is_err())
          && partial.2.as_ref() != Ok(&reference)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Original directive input and the parser's full return value.
type OffsetSpelling = (&'static str, &'static str, crate::ParseResult<DateTime<FixedOffset>>);

/// Expected local reading and results for valid, invalid and partially matched offsets.
type OffsetSpellings = (DateTime<FixedOffset>, Vec<OffsetSpelling>, Vec<OffsetSpelling>, OffsetSpelling);

#[test]
fn test_to_string_round_trip() -> Result<(), strict_test_support::PredicateFailure<Option<DisplayedZones>>> {
  let samples = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).single().map(|original| {
    let decoded = original.to_string().parse::<DateTime<Utc>>();
    let fixed = [3600, 0].map(|seconds| {
      let zone = FixedOffset::east_opt(seconds)?;
      let Ok(sample) = original.with_timezone(&zone);
      Some((sample, sample.to_string().parse::<DateTime<FixedOffset>>()))
    });
    (original, decoded, fixed)
  });
  strict_test_support::ensure_that(samples, "display text preserves the UTC instant and each fixed offset", |cases| {
    let Some((ref original, Ok(ref utc), ref fixed)) = *cases else {
      return false;
    };
    utc == original
      && fixed
        .iter()
        .all(|row| matches!(*row, Some((ref source, Ok(ref decoded))) if decoded == original && decoded.offset() == source.offset()))
  })
  .map(drop)
}

/// The original UTC instant and the parsed UTC and fixed-offset display forms.
type DisplayedZones = (
  DateTime<Utc>,
  Result<DateTime<Utc>, crate::ParseError>,
  [Option<FixedDisplayReading>; 2],
);

/// A fixed-offset instant and the result of parsing its displayed text.
type FixedDisplayReading = (DateTime<FixedOffset>, ParsedOffsetTime);

/// A system-local sample and the offset datetime decoded from its display text.
#[cfg(feature = "clock")]
type LocalDisplay = Result<(DateTime<Local>, Result<DateTime<FixedOffset>, crate::ParseError>), crate::ClockError>;

#[test]
#[cfg(feature = "clock")]
fn test_to_string_round_trip_with_local() -> Result<(), strict_test_support::PredicateFailure<LocalDisplay>> {
  let reading = Local::try_now().map(|instant| (instant, instant.to_string().parse::<DateTime<FixedOffset>>()));
  strict_test_support::ensure_that(
    reading,
    "local display round trips the instant and its UTC displacement",
    |sample| {
      sample.as_ref().is_ok_and(|&(original, parsed)| {
        parsed
          .as_ref()
          .is_ok_and(|restored| original == *restored && original.offset() == restored.offset())
      })
    },
  )
  .map(drop)
}

/// The same year formatted through a system-local conversion and through UTC.
#[cfg(feature = "clock")]
type LocalYear = (Result<DisplayReading, crate::LocalOffsetError>, DisplayReading);

#[test]
#[cfg(feature = "clock")]
fn test_datetime_format_with_local() -> crate::PredicateTest<Option<LocalYear>> {
  let years = Utc.with_ymd_and_hms(2024, 5, 1, 0, 0, 0).single().map(|utc| {
    (
      utc
        .with_timezone(&Local)
        .map(|local| DisplayReading::record(&local.format_with_pattern("%Y"))),
      DisplayReading::record(&utc.format_with_pattern("%Y")),
    )
  });
  strict_test_support::ensure_that(years, "May has the same formatted year in UTC and the local timezone", |sample| {
    sample.as_ref().is_some_and(|rendered| {
      rendered
        .0
        .as_ref()
        .is_ok_and(|year| year.matches("2024") && rendered.1.matches("2024"))
    })
  })
  .map(drop)
  .map_err(Box::new)
}

/// Duplicate a reading that can be transferred independently of the thread owning its rules.
#[allow(
  clippy::single_call_fn,
  reason = "enforces Send and Copy statically for the same reading used in the runtime timezone assertion"
)]
fn transferable_copies<Reading: Send + Copy>(reading: Reading) -> [Reading; 2] {
  [reading; 2]
}

/// UTC timestamp and offset of each candidate after replacing a local clock time.
type ClockReplacements = [MappedLocalTime<(i64, i32)>; 3];

#[test]
fn with_time_resolves_the_new_clock_across_folds_and_gaps() -> crate::ComparisonTest<Option<ClockReplacements>> {
  let replacements = (|| {
    let zone = DstTester::new()?;
    let autumn = zoned_reading(&zone, (2024, 4, 15), (12, 0, 0, 0)).single()?;
    let spring = zoned_reading(&zone, (2024, 9, 15), (12, 0, 0, 0)).single()?;
    let fold = NaiveTime::from_hms_opt(1, 30, 0)?;
    let gap = NaiveTime::from_hms_opt(2, 30, 0)?;
    let ordinary = NaiveTime::from_hms_opt(9, 30, 0)?;
    Some(
      [autumn.with_time(fold), spring.with_time(gap), spring.with_time(ordinary)]
        .map(|mapping| mapping.map(|instant| (instant.timestamp(), instant.offset().fix().local_minus_utc()))),
    )
  })();
  let expected = [
    MappedLocalTime::Ambiguous((1_713_112_200, 32_400), (1_713_115_800, 28_800)),
    MappedLocalTime::None,
    MappedLocalTime::Single((1_726_360_200, 32_400)),
  ];
  strict_test_support::ensure_eq(
    replacements,
    Some(expected),
    "clock replacement resolves the new local time and ordered UTC candidates",
  )
  .map(drop)
  .map_err(Box::new)
}

/// A parsed offset-aware prefix and the remaining portion of its original input.
type OffsetPrefix = crate::ParseResult<(DateTime<FixedOffset>, &'static str)>;

#[test]
fn offset_prefix_parsing_requires_an_offset_and_retains_it() -> crate::PredicateTest<[OffsetPrefix; 3]> {
  use crate::format::ParseErrorKind;

  let parsed = [
    ("1970-01-01 05:45:00 +05:45 \u{2014} log", "%F %T %:z"),
    ("1970-01-01 05:45:00 +24:00 invalid", "%F %T %:z"),
    ("1970-01-01 05:45:00 missing offset", "%F %T"),
  ]
  .map(|(source, pattern)| DateTime::parse_and_remainder(source, pattern));
  strict_test_support::ensure_that(
    parsed,
    "a fixed-offset prefix preserves its local offset and the unconsumed text",
    |&[valid, invalid, missing]| {
      valid.is_ok_and(|(instant, tail)| {
        instant == DateTime::UNIX_EPOCH && instant.offset().local_minus_utc() == 20_700 && tail == " \u{2014} log"
      }) && invalid.is_err_and(|error| error.kind() == ParseErrorKind::OutOfRange)
        && missing.is_err_and(|error| error.kind() == ParseErrorKind::NotEnough)
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// The number of distinct instants under hashing and ordering, and their UTC order.
type ZonedKeys = (usize, Vec<DateTime<Utc>>);

#[test]
fn differently_spelled_offsets_are_the_same_collection_key() -> crate::ComparisonTest<Option<ZonedKeys>> {
  use std::collections::BTreeSet;
  use std::collections::HashSet;

  let epoch = DateTime::UNIX_EPOCH;
  let after = DateTime::from_timestamp_nanos(1);
  let stored = (|| {
    let east = FixedOffset::east_opt(20_700)?;
    let west = FixedOffset::west_opt(12_600)?;
    let readings = [
      epoch.with_timezone(&east).ok()?,
      after.with_timezone(&west).ok()?,
      epoch.with_timezone(&west).ok()?,
    ];
    let hashed = readings.into_iter().collect::<HashSet<_>>();
    let sorted = readings.into_iter().collect::<BTreeSet<_>>();
    Some((hashed.len(), sorted.into_iter().map(|instant| instant.to_utc()).collect()))
  })();
  strict_test_support::ensure_eq(
    stored,
    Some((2, vec![epoch, after])),
    "hashing and ordering use the UTC instant, including its fraction",
  )
  .map(drop)
  .map_err(Box::new)
}

/// Arbitrary UTC and offset-aware values produced by the same empty entropy source.
#[cfg(all(feature = "arbitrary", feature = "std"))]
type ArbitraryBoundary = (arbitrary::Result<DateTime<Utc>>, arbitrary::Result<DateTime<FixedOffset>>);

#[cfg(all(feature = "arbitrary", feature = "std"))]
#[test]
fn arbitrary_offset_can_cross_the_local_calendar_boundary() -> crate::PredicateTest<ArbitraryBoundary> {
  use arbitrary::Arbitrary as _;
  use arbitrary::Unstructured;

  let readings = (
    DateTime::<Utc>::arbitrary(&mut Unstructured::new(&[])),
    DateTime::<FixedOffset>::arbitrary(&mut Unstructured::new(&[])),
  );
  let earliest = DateTime::<Utc>::MIN_UTC;
  strict_test_support::ensure_that(
    readings,
    "empty entropy selects the lower bounds without narrowing the UTC calendar",
    |&(utc, fixed)| {
      utc == Ok(earliest)
        && fixed.is_ok_and(|instant| {
          instant.to_utc() == earliest && instant.offset().local_minus_utc() == -86_399 && instant.naive_local().is_none()
        })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Copies of the UTC instant or the error from obtaining its offset.
type TransferableReadings = Result<[DateTime<EpochRules>; 2], RulesUnavailable>;

#[test]
fn test_datetime_is_send_and_copy() -> crate::PredicateTest<TransferableReadings> {
  let rules = EpochRules::default();
  let copies = DateTime::UNIX_EPOCH.with_timezone(&rules).map(transferable_copies);
  strict_test_support::ensure_that(copies, "a zoned instant can be copied and sent when its offset can", |reading| {
    reading.as_ref().is_ok_and(|twins| {
      twins
        .iter()
        .all(|instant| instant == &DateTime::UNIX_EPOCH && *instant.offset() == Utc.fix())
    })
  })
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn utc_lookup_failures_reach_conversions_timestamps_and_shifts() -> crate::PredicateTest<RuleObservations> {
  let rules = EpochRules::default();
  let before = DateTime::from_timestamp_nanos(-1);
  let after = DateTime::from_timestamp_nanos(1);
  let epoch = DateTime::UNIX_EPOCH;
  let shifts = epoch.with_timezone(&rules).map(|instant| {
    let tick = TimeDelta::nanoseconds(1);
    [instant.checked_sub_signed(tick), instant.checked_add_signed(tick)]
  });
  let timestamps = [
    rules.timestamp_opt(0, 1),
    rules.timestamp_millis_opt(1),
    rules.timestamp_micros(1),
    rules.timestamp_opt(i64::MAX, 0),
  ];
  let failures = [
    before.with_timezone(&rules),
    rules.resolve_utc_datetime(after.naive_utc()),
    rules.timestamp_nanos(1),
  ];
  strict_test_support::ensure_that(
    (failures, timestamps, shifts),
    "missing timezone rules preserve the requested UTC instant and make checked shifts unavailable",
    |observation| {
      let lookups = &observation.0;
      let mapped = &observation.1;
      let shifted = &observation.2;
      lookups
        .iter()
        .zip([before, after, after])
        .all(|(outcome, request)| outcome.as_ref().err() == Some(&RulesUnavailable(request.naive_utc())))
        && mapped
          == &[
            Err(RulesUnavailable(after.naive_utc())),
            Err(RulesUnavailable(DateTime::from_timestamp_nanos(1_000_000).naive_utc())),
            Err(RulesUnavailable(DateTime::from_timestamp_nanos(1_000).naive_utc())),
            Ok(None),
          ]
        && shifted.as_ref().is_ok_and(|pair| pair.iter().all(Option::is_none))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Results of UTC conversion, timestamp construction, and signed arithmetic under partial rules.
type RuleObservations = (
  [Result<DateTime<EpochRules>, RulesUnavailable>; 3],
  [Result<Option<DateTime<EpochRules>>, RulesUnavailable>; 4],
  Result<[Option<DateTime<EpochRules>>; 2], RulesUnavailable>,
);

/// A rounded instant or its range or timezone lookup failure.
type RuleRounding = Result<DateTime<EpochRules>, crate::RoundingError<RulesUnavailable>>;

#[test]
fn duration_rounding_retains_the_offset_lookup_error() -> crate::ComparisonTest<[RuleRounding; 3]> {
  use crate::DurationRound as _;

  let original = DateTime::<EpochRules>::from_naive_utc_and_offset(DateTime::from_timestamp_nanos(1).naive_utc(), Utc.fix());
  let interval = TimeDelta::nanoseconds(2);
  let rounded = [
    original.duration_trunc(interval),
    original.duration_round(interval),
    original.duration_round_up(interval),
  ];
  let floor = DateTime::<EpochRules>::from_naive_utc_and_offset(DateTime::UNIX_EPOCH.naive_utc(), Utc.fix());
  let ceiling = crate::RoundingError::TimeZone(RulesUnavailable(DateTime::from_timestamp_nanos(2).naive_utc()));
  strict_test_support::ensure_eq(
    rounded,
    [Ok(floor), Err(ceiling), Err(ceiling)],
    "rounding distinguishes an uncovered boundary from calendar overflow",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_subsecond_part() -> crate::ComparisonTest<Option<[u32; 3]>> {
  let fields = zoned_reading(&Utc, (2014, 7, 8), (9, 10, 11, 1_234_567))
    .single()
    .map(|instant| {
      [
        instant.timestamp_subsec_millis(),
        instant.timestamp_subsec_micros(),
        instant.timestamp_subsec_nanos(),
      ]
    });
  strict_test_support::ensure_eq(
    fields,
    Some([1, 1_234, 1_234_567]),
    "millisecond, microsecond and nanosecond views of the same fraction",
  )
  .map(drop)
  .map_err(Box::new)
}

// Some targets, such as `wasm32-wasi`, have a problematic definition of `SystemTime`, such as an
// `i32` (year 2035 problem), or an `u64` (no values before `UNIX-EPOCH`).
// See https://github.com/rust-lang/rust/issues/44394.
#[test]
#[cfg(all(feature = "std", not(all(target_family = "wasm", target_os = "wasi"))))]
fn test_from_system_time() -> crate::PredicateTest<[SystemConversion; 3]> {
  use std::time::Duration;
  use std::time::UNIX_EPOCH;
  let distance = Duration::new(999_999_999, 999_999_000);
  let samples = [
    (Some(UNIX_EPOCH), Some(DateTime::UNIX_EPOCH)),
    (
      UNIX_EPOCH.checked_add(distance),
      NaiveDate::from_ymd_opt(2001, 9, 9)
        .and_then(|day| day.and_hms_nano_opt(1, 46, 39, 999_999_000))
        .map(NaiveDateTime::and_utc),
    ),
    (
      UNIX_EPOCH.checked_sub(distance),
      NaiveDate::from_ymd_opt(1938, 4, 24)
        .and_then(|day| day.and_hms_nano_opt(22, 13, 20, 1_000))
        .map(NaiveDateTime::and_utc),
    ),
  ]
  .map(|(sample, expected)| {
    let decoded = sample.map(DateTime::<Utc>::try_from);
    let encoded = expected.map(SystemTime::try_from);
    (sample, expected, decoded, encoded)
  });
  strict_test_support::ensure_that(
    samples,
    "the host clock and UTC calendar agree at the epoch and on both sides",
    |rows| {
      rows.iter().all(|&(sample, expected, ref decoded, ref encoded)| {
        decoded
          .as_ref()
          .is_some_and(|actual| actual.as_ref().is_ok_and(|stamp| Some(*stamp) == expected))
          && encoded
            .as_ref()
            .is_some_and(|actual| actual.as_ref().is_ok_and(|stamp| Some(*stamp) == sample))
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Native samples, expected UTC calendars, and both fallible conversion outcomes.
#[cfg(all(feature = "std", not(all(target_family = "wasm", target_os = "wasi"))))]
type SystemConversion = (
  Option<SystemTime>,
  Option<DateTime<Utc>>,
  Option<Result<DateTime<Utc>, crate::DateTimeConversionError>>,
  Option<Result<SystemTime, crate::SystemTimeRangeError<Utc>>>,
);

/// A fixed timezone and its native representation of the Unix epoch.
#[cfg(feature = "std")]
type OffsetEpoch = (
  Option<FixedOffset>,
  Option<Result<SystemTime, crate::SystemTimeRangeError<FixedOffset>>>,
);

#[cfg(feature = "std")]
#[test]
fn epoch_converts_from_east_and_west_offsets() -> Result<(), strict_test_support::PredicateFailure<[OffsetEpoch; 2]>> {
  use std::time::UNIX_EPOCH;
  let samples = [FixedOffset::east_opt(32_400), FixedOffset::west_opt(28_800)].map(|zone| {
    (
      zone,
      zone.map(|offset| {
        let Ok(instant) = DateTime::UNIX_EPOCH.with_timezone(&offset);
        SystemTime::try_from(instant)
      }),
    )
  });
  strict_test_support::ensure_that(samples, "fixed offsets preserve the epoch when converting to SystemTime", |rows| {
    rows.iter().all(|sample| {
      sample
        .1
        .as_ref()
        .is_some_and(|reading| reading.as_ref().is_ok_and(|stamp| *stamp == UNIX_EPOCH))
    })
  })
  .map(drop)
}

/// Native clock and local calendar conversion outcomes at the Unix epoch.
#[cfg(feature = "clock")]
type LocalSystemConversion = (
  Result<DateTime<Local>, crate::DateTimeConversionError>,
  Option<Result<SystemTime, crate::SystemTimeRangeError<Local>>>,
);

#[cfg(feature = "clock")]
#[test]
fn local_epoch_roundtrips_through_system_time() -> crate::PredicateTest<LocalSystemConversion> {
  use std::time::UNIX_EPOCH;
  let decoded = DateTime::<Local>::try_from(UNIX_EPOCH);
  let encoded = decoded.as_ref().ok().map(|instant| SystemTime::try_from(*instant));
  strict_test_support::ensure_that(
    (decoded, encoded),
    "the system timezone retains the Unix epoch in both directions",
    |observed| {
      observed
        .0
        .as_ref()
        .is_ok_and(|instant| instant.naive_utc() == DateTime::UNIX_EPOCH.naive_utc())
        && observed
          .1
          .as_ref()
          .is_some_and(|reading| reading.as_ref().is_ok_and(|stamp| *stamp == UNIX_EPOCH))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Local constructor results for an ordinary wall time and the two calendar endpoints.
type LocalConstructor = (FixedOffset, NaiveDateTime, [Option<DateTime<FixedOffset>>; 3]);

/// Reference UTC instant and observations spanning east and west of UTC.
type LocalConstructorReadings = (Option<NaiveDateTime>, [Option<LocalConstructor>; 2]);

#[test]
fn test_datetime_from_local() -> crate::PredicateTest<LocalConstructorReadings> {
  let utc = NaiveDate::from_ymd_opt(2000, 1, 12).and_then(|day| day.and_hms_opt(2, 0, 0));
  let readings = [(28_800, 12, 10), (-25_200, 11, 19)].map(|(seconds, day, hour)| {
    let zone = FixedOffset::east_opt(seconds)?;
    let wall = NaiveDate::from_ymd_opt(2000, 1, day)?.and_hms_opt(hour, 0, 0)?;
    let results =
      [wall, NaiveDateTime::MIN, NaiveDateTime::MAX].map(|time| DateTime::<FixedOffset>::from_naive_local_and_offset(time, zone));
    Some((zone, wall, results))
  });
  strict_test_support::ensure_that(
    (utc, readings),
    "the local constructor preserves offset and rejects out-of-range UTC instants",
    |&(expected, ref samples)| {
      let Some(origin) = expected else { return false };
      samples.iter().all(|sample| {
        let Some((zone, wall, [Some(regular), minimum, maximum])) = *sample else {
          return false;
        };
        regular.naive_utc() == origin
          && regular.naive_local() == Some(wall)
          && *regular.offset() == zone
          && minimum.is_some() == (zone.local_minus_utc() < 0)
          && maximum.is_some() == (zone.local_minus_utc() > 0)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Native rule lookup retains its typed failure for the requested UTC time.
#[cfg(feature = "clock")]
type LocalLookup = Result<DateTime<Local>, crate::LocalOffsetError>;

/// A UTC instant and the local-rule result at the Windows epoch.
#[cfg(feature = "clock")]
type FiletimeBoundary = (NaiveDateTime, LocalLookup);

#[test]
#[cfg(feature = "clock")]
fn test_datetime_before_windows_api_limits() -> crate::PredicateTest<Option<FiletimeBoundary>> {
  // dt corresponds to `FILETIME = 147221225472` from issue 651.
  // (https://github.com/chronotope/chrono/issues/651)
  // This used to fail on Windows for timezones with an offset of -5:00 or greater.
  // The API limits years to 1601..=30827.
  let reading = NaiveDate::from_ymd_opt(1601, 1, 1)
    .and_then(|day| day.and_hms_milli_opt(4, 5, 22, 122))
    .map(|utc| (utc, Local.resolve_utc_datetime(utc)));
  strict_test_support::ensure_that(
    reading,
    "the local timezone preserves the UTC instant at the FILETIME boundary",
    |observed| {
      observed
        .as_ref()
        .is_some_and(|&(utc, ref local)| local.as_ref().is_ok_and(|instant| instant.naive_utc() == utc))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Constructed comparison date, its elapsed years, and expected elapsed years.
type ElapsedYears = (Option<(DateTime<Utc>, Option<u32>)>, Option<u32>);

#[test]
fn test_years_elapsed() -> crate::PredicateTest<[ElapsedYears; 3]> {
  let reference = DateTime::UNIX_EPOCH;
  let results = [(-400, Some(1)), (-750, Some(2)), (100, None)].map(|(days, expected)| {
    let observed = TimeDelta::try_days(days)
      .and_then(|span| reference.checked_add_signed(span))
      .map(|comparison| (comparison, reference.years_since(&comparison)));
    (observed, expected)
  });
  strict_test_support::ensure_that(
    results,
    "whole calendar years before the reference and absence after it",
    |readings| {
      readings
        .iter()
        .all(|&(observed, expected)| observed.is_some_and(|(_, elapsed)| elapsed == expected))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn signed_shifts_preserve_the_fixed_offset_and_instant() -> crate::PredicateTest<Option<[Option<FixedShifts>; 3]>> {
  let cases = (|| {
    let day = NaiveDate::from_ymd_opt(2000, 1, 1)?;
    let midnight = day.and_hms_opt(0, 0, 0)?.and_utc();
    let noon = day.and_hms_opt(12, 0, 0)?.and_utc();
    let minute = TimeDelta::try_minutes(1)?;
    let ninety = TimeDelta::try_minutes(90)?;
    Some([0, 3600, -7200].map(|seconds| {
      let zone = FixedOffset::east_opt(seconds)?;
      let Ok(zoned_midnight) = midnight.with_timezone(&zone);
      let Ok(zoned_noon) = noon.with_timezone(&zone);
      let observed = [zoned_midnight + minute, zoned_noon - ninety];
      let expected = [midnight + minute, noon - ninety];
      Some((zone, observed, expected))
    }))
  })();
  let same_instant = |&(zone, actual, expected): &FixedShifts| {
    actual.iter().zip(expected).all(|(value, utc)| {
      matches!((value.as_ref(), utc.as_ref()),
      (Some(shifted), Some(instant)) if shifted == instant && *shifted.offset() == zone)
    })
  };
  strict_test_support::ensure_that(
    cases,
    "signed addition and subtraction produce the same instant before and after fixing the timezone",
    |readings| {
      readings
        .as_ref()
        .is_some_and(|rows| rows.iter().all(|row| row.as_ref().is_some_and(same_instant)))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// A fixed zone with its signed shifts and the corresponding direct UTC results.
type FixedShifts = (FixedOffset, [Option<DateTime<FixedOffset>>; 2], [Option<DateTime<Utc>>; 2]);

/// The two UTC limits with a displacement placing the local date outside the public calendar.
fn buffered_endpoints() -> [Option<DateTime<FixedOffset>>; 2] {
  [(NaiveDateTime::MIN, -7200), (NaiveDateTime::MAX, 7200)].map(|(utc, seconds)| {
    let zone = FixedOffset::east_opt(seconds)?;
    let Ok(instant) = zone.resolve_utc_datetime(utc);
    Some(instant)
  })
}

/// Public date, ISO week and clock components of a buffered local reading.
type EndpointFields = (i32, [u32; 6], Weekday, (i32, u32), [u32; 4]);

/// Complete observed and expected fields and spellings after applying each offset.
type EndpointFormat = (
  Option<DateTime<FixedOffset>>,
  EndpointFields,
  &'static str,
  &'static str,
  Option<(EndpointFields, Vec<DisplayReading>)>,
);

#[test]
fn test_min_max_getters() -> Result<(), strict_test_support::PredicateFailure<Vec<EndpointFormat>>> {
  let expected = [
    (
      (-262_144, [12, 11, 31, 30, 366, 365], Weekday::Wed, (-262_143, 1), [22, 0, 0, 0]),
      "-262144-12-31T22:00:00-02:00",
      "%Y-%m-%dT%H:%M:%S%:z",
    ),
    (
      (262_143, [1, 0, 1, 0, 1, 0], Weekday::Tue, (262_143, 1), [1, 59, 59, 999_999_999]),
      "+262143-01-01T01:59:59.999999999+02:00",
      "%Y-%m-%dT%H:%M:%S%.9f%:z",
    ),
  ];
  let samples = buffered_endpoints()
    .into_iter()
    .zip(expected)
    .map(|(original, (wanted, spelling, pattern))| {
      let reading = original.map(|clock| {
        let fields = (
          clock.year(),
          [
            clock.month(),
            clock.month0(),
            clock.day(),
            clock.day0(),
            clock.ordinal(),
            clock.ordinal0(),
          ],
          clock.weekday(),
          (clock.iso_week().year(), clock.iso_week().week()),
          [clock.hour(), clock.minute(), clock.second(), clock.nanosecond()],
        );
        #[cfg(feature = "alloc")]
        let text = vec![
          DisplayReading::record(&format_args!("{clock:?}")),
          DisplayReading::record(&clock.to_rfc3339()),
          DisplayReading::record(&clock.format_with_pattern(pattern)),
        ];
        #[cfg(not(feature = "alloc"))]
        let text = vec![DisplayReading::record(&format_args!("{clock:?}"))];
        (fields, text)
      });
      (original, wanted, spelling, pattern, reading)
    })
    .collect();
  strict_test_support::ensure_that(
    samples,
    "buffered local fields and all supported formatters agree at both UTC limits",
    |rows: &Vec<EndpointFormat>| {
      rows.iter().all(|&(_, calendar_fields, spelling, _, ref reading)| {
        reading
          .as_ref()
          .is_some_and(|&(fields, ref forms)| fields == calendar_fields && forms.iter().all(|text| text.matches(spelling)))
      })
    },
  )
  .map(drop)
}

/// Results of changing one civil field of a timezone-aware calendar endpoint.
#[derive(Debug)]
struct EndpointEdits {
  /// Original instant with its fixed offset.
  original: DateTime<FixedOffset>,
  /// Calendar year replaced with a representable interior year.
  interior: Option<DateTime<FixedOffset>>,
  /// Each setter invoked with its existing value.
  identity: [Option<DateTime<FixedOffset>>; 11],
  /// Replacements which would put UTC outside the supported interval.
  outside:  [Option<DateTime<FixedOffset>>; 7],
  /// A one-hour movement back into the range and the independent duration shift.
  hour:     [Option<DateTime<FixedOffset>>; 2],
}

impl EndpointEdits {
  /// Interior and identity replacements keep their offsets, and every outward replacement fails.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps identity, in-range and out-of-range setter verdicts together for each retained boundary observation"
  )]
  fn agrees(&self) -> bool {
    let Some(interior) = self.interior else { return false };
    let components = |date: DateTime<FixedOffset>| (date.month(), date.day(), date.time(), *date.offset());
    interior.year() == 2020
      && components(interior) == components(self.original)
      && self
        .identity
        .iter()
        .all(|date| date.is_some_and(|unchanged| unchanged == self.original && unchanged.offset() == self.original.offset()))
      && self.outside.iter().all(Option::is_none)
      && matches!(self.hour, [Some(changed), Some(shifted)] if changed == shifted && changed.offset() == self.original.offset())
  }
}

#[test]
fn test_min_max_setters() -> crate::PredicateTest<[Option<EndpointEdits>; 2]> {
  let observations = buffered_endpoints().map(|sample| {
    sample.map(|clock| {
      let (hour, shift) = if clock.offset().local_minus_utc() < 0 {
        (23, 1)
      } else {
        (0, -1)
      };
      EndpointEdits {
        original: clock,
        interior: clock.with_year(2020),
        identity: [
          clock.with_year(clock.year()),
          clock.with_month(clock.month()),
          clock.with_month0(clock.month0()),
          clock.with_day(clock.day()),
          clock.with_day0(clock.day0()),
          clock.with_ordinal(clock.ordinal()),
          clock.with_ordinal0(clock.ordinal0()),
          clock.with_hour(clock.hour()),
          clock.with_minute(clock.minute()),
          clock.with_second(clock.second()),
          clock.with_nanosecond(clock.nanosecond()),
        ],
        outside:  [
          clock.with_month(3),
          clock.with_month0(3),
          clock.with_day(15),
          clock.with_day0(15),
          clock.with_ordinal(200),
          clock.with_ordinal0(200),
          clock.with_hour(5),
        ],
        hour:     [
          clock.with_hour(hour),
          TimeDelta::try_hours(shift).and_then(|delta| clock.checked_add_signed(delta)),
        ],
      }
    })
  });
  strict_test_support::ensure_that(
    observations,
    "endpoint setters retain the stored offset and reject unrepresentable UTC results",
    |samples| samples.iter().all(|sample| sample.as_ref().is_some_and(EndpointEdits::agrees)),
  )
  .map(drop)
  .map_err(Box::new)
}

/// A fixed offset, original UTC endpoint, observed calendar shifts, and their expected UTC
/// coordinates.
type CalendarShifts = (
  FixedOffset,
  NaiveDateTime,
  [Option<DateTime<FixedOffset>>; 8],
  [Option<NaiveDateTime>; 8],
);

#[test]
fn calendar_shifts_preserve_the_offset_at_utc_limits() -> crate::PredicateTest<[Option<CalendarShifts>; 2]> {
  let observations = [(NaiveDateTime::MIN, -7_200), (NaiveDateTime::MAX, 7_200)].map(|(endpoint, seconds)| {
    let zone = FixedOffset::east_opt(seconds)?;
    let Ok(instant) = zone.resolve_utc_datetime(endpoint);
    let origin = endpoint.date();
    let expected = [
      Some(origin),
      Some(origin),
      origin + Days::new(1),
      origin - Days::new(1),
      Some(origin),
      Some(origin),
      origin + Months::new(1),
      origin - Months::new(1),
    ]
    .map(|day| day.map(|calendar_day| calendar_day.and_time(endpoint.time())));
    let observed = [
      instant.checked_add_days(Days::new(0)),
      instant.checked_sub_days(Days::new(0)),
      instant.checked_add_days(Days::new(1)),
      instant.checked_sub_days(Days::new(1)),
      instant.checked_add_months(Months::new(0)),
      instant.checked_sub_months(Months::new(0)),
      instant.checked_add_months(Months::new(1)),
      instant.checked_sub_months(Months::new(1)),
    ];
    Some((zone, endpoint, observed, expected))
  });
  let matches_bounds = |&(ref zone, endpoint, ref observed, ref expected): &CalendarShifts| {
    let at_minimum = endpoint == NaiveDateTime::MIN;
    let representable = [true, true, at_minimum, !at_minimum, true, true, at_minimum, !at_minimum];
    observed.iter().zip(expected).zip(representable).all(|((actual, utc), fits)| {
      actual.is_some() == fits && actual.as_ref().map(|instant| (instant.naive_utc(), instant.offset())) == utc.map(|naive| (naive, zone))
    })
  };
  strict_test_support::ensure_that(
    observations,
    "UTC endpoints retain their fixed offset for representable calendar shifts",
    |cases| cases.iter().all(|case| case.as_ref().is_some_and(matches_bounds)),
  )
  .map(drop)
  .map_err(Box::new)
}

/// UTC endpoint and both public local calendar projections.
type EndpointReading = (DateTime<FixedOffset>, Option<NaiveDateTime>, Option<NaiveDate>);

/// A stored UTC value and both directions of a fixed displacement in a different timezone.
type ShiftedInstant = (DateTime<FixedOffset>, [Option<DateTime<FixedOffset>>; 2]);

#[test]
fn fixed_displacements_shift_utc_and_preserve_the_stored_offset() -> crate::PredicateTest<Option<[ShiftedInstant; 3]>> {
  let samples = FixedOffset::west_opt(18_000)
    .zip(FixedOffset::east_opt(3600))
    .map(|(zone, hour)| {
      [NaiveDateTime::MIN, DateTime::UNIX_EPOCH.naive_utc(), NaiveDateTime::MAX].map(|utc| {
        let Ok(instant) = zone.resolve_utc_datetime(utc);
        (instant, [instant + hour, instant - hour])
      })
    });
  let correct_shift = |&(original, results): &ShiftedInstant| {
    let utc = original.naive_utc();
    results.iter().zip([3600, -3600]).all(|(result, seconds)| {
      result.as_ref().map_or_else(
        || (utc == NaiveDateTime::MIN && seconds < 0) || (utc == NaiveDateTime::MAX && seconds > 0),
        |shifted| shifted.naive_utc().signed_duration_since(utc).num_seconds() == seconds && shifted.offset() == original.offset(),
      )
    })
  };
  strict_test_support::ensure_that(
    samples,
    "offset arithmetic moves the UTC instant without changing its stored timezone offset",
    |readings| readings.as_ref().is_some_and(|cases| cases.iter().all(correct_shift)),
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn local_projections_check_both_calendar_boundaries() -> crate::PredicateTest<[Option<[EndpointReading; 2]>; 2]> {
  let readings = [-7200, 7200].map(|seconds| {
    let zone = FixedOffset::east_opt(seconds)?;
    Some([NaiveDateTime::MIN, NaiveDateTime::MAX].map(|utc| {
      let Ok(instant) = zone.resolve_utc_datetime(utc);
      (instant, instant.naive_local(), instant.date_naive())
    }))
  });
  let has_public_projection = |&(ref instant, wall, date): &EndpointReading| {
    let utc = instant.naive_utc();
    let fits = (utc == NaiveDateTime::MIN) == (instant.offset().local_minus_utc() > 0);
    wall.is_some() == fits
      && date == wall.map(NaiveDateTime::date)
      && wall.is_none_or(|local| local.checked_sub_offset(*instant.offset()) == Some(utc))
  };
  strict_test_support::ensure_that(
    readings,
    "only wall times within the public calendar have a datetime and a date",
    |samples| {
      samples
        .iter()
        .all(|sample| sample.as_ref().is_some_and(|ends| ends.iter().all(has_public_projection)))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Seasonal offset comparisons across the year, retaining the first lookup failure.
#[cfg(feature = "clock")]
type LocalYearSteps = Result<Option<Vec<[LocalSteps; 2]>>, crate::LocalOffsetError>;

#[test]
#[cfg(feature = "clock")]
fn consecutive_local_days_resolve_both_seasonal_offsets() -> crate::PredicateTest<LocalYearSteps> {
  let readings = NaiveDate::from_ymd_opt(2022, 1, 1)
    .and_then(|day| day.and_hms_opt(0, 0, 0))
    .map(|start| Local.resolve_utc_datetime(start))
    .transpose()
    .map(|initial| {
      let origin = initial?;
      let day = TimeDelta::try_days(1)?;
      let mut later = Some(origin);
      let mut earlier = Some(origin);
      let mut results = Vec::new();
      for count in 1..=365 {
        let total = TimeDelta::try_days(count)?;
        later = later.and_then(|instant| instant + day);
        earlier = earlier.and_then(|instant| instant - day);
        results.push([(later, origin + total), (earlier, origin - total)]);
      }
      Some(results)
    });
  strict_test_support::ensure_that(
    readings,
    "each of 365 elapsed-day shifts agrees with the direct UTC span and its local offset",
    |sample| {
      let Ok(Some(ref rows)) = *sample else { return false };
      rows.len() == 365 && rows.iter().flatten().all(|&(step, direct)| {
        matches!((step.as_ref(), direct.as_ref()), (Some(actual), Some(expected)) if actual == expected && actual.offset() == expected.offset())
      })
    },
  )
  .map(drop).map_err(Box::new)
}

/// A local sample reached by daily steps and by one elapsed duration.
#[cfg(feature = "clock")]
type LocalSteps = (Option<DateTime<Local>>, Option<DateTime<Local>>);

/// Checked shifts from the start, including overflows on either side of the calendar.
type DurationShifts = [Option<DateTime<Utc>>; 7];

#[test]
fn standard_durations_report_overflow_and_resolve_the_result() -> crate::PredicateTest<Option<DurationShifts>> {
  use core::time::Duration;
  let start = Utc.with_ymd_and_hms(2023, 8, 29, 11, 34, 12).single();
  let hour = Duration::from_secs(3600);
  let observations = start.map(|sample| {
    [
      sample + Duration::ZERO,
      sample + hour,
      sample - hour,
      sample + Duration::MAX,
      sample - Duration::MAX,
      DateTime::<Utc>::MAX_UTC + Duration::from_nanos(1),
      DateTime::<Utc>::MIN_UTC - Duration::from_nanos(1),
    ]
  });
  let expected = [
    start,
    Utc.with_ymd_and_hms(2023, 8, 29, 12, 34, 12).single(),
    Utc.with_ymd_and_hms(2023, 8, 29, 10, 34, 12).single(),
    None,
    None,
    None,
    None,
  ];
  strict_test_support::ensure_that(
    observations,
    "standard durations preserve zero, shift one hour and return absence on both range failures",
    |actual| *actual == Some(expected),
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
#[cfg(feature = "clock")]
fn test_datetime_local_from_preserves_offset() -> crate::PredicateTest<Option<LocalLookup>> {
  let sample = NaiveDate::from_ymd_opt(2023, 1, 1)
    .and_then(|day| day.and_hms_opt(0, 0, 0))
    .map(|utc| Local.resolve_utc_datetime(utc));
  strict_test_support::ensure_that(
    sample,
    "fixing the system timezone retains the observed instant and offset",
    |lookup| {
      lookup.as_ref().is_some_and(|reading| {
        reading.as_ref().is_ok_and(|local| {
          let fixed = DateTime::<FixedOffset>::from(*local);
          fixed == *local && fixed.offset() == local.offset() && local.fixed_offset().offset() == fixed.offset()
        })
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_fixed_offset() -> crate::PredicateTest<Option<[DateTime<FixedOffset>; 3]>> {
  let readings = (|| {
    let wall = NaiveDate::from_ymd_opt(2023, 1, 1)?.and_hms_opt(0, 0, 0)?;
    let zero = Utc.fix().resolve_local_datetime(wall).single()?;
    let east = FixedOffset::east_opt(3_600)?.resolve_local_datetime(wall).single()?;
    Some([wall.and_utc().fixed_offset(), zero, east])
  })();
  strict_test_support::ensure_that(
    readings,
    "fixing a UTC or already fixed instant preserves time and the numeric offset",
    |sample| {
      sample.is_some_and(|[utc, zero, east]| {
        utc == zero && utc.offset() == zero.offset() && east.fixed_offset() == east && east.fixed_offset().offset() == east.offset()
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_datetime_to_utc() -> crate::PredicateTest<Option<DateTime<FixedOffset>>> {
  let sample = FixedOffset::east_opt(3_600).and_then(|zone| zone.with_ymd_and_hms(2020, 2, 22, 23, 24, 25).single());
  strict_test_support::ensure_that(
    sample,
    "conversion to UTC preserves the instant and uses the zero offset",
    |reading| reading.is_some_and(|instant| instant.to_utc() == instant && instant.to_utc().offset() == &Utc),
  )
  .map(drop)
  .map_err(Box::new)
}

/// Month shifts paired with their independently constructed UTC calendar dates.
type MonthShift = Option<(Option<DateTime<Utc>>, DateTime<Utc>)>;

#[test]
fn test_add_sub_months() -> crate::PredicateTest<[MonthShift; 6]> {
  let at = |(year, month, day)| Utc.with_ymd_and_hms(year, month, day, 23, 58, 0).single();
  let cases = [
    ((2018, 9, 5), 15_i32, (2019, 12, 5)),
    ((2020, 1, 31), 1, (2020, 2, 29)),
    ((2020, 1, 31), 2, (2020, 3, 31)),
    ((2018, 9, 5), -15, (2017, 6, 5)),
    ((2020, 3, 31), -1, (2020, 2, 29)),
    ((2020, 3, 31), -2, (2020, 1, 31)),
  ]
  .map(|(source, count, expected)| {
    let origin = at(source)?;
    let months = Months::new(count.unsigned_abs());
    Some((if count < 0 { origin - months } else { origin + months }, at(expected)?))
  });
  strict_test_support::ensure_that(
    cases,
    "month arithmetic crosses years and clamps the day to leap February",
    |samples| {
      samples
        .iter()
        .all(|sample| matches!(sample, Some((Some(shifted), expected)) if shifted == expected))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Construction of one instant in UTC and in a fixed offset.
type EquivalentTimes = (DateTime<Utc>, DateTime<FixedOffset>);

#[test]
fn test_auto_conversion() -> crate::PredicateTest<Option<EquivalentTimes>> {
  let utc = Utc.with_ymd_and_hms(2018, 9, 5, 23, 58, 0).single();
  let fixed = FixedOffset::west_opt(18_000).and_then(|zone| zone.with_ymd_and_hms(2018, 9, 5, 18, 58, 0).single());
  strict_test_support::ensure_that(
    utc.zip(fixed),
    "the From conversion accounts for the five-hour displacement",
    |readings| readings.is_some_and(|(expected, local)| DateTime::<Utc>::from(local) == expected),
  )
  .map(drop)
  .map_err(Box::new)
}

/// A system-local reading reconstructed from both UTC and local components.
#[cfg(feature = "clock")]
type LocalComponents = Result<(DateTime<Local>, Option<DateTime<Local>>, DateTime<Local>), crate::ClockError>;

#[test]
#[cfg(feature = "clock")]
fn component_constructors_preserve_the_existing_offset() -> Result<(), strict_test_support::PredicateFailure<LocalComponents>> {
  let readings = Local::try_now().map(|sample| {
    let offset = *sample.offset();
    let local = sample
      .naive_local()
      .and_then(|wall| DateTime::<Local>::from_naive_local_and_offset(wall, offset));
    (
      sample,
      local,
      DateTime::<Local>::from_naive_utc_and_offset(sample.naive_utc(), offset),
    )
  });
  strict_test_support::ensure_that(readings, "both component constructors restore the instant and offset", |read| {
    read.as_ref().is_ok_and(|&(sample, local, utc)| {
      local
        .as_ref()
        .is_some_and(|instant| *instant == sample && instant.offset() == sample.offset())
        && utc == sample
        && utc.offset() == sample.offset()
    })
  })
  .map(drop)
}

/// Localized formatter output and the independently expected decimal spelling.
#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
type LocaleSpelling = (DisplayReading, &'static str);

#[test]
#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
fn locale_decimal_point() -> crate::PredicateTest<Option<Vec<LocaleSpelling>>> {
  use crate::Locale::ar_SY;
  use crate::Locale::nl_NL;
  let sample = zoned_reading(&Utc, (2018, 9, 5), (18, 58, 0, 123_456_780))
    .single()
    .map(|instant| {
      [
        (nl_NL, "%T%.f", "18:58:00,123456780"),
        (nl_NL, "%T%.3f", "18:58:00,123"),
        (nl_NL, "%T%.6f", "18:58:00,123456"),
        (nl_NL, "%T%.9f", "18:58:00,123456780"),
        (ar_SY, "%T%.f", "18:58:00.123456780"),
        (ar_SY, "%T%.3f", "18:58:00.123"),
        (ar_SY, "%T%.6f", "18:58:00.123456"),
        (ar_SY, "%T%.9f", "18:58:00.123456780"),
      ]
      .into_iter()
      .map(|(locale, pattern, expected)| (DisplayReading::record(&instant.format_localized(pattern, locale)), expected))
      .collect::<Vec<_>>()
    });
  strict_test_support::ensure_that(sample, "localized decimal marks at every requested precision", |rows| {
    rows
      .as_ref()
      .is_some_and(|readings| readings.iter().all(|&(ref actual, expected)| actual.matches(expected)))
  })
  .map(drop)
  .map_err(Box::new)
}

/// This is an extended test for <https://github.com/chronotope/chrono/issues/1289>.
#[test]
fn nanosecond_counts_round_trip_across_integer_boundaries() -> crate::ComparisonTest<[Option<i64>; 19]> {
  const BILLION: i64 = 1_000_000_000;

  let counts = [
    i64::MIN,
    i64::MIN + 1,
    i64::MIN + 2,
    i64::MIN + BILLION - 1,
    i64::MIN + BILLION,
    i64::MIN + BILLION + 1,
    -BILLION - 1,
    -BILLION,
    -BILLION + 1,
    0,
    BILLION - 1,
    BILLION,
    BILLION + 1,
    i64::MAX - BILLION - 1,
    i64::MAX - BILLION,
    i64::MAX - BILLION + 1,
    i64::MAX - 2,
    i64::MAX - 1,
    i64::MAX,
  ];
  let actual = counts.map(|nanos| {
    let Ok(instant) = Utc.timestamp_nanos(nanos);
    instant.timestamp_nanos_opt()
  });
  strict_test_support::ensure_eq(
    actual,
    counts.map(Some),
    "signed nanoseconds round trip around the epoch and both limits",
  )
  .map(drop)
  .map_err(Box::new)
}
