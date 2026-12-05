// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! The time zone, which calculates offsets from the local time to UTC.
//!
//! There are four operations provided by the `TimeZone` trait:
//!
//! 1. Converting the local `NaiveDateTime` to `DateTime<Tz>`
//! 2. Converting the UTC `NaiveDateTime` to `DateTime<Tz>`
//! 3. Converting `DateTime<Tz>` to the local `NaiveDateTime`
//! 4. Constructing `DateTime<Tz>` objects from various offsets
//!
//! 1 is used for constructors. 2 is used for the `with_timezone` method of date and time types.
//! 3 is used for other methods, e.g. `year()` or `format_with_pattern()`, and provided by an
//! associated type which implements `Offset` (which then passed to `TimeZone` for actual
//! implementations). Technically speaking `TimeZone` has a total knowledge about given timescale,
//! but `Offset` is used as a cache to avoid the repeated conversion
//! and provides implementations for 1 and 3.
//! An `TimeZone` instance can be reconstructed from the corresponding `Offset` instance.

use core::error::Error;
use core::fmt;

use crate::DateTime;
use crate::ZonedParseError;
use crate::format::Parsed;
use crate::format::StrftimeItems;
use crate::format::parse;
use crate::naive::NaiveDate;
use crate::naive::NaiveDateTime;

pub(crate) mod fixed;
pub use self::fixed::FixedOffset;

#[cfg(feature = "clock")]
pub(crate) mod local;
#[cfg(feature = "clock")]
pub use self::local::Local;
#[cfg(feature = "clock")]
pub use self::local::LocalOffsetError;

pub(crate) mod utc;
pub use self::utc::Utc;

/// The result of mapping a local time to a concrete instant in a given time zone.
///
/// The calculation to go from a local time (wall clock time) to an instant in UTC can end up in
/// three cases:
/// * A single, simple result.
/// * An ambiguous result when the clock is turned backwards during a transition due to for example
///   DST.
/// * No result when the clock is turned forwards during a transition due to for example DST.
///
/// <div class="warning">
///
/// In wasm, when using [`Local`], only the [`LocalResult::Single`] variant is returned.
/// Specifically:
///
/// * When the clock is turned backwards, where `Ambiguous(earliest, latest)` would be expected,
///   `Single(earliest)` is returned instead.
/// * When the clock is turned forwards, where `None` would be expected, `Single(t)` is returned,
///   with `t` being the requested local time represented as though there is no transition on that
///   day (i.e. still "summer time")
///
/// This is caused because of limitations in the JavaScript
/// [`Date`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Date)
/// API, which always parses a local time as a single, valid time - even for an
/// input which describes a nonexistent or ambiguous time.
///
/// See further discussion and workarounds in <https://github.com/chronotope/chrono/issues/1701>.
///
/// </div>
///
/// When the clock is turned backwards it creates a _fold_ in local time, during which the local
/// time is _ambiguous_. When the clock is turned forwards it creates a _gap_ in local time, during
/// which the local time is _missing_, or does not exist.
///
/// Chrono does not return a default choice or invalid data during time zone transitions, but has
/// the `MappedLocalTime` type to help deal with the result correctly.
///
/// The type of `T` is usually a [`DateTime`] but may also be only an offset.
pub type MappedLocalTime<T> = LocalResult<T>;
#[derive(Clone, PartialEq, Debug, Copy, Eq, Hash)]
/// Old name of [`MappedLocalTime`]. See that type for more documentation.
pub enum LocalResult<T> {
  /// The local time maps to a single unique result.
  Single(T),

  /// The local time is _ambiguous_ because there is a _fold_ in the local time.
  ///
  /// This variant contains the two possible results, in the order `(earliest, latest)`.
  Ambiguous(T, T),

  /// The local time does not exist because there is a _gap_ in the local time.
  ///
  /// This variant may also be returned if there was an error while resolving the local time,
  /// caused by for example missing time zone data files, an error in an OS API, or overflow.
  None,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  LocalResult<T> where T;
  Self::Single(ref reading) => "Single({=?})", reading;
  Self::Ambiguous(ref early, ref late) => "Ambiguous({=?}, {=?})", early, late;
  Self::None => "None";
}

