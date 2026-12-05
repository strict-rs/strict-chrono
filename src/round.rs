// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! Functionality for rounding or truncating a `DateTime` by a `TimeDelta`.

use core::convert::Infallible;
#[cfg(any(feature = "std", feature = "core-error"))]
use core::error::Error;
use core::fmt;
use core::ops::Add;
use core::ops::Sub;

use crate::DateTime;
use crate::NaiveDateTime;
use crate::TimeDelta;
use crate::TimeZone;
use crate::Timelike;

/// Round or truncate a time to a maximum number of fractional digits.
///
/// Rounding can be used to decrease the error variance when
/// serializing/persisting to lower precision. Truncation is the default
/// behavior in Chrono display formatting.  Either can be used to guarantee
/// equality (e.g. for testing) when round-tripping through a lower precision
/// format.
pub trait SubsecRound {
  /// Result of shifting the underlying time to a representable precision boundary.
  /// Calendar datetimes return `Option<Self>`. A time of day wraps within its day and returns
  /// `Self`.
  type Rounded;

  /// Return a copy rounded to the specified number of subsecond digits. With
  /// 9 or more digits, self is returned unmodified. Halfway values are
  /// rounded toward the following second.
  ///
  /// # Example
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::SubsecRound;
  /// use chrono::Timelike as _;
  /// # fn main() -> impl std::process::Termination {
  /// let instant = NaiveDate::from_ymd_opt(2018, 1, 11)
  ///   .and_then(|day| day.and_hms_milli_opt(12, 0, 0, 154))
  ///   .map(|wall| wall.and_utc());
  /// let observed = [2, 1].map(|digits| {
  ///   instant
  ///     .and_then(|sample| sample.round_subsecs(digits))
  ///     .map(|value| value.nanosecond())
  /// });
  /// strict_test_support::ensure_eq(
  ///   observed,
  ///   [Some(150_000_000), Some(200_000_000)],
  ///   "retained decimal precision",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  fn round_subsecs(self, digits: u16) -> Self::Rounded;

  /// Return a copy truncated to the specified number of subsecond
  /// digits. With 9 or more digits, self is returned unmodified.
  ///
  /// # Example
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::SubsecRound;
  /// use chrono::Timelike as _;
  /// # fn main() -> impl std::process::Termination {
  /// let instant = NaiveDate::from_ymd_opt(2018, 1, 11)
  ///   .and_then(|day| day.and_hms_milli_opt(12, 0, 0, 154))
  ///   .map(|wall| wall.and_utc());
  /// let observed = [2, 1].map(|digits| {
  ///   instant
  ///     .and_then(|sample| sample.trunc_subsecs(digits))
  ///     .map(|value| value.nanosecond())
  /// });
  /// strict_test_support::ensure_eq(
  ///   observed,
  ///   [Some(150_000_000), Some(100_000_000)],
  ///   "retained decimal precision",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  fn trunc_subsecs(self, digits: u16) -> Self::Rounded;
}

impl<Value, Rounded> SubsecRound for Value
where
  Value: Timelike + Add<TimeDelta, Output = Rounded> + Sub<TimeDelta, Output = Rounded>,
  Rounded: From<Value>,
{
  type Rounded = Rounded;

  fn round_subsecs(self, digits: u16) -> Rounded {
    let span = span_for_digits(digits);
    let down = self.nanosecond().rem_euclid(span);
    if down == 0 {
      return self.into();
    }
    let up = span.saturating_sub(down);
    if up <= down {
      self.add(TimeDelta::nanoseconds(i64::from(up)))
    } else {
      self.sub(TimeDelta::nanoseconds(i64::from(down)))
    }
  }

  fn trunc_subsecs(self, digits: u16) -> Rounded {
    let down = self.nanosecond().rem_euclid(span_for_digits(digits));
    if down == 0 {
      self.into()
    } else {
      self.sub(TimeDelta::nanoseconds(i64::from(down)))
    }
  }
}

/// Nanoseconds in one unit at the requested decimal precision, always at least one.
const fn span_for_digits(digits: u16) -> u32 {
  // fast lookup form of: 10^(9-min(9,digits))
  match digits {
    0 => 1_000_000_000,
    1 => 100_000_000,
    2 => 10_000_000,
    3 => 1_000_000,
    4 => 100_000,
    5 => 10_000,
    6 => 1_000,
    7 => 100,
    8 => 10,
    _ => 1,
  }
}

