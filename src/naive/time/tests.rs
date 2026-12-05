use core::ops::Neg;

use super::NaiveTime;
use crate::FixedOffset;
use crate::TextFailure;
use crate::TimeDelta;
use crate::Timelike as _;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::ArchiveFailure;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::check_archives;
use crate::text_round_trips;

/// A civil hour, minute, second and fractional part in the unit of its constructor.
type ClockFields = (u32, u32, u32, u32);

/// Construct a millisecond reading, including the extra second at the end of a minute.
fn at_millis((hour, minute, second, millis): ClockFields) -> Option<NaiveTime> {
  NaiveTime::from_hms_milli_opt(hour, minute, second, millis)
}

/// Read the four public fields, including a leap fraction displaced by an offset.
fn clock_fields(clock: NaiveTime) -> ClockFields {
  (clock.hour(), clock.minute(), clock.second(), clock.nanosecond())
}

#[cfg(feature = "arbitrary")]
#[test]
fn arbitrary_time_can_generate_an_ordinary_or_leap_second() -> crate::ComparisonTest<[arbitrary::Result<NaiveTime>; 2]> {
  use arbitrary::Arbitrary as _;
  use arbitrary::Unstructured;

  // The two minute bytes select midnight. The next byte selects the second. With no
  // remaining bytes, Arbitrary chooses zero for the fractional part of that second.
  let entropy: [&[u8]; 2] = [&[], &[0, 0, 60]];
  let states = entropy.map(|bytes| NaiveTime::arbitrary(&mut Unstructured::new(bytes)));
  let leap = NaiveTime::from_hms_nano_opt(0, 0, 59, 1_000_000_000).ok_or(arbitrary::Error::IncorrectFormat);
  strict_test_support::ensure_eq(
    states,
    [Ok(NaiveTime::MIN), leap],
    "arbitrary leap seconds use the extra nanosecond range",
  )
  .map(drop)
  .map_err(Box::new)
}

/// Fraction input and both the unit-specific and independent nanosecond constructors.
type FractionReading = ((u32, u32), Option<u32>, Option<NaiveTime>, Option<NaiveTime>);

/// Check the ordinary, leap and invalid fractions through the chosen public constructor.
fn check_fractions(
  construct: impl Fn(u32, u32, u32, u32) -> Option<NaiveTime>,
  cases: impl IntoIterator<Item = (u32, u32, Option<u32>)>,
) -> Result<Vec<FractionReading>, strict_test_support::PredicateFailure<Vec<FractionReading>>> {
  let readings = cases
    .into_iter()
    .map(|(second, fraction, nanos)| {
      let actual = construct(3, 5, second, fraction);
      let reference = nanos.and_then(|fractional| NaiveTime::from_hms_nano_opt(3, 5, second, fractional));
      ((second, fraction), nanos, actual, reference)
    })
    .collect();
  strict_test_support::ensure_that(
    readings,
    "subsecond units convert exactly and reject fractions outside the leap range",
    |rows: &Vec<FractionReading>| {
      rows.iter().all(|&((second, _), nanos, actual, reference)| {
        actual == reference && actual.map(clock_fields) == nanos.map(|fraction| (3, 5, second, fraction))
      })
    },
  )
}

/// Unit-specific fractional input and the reference nanoseconds, or an out-of-range value.
type FractionCase = (u32, u32, Option<u32>);

/// The shared ordinary and leap boundaries in milliseconds and microseconds, respectively.
const FRACTION_LIMITS: [[FractionCase; 2]; 6] = [
  [(7, 0, Some(0)), (7, 0, Some(0))],
  [(59, 1_999, Some(1_999_000_000)), (59, 1_999_999, Some(1_999_999_000))],
  [(7, 1_000, None), (7, 1_000_000, None)],
  [(59, 2_000, None), (59, 2_000_000, None)],
  [(59, 5_000, None), (59, 5_000_000, None)],
  [(59, u32::MAX, None), (59, u32::MAX, None)],
];

#[test]
fn test_time_from_hms_milli() -> Result<(), strict_test_support::PredicateFailure<Vec<FractionReading>>> {
  let cases = FRACTION_LIMITS
    .map(|[millis, _]| millis)
    .into_iter()
    .chain([(7, 777, Some(777_000_000))]);
  check_fractions(NaiveTime::from_hms_milli_opt, cases).map(drop)
}