impl<T> MappedLocalTime<T> {
  /// Returns `Some` if the time zone mapping has a single result.
  ///
  /// # Errors
  ///
  /// Returns `None` if local time falls in a _fold_ or _gap_ in the local time, or if there was
  /// an error.
  #[must_use]
  pub fn single(self) -> Option<T> {
    self.unique().ok()
  }

  /// Select a unique result and retain the full mapping when no single result exists.
  ///
  /// # Errors
  ///
  /// Returns the original `None` or `Ambiguous(earliest, latest)` mapping.
  pub fn unique(self) -> Result<T, Self> {
    match self {
      Self::Single(instant) => Ok(instant),
      mapping @ (Self::None | Self::Ambiguous(..)) => Err(mapping),
    }
  }

  /// Returns the earliest possible result of the time zone mapping.
  ///
  /// # Errors
  ///
  /// Returns `None` if local time falls in a _gap_ in the local time, or if there was an error.
  #[must_use]
  pub fn earliest(self) -> Option<T> {
    match self {
      Self::Single(first) | Self::Ambiguous(first, _) => Some(first),
      Self::None => None,
    }
  }

  /// Returns the latest possible result of the time zone mapping.
  ///
  /// # Errors
  ///
  /// Returns `None` if local time falls in a _gap_ in the local time, or if there was an error.
  #[must_use]
  pub fn latest(self) -> Option<T> {
    match self {
      Self::Single(last) | Self::Ambiguous(_, last) => Some(last),
      Self::None => None,
    }
  }

  /// Maps a `MappedLocalTime<T>` into `MappedLocalTime<U>` with given function.
  #[must_use]
  pub fn map<U, F: FnMut(T) -> U>(self, mut f: F) -> MappedLocalTime<U> {
    match self {
      Self::None => MappedLocalTime::None,
      Self::Single(single) => MappedLocalTime::Single(f(single)),
      Self::Ambiguous(min, max) => MappedLocalTime::Ambiguous(f(min), f(max)),
    }
  }

  /// Maps a `MappedLocalTime<T>` into `MappedLocalTime<U>` with given function.
  ///
  /// Returns `MappedLocalTime::None` if the function returns `None`.
  #[must_use]
  pub(crate) fn and_then<U, F: FnMut(T) -> Option<U>>(self, mut f: F) -> MappedLocalTime<U> {
    match self {
      Self::None => MappedLocalTime::None,
      Self::Single(single) => f(single).map_or(MappedLocalTime::None, MappedLocalTime::Single),
      Self::Ambiguous(first, last) => f(first)
        .zip(f(last))
        .map_or(MappedLocalTime::None, |(early, late)| MappedLocalTime::Ambiguous(early, late)),
    }
  }
}

/// The offset from the local time to UTC.
pub trait Offset: Sized + Clone + fmt::Debug {
  /// Returns the fixed offset from UTC to the local time stored.
  fn fix(&self) -> FixedOffset;
}

/// The time zone.
///
/// The methods here are the primary constructors for the [`DateTime`] type.
pub trait TimeZone: Sized + Clone {
  /// An associated offset type.
  /// This type is used to store the actual offset in date and time types.
  /// The original `TimeZone` value can be recovered via `TimeZone::from_offset`.
  type Offset: Offset;

  /// Failure to obtain the offset at a known UTC instant. Zones with a fixed offset use
  /// [`core::convert::Infallible`].
  type OffsetError: Error + 'static;