/// Extension trait for rounding or truncating a `DateTime` by a `TimeDelta`.
///
/// # Limitations
///
/// The interval must be positive and fit in signed 64-bit nanoseconds
/// ([`TimeDelta::num_nanoseconds`]). The local calendar reading must also fit that range when
/// expressed as nanoseconds since the epoch ([`DateTime::timestamp_nanos_opt`]). The interval may
/// exceed the distance to the epoch. In that case the selected boundary can be on the other
/// side of the epoch.
pub trait DurationRound: Sized {
  /// Error that can occur in rounding or truncating
  #[cfg(any(feature = "std", feature = "core-error"))]
  type Err: Error;

  /// Error that can occur in rounding or truncating
  #[cfg(all(not(feature = "std"), not(feature = "core-error")))]
  type Err: fmt::Debug + fmt::Display;

  /// Return a copy rounded by `TimeDelta`.
  ///
  /// # Errors
  ///
  /// Returns an error for a nonpositive or oversized interval or an unrepresentable timestamp.
  ///
  /// # Example
  /// ``` rust
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::DurationRound;
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  /// let instant = NaiveDate::from_ymd_opt(2018, 1, 11)
  ///   .and_then(|date| date.and_hms_milli_opt(12, 0, 0, 154))
  ///   .map(|wall| wall.and_utc());
  /// let rounded = [TimeDelta::try_milliseconds(10), TimeDelta::try_days(1)]
  ///   .map(|interval| instant.zip(interval).map(|(reading, step)| reading.duration_round(step)));
  /// let expected = [(11, 12, 150), (12, 0, 0)].map(|(day, hour, millis)| {
  ///   NaiveDate::from_ymd_opt(2018, 1, day)
  ///     .and_then(|date| date.and_hms_milli_opt(hour, 0, 0, millis))
  ///     .map(|wall| Ok(wall.and_utc()))
  /// });
  /// strict_test_support::ensure_eq(rounded, expected, "round to the nearest interval").map(drop)
  /// # }
  /// ```
  fn duration_round(self, duration: TimeDelta) -> Result<Self, Self::Err>;

  /// Return a copy truncated by `TimeDelta`.
  ///
  /// # Errors
  ///
  /// Returns an error for a nonpositive or oversized interval or an unrepresentable timestamp.
  ///
  /// # Example
  /// ``` rust
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::DurationRound;
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  /// let date = NaiveDate::from_ymd_opt(2018, 1, 11);
  /// let instant = date
  ///   .and_then(|day| day.and_hms_milli_opt(12, 0, 0, 154))
  ///   .map(|wall| wall.and_utc());
  /// let truncated = [TimeDelta::try_milliseconds(10), TimeDelta::try_days(1)]
  ///   .map(|interval| instant.zip(interval).map(|(reading, step)| reading.duration_trunc(step)));
  /// let expected = [(12, 150), (0, 0)].map(|(hour, millis)| {
  ///   date
  ///     .and_then(|day| day.and_hms_milli_opt(hour, 0, 0, millis))
  ///     .map(|wall| Ok(wall.and_utc()))
  /// });
  /// strict_test_support::ensure_eq(truncated, expected, "truncate toward the earlier interval")
  ///   .map(drop)
  /// # }
  /// ```
  fn duration_trunc(self, duration: TimeDelta) -> Result<Self, Self::Err>;

  /// Return a copy rounded **up** by `TimeDelta`.
  ///
  /// # Errors
  ///
  /// Returns an error for a nonpositive or oversized interval or an unrepresentable timestamp.
  ///
  /// # Example
  /// ```rust
  /// use chrono::DurationRound;
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  /// # type Results = [Option<Result<chrono::DateTime<chrono::Utc>, chrono::RoundingError>>; 3];
  /// # fn main() -> Result<(), strict_test_support::PredicateFailure<Results>> {
  /// let start = NaiveDate::from_ymd_opt(2018, 1, 11)
  ///   .and_then(|day| day.and_hms_milli_opt(12, 0, 0, 154))
  ///   .map(|instant| instant.and_utc());
  /// let results = [TimeDelta::try_milliseconds(10), TimeDelta::try_hours(1), TimeDelta::try_days(1)]
  ///   .map(|step| start.zip(step).map(|(instant, span)| instant.duration_round_up(span)));
  /// let expected = [
  ///   "2018-01-11 12:00:00.160 UTC", "2018-01-11 13:00:00 UTC", "2018-01-12 00:00:00 UTC",
  /// ];
  /// strict_test_support::ensure_that(results, "upward rounding intervals", |rows| {
  ///   rows.iter().zip(expected).all(|(row, text)| {
  ///     row
  ///       .as_ref()
  ///       .is_some_and(|outcome| outcome.as_ref().is_ok_and(|instant| instant.to_string() == text))
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  fn duration_round_up(self, duration: TimeDelta) -> Result<Self, Self::Err>;
}