#[test]
fn test_time_from_hms_micro() -> Result<(), strict_test_support::PredicateFailure<Vec<FractionReading>>> {
  let cases = FRACTION_LIMITS
    .map(|[_, micros]| micros)
    .into_iter()
    .chain([(7, 333, Some(333_000)), (7, 777_777, Some(777_777_000))]);
  check_fractions(NaiveTime::from_hms_micro_opt, cases).map(drop)
}

/// A replacement's expected public fields and the native setter result.
type Replacement = (Option<ClockFields>, Option<NaiveTime>);

/// The original clock and the expected and observed results of its component replacements.
type ClockReplacements = (Option<NaiveTime>, Vec<Replacement>);

#[test]
fn test_time_hms() -> crate::PredicateTest<Vec<ClockReplacements>> {
  let samples = [((3, 5, 7, 0), 0), ((23, 59, 59, 1300), 1_300_000_000)].map(|(components, fraction)| {
    let original = at_millis(components);
    let (hour, minute, second, _) = components;
    let mut replacements = vec![(Some((hour, minute, second, fraction)), original)];
    for next in [0, 23, 24, u32::MAX] {
      replacements.push((
        (next < 24).then_some((next, minute, second, fraction)),
        original.and_then(|clock| clock.with_hour(next)),
      ));
    }
    for next in [0, 59, 60, u32::MAX] {
      replacements.push((
        (next < 60).then_some((hour, next, second, fraction)),
        original.and_then(|clock| clock.with_minute(next)),
      ));
      replacements.push((
        (next < 60).then_some((hour, minute, next, fraction)),
        original.and_then(|clock| clock.with_second(next)),
      ));
    }
    (original, replacements)
  });
  strict_test_support::ensure_that(
    Vec::from(samples),
    "clock setters change one field and retain even a displaced leap fraction",
    |rows| {
      rows.iter().all(|&(original, ref replacements)| {
        original.is_some()
          && replacements
            .iter()
            .all(|&(expected, actual)| actual.map(clock_fields) == expected)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Inputs and results for the wrapped sum and day carry reported by a signed clock shift.
#[derive(Debug)]
struct ClockShift {
  /// Time before the operation.
  original:    Option<NaiveTime>,
  /// The signed displacement.
  span:        Option<TimeDelta>,
  /// Independent expected clock and carry, in seconds.
  expected:    Option<(NaiveTime, i64)>,
  /// Addition of the span and subtraction of its negation.
  operators:   [Option<NaiveTime>; 2],
  /// Result of the explicitly overflowing operation.
  overflowing: Option<(NaiveTime, i64)>,
}

/// Check signed addition and carry against independent expected readings.
fn check_shifts(
  samples: impl IntoIterator<Item = (ClockFields, Option<TimeDelta>, ClockFields, i64)>,
) -> Result<Vec<ClockShift>, strict_test_support::PredicateFailure<Vec<ClockShift>>> {
  use core::ops::Add;
  use core::ops::Sub;
  /// An operator that shifts a clock without reporting its carry.
  type ClockOperation = fn(NaiveTime, TimeDelta) -> NaiveTime;
  let [add, subtract]: [ClockOperation; 2] = [Add::add, Sub::sub];
  let readings = samples
    .into_iter()
    .map(|(start, span, end, carry)| {
      let original = at_millis(start);
      let operands = original.zip(span);
      ClockShift {
        original,
        span,
        expected: at_millis(end).map(|clock| (clock, carry)),
        operators: [(add, span), (subtract, span.map(Neg::neg))]
          .map(|(apply, operand)| original.zip(operand).map(|(clock, displacement)| apply(clock, displacement))),
        overflowing: operands.map(|(clock, delta)| clock.overflowing_add_signed(delta)),
      }
    })
    .collect();
  strict_test_support::ensure_that(
    readings,
    "adding a span yields the expected wrapped time and signed day carry",
    |cases: &Vec<ClockShift>| {
      cases.iter().all(|reading| {
        reading.original.is_some()
          && reading.span.is_some()
          && reading.expected.is_some()
          && reading.overflowing == reading.expected
          && reading.operators == [reading.expected.map(|(clock, _)| clock); 2]
      })
    },
  )
}

#[test]
fn test_time_add() -> Result<(), strict_test_support::PredicateFailure<Vec<ClockShift>>> {
  let regular = (3, 5, 59, 900);
  let leap = (3, 5, 59, 1300);
  let midnight = (0, 0, 0, 0);
  check_shifts([
    (regular, Some(TimeDelta::zero()), regular, 0),
    (regular, TimeDelta::try_milliseconds(100), (3, 6, 0, 0), 0),
    (leap, TimeDelta::try_milliseconds(-1800), (3, 5, 58, 500), 0),
    (leap, TimeDelta::try_milliseconds(-800), (3, 5, 59, 500), 0),
    (leap, TimeDelta::try_milliseconds(-100), (3, 5, 59, 1200), 0),
    (leap, TimeDelta::try_milliseconds(100), (3, 5, 59, 1400), 0),
    (leap, TimeDelta::try_milliseconds(800), (3, 6, 0, 100), 0),
    (leap, TimeDelta::try_milliseconds(1800), (3, 6, 1, 100), 0),
    (regular, TimeDelta::try_seconds(86_399), (3, 5, 58, 900), 86_400),
    (regular, TimeDelta::try_seconds(-86_399), (3, 6, 0, 900), -86_400),
    (regular, TimeDelta::try_days(12_345), regular, 1_066_608_000),
    (leap, TimeDelta::try_days(1), (3, 5, 59, 300), 86_400),
    (leap, TimeDelta::try_days(-1), (3, 6, 0, 300), -86_400),
    (midnight, TimeDelta::try_milliseconds(-990), (23, 59, 59, 10), -86_400),
    (midnight, TimeDelta::try_milliseconds(-9990), (23, 59, 50, 10), -86_400),
  ])
  .map(drop)
}

#[test]
fn test_time_overflowing_add() -> Result<(), strict_test_support::PredicateFailure<Vec<ClockShift>>> {
  let regular = (3, 4, 5, 678);
  let leap = (3, 4, 59, 1678);
  check_shifts([
    (regular, TimeDelta::try_hours(11), (14, 4, 5, 678), 0),
    (regular, TimeDelta::try_hours(23), (2, 4, 5, 678), 86_400),
    (regular, TimeDelta::try_hours(-7), (20, 4, 5, 678), -86_400),
    (leap, TimeDelta::try_days(1), (3, 4, 59, 678), 86_400),
    (leap, TimeDelta::try_days(-1), (3, 5, 0, 678), -86_400),
  ])
  .map(drop)
}

#[test]
fn assignment_wraps_in_both_directions() -> crate::PredicateTest<Option<[NaiveTime; 4]>> {
  let readings = at_millis((12, 12, 12, 0)).zip(TimeDelta::try_hours(10)).map(|(start, span)| {
    let mut later = start;
    let mut earlier = start;
    later += span;
    earlier -= span;
    let first_forward = later;
    let first_backward = earlier;
    later += span;
    earlier -= span;
    [first_forward, later, first_backward, earlier]
  });
  strict_test_support::ensure_that(
    readings,
    "successive ten-hour assignments pass midnight in both directions",
    |clocks| clocks.is_some_and(|actual| actual.map(clock_fields) == [22, 8, 2, 16].map(|hour| (hour, 12, 12, 0))),
  )
  .map(drop)
  .map_err(Box::new)
}

/// Signed differences in both directions, with their source times and expected span.
type Differences = Vec<(Option<NaiveTime>, Option<NaiveTime>, Option<TimeDelta>, [Option<TimeDelta>; 2])>;

#[test]
fn test_time_sub() -> Result<(), strict_test_support::PredicateFailure<Differences>> {
  use strict_test_support::ensure_that;
  let time = |(hour, minute, second, millis)| NaiveTime::from_hms_milli_opt(hour, minute, second, millis);
  let cases = [
    ((3, 5, 7, 900), (3, 5, 7, 900), 0),
    ((3, 5, 7, 900), (3, 5, 7, 600), 300),
    ((3, 5, 7, 200), (2, 4, 6, 200), 3_661_000),
    ((3, 5, 7, 200), (2, 4, 6, 300), 3_660_900),
    ((3, 6, 0, 200), (3, 5, 59, 1_800), 400),
    ((3, 5, 7, 200), (3, 5, 6, 800), 400),
  ]
  .map(|(left, right, millis)| {
    let later = time(left);
    let earlier = time(right);
    let results = [
      later.zip(earlier).map(|(end, start)| end.signed_duration_since(start)),
      earlier.zip(later).map(|(start, end)| start.signed_duration_since(end)),
    ];
    (later, earlier, TimeDelta::try_milliseconds(millis), results)
  });
  ensure_that(
    Vec::from(cases),
    "civil time differences and leap-second antisymmetry",
    |rows: &Differences| {
      rows.iter().all(|&(later, earlier, expected, actual)| {
        later.is_some()
          && earlier.is_some()
          && expected.is_some()
          && actual == [expected, expected.map(Neg::neg)]
          && later
            .zip(earlier)
            .zip(expected)
            .is_some_and(|((end, start), span)| end.nanosecond() >= 1_000_000_000 || start + span == end)
      })
    },
  )
  .map(drop)
}

#[test]
fn test_core_duration_ops() -> crate::ComparisonTest<[Option<NaiveTime>; 9]> {
  use core::time::Duration;

  let ordinary = NaiveTime::from_hms_opt(11, 34, 23);
  let leap = NaiveTime::from_hms_nano_opt(23, 59, 59, 1_500_000_000);
  let later = ordinary.map(|mut time| {
    time += Duration::from_secs(3600);
    time
  });
  let earlier = later.map(|mut time| {
    time -= Duration::from_secs(7200);
    time
  });
  let two_days = Duration::from_hours(48);
  let observed = [
    ordinary.map(|time| time + Duration::ZERO),
    later,
    earlier,
    leap.map(|time| time + two_days),
    leap.map(|time| time - two_days),
    ordinary.map(|time| time + Duration::MAX),
    ordinary.map(|time| time - Duration::MAX),
    leap.map(|time| time + Duration::MAX),
    leap.map(|time| time - Duration::MAX),
  ];
  let expected = [
    ordinary,
    NaiveTime::from_hms_opt(12, 34, 23),
    NaiveTime::from_hms_opt(10, 34, 23),
    NaiveTime::from_hms_milli_opt(23, 59, 59, 500),
    NaiveTime::from_hms_milli_opt(0, 0, 0, 500),
    NaiveTime::from_hms_nano_opt(18, 34, 38, 999_999_999),
    NaiveTime::from_hms_nano_opt(4, 34, 7, 1),
    NaiveTime::from_hms_nano_opt(7, 0, 15, 499_999_999),
    NaiveTime::from_hms_nano_opt(16, 59, 44, 500_000_001),
  ];
  strict_test_support::ensure_eq(
    observed,
    expected,
    "standard durations wrap within a day and cross the leap second exactly once",
  )
  .map(drop)
  .map_err(Box::new)
}

/// Clock, expected spelling, normal output, and output with a width specifier.
type ClockText = (Option<NaiveTime>, &'static str, Option<String>, Option<String>);

#[test]
fn test_time_fmt() -> crate::PredicateTest<Vec<ClockText>> {
  let samples = [
    (at_millis((23, 59, 59, 999)), "23:59:59.999"),
    (at_millis((23, 59, 59, 1000)), "23:59:60"),
    (at_millis((23, 59, 59, 1001)), "23:59:60.001"),
    (NaiveTime::from_hms_micro_opt(0, 0, 0, 43_210), "00:00:00.043210"),
    (NaiveTime::from_hms_nano_opt(0, 0, 0, 6_543_210), "00:00:00.006543210"),
    (at_millis((3, 5, 7, 9)), "03:05:07.009"),
  ]
  .map(|(clock, expected)| {
    (
      clock,
      expected,
      clock.map(|time| time.to_string()),
      clock.map(|time| format!("{time:30}")),
    )
  });
  strict_test_support::ensure_that(
    Vec::from(samples),
    "Display retains fractional precision and ignores the width specifier",
    |rows| {
      rows
        .iter()
        .all(|&(clock, expected, ref ordinary, ref width)| clock.is_some() && ordinary.as_deref() == Some(expected) && ordinary == width)
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_time_from_str() -> Result<(), TextFailure<NaiveTime>> {
  let valid = [
    "0:0:0", "0:0:0.0000000", "0:0:0.0000003", " 4 : 3 : 2.1 ", " 09:08:07 ", " 09:08 ", " 9:8:07 ", "01:02:03", "4:3:2.1", "9:8:7",
    "09:8:7", "9:08:7", "9:8:07", "09:08:7", "09:8:07", "09:08:7", "9:08:07", "09:08:07", "9:8:07.123", "9:08:7.123", "09:8:7.123",
    "09:08:7.123", "9:08:07.123", "09:8:07.123", "09:08:07.123", "09:08:07.123", "09:08:07.1234", "09:08:07.12345", "09:08:07.123456",
    "09:08:07.1234567", "09:08:07.12345678", "09:08:07.123456789", "09:08:07.1234567891", "09:08:07.12345678912", "23:59:60.373929310237",
  ];
  let invalid = [
    "",                  // empty
    "x",                 // invalid
    "15",                // missing data
    "15:8:",             // trailing colon
    "15:8:x",            // invalid data
    "15:8:9x",           // invalid data
    "23:59:61",          // invalid second (out of bounds)
    "23:54:35 GMT",      // invalid (timezone non-sensical for NaiveTime)
    "23:54:35 +0000",    // invalid (timezone non-sensical for NaiveTime)
    "1441497364.649",    // valid datetime, not a NaiveTime
    "+1441497364.649",   // valid datetime, not a NaiveTime
    "+1441497364",       // valid datetime, not a NaiveTime
    "001:02:03",         // invalid hour
    "01:002:03",         // invalid minute
    "01:02:003",         // invalid second
    "12:34:56.x",        // invalid fraction
    "12:34:56. 0",       // invalid fraction format
    "09:08:00000000007", // invalid second / invalid fraction format
  ];
  text_round_trips::<NaiveTime>(&valid, &invalid).map(drop)
}

/// Input and format, expected clock fields, and the parser's full return value.
type ParsedClock = (&'static str, &'static str, Option<ClockFields>, crate::ParseResult<NaiveTime>);

#[test]
fn test_time_parse_from_str() -> crate::PredicateTest<Vec<ParsedClock>> {
  let morning = Some((12, 59, 0, 0));
  let samples = [
    ("2014-5-7T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z", Some((12, 34, 56, 0))),
    ("PM 12:59", "%P %H:%M", morning),
    ("12:59 \n\t PM", "%H:%M \n\t %P", morning),
    ("\t\t12:59\tPM\t", "\t\t%H:%M\t%P\t", morning),
    ("\t\t1259\t\tPM\t", "\t\t%H%M\t\t%P\t", morning),
    ("12:59 PM", "%H:%M\t%P", morning),
    ("\t\t12:59 PM\t", "\t\t%H:%M\t%P\t", morning),
    ("12:59  PM", "%H:%M %P", morning),
    ("12:3456", "%H:%M:%S", None),
  ]
  .map(|(input, pattern, expected)| (input, pattern, expected, NaiveTime::parse_from_str(input, pattern)));
  strict_test_support::ensure_that(
    Vec::from(samples),
    "parse clock fields with whitespace and meridiems while ignoring date and offset",
    |rows| {
      rows
        .iter()
        .all(|&(_, _, expected, result)| result.ok().map(clock_fields) == expected)
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Offset, expected clock and day carry in each direction, and both native operators.
type OffsetShift = (
  Option<NaiveTime>,
  Option<FixedOffset>,
  [Option<(NaiveTime, i32)>; 2],
  Option<([(NaiveTime, i32); 2], [NaiveTime; 2])>,
);

#[test]
fn test_overflowing_offset() -> Result<(), strict_test_support::PredicateFailure<Vec<OffsetShift>>> {
  let normal = (5, 6, 7, 890);
  let leap = (23, 59, 59, 1000);
  let samples = [
    (normal, 14_400, ((9, 6, 7, 890), 0), ((1, 6, 7, 890), 0)),
    (leap, 14_400, ((3, 59, 59, 1000), 1), ((19, 59, 59, 1000), 0)),
    ((1, 2, 3, 456), 14_400, ((5, 2, 3, 456), 0), ((21, 2, 3, 456), -1)),
    (normal, -7384, ((3, 3, 3, 890), 0), ((7, 9, 11, 890), 0)),
  ]
  .map(|(start, seconds, east, west)| {
    let original = at_millis(start);
    let offset = FixedOffset::east_opt(seconds);
    let expected = [east, west].map(|(clock, carry)| at_millis(clock).map(|time| (time, carry)));
    let shifts = original.zip(offset).map(|(time, displacement)| {
      (
        [
          time.overflowing_add_offset(displacement),
          time.overflowing_sub_offset(displacement),
        ],
        [time + displacement, time - displacement],
      )
    });
    (original, offset, expected, shifts)
  });
  strict_test_support::ensure_that(
    Vec::from(samples),
    "positive and negative offsets preserve leap fractions and carry calendar days",
    |rows: &Vec<OffsetShift>| {
      rows.iter().all(|&(original, offset, expected, shifted)| {
        original.is_some()
          && offset.is_some()
          && shifted.is_some_and(|(with_carry, clocks)| with_carry.map(Some) == expected && clocks == with_carry.map(|(clock, _)| clock))
      })
    },
  )
  .map(drop)
}

#[test]
#[cfg(feature = "rkyv-validation")]
fn test_rkyv_validation() -> Result<(), ArchiveFailure<NaiveTime, 2>> {
  check_archives([NaiveTime::MIN, NaiveTime::MAX], PartialEq::eq).map(drop)
}