  /// Make a new `DateTime` from year, month, day, time components and current time zone.
  ///
  /// This assumes the proleptic Gregorian calendar, with the year 0 being 1 BCE.
  ///
  /// Returns `MappedLocalTime::None` on invalid input data.
  fn with_ymd_and_hms(&self, year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> MappedLocalTime<DateTime<Self>> {
    NaiveDate::from_ymd_opt(year, month, day)
      .and_then(|calendar_day| calendar_day.and_hms_opt(hour, min, sec))
      .map_or(MappedLocalTime::None, |local| self.resolve_local_datetime(local))
  }

  /// Makes a new `DateTime` from the number of non-leap seconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp")
  /// and the number of nanoseconds since the last whole non-leap second.
  ///
  /// The nanosecond part can exceed 1,000,000,000 in order to represent a
  /// [leap second](crate::NaiveTime#leap-second-handling), but only when `secs % 60 == 59`.
  /// (The true "UNIX timestamp" cannot represent a leap second unambiguously.)
  ///
  /// # Errors
  ///
  /// Returns `Ok(None)` for an out-of-range timestamp or an invalid nanosecond.
  /// A timezone lookup failure returns `Err` with the original error.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let Ok(reading) = Utc.timestamp_opt(1431648000, 0);
  /// strict_test_support::ensure_eq(
  ///   reading.map(|instant| instant.to_string()),
  ///   Some("2015-05-15 00:00:00 UTC".to_owned()),
  ///   "UTC timestamp",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn timestamp_opt(&self, secs: i64, nsecs: u32) -> Result<Option<DateTime<Self>>, Self::OffsetError> {
    DateTime::from_timestamp(secs, nsecs)
      .map(|instant| instant.with_timezone(self))
      .transpose()
  }

  /// Makes a new `DateTime` from the number of non-leap milliseconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp").
  ///
  /// # Errors
  ///
  /// Returns `Ok(None)` for an out-of-range number of milliseconds. An unavailable timezone
  /// offset returns the original lookup error.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  /// # fn main() -> impl std::process::Termination {
  /// let Ok(reading) = Utc.timestamp_millis_opt(1431648000);
  /// strict_test_support::ensure_eq(
  ///   reading.map(|instant| instant.timestamp()),
  ///   Some(1431648),
  ///   "Unix seconds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn timestamp_millis_opt(&self, millis: i64) -> Result<Option<DateTime<Self>>, Self::OffsetError> {
    DateTime::from_timestamp_millis(millis)
      .map(|instant| instant.with_timezone(self))
      .transpose()
  }

  /// Makes a new `DateTime` from the number of non-leap nanoseconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp").
  ///
  /// Every signed nanosecond timestamp fits the UTC calendar.
  ///
  /// # Errors
  ///
  /// Returns the timezone's offset lookup error if its rules do not cover the instant.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// strict_test_support::ensure_eq(
  ///   Utc.timestamp_nanos(1431648000000000).map(|instant| instant.timestamp()),
  ///   Ok(1431648),
  ///   "Unix seconds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn timestamp_nanos(&self, nanos: i64) -> Result<DateTime<Self>, Self::OffsetError> {
    self.resolve_utc_datetime(DateTime::from_timestamp_nanos(nanos).naive_utc())
  }

  /// Makes a new `DateTime` from the number of non-leap microseconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp").
  ///
  /// # Errors
  ///
  /// Returns `Ok(None)` for an out-of-range number of microseconds, or the timezone's error if
  /// its rules do not cover the instant.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let Ok(reading) = Utc.timestamp_micros(1431648000000);
  /// strict_test_support::ensure_eq(
  ///   reading.map(|instant| instant.timestamp()),
  ///   Some(1431648),
  ///   "Unix seconds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn timestamp_micros(&self, micros: i64) -> Result<Option<DateTime<Self>>, Self::OffsetError> {
    DateTime::from_timestamp_micros(micros)
      .map(|instant| instant.with_timezone(self))
      .transpose()
  }

  /// Parses a string with the specified format string and returns a
  /// `DateTime` with the current offset.
  ///
  /// See the [`crate::format::strftime`] module on the
  /// supported escape sequences.
  ///
  /// If the to-be-parsed string includes an offset, it *must* match the
  /// offset of the `TimeZone`, otherwise an error will be returned.
  ///
  /// See also [`DateTime::parse_from_str`] which gives a [`DateTime`] with
  /// parsed [`FixedOffset`].
  ///
  /// See also [`NaiveDateTime::parse_from_str`] which gives a [`NaiveDateTime`] without
  /// an offset, but can be converted to a [`DateTime`] with [`NaiveDateTime::and_utc`] or
  /// [`NaiveDateTime::and_local_timezone`].
  ///
  /// # Errors
  ///
  /// Returns a parse error if the fields do not describe one local instant in this timezone or
  /// disagree with the supplied offset. A failed UTC lookup retains the timezone's error.
  #[deprecated(
    since = "0.4.29",
    note = "use `DateTime::parse_from_str` or `NaiveDateTime::parse_from_str` with `and_utc()` or `and_local_timezone()` instead"
  )]
  fn datetime_from_str(&self, input: &str, fmt: &str) -> Result<DateTime<Self>, ZonedParseError<Self::OffsetError>> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_datetime_with_timezone(self)
  }

  /// Reconstructs the time zone from the offset.
  fn from_offset(offset: &Self::Offset) -> Self;

  /// Resolve the offsets that can represent a local wall-clock reading.
  fn offset_from_local_datetime(&self, local: NaiveDateTime) -> MappedLocalTime<Self::Offset>;

  /// Resolve a wall-clock reading in this timezone, preserving distinct candidates in a fold.
  fn resolve_local_datetime(&self, local: NaiveDateTime) -> MappedLocalTime<DateTime<Self>> {
    self
      .offset_from_local_datetime(local)
      .and_then(|offset| DateTime::from_naive_local_and_offset(local, offset))
  }

  /// Looks up the unique offset in effect at a UTC instant.
  ///
  /// # Errors
  ///
  /// Returns the timezone's lookup failure if its rules cannot resolve the instant.
  fn offset_from_utc_datetime(&self, utc: NaiveDateTime) -> Result<Self::Offset, Self::OffsetError>;

  /// Attach this timezone's offset to the supplied UTC calendar reading.
  ///
  /// # Errors
  ///
  /// Returns the error from looking up the offset for the UTC instant.
  fn resolve_utc_datetime(&self, utc: NaiveDateTime) -> Result<DateTime<Self>, Self::OffsetError> {
    self
      .offset_from_utc_datetime(utc)
      .map(|offset| DateTime::from_naive_utc_and_offset(utc, offset))
  }
}