impl<Tz: TimeZone> DurationRound for DateTime<Tz> {
  type Err = RoundingError<Tz::OffsetError>;

  fn duration_round(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Nearest.apply(self, duration)
  }

  fn duration_trunc(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Floor.apply(self, duration)
  }

  fn duration_round_up(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Ceiling.apply(self, duration)
  }
}

impl DurationRound for NaiveDateTime {
  type Err = RoundingError;

  fn duration_round(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Nearest.apply_naive(self, duration)
  }

  fn duration_trunc(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Floor.apply_naive(self, duration)
  }

  fn duration_round_up(self, duration: TimeDelta) -> Result<Self, Self::Err> {
    PrecisionBoundary::Ceiling.apply_naive(self, duration)
  }
}

/// Multiple of the rounding interval selected on the local timeline.
enum PrecisionBoundary {
  /// Closest multiple, choosing the later instant at a tie.
  Nearest,
  /// Preceding multiple.
  Floor,
  /// Following multiple.
  Ceiling,
}

impl PrecisionBoundary {
  /// A naive reading has no offset to resolve and uses the UTC calendar directly.
  fn apply_naive(self, wall: NaiveDateTime, duration: TimeDelta) -> Result<NaiveDateTime, RoundingError> {
    self.apply(wall.and_utc(), duration).map(|instant| instant.naive_utc())
  }

  /// Compute the adjustment on the wall-clock timeline, measured from local midnight at the epoch.
  ///
  /// Apply that elapsed adjustment to the original UTC instant. Re-resolve its offset because
  /// the adjusted instant may be on the other side of a timezone transition. Exact hits preserve
  /// the original reading, including its already resolved offset.
  fn apply<Zone: TimeZone>(
    self,
    original: DateTime<Zone>,
    duration: TimeDelta,
  ) -> Result<DateTime<Zone>, RoundingError<Zone::OffsetError>> {
    let span = duration
      .num_nanoseconds()
      .filter(|&step| step > 0)
      .ok_or(RoundingError::DurationExceedsLimit)?;
    let stamp = original
      .naive_local()
      .and_then(|local| local.and_utc().timestamp_nanos_opt())
      .ok_or(RoundingError::TimestampExceedsLimit)?;
    let down = stamp.rem_euclid(span);
    if down == 0 {
      return Ok(original);
    }
    let up = span.saturating_sub(down);
    let adjustment = match self {
      Self::Nearest if up <= down => up,
      Self::Floor | Self::Nearest => down.saturating_neg(),
      Self::Ceiling => up,
    };
    let utc = original
      .naive_utc()
      .checked_add_signed(TimeDelta::nanoseconds(adjustment))
      .ok_or(RoundingError::TimestampExceedsLimit)?;
    original.timezone().resolve_utc_datetime(utc).map_err(RoundingError::TimeZone)
  }
}