#[cfg(test)]
mod tests {
  use core::convert::Infallible;

  use super::*;

  /// The original candidate strings survive a failed unique lookup in chronological order.
  type UniqueMapping = Result<String, MappedLocalTime<String>>;

  #[test]
  fn unique_returns_the_gap_or_both_owned_fold_candidates() -> crate::ComparisonTest<[UniqueMapping; 3]> {
    let fold = MappedLocalTime::Ambiguous("first".to_owned(), "second".to_owned());
    let observed = [
      MappedLocalTime::Single("only".to_owned()).unique(),
      MappedLocalTime::None.unique(),
      fold.clone().unique(),
    ];
    strict_test_support::ensure_eq(
      observed,
      [Ok("only".to_owned()), Err(MappedLocalTime::None), Err(fold)],
      "unique mappings retain both candidates or the original gap",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Earliest and latest choices as UTC timestamps for a fold, a gap and an ordinary reading.
  type LocalChoices = Option<[(Option<i64>, Option<i64>); 3]>;

  #[test]
  fn chronological_choices_distinguish_a_fold_from_a_gap() -> crate::ComparisonTest<LocalChoices> {
    let choices = crate::DstTester::new().map(|zone| {
      let fold = crate::zoned_reading(&zone, (2022, 4, 15), (1, 30, 0, 0));
      let gap = crate::zoned_reading(&zone, (2022, 9, 15), (2, 30, 0, 0));
      let ordinary = Utc.resolve_local_datetime(DateTime::UNIX_EPOCH.naive_utc());
      let fold_seconds = fold.map(|instant| instant.timestamp());
      let gap_seconds = gap.map(|instant| instant.timestamp());
      let ordinary_seconds = ordinary.map(|instant| instant.timestamp());
      [fold_seconds, gap_seconds, ordinary_seconds].map(|mapping| (mapping.earliest(), mapping.latest()))
    });
    strict_test_support::ensure_eq(
      choices,
      Some([(Some(1_649_953_800), Some(1_649_957_400)), (None, None), (Some(0), Some(0))]),
      "an ambiguous wall time has ordered instants, while a gap has neither choice",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Both directions of the timezone mapping at the public datetime limits.
  type Endpoint = (NaiveDateTime, DateTime<FixedOffset>, MappedLocalTime<DateTime<FixedOffset>>);

  #[test]
  fn test_fixed_offset_min_max_dates() -> crate::PredicateTest<Vec<Option<[Endpoint; 2]>>> {
    let samples: Vec<_> = (-82_800..=82_800)
      .step_by(3600)
      .map(|seconds| {
        let zone = FixedOffset::east_opt(seconds)?;
        Some([NaiveDateTime::MIN, NaiveDateTime::MAX].map(|end| {
          let Ok(utc) = zone.resolve_utc_datetime(end);
          (end, utc, zone.resolve_local_datetime(end))
        }))
      })
      .collect();
    let preserves_endpoint = |&(end, utc, mapping): &Endpoint| {
      let target = end.checked_sub_offset(*utc.offset());
      utc.naive_utc() == end
        && match (mapping, target) {
          (MappedLocalTime::None, None) => true,
          (MappedLocalTime::Single(local), Some(expected)) => {
            local.naive_utc() == expected && local.naive_local() == Some(end) && local.offset() == utc.offset()
          }
          _ => false,
        }
    };
    strict_test_support::ensure_that(
      samples,
      "UTC endpoints keep their instant and fixed-offset local endpoints require a representable UTC value",
      |cases| {
        cases
          .iter()
          .all(|case| case.as_ref().is_some_and(|ends| ends.iter().all(preserves_endpoint)))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Source count, resolved UTC instant, and expected calendar representation.
  type NegativeTimestamp = (i64, Result<Option<DateTime<Utc>>, Infallible>, &'static str);

  #[test]
  fn negative_subsecond_timestamps_resolve_before_the_epoch() -> Result<(), strict_test_support::PredicateFailure<Vec<NegativeTimestamp>>> {
    let millis = [
      (-1000, "1969-12-31 23:59:59 UTC"),
      (-7000, "1969-12-31 23:59:53 UTC"),
      (-7001, "1969-12-31 23:59:52.999 UTC"),
      (-7003, "1969-12-31 23:59:52.997 UTC"),
      (-999, "1969-12-31 23:59:59.001 UTC"),
      (-1, "1969-12-31 23:59:59.999 UTC"),
      (-60_000, "1969-12-31 23:59:00 UTC"),
      (-3_600_000, "1969-12-31 23:00:00 UTC"),
    ];
    let micros = [
      (-1_000_000, "1969-12-31 23:59:59 UTC"),
      (-999_999, "1969-12-31 23:59:59.000001 UTC"),
      (-1, "1969-12-31 23:59:59.999999 UTC"),
      (-60_000_000, "1969-12-31 23:59:00 UTC"),
      (-3_600_000_000, "1969-12-31 23:00:00 UTC"),
    ];
    let nanos = [
      (-1_000_000_000, "1969-12-31 23:59:59 UTC"),
      (-999_999_999, "1969-12-31 23:59:59.000000001 UTC"),
      (-1, "1969-12-31 23:59:59.999999999 UTC"),
      (-60_000_000_000, "1969-12-31 23:59:00 UTC"),
      (-3_600_000_000_000, "1969-12-31 23:00:00 UTC"),
    ];
    let observations = millis
      .into_iter()
      .map(|(count, text)| (count, Utc.timestamp_millis_opt(count), text))
      .chain(
        micros
          .into_iter()
          .map(|(count, text)| (count, Utc.timestamp_micros(count), text)),
      )
      .chain(
        nanos
          .into_iter()
          .map(|(count, text)| (count, Utc.timestamp_nanos(count).map(Some), text)),
      )
      .collect::<Vec<_>>();
    strict_test_support::ensure_that(observations, "negative timestamp fractions and minute boundaries", |rows| {
      rows
        .iter()
        .all(|&(_, ref mapping, expected)| matches!(mapping, Ok(Some(instant)) if instant.to_string() == expected))
    })
    .map(drop)
  }

  #[test]
  fn nanosecond_limits_round_trip() -> crate::PredicateTest<[DateTime<Utc>; 3]> {
    let nanos = [i64::MAX, 0, i64::MIN];
    let observed = nanos.map(|stamp| {
      let Ok(instant) = Utc.timestamp_nanos(stamp);
      instant
    });
    strict_test_support::ensure_that(observed, "full signed nanosecond range", |readings| {
      readings
        .iter()
        .zip(nanos)
        .all(|(instant, expected)| instant.timestamp_nanos_opt() == Some(expected))
    })
    .map(drop)
    .map_err(Box::new)
  }
}