/// An error from rounding by `TimeDelta`
///
/// See: [`DurationRound`]
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum RoundingError<ZoneError = Infallible> {
  /// Error when the `TimeDelta` exceeds the `TimeDelta` from or until the Unix epoch.
  ///
  /// Note: this error is not produced anymore.
  DurationExceedsTimestamp,

  /// Error when `TimeDelta.num_nanoseconds` exceeds the limit.
  ///
  /// ``` rust
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::DurationRound;
  /// use chrono::NaiveDate;
  /// use chrono::RoundingError;
  /// use chrono::TimeDelta;
  /// let instant = NaiveDate::from_ymd_opt(2260, 12, 31)
  ///   .and_then(|date| date.and_hms_nano_opt(23, 59, 59, 175_500_000));
  /// let reading = instant
  ///   .zip(TimeDelta::try_days(109_500))
  ///   .map(|(wall, period)| wall.and_utc().duration_round(period));
  ///
  /// strict_test_support::ensure_eq(
  ///   reading,
  ///   Some(Err(RoundingError::DurationExceedsLimit)),
  ///   "300 365-day years exceed the supported nanosecond interval",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  DurationExceedsLimit,

  /// Error when `DateTime.timestamp_nanos` exceeds the limit.
  ///
  /// ``` rust
  /// use chrono::DurationRound;
  /// use chrono::RoundingError;
  /// use chrono::TimeDelta;
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  /// # fn main() -> impl std::process::Termination {
  /// let reading = Utc.with_ymd_and_hms(2300, 12, 12, 0, 0, 0).single();
  /// let rounded = reading
  ///   .zip(TimeDelta::try_days(1))
  ///   .map(|(instant, step)| instant.duration_round(step));
  /// strict_test_support::ensure_eq(
  ///   rounded,
  ///   Some(Err(RoundingError::TimestampExceedsLimit)),
  ///   "outside the signed nanosecond range",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  TimestampExceedsLimit,
  /// The adjusted UTC instant is representable, but the zone cannot supply its offset.
  TimeZone(ZoneError),
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  RoundingError<ZoneError> where ZoneError;
  Self::DurationExceedsTimestamp => "DurationExceedsTimestamp";
  Self::DurationExceedsLimit => "DurationExceedsLimit";
  Self::TimestampExceedsLimit => "TimestampExceedsLimit";
  Self::TimeZone(ref error) => "TimeZone({=?})", error;
}

impl<ZoneError: fmt::Display> fmt::Display for RoundingError<ZoneError> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::DurationExceedsTimestamp => {
        write!(f, "duration in nanoseconds exceeds timestamp")
      }
      Self::DurationExceedsLimit => {
        write!(f, "duration exceeds num_nanoseconds limit")
      }
      Self::TimestampExceedsLimit => {
        write!(f, "timestamp exceeds num_nanoseconds limit")
      }
      Self::TimeZone(ref cause) => write!(f, "cannot resolve the rounded instant: {cause}"),
    }
  }
}

#[cfg(any(feature = "std", feature = "core-error"))]
impl<ZoneError: Error + 'static> Error for RoundingError<ZoneError> {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match *self {
      Self::TimeZone(ref cause) => Some(cause),
      Self::DurationExceedsTimestamp | Self::DurationExceedsLimit | Self::TimestampExceedsLimit => None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::DurationRound as _;
  use super::RoundingError;
  use super::SubsecRound as _;
  use super::TimeDelta;
  use crate::DateTime;
  #[cfg(any(feature = "std", feature = "core-error"))]
  use crate::EpochRules;
  use crate::NaiveDateTime;
  #[cfg(any(feature = "std", feature = "core-error"))]
  use crate::RulesUnavailable;
  #[cfg(any(feature = "std", feature = "core-error"))]
  use crate::format::DisplayReading;
  use crate::offset::FixedOffset;
  use crate::offset::TimeZone as _;
  use crate::offset::Utc;

  /// Record the rounded and truncated wall readings at each precision of a single timestamp.
  fn observe_fractions(readings: &mut Vec<FractionCase>, source: &str, rounded: &[(u16, &str, &str)]) -> Result<(), crate::ParseError> {
    let original = source.parse::<DateTime<FixedOffset>>()?;
    for &(digits, nearest, floor) in rounded {
      let expected = [nearest.parse::<NaiveDateTime>()?, floor.parse::<NaiveDateTime>()?];
      readings.push((
        original,
        digits,
        [original.round_subsecs(digits), original.trunc_subsecs(digits)],
        expected,
      ));
    }
    Ok(())
  }

  #[test]
  fn subsecond_rounding_preserves_wall_fields_and_offset() -> crate::PredicateTest<Result<Vec<FractionCase>, crate::ParseError>> {
    let samples = (|| {
      let mut readings = Vec::new();
      observe_fractions(&mut readings, "2018-01-11T10:05:13.084660684+08:00", &[
        (10, "2018-01-11T10:05:13.084660684", "2018-01-11T10:05:13.084660684"),
        (9, "2018-01-11T10:05:13.084660684", "2018-01-11T10:05:13.084660684"),
        (8, "2018-01-11T10:05:13.084660680", "2018-01-11T10:05:13.084660680"),
        (7, "2018-01-11T10:05:13.084660700", "2018-01-11T10:05:13.084660600"),
        (6, "2018-01-11T10:05:13.084661000", "2018-01-11T10:05:13.084660000"),
        (5, "2018-01-11T10:05:13.084660000", "2018-01-11T10:05:13.084660000"),
        (4, "2018-01-11T10:05:13.084700000", "2018-01-11T10:05:13.084600000"),
        (3, "2018-01-11T10:05:13.085", "2018-01-11T10:05:13.084"),
        (2, "2018-01-11T10:05:13.080", "2018-01-11T10:05:13.080"),
        (1, "2018-01-11T10:05:13.1", "2018-01-11T10:05:13"),
        (0, "2018-01-11T10:05:13", "2018-01-11T10:05:13"),
      ])?;
      let half = [
        (9, "2018-01-11T10:05:27.750500", "2018-01-11T10:05:27.750500"),
        (4, "2018-01-11T10:05:27.750500", "2018-01-11T10:05:27.750500"),
        (3, "2018-01-11T10:05:27.751", "2018-01-11T10:05:27.750"),
        (2, "2018-01-11T10:05:27.750", "2018-01-11T10:05:27.750"),
        (1, "2018-01-11T10:05:27.800", "2018-01-11T10:05:27.700"),
        (0, "2018-01-11T10:05:28", "2018-01-11T10:05:27"),
      ];
      observe_fractions(&mut readings, "2018-01-11T10:05:27.750500Z", &half)?;
      observe_fractions(&mut readings, "2018-01-11T10:05:27.750500+08:00", &half)?;
      observe_fractions(&mut readings, "2016-12-31T23:59:60.750500Z", &[
        (9, "2016-12-31T23:59:60.750500", "2016-12-31T23:59:60.750500"),
        (4, "2016-12-31T23:59:60.750500", "2016-12-31T23:59:60.750500"),
        (2, "2016-12-31T23:59:60.750", "2016-12-31T23:59:60.750"),
        (1, "2016-12-31T23:59:60.800", "2016-12-31T23:59:60.700"),
        (0, "2017-01-01T00:00:00", "2016-12-31T23:59:60"),
      ])?;
      Ok(readings)
    })();
    let preserves_reading = |sample: &FractionCase| {
      sample.2.iter().zip(&sample.3).all(|(reading, wall)| {
        reading
          .as_ref()
          .is_some_and(|actual| actual.naive_local() == Some(*wall) && actual.offset() == sample.0.offset())
      })
    };
    strict_test_support::ensure_that(
      samples,
      "decimal precision preserves the offset and distinguishes ties, truncation and leap-second carries",
      |result| {
        result
          .as_ref()
          .is_ok_and(|observations| observations.iter().all(preserves_reading))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// The source and requested precision together with rounded, truncated and expected wall times.
  type FractionCase = (DateTime<FixedOffset>, u16, [Option<DateTime<FixedOffset>>; 2], [NaiveDateTime; 2]);

  #[test]
  fn subsecond_rounding_observes_the_calendar_limits() -> crate::ComparisonTest<[Option<NaiveDateTime>; 4]> {
    let maximum = NaiveDateTime::MAX;
    let minimum = NaiveDateTime::MIN;
    let observed = [
      maximum.round_subsecs(0),
      maximum.and_utc().round_subsecs(0).map(|instant| instant.naive_utc()),
      minimum.round_subsecs(0),
      maximum.trunc_subsecs(0),
    ];
    let expected = [None, None, Some(minimum), maximum.date().and_hms_opt(23, 59, 59)];
    strict_test_support::ensure_eq(
      observed,
      expected,
      "calendar rounding reports an unrepresentable carry and retains representable endpoints",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn duration_rounds_naive_and_utc_to_the_same_boundaries() -> crate::PredicateTest<Vec<Result<BoundaryCase, crate::ParseError>>> {
    let mut samples = Vec::new();
    let mut observe = |input: &str, micros: i64, expected: [&str; 3]| {
      let reading = (|| {
        let source = input.parse::<NaiveDateTime>()?;
        let [floor, nearest, ceiling] = expected;
        let boundaries = [floor.parse()?, nearest.parse()?, ceiling.parse()?];
        let step = TimeDelta::microseconds(micros);
        Ok((
          source,
          step,
          all_boundaries(source, step),
          all_boundaries(source.and_utc(), step),
          boundaries,
        ))
      })();
      samples.push(reading);
    };
    observe("2016-12-31T23:59:59.175500", 10_000, [
      "2016-12-31T23:59:59.170", "2016-12-31T23:59:59.180", "2016-12-31T23:59:59.180",
    ]);
    for (source, nearest_five) in [
      ("2012-12-12T18:22:30", "2012-12-12T18:25:00"),
      ("2012-12-12T18:22:29.999", "2012-12-12T18:20:00"),
    ] {
      observe(source, 300_000_000, ["2012-12-12T18:20:00", nearest_five, "2012-12-12T18:25:00"]);
      observe(source, 600_000_000, [
        "2012-12-12T18:20:00", "2012-12-12T18:20:00", "2012-12-12T18:30:00",
      ]);
      observe(source, 1_800_000_000, [
        "2012-12-12T18:00:00", "2012-12-12T18:30:00", "2012-12-12T18:30:00",
      ]);
      observe(source, 3_600_000_000, [
        "2012-12-12T18:00:00", "2012-12-12T18:00:00", "2012-12-12T19:00:00",
      ]);
      observe(source, 86_400_000_000, [
        "2012-12-12T00:00:00", "2012-12-13T00:00:00", "2012-12-13T00:00:00",
      ]);
    }
    observe("1969-12-12T12:12:12", 600_000_000, [
      "1969-12-12T12:10:00", "1969-12-12T12:10:00", "1969-12-12T12:20:00",
    ]);
    observe("1970-01-01T00:00:15", 900_000_000, [
      "1970-01-01T00:00:00", "1970-01-01T00:00:00", "1970-01-01T00:15:00",
    ]);
    observe("1969-12-31T23:59:45", 900_000_000, [
      "1969-12-31T23:45:00", "1970-01-01T00:00:00", "1970-01-01T00:00:00",
    ]);
    let agrees = |sample: &BoundaryCase| {
      sample
        .2
        .iter()
        .zip(&sample.3)
        .zip(&sample.4)
        .all(|((wall, instant), boundary)| wall == &Ok(*boundary) && instant == &Ok(boundary.and_utc()))
    };
    strict_test_support::ensure_that(
      samples,
      "floor, nearest and ceiling agree with the expected civil boundaries on either side of the epoch",
      |rows| rows.iter().all(|row| row.as_ref().is_ok_and(agrees)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Results of truncation, nearest rounding and upward rounding, in chronological order.
  type Boundaries<Instant> = [Result<Instant, RoundingError>; 3];
  /// Source, interval, both implementations' observations, and independent calendar expectations.
  type BoundaryCase = (
    NaiveDateTime,
    TimeDelta,
    Boundaries<NaiveDateTime>,
    Boundaries<DateTime<Utc>>,
    [NaiveDateTime; 3],
  );

  /// Observe the three public operations at the same input and interval.
  fn all_boundaries<Instant: Copy + super::DurationRound<Err = RoundingError>>(source: Instant, step: TimeDelta) -> Boundaries<Instant> {
    [
      source.duration_trunc(step),
      source.duration_round(step),
      source.duration_round_up(step),
    ]
  }

  /// A timezone-aware day or week rounded on its local timeline.
  type OffsetBoundary = (DateTime<FixedOffset>, Boundaries<DateTime<FixedOffset>>, [&'static str; 3]);

  #[test]
  fn day_and_week_rounding_preserve_east_and_west_local_midnight() -> crate::PredicateTest<[Option<[OffsetBoundary; 2]>; 2]> {
    let samples = [-3600, 3600].map(|seconds| {
      let zone = FixedOffset::east_opt(seconds)?;
      let origin = zone.with_ymd_and_hms(2020, 10, 27, 15, 0, 0).single()?;
      let day = all_boundaries(origin, TimeDelta::try_days(1)?);
      let week = all_boundaries(origin, TimeDelta::try_weeks(1)?);
      Some([
        (origin, day, ["2020-10-27T00:00:00", "2020-10-28T00:00:00", "2020-10-28T00:00:00"]),
        (origin, week, ["2020-10-22T00:00:00", "2020-10-29T00:00:00", "2020-10-29T00:00:00"]),
      ])
    });
    let matches_midnight = |&(origin, ref observed, expected): &OffsetBoundary| {
      observed.iter().zip(expected).all(|(reading, text)| {
        matches!((reading.as_ref(), text.parse::<NaiveDateTime>()), (Ok(instant), Ok(wall))
          if instant.naive_local() == Some(wall) && instant.offset() == origin.offset())
      })
    };
    strict_test_support::ensure_that(
      samples,
      "each rounding boundary is a local midnight with the source offset",
      |rows| {
        rows
          .iter()
          .all(|row| row.as_ref().is_some_and(|cases| cases.iter().all(matches_midnight)))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Native results from both rounding implementations for a rejected interval or timestamp.
  type RejectedStep = (
    Option<DateTime<Utc>>,
    TimeDelta,
    RoundingError,
    Option<(Boundaries<NaiveDateTime>, Boundaries<DateTime<Utc>>)>,
  );

  #[test]
  fn invalid_intervals_and_out_of_range_timestamps_return_distinct_errors() -> crate::PredicateTest<[RejectedStep; 8]> {
    let reference = DateTime::from_timestamp(1_483_228_799, 175_500_000);
    let cases = [
      (reference, TimeDelta::microseconds(-1_000_000), RoundingError::DurationExceedsLimit),
      (reference, TimeDelta::zero(), RoundingError::DurationExceedsLimit),
      (reference, TimeDelta::MAX, RoundingError::DurationExceedsLimit),
      (
        DateTime::from_timestamp(-4_227_854_320, 678_774_288),
        TimeDelta::microseconds(-7_019_067_213_869_040),
        RoundingError::DurationExceedsLimit,
      ),
      (
        DateTime::from_timestamp(320_041_586, 920_103_021),
        TimeDelta::nanoseconds(-8_923_838_508_697_114_584),
        RoundingError::DurationExceedsLimit,
      ),
      (
        DateTime::from_timestamp(-2_621_440, 0),
        TimeDelta::nanoseconds(-9_223_372_036_854_771_421),
        RoundingError::DurationExceedsLimit,
      ),
      (
        Some(DateTime::<Utc>::MIN_UTC),
        TimeDelta::nanoseconds(1),
        RoundingError::TimestampExceedsLimit,
      ),
      (
        Some(DateTime::<Utc>::MAX_UTC),
        TimeDelta::nanoseconds(1),
        RoundingError::TimestampExceedsLimit,
      ),
    ]
    .map(|(origin, step, expected)| {
      (
        origin,
        step,
        expected,
        origin.map(|instant| (all_boundaries(instant.naive_utc(), step), all_boundaries(instant, step))),
      )
    });
    let rejected = |sample: &RejectedStep| {
      let Some((ref naive, ref utc)) = sample.3 else { return false };
      naive.iter().all(|result| result.as_ref().err() == Some(&sample.2))
        && utc.iter().all(|result| result.as_ref().err() == Some(&sample.2))
    };
    strict_test_support::ensure_that(cases, "all three operations retain the interval or timestamp failure", |rows| {
      rows.iter().all(rejected)
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// A rounded timestamp or its native error, and the error as reported to the caller.
  #[cfg(any(feature = "std", feature = "core-error"))]
  type Diagnostic = (
    Result<DateTime<EpochRules>, RoundingError<RulesUnavailable>>,
    Option<DisplayReading>,
  );

  #[cfg(any(feature = "std", feature = "core-error"))]
  #[test]
  fn rounding_diagnostics_expose_zone_failures_as_error_sources() -> crate::PredicateTest<[Diagnostic; 2]> {
    use core::error::Error as _;

    use crate::Offset as _;

    let original = DateTime::<EpochRules>::from_naive_utc_and_offset(DateTime::from_timestamp_nanos(1).naive_utc(), Utc.fix());
    let diagnostics = [TimeDelta::zero(), TimeDelta::nanoseconds(2)].map(|step| {
      let result = original.duration_round_up(step);
      let displayed = result.as_ref().err().map(DisplayReading::record);
      (result, displayed)
    });
    let expected_cause = RulesUnavailable(DateTime::from_timestamp_nanos(2).naive_utc());
    strict_test_support::ensure_that(
      diagnostics,
      "an invalid interval has no underlying error, but a timezone failure carries the actual lookup error",
      |records| {
        let [interval, zone] = records.each_ref();
        interval
          .0
          .as_ref()
          .is_err_and(|error| *error == RoundingError::DurationExceedsLimit && error.source().is_none())
          && interval
            .1
            .as_ref()
            .is_some_and(|text| text.matches("duration exceeds num_nanoseconds limit"))
          && zone
            .0
            .as_ref()
            .is_err_and(|error| error.source().and_then(|source| source.downcast_ref::<RulesUnavailable>()) == Some(&expected_cause))
          && zone
            .1
            .as_ref()
            .is_some_and(|text| text.matches("cannot resolve the rounded instant: no timezone rule for 1970-01-01 00:00:00.000000002"))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn largest_nanosecond_interval_rounds_on_each_side_of_its_midpoint()
  -> Result<(), strict_test_support::ComparisonFailure<BoundedNearest, BoundedNearest>> {
    let span = TimeDelta::nanoseconds(i64::MAX);
    let low = i64::MIN.div_euclid(2);
    let high = i64::MAX.div_euclid(2);
    let observed = [
      low.saturating_sub(1),
      low.saturating_add(1),
      high.saturating_add(1),
      high.saturating_sub(1),
    ]
    .map(|nanos| DateTime::from_timestamp_nanos(nanos).duration_round(span));
    let expected = [i64::MAX.saturating_neg(), 0, i64::MAX, 0].map(|stamp| Ok(DateTime::from_timestamp_nanos(stamp)));
    strict_test_support::ensure_eq(
      observed,
      expected,
      "rounding changes from the epoch to the correct signed extreme across each midpoint",
    )
    .map(drop)
  }

  /// Four nearest-boundary results straddling the extreme half intervals.
  type BoundedNearest = [Result<DateTime<Utc>, RoundingError>; 4];

  /// Preserve each UTC input and its rounding result on both sides of the epoch.
  type EpochRounding = [(
    Option<DateTime<Utc>>,
    Option<TimeDelta>,
    Option<Result<DateTime<Utc>, RoundingError>>,
    Option<DateTime<Utc>>,
  ); 2];

  #[test]
  fn test_duration_round_up_pre_epoch() -> crate::PredicateTest<EpochRounding> {
    let readings = [
      (
        Utc.with_ymd_and_hms(1969, 12, 12, 12, 12, 12).single(),
        TimeDelta::try_minutes(10),
        Utc.with_ymd_and_hms(1969, 12, 12, 12, 20, 0).single(),
      ),
      (Some(DateTime::UNIX_EPOCH), TimeDelta::try_minutes(30), Some(DateTime::UNIX_EPOCH)),
    ]
    .map(|(anchor, span, expected)| {
      (
        anchor,
        span,
        anchor.zip(span).map(|(instant, step)| instant.duration_round_up(step)),
        expected,
      )
    });
    strict_test_support::ensure_that(readings, "rounding up before and at the Unix epoch", |rows| {
      rows.iter().all(|&(_, _, ref actual, expected)| {
        expected.is_some() && actual.as_ref().is_some_and(|result| result.as_ref().ok().copied() == expected)
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// An optional starting instant and the native round-up result when it exists.
  type RoundedUtc = Option<Result<DateTime<Utc>, RoundingError>>;

  #[test]
  fn test_duration_round_up_close_to_min_max() -> crate::PredicateTest<[RoundedUtc; 5]> {
    let span = TimeDelta::nanoseconds(i64::MAX);
    let starts = [
      Utc.with_ymd_and_hms(2012, 12, 12, 18, 22, 30).single(),
      DateTime::UNIX_EPOCH + TimeDelta::nanoseconds(1),
      Some(DateTime::from_timestamp_nanos(1)),
      Some(DateTime::from_timestamp_nanos(-1)),
      Some(DateTime::from_timestamp_nanos(i64::MIN.saturating_add(2))),
    ];
    let observed = starts.map(|sample| sample.map(|instant| instant.duration_round_up(span)));
    let upper = DateTime::from_timestamp_nanos(i64::MAX);
    let epoch = DateTime::UNIX_EPOCH;
    strict_test_support::ensure_that(
      observed,
      "upward rounding by the largest signed nanosecond span selects the upper endpoint or epoch",
      |samples| {
        samples
          .iter()
          .zip([upper, upper, upper, epoch, epoch])
          .all(|(sample, expected)| *sample == Some(Ok(expected)))
          && upper.to_string() == "2262-04-11 23:47:16.854775807 UTC"
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
