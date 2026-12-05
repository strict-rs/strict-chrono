// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! ISO 8601 time without timezone.

use core::fmt;
use core::ops::Add;
use core::ops::AddAssign;
use core::ops::Sub;
use core::ops::SubAssign;
use core::str;
use core::time::Duration;

use crate::FixedOffset;
use crate::SecondsFormat;
use crate::TimeDelta;
use crate::Timelike;
use crate::format::Fixed;
use crate::format::Item;
use crate::format::Numeric;
use crate::format::Pad;
use crate::format::ParseError;
use crate::format::ParseResult;
use crate::format::Parsed;
use crate::format::StrftimeItems;
use crate::format::parse;
use crate::format::parse_and_remainder;
use crate::try_opt;
use crate::wide_i32;

/// Serde support for a clock time without a timezone.
#[cfg(feature = "serde")]
mod serde;

#[cfg(test)]
mod tests;

crate::ordered_archive! {
/// ISO 8601 time without timezone.
/// Allows for the nanosecond precision and optional leap second representation.
///
/// # Leap Second Handling
///
/// Since 1960s, the manmade atomic clock has been so accurate that
/// it is much more accurate than Earth's own motion.
/// It became desirable to define the civil time in terms of the atomic clock,
/// but that risks the desynchronization of the civil time from Earth.
/// To account for this, the designers of the Coordinated Universal Time (UTC)
/// made that the UTC should be kept within 0.9 seconds of the observed Earth-bound time.
/// When the mean solar day is longer than the ideal (86,400 seconds),
/// the error slowly accumulates and it is necessary to add a **leap second**
/// to slow the UTC down a bit.
/// (We may also remove a second to speed the UTC up a bit, but it never happened.)
/// The leap second, if any, follows 23:59:59 of June 30 or December 31 in the UTC.
///
/// Fast forward to the 21st century,
/// we have seen 26 leap seconds from January 1972 to December 2015.
/// Yes, 26 seconds. Probably you can read this paragraph within 26 seconds.
/// But those 26 seconds, and possibly more in the future, are never predictable,
/// and whether to add a leap second or not is known only before 6 months.
/// Internet-based clocks (via NTP) do account for known leap seconds,
/// but the system API normally doesn't (and often can't, with no network connection)
/// and there is no reliable way to retrieve leap second information.
///
/// Chrono does not try to accurately implement leap seconds; it is impossible.
/// Rather, **it allows for leap seconds but behaves as if there are *no other* leap seconds.**
/// Various operations will ignore any possible leap second(s)
/// except when any of the operands were actually leap seconds.
///
/// If you cannot tolerate this behavior,
/// you must use a separate `TimeZone` for the International Atomic Time (TAI).
/// TAI is like UTC but has no leap seconds, and thus slightly differs from UTC.
/// Chrono does not yet provide such implementation, but it is planned.
///
/// ## Representing Leap Seconds
///
/// The leap second is indicated via fractional seconds more than 1 second.
/// This makes possible to treat a leap second as the prior non-leap second
/// if you don't care about sub-second accuracy.
/// You should use the proper formatting to get the raw leap second.
///
/// All methods accepting fractional seconds will accept such values.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
/// use chrono::NaiveTime;
/// use chrono::Timelike;
///
/// let time = NaiveTime::from_hms_milli_opt(8, 59, 59, 1_000);
///
/// let local =
///   NaiveDate::from_ymd_opt(2015, 7, 1).and_then(|day| day.and_hms_micro_opt(8, 59, 59, 1_000_000));
///
/// let utc = NaiveDate::from_ymd_opt(2015, 6, 30)
///   .and_then(|day| day.and_hms_nano_opt(23, 59, 59, 1_000_000_000))
///   .map(|wall| wall.and_utc());
/// strict_test_support::ensure_that(
///   (time, local, utc),
///   "three ways to represent a leap second",
///   |(time, local, utc)| {
///     time.is_some_and(|clock| clock.nanosecond() == 1_000_000_000)
///       && local.is_some_and(|wall| wall.nanosecond() == 1_000_000_000)
///       && utc.is_some_and(|instant| instant.nanosecond() == 1_000_000_000)
///   },
/// )
/// .map(drop)
/// # }
/// ```
///
/// Note that the leap second can happen anytime given an appropriate time zone;
/// 2015-07-01 01:23:60 would be a proper leap second if UTC+01:24 had existed.
/// Practically speaking, though, by the time of the first leap second on 1972-06-30,
/// every time zone offset around the world has standardized to the 5-minute alignment.
///
/// ## Date And Time Arithmetic
///
/// As a concrete example, let's assume that `03:00:60` and `04:00:60` are leap seconds.
/// In reality, of course, leap seconds are separated by at least 6 months.
/// We will also use some intuitive concise notations for the explanation.
///
/// `Time + TimeDelta`
/// (short for [`NaiveTime::overflowing_add_signed`](#method.overflowing_add_signed)):
///
/// - `03:00:00 + 1s = 03:00:01`.
/// - `03:00:59 + 60s = 03:01:59`.
/// - `03:00:59 + 61s = 03:02:00`.
/// - `03:00:59 + 1s = 03:01:00`.
/// - `03:00:60 + 1s = 03:01:00`. Note that the sum is identical to the previous.
/// - `03:00:60 + 60s = 03:01:59`.
/// - `03:00:60 + 61s = 03:02:00`.
/// - `03:00:60.1 + 0.8s = 03:00:60.9`.
///
/// `Time - TimeDelta`
/// (short for [`NaiveTime::overflowing_sub_signed`](#method.overflowing_sub_signed)):
///
/// - `03:00:00 - 1s = 02:59:59`.
/// - `03:01:00 - 1s = 03:00:59`.
/// - `03:01:00 - 60s = 03:00:00`.
/// - `03:00:60 - 60s = 03:00:00`. Note that the result is identical to the previous.
/// - `03:00:60.7 - 0.4s = 03:00:60.3`.
/// - `03:00:60.7 - 0.9s = 03:00:59.8`.
///
/// `Time - Time`
/// (short for [`NaiveTime::signed_duration_since`](#method.signed_duration_since)):
///
/// - `04:00:00 - 03:00:00 = 3600s`.
/// - `03:01:00 - 03:00:00 = 60s`.
/// - `03:00:60 - 03:00:00 = 60s`. Note that the difference is identical to the previous.
/// - `03:00:60.6 - 03:00:59.4 = 1.2s`.
/// - `03:01:00 - 03:00:59.8 = 0.2s`.
/// - `03:01:00 - 03:00:60.5 = 0.5s`. Note that the difference is larger than the previous, even
///   though the leap second clearly follows the previous whole second.
/// - `04:00:60.9 - 03:00:60.1 = (04:00:60.9 - 04:00:00) + (04:00:00 - 03:01:00) + (03:01:00 -
///   03:00:60.1) = 60.9s + 3540s + 0.9s = 3601.8s`.
///
/// In general,
///
/// - `Time + TimeDelta` unconditionally equals to `TimeDelta + Time`.
///
/// - `Time - TimeDelta` unconditionally equals to `Time + (-TimeDelta)`.
///
/// - `Time1 - Time2` unconditionally equals to `-(Time2 - Time1)`.
///
/// - Associativity does not generally hold, because `(Time + TimeDelta1) - TimeDelta2` no longer
///   equals to `Time + (TimeDelta1 - TimeDelta2)` for two positive durations.
///
///     - As a special case, `(Time + TimeDelta) - TimeDelta` also does not equal to `Time`.
///
///     - If you can assume that all durations have the same sign, however, then the associativity
///       holds: `(Time + TimeDelta1) + TimeDelta2` equals to `Time + (TimeDelta1 + TimeDelta2)` for
///       two positive durations.
///
/// ## Reading And Writing Leap Seconds
///
/// The "typical" leap seconds on the minute boundary are
/// correctly handled both in the formatting and parsing.
/// The leap second in the human-readable representation
/// will be represented as the second part being 60, as required by ISO 8601.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
///
/// let rendered = NaiveDate::from_ymd_opt(2015, 6, 30)
///   .and_then(|date| date.and_hms_milli_opt(23, 59, 59, 1_000))
///   .map(|wall| format!("{:?}", wall.and_utc()));
/// strict_test_support::ensure_eq(
///   rendered,
///   Some("2015-06-30T23:59:60Z".to_owned()),
///   "UTC leap second",
/// )
/// .map(drop)
/// # }
/// ```
///
/// There are hypothetical leap seconds not on the minute boundary nevertheless supported by Chrono.
/// They are allowed for the sake of completeness and consistency; there were several "exotic" time
/// zone offsets with fractional minutes prior to UTC after all.
/// For such cases the human-readable representation is ambiguous and would be read back to the next
/// non-leap second.
///
/// A `NaiveTime` with a leap second that is not on a minute boundary can only be created from a
/// [`DateTime`](crate::DateTime) with fractional minutes as offset, or using
/// [`Timelike::with_nanosecond()`].
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::FixedOffset;
/// use chrono::NaiveDate;
/// use chrono::TimeZone;
///
/// let paramaribo_pre1945 = FixedOffset::east_opt(-13_236); // -03:40:36
/// let leap_sec_2015 =
///   NaiveDate::from_ymd_opt(2015, 6, 30).and_then(|date| date.and_hms_milli_opt(23, 59, 59, 1_000));
/// let next_sec = NaiveDate::from_ymd_opt(2015, 7, 1).and_then(|date| date.and_hms_opt(0, 0, 0));
///
/// let readings = paramaribo_pre1945.zip(leap_sec_2015.zip(next_sec)).map(|(zone, (leap, next))| {
///   let Ok(leap) = zone.resolve_utc_datetime(leap);
///   let Ok(next) = zone.resolve_utc_datetime(next);
///   let times = [leap.time(), next.time()];
///   (
///     times,
///     [format!("{leap:?}"), format!("{next:?}")],
///     times.map(|time| [format!("{time:?}"), time.to_string()]),
///   )
/// });
/// strict_test_support::ensure_that(
///   readings,
///   "two distinct local readings can render alike",
///   |result| {
///     result.as_ref().is_some_and(|([leap, next], datetimes, clocks)| {
///       leap != next
///         && datetimes.each_ref().map(String::as_str) == ["2015-06-30T20:19:24-03:40:36"; 2]
///         && clocks.each_ref().map(|pair| pair.each_ref().map(String::as_str))
///           == [["20:19:24"; 2]; 2]
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
///
/// Since Chrono alone cannot determine any existence of leap seconds,
/// **there is absolutely no guarantee that the leap second read has actually happened**.
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Copy, Clone)]
pub struct NaiveTime {
  /// Whole non-leap seconds from midnight.
  secs: u32,
  /// Nanoseconds following the stored second, including the extra billion during a leap second.
  frac: u32,
}
}

#[cfg(feature = "arbitrary")]
impl arbitrary::Arbitrary<'_> for NaiveTime {
  fn arbitrary(input: &mut arbitrary::Unstructured<'_>) -> arbitrary::Result<Self> {
    let minute = input.int_in_range(0_u32..=1439)?;
    let second = input.int_in_range(0_u32..=60)?;
    let fraction = input.int_in_range(0_u32..=999_999_999)?;
    let nanosecond = if second == 60 {
      fraction.saturating_add(1_000_000_000)
    } else {
      fraction
    };
    Self::from_hms_nano_opt(minute.div_euclid(60), minute.rem_euclid(60), second.min(59), nanosecond)
      .ok_or(arbitrary::Error::IncorrectFormat)
  }
}

impl NaiveTime {
  /// Makes a new `NaiveTime` from hour, minute and second.
  ///
  /// For a [leap second](#leap-second-handling), use a fractional-second constructor.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute and/or second.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// let inputs = [(0, 0, 0), (23, 59, 59), (24, 0, 0), (23, 60, 0), (23, 59, 60)];
  /// let times = inputs.map(|(h, m, s)| NaiveTime::from_hms_opt(h, m, s));
  /// strict_test_support::ensure_that(
  ///   times,
  ///   "whole-second clock bounds",
  ///   |[midnight, last, hour, minute, second]| {
  ///     midnight == &Some(NaiveTime::MIN)
  ///       && last.is_some_and(|time| time.num_seconds_from_midnight() == 86_399)
  ///       && [hour, minute, second].into_iter().all(Option::is_none)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_hms_opt(hour: u32, min: u32, sec: u32) -> Option<Self> {
    Self::from_hms_nano_opt(hour, min, sec, 0)
  }

  /// Makes a new `NaiveTime` from hour, minute, second and millisecond.
  ///
  /// Milliseconds from 1,000 through 1,999 represent a [leap second](#leap-second-handling) when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or millisecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (0, 0, 0, 0),
  ///   (23, 59, 59, 999),
  ///   (23, 59, 59, 1_999),
  ///   (24, 0, 0, 0),
  ///   (23, 60, 0, 0),
  ///   (23, 59, 60, 0),
  ///   (23, 59, 59, 2_000),
  /// ];
  /// let clocks = inputs.map(|(h, m, s, millis)| NaiveTime::from_hms_milli_opt(h, m, s, millis));
  /// strict_test_support::ensure_that(
  ///   clocks,
  ///   "milliseconds extend through a leap second",
  ///   |[midnight, regular, leap, hour, minute, second, fraction]| {
  ///     midnight == &Some(NaiveTime::MIN)
  ///       && regular.is_some_and(|clock| clock.nanosecond() == 999_000_000)
  ///       && leap.is_some_and(|clock| clock.nanosecond() == 1_999_000_000)
  ///       && [hour, minute, second, fraction].into_iter().all(Option::is_none)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes checked millisecond input with the same leap-second rules as nanosecond construction"
  )]
  pub const fn from_hms_milli_opt(hour: u32, min: u32, sec: u32, milli: u32) -> Option<Self> {
    let nano = try_opt!(milli.checked_mul(1_000_000));
    Self::from_hms_nano_opt(hour, min, sec, nano)
  }

  /// Makes a new `NaiveTime` from hour, minute, second and microsecond.
  ///
  /// Microseconds from 1,000,000 through 1,999,999 represent a [leap second](#leap-second-handling) when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or microsecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (0, 0, 0, 0),
  ///   (23, 59, 59, 999_999),
  ///   (23, 59, 59, 1_999_999),
  ///   (24, 0, 0, 0),
  ///   (23, 60, 0, 0),
  ///   (23, 59, 60, 0),
  ///   (23, 59, 59, 2_000_000),
  /// ];
  /// let clocks = inputs.map(|(h, m, s, micros)| NaiveTime::from_hms_micro_opt(h, m, s, micros));
  /// strict_test_support::ensure_that(
  ///   clocks,
  ///   "microseconds extend through a leap second",
  ///   |[midnight, regular, leap, hour, minute, second, fraction]| {
  ///     midnight == &Some(NaiveTime::MIN)
  ///       && regular.is_some_and(|clock| clock.nanosecond() == 999_999_000)
  ///       && leap.is_some_and(|clock| clock.nanosecond() == 1_999_999_000)
  ///       && [hour, minute, second, fraction].into_iter().all(Option::is_none)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes checked microsecond input with the same leap-second rules as nanosecond construction"
  )]
  pub const fn from_hms_micro_opt(hour: u32, min: u32, sec: u32, micro: u32) -> Option<Self> {
    let nano = try_opt!(micro.checked_mul(1_000));
    Self::from_hms_nano_opt(hour, min, sec, nano)
  }

  /// Makes a new `NaiveTime` from hour, minute, second and nanosecond.
  ///
  /// The nanosecond part is allowed to exceed 1,000,000,000 in order to represent a
  /// [leap second](#leap-second-handling), but only when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or nanosecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (0, 0, 0, 0),
  ///   (23, 59, 59, 999_999_999),
  ///   (23, 59, 59, 1_999_999_999),
  ///   (24, 0, 0, 0),
  ///   (23, 60, 0, 0),
  ///   (23, 59, 60, 0),
  ///   (23, 59, 59, 2_000_000_000),
  /// ];
  /// let clocks = inputs.map(|(h, m, s, nanos)| NaiveTime::from_hms_nano_opt(h, m, s, nanos));
  /// strict_test_support::ensure_that(
  ///   clocks,
  ///   "nanoseconds extend through a leap second",
  ///   |[midnight, regular, leap, hour, minute, second, fraction]| {
  ///     midnight == &Some(NaiveTime::MIN)
  ///       && regular.is_some_and(|clock| clock.nanosecond() == 999_999_999)
  ///       && leap.is_some_and(|clock| clock.nanosecond() == 1_999_999_999)
  ///       && [hour, minute, second, fraction].into_iter().all(Option::is_none)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_hms_nano_opt(hour: u32, min: u32, sec: u32, nano: u32) -> Option<Self> {
    if hour >= 24 || min >= 60 || sec >= 60 {
      return None;
    }
    let seconds = hour
      .saturating_mul(3600)
      .saturating_add(min.saturating_mul(60))
      .saturating_add(sec);
    Self::from_num_seconds_from_midnight_opt(seconds, nano)
  }

  /// Makes a new `NaiveTime` from the number of seconds since midnight and nanosecond.
  ///
  /// The nanosecond part is allowed to exceed 1,000,000,000 in order to represent a
  /// [leap second](#leap-second-handling), but only when `secs % 60 == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid number of seconds and/or nanosecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (0, 0),
  ///   (86_399, 999_999_999),
  ///   (86_399, 1_999_999_999),
  ///   (86_400, 0),
  ///   (86_399, 2_000_000_000),
  /// ];
  /// let clocks =
  ///   inputs.map(|(seconds, nanos)| NaiveTime::from_num_seconds_from_midnight_opt(seconds, nanos));
  /// strict_test_support::ensure_that(
  ///   clocks,
  ///   "counted seconds stop before the next midnight",
  ///   |[midnight, last, leap, beyond_day, beyond_leap]| {
  ///     midnight == &Some(NaiveTime::MIN)
  ///       && last.is_some_and(|clock| clock.nanosecond() == 999_999_999)
  ///       && leap.is_some_and(|clock| clock.nanosecond() == 1_999_999_999)
  ///       && beyond_day.is_none()
  ///       && beyond_leap.is_none()
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_num_seconds_from_midnight_opt(secs: u32, nano: u32) -> Option<Self> {
    if secs >= 86_400 || nano >= 2_000_000_000 || (nano >= 1_000_000_000 && secs.rem_euclid(60) != 59) {
      return None;
    }
    Some(Self {
      secs,
      frac: nano,
    })
  }

  /// Parses a string with the specified format string and returns a new `NaiveTime`.
  /// See the [`format::strftime` module](crate::format::strftime)
  /// on the supported escape sequences.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  ///
  /// let parsed = [("23:56:04", "%H:%M:%S"), ("pm012345.6789", "%p%I%M%S%.f")]
  ///   .map(|(text, pattern)| NaiveTime::parse_from_str(text, pattern));
  /// let expected = [
  ///   NaiveTime::from_hms_opt(23, 56, 4),
  ///   NaiveTime::from_hms_micro_opt(13, 23, 45, 678_900),
  /// ];
  /// strict_test_support::ensure_that(parsed, "explicit 24-hour and AM/PM formats", |results| {
  ///   results
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(result, clock)| result.as_ref().is_ok_and(|time| Some(*time) == clock))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Date and offset is ignored for the purpose of parsing.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveTime;
  /// let reading = NaiveTime::parse_from_str("2014-5-17T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z");
  /// strict_test_support::ensure_that(reading, "the parsed clock is local", |result| {
  ///   result
  ///     .as_ref()
  ///     .is_ok_and(|time| Some(*time) == NaiveTime::from_hms_opt(12, 34, 56))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// [Leap seconds](#leap-second-handling) are correctly handled by
  /// treating any time of the form `hh:mm:60` as a leap second.
  /// (This equally applies to the formatting, so the round trip is possible.)
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveTime;
  /// let reading = NaiveTime::parse_from_str("08:59:60.123", "%H:%M:%S%.f");
  /// strict_test_support::ensure_that(
  ///   reading,
  ///   "second 60 becomes an extended fraction",
  ///   |result| {
  ///     result
  ///       .as_ref()
  ///       .is_ok_and(|time| Some(*time) == NaiveTime::from_hms_milli_opt(8, 59, 59, 1_123))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Missing seconds are assumed to be zero,
  /// but out-of-bound times or insufficient fields are errors otherwise.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveTime;
  /// let inputs = [
  ///   ("7:15", "%H:%M"),
  ///   ("04m33s", "%Mm%Ss"),
  ///   ("12", "%H"),
  ///   ("17:60", "%H:%M"),
  ///   ("24:00:00", "%H:%M:%S"),
  /// ];
  /// let parsed = inputs.map(|(text, pattern)| NaiveTime::parse_from_str(text, pattern));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "the hour and minute must be present and valid",
  ///   |[valid, no_hour, no_minute, bad_minute, bad_hour]| {
  ///     valid
  ///       .as_ref()
  ///       .is_ok_and(|time| Some(*time) == NaiveTime::from_hms_opt(7, 15, 0))
  ///       && [no_hour, no_minute, bad_minute, bad_hour].into_iter().all(Result::is_err)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// All parsed fields should be consistent to each other, otherwise it's an error.
  /// Here `%H` is for 24-hour clocks, unlike `%I`,
  /// and thus can be independently determined without AM/PM.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveTime;
  /// let reading = NaiveTime::parse_from_str("13:07 AM", "%H:%M %p");
  /// strict_test_support::ensure_that(reading, "13:07 conflicts with AM", Result::is_err).map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the input does not match the entire format or its fields do not
  /// determine a valid time.
  #[allow(
    clippy::single_call_fn,
    reason = "exposes whole-input parsing for a civil time with field consistency and the user-selected format"
  )]
  pub fn parse_from_str(input: &str, fmt: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_naive_time()
  }

  /// Parses a string from a user-specified format into a new `NaiveTime` value, and a slice with
  /// the remaining portion of the string.
  /// See the [`format::strftime` module](crate::format::strftime)
  /// on the supported escape sequences.
  ///
  /// Similar to [`parse_from_str`](#method.parse_from_str).
  ///
  /// # Example
  ///
  /// ```rust
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveTime};
  /// let reading = NaiveTime::parse_and_remainder("3h4m33s trailing text", "%-Hh%-Mm%-Ss");
  /// strict_test_support::ensure_that(
  ///   reading,
  ///   "the clock is parsed and the suffix remains",
  ///   |result| {
  ///     result.as_ref().is_ok_and(|(time, remainder)| {
  ///       Some(*time) == NaiveTime::from_hms_opt(3, 4, 33) && *remainder == " trailing text"
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the matched prefix is malformed or its fields do not determine a
  /// valid time.
  pub fn parse_and_remainder<'a>(input: &'a str, fmt: &str) -> ParseResult<(Self, &'a str)> {
    let mut parsed = Parsed::new();
    let remainder = parse_and_remainder(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_naive_time().map(|clock_time| (clock_time, remainder))
  }

  /// Adds given `TimeDelta` to the current time, and also returns the number of *seconds*
  /// in the integral number of days ignored from the addition.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::TimeDelta;
  ///
  /// let start = NaiveTime::from_hms_opt(3, 4, 5);
  /// let readings = [11, 23, -7].map(|hours| {
  ///   start
  ///     .zip(TimeDelta::try_hours(hours))
  ///     .map(|(clock, delta)| clock.overflowing_add_signed(delta))
  /// });
  /// let expected = [(14, 0), (2, 86_400), (20, -86_400)]
  ///   .map(|(hour, carry)| NaiveTime::from_hms_opt(hour, 4, 5).map(|clock| (clock, carry)));
  /// strict_test_support::ensure_eq(readings, expected, "addition reports the signed day carry")
  ///   .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn overflowing_add_signed(self, rhs: TimeDelta) -> (Self, i64) {
    let mut seconds = wide_i32(self.secs.cast_signed());
    let mut fraction = self.frac.cast_signed();
    let secs_to_add = rhs.num_seconds();
    let frac_to_add = rhs.subsec_nanos();

    // Check if `self` is a leap second and adding `rhs` would escape that leap second.
    // If that is the case, update `frac` and `secs` to involve no leap second.
    // If it stays within the leap second or the second before, and only adds a fractional
    // second, just do that and return (this way the rest of the code can ignore leap seconds).
    if fraction >= 1_000_000_000 {
      if secs_to_add > 0 || (frac_to_add > 0 && fraction >= 2_000_000_000_i32.saturating_sub(frac_to_add)) {
        fraction = fraction.saturating_sub(1_000_000_000);
      } else if secs_to_add < 0 {
        fraction = fraction.saturating_sub(1_000_000_000);
        seconds = seconds.saturating_add(1);
      } else {
        return (
          Self {
            secs: self.secs,
            frac: fraction.saturating_add(frac_to_add).cast_unsigned(),
          },
          0,
        );
      }
    }

    let subsecond = fraction.saturating_add(frac_to_add);
    let total = seconds
      .saturating_add(secs_to_add)
      .saturating_add(wide_i32(subsecond.div_euclid(1_000_000_000)));
    let (days, within_day) = Self::split_day(total);
    (
      Self {
        secs: within_day,
        frac: subsecond.rem_euclid(1_000_000_000).cast_unsigned(),
      },
      days.saturating_mul(86_400),
    )
  }

  /// Split a signed Unix-second count at midnight. Its Euclidean remainder fits in 17 bits.
  pub(crate) const fn split_day(seconds: i64) -> (i64, u32) {
    let within_day = seconds.rem_euclid(86_400);
    (seconds.div_euclid(86_400), Self::seconds_of_day(within_day.cast_unsigned()))
  }

  /// A full calendar day in nanoseconds.
  pub(crate) const NANOS_PER_DAY: i64 = 86_400_000_000_000;

  /// Extract the time of day from a signed Unix nanosecond count, including negative fractional
  /// seconds.
  #[allow(
    clippy::single_call_fn,
    reason = "owns the normalized clock remainder of negative Unix timestamps and the packed time-of-day representation"
  )]
  pub(crate) const fn time_at_unix_nanos(timestamp: i64) -> Self {
    let elapsed = Duration::from_nanos(timestamp.rem_euclid(Self::NANOS_PER_DAY).cast_unsigned());
    Self {
      secs: Self::seconds_of_day(elapsed.as_secs()),
      frac: elapsed.subsec_nanos(),
    }
  }

  /// The low three bytes contain every second within a civil day.
  const fn seconds_of_day(within_day: u64) -> u32 {
    let [least, middle, high, ..] = within_day.to_le_bytes();
    u32::from_le_bytes([least, middle, high, 0])
  }

  /// Subtracts given `TimeDelta` from the current time, and also returns the number of *seconds*
  /// in the integral number of days ignored from the subtraction.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveTime;
  /// use chrono::TimeDelta;
  ///
  /// let start = NaiveTime::from_hms_opt(3, 4, 5);
  /// let readings = [2, 17, -22].map(|hours| {
  ///   start
  ///     .zip(TimeDelta::try_hours(hours))
  ///     .map(|(clock, delta)| clock.overflowing_sub_signed(delta))
  /// });
  /// let expected = [(1, 0), (10, 86_400), (1, -86_400)]
  ///   .map(|(hour, carry)| NaiveTime::from_hms_opt(hour, 4, 5).map(|clock| (clock, carry)));
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   expected,
  ///   "subtraction reports the seconds discarded",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn overflowing_sub_signed(self, rhs: TimeDelta) -> (Self, i64) {
    let (time, discarded_seconds) = self.overflowing_add_signed(rhs.negated());
    (time, discarded_seconds.saturating_neg())
  }

  /// Subtracts another `NaiveTime` from the current time.
  /// Returns a `TimeDelta` within +/- 1 day.
  /// This does not overflow or underflow at all.
  ///
  /// As a part of Chrono's [leap second handling](#leap-second-handling),
  /// the subtraction assumes that **there is no leap second ever**,
  /// except when any of the `NaiveTime`s themselves represents a leap second
  /// in which case the assumption becomes that
  /// **there are exactly one (or two) leap second(s) ever**.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::TimeDelta;
  /// # fn main() -> impl std::process::Termination {
  /// let end = NaiveTime::from_hms_milli_opt(3, 5, 7, 900);
  /// let starts = [
  ///   (3, 5, 7, 900),
  ///   (3, 5, 7, 875),
  ///   (3, 5, 6, 925),
  ///   (3, 5, 0, 900),
  ///   (3, 0, 7, 900),
  ///   (0, 5, 7, 900),
  ///   (4, 5, 7, 900),
  ///   (2, 4, 6, 800),
  /// ];
  /// let elapsed = starts.map(|(hour, minute, second, millis)| {
  ///   let start = NaiveTime::from_hms_milli_opt(hour, minute, second, millis)?;
  ///   Some(end?.signed_duration_since(start))
  /// });
  /// let expected = [0, 25, 975, 7_000, 300_000, 10_800_000, -3_600_000, 3_661_100];
  /// strict_test_support::ensure_eq(
  ///   elapsed,
  ///   expected.map(TimeDelta::try_milliseconds),
  ///   "signed elapsed times",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds are handled, but the subtraction assumes that
  /// there were no other leap seconds happened.
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::TimeDelta;
  /// # fn main() -> impl std::process::Termination {
  /// let elapsed = || {
  ///   let hour = NaiveTime::from_hms_opt(3, 0, 0)?;
  ///   let ordinary = NaiveTime::from_hms_opt(3, 0, 59)?;
  ///   let leap = NaiveTime::from_hms_milli_opt(3, 0, 59, 1_000)?;
  ///   let halfway = NaiveTime::from_hms_milli_opt(3, 0, 59, 1_500)?;
  ///   let earlier_leap = NaiveTime::from_hms_milli_opt(2, 59, 59, 1_000)?;
  ///   Some([
  ///     leap.signed_duration_since(ordinary),
  ///     halfway.signed_duration_since(ordinary),
  ///     leap.signed_duration_since(hour),
  ///     hour.signed_duration_since(earlier_leap),
  ///     leap.signed_duration_since(earlier_leap),
  ///   ])
  /// };
  /// let expected =
  ///   [1_000_000, 1_500_000, 60_000_000, 1_000_000, 61_000_000].map(TimeDelta::microseconds);
  /// strict_test_support::ensure_eq(elapsed(), Some(expected), "elapsed leap seconds").map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn signed_duration_since(self, rhs: Self) -> TimeDelta {
    self.difference_with_days(rhs, 0)
  }

  /// Combine a whole-day difference with these clock readings, counting a leap second present at
  /// either endpoint.
  pub(super) const fn difference_with_days(self, rhs: Self, days: i32) -> TimeDelta {
    //     |    |    :leap|    |    |    |    |    |    |    :leap|    |
    //     |    |    :    |    |    |    |    |    |    |    :    |    |
    // ----+----+-----*---+----+----+----+----+----+----+-------*-+----+----
    //          |   `rhs` |                             |    `self`
    //          |======================================>|       |
    //          |     |  `self.secs - rhs.secs`         |`self.frac`
    //          |====>|   |                             |======>|
    //      `rhs.frac`|========================================>|
    //          |     |   |        `self - rhs`         |       |

    let seconds = self.secs.cast_signed().saturating_sub(rhs.secs.cast_signed());
    let fraction = self.frac.cast_signed().saturating_sub(rhs.frac.cast_signed());
    let adjusted = if self.secs > rhs.secs && rhs.frac >= 1_000_000_000 {
      seconds.saturating_add(1)
    } else if self.secs < rhs.secs && self.frac >= 1_000_000_000 {
      seconds.saturating_sub(1)
    } else {
      seconds
    };
    TimeDelta::from_calendar_parts(days, adjusted, fraction)
  }

  /// Adds given `FixedOffset` to the current time, and returns the number of days that should be
  /// added to a date as a result of the offset (either `-1`, `0`, or `1` because the offset is
  /// always less than 24h).
  ///
  /// This method is similar to [`overflowing_add_signed`](#method.overflowing_add_signed), but
  /// preserves leap seconds.
  pub(super) const fn overflowing_add_offset(self, offset: FixedOffset) -> (Self, i32) {
    self.shift_by_offset(offset.local_minus_utc())
  }

  /// Subtracts given `FixedOffset` from the current time, and returns the number of days that
  /// should be added to a date as a result of the offset (either `-1`, `0`, or `1` because the
  /// offset is always less than 24h).
  ///
  /// This method is similar to [`overflowing_sub_signed`](#method.overflowing_sub_signed), but
  /// preserves leap seconds.
  pub(super) const fn overflowing_sub_offset(self, offset: FixedOffset) -> (Self, i32) {
    self.shift_by_offset(offset.utc_minus_local())
  }

  /// Shift whole seconds across midnight while retaining the original leap-second fraction.
  const fn shift_by_offset(self, displacement: i32) -> (Self, i32) {
    let total = self.secs.cast_signed().saturating_add(displacement);
    (
      Self {
        secs: total.rem_euclid(86_400).cast_unsigned(),
        frac: self.frac,
      },
      total.div_euclid(86_400),
    )
  }

  #[cfg(feature = "alloc")]
  naive_formatters!(
    self,
    None,
    Some(self),
    "Formats the time with the specified formatting items.",
    "Formats the time with the specified format string.\n\n`%H:%M:%S%.6f` includes the fractional second to six digits. `%-I:%M %p` uses \
     an unpadded twelve-hour clock and a meridiem marker."
  );

  /// Clock fields with second 60 for a leap second and a fraction below one second.
  pub(crate) const fn display_parts(self) -> (u32, u32, u32, u32) {
    let (hour, minute, second) = self.hms();
    (
      hour,
      minute,
      second.saturating_add(self.frac.div_euclid(1_000_000_000)),
      self.frac.rem_euclid(1_000_000_000),
    )
  }

  /// Write hours, minutes, and seconds with the requested fractional precision.
  pub(crate) fn write_hms(self, writer: &mut (impl fmt::Write + ?Sized), precision: SecondsFormat) -> fmt::Result {
    let (hour, minute, second, nanos) = self.display_parts();
    write!(writer, "{hour:02}:{minute:02}:{second:02}")?;
    precision.write_fraction(writer, ".", nanos)
  }

  /// Returns a triple of the hour, minute and second numbers.
  pub(crate) const fn hms(self) -> (u32, u32, u32) {
    let minutes = self.secs.div_euclid(60);
    (minutes.div_euclid(60), minutes.rem_euclid(60), self.secs.rem_euclid(60))
  }

  /// Change ordinary clock fields while keeping the original fraction, including a leap second
  /// displaced from a minute boundary by a historical timezone.
  fn with_hms(self, hour: u32, minute: u32, second: u32) -> Option<Self> {
    let whole = Self::from_hms_opt(hour, minute, second)?;
    Some(Self {
      frac: self.frac,
      ..whole
    })
  }

  /// Returns the number of non-leap seconds past the last midnight.
  #[inline]
  pub(crate) const fn whole_seconds(self) -> u32 {
    self.secs
  }

  /// Returns the number of nanoseconds since the whole non-leap second.
  #[inline]
  pub(crate) const fn fractional_nanos(self) -> u32 {
    self.frac
  }

  /// The earliest possible `NaiveTime`
  pub const MIN: Self = Self {
    secs: 0, frac: 0
  };
  /// Last ordinary instant of the calendar day.
  pub(super) const MAX: Self = Self {
    secs: 23 * 3600 + 59 * 60 + 59,
    frac: 999_999_999,
  };
}

impl Timelike for NaiveTime {
  /// Returns the hour number from 0 to 23.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clocks = [
  ///   NaiveTime::from_hms_opt(0, 0, 0),
  ///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
  /// ];
  /// let hours = clocks.map(|clock| clock.as_ref().map(Timelike::hour));
  /// strict_test_support::ensure_eq(hours, [Some(0), Some(23)], "hour of day").map(drop)
  /// # }
  /// ```
  #[inline]
  fn hour(&self) -> u32 {
    self.hms().0
  }

  /// Returns the minute number from 0 to 59.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clocks = [
  ///   NaiveTime::from_hms_opt(0, 0, 0),
  ///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
  /// ];
  /// let minutes = clocks.map(|clock| clock.as_ref().map(Timelike::minute));
  /// strict_test_support::ensure_eq(minutes, [Some(0), Some(56)], "minute of hour").map(drop)
  /// # }
  /// ```
  #[inline]
  fn minute(&self) -> u32 {
    self.hms().1
  }

  /// Returns the second number from 0 to 59.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clocks = [
  ///   NaiveTime::from_hms_opt(0, 0, 0),
  ///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
  /// ];
  /// let seconds = clocks.map(|clock| clock.as_ref().map(Timelike::second));
  /// strict_test_support::ensure_eq(seconds, [Some(0), Some(4)], "second of minute").map(drop)
  /// # }
  /// ```
  ///
  /// This method never returns 60 even when it is a leap second.
  /// ([Why?](#leap-second-handling))
  /// Use the proper [formatting method](#method.format_with_pattern) to get a human-readable representation.
  ///
  /// ```
  /// # #[cfg(feature = "alloc")]
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveTime, Timelike};
  /// let leap = NaiveTime::from_hms_milli_opt(23, 59, 59, 1_000);
  /// let mut text = String::new();
  /// let reading = leap.map(|time| {
  ///   (
  ///     time.second(),
  ///     time.format_with_pattern("%H:%M:%S").write_to(&mut text),
  ///   )
  /// });
  /// strict_test_support::ensure_eq(
  ///   (reading, text),
  ///   (Some((59, Ok(()))), String::from("23:59:60")),
  ///   "stored and displayed seconds",
  /// )
  /// .map(drop)
  /// # }
  /// # #[cfg(not(feature = "alloc"))]
  /// # fn main() {}
  /// ```
  #[inline]
  fn second(&self) -> u32 {
    self.hms().2
  }

  /// Returns the number of nanoseconds since the whole non-leap second.
  /// The range from 1,000,000,000 to 1,999,999,999 represents
  /// the [leap second](#leap-second-handling).
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clocks = [
  ///   NaiveTime::from_hms_opt(0, 0, 0),
  ///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
  /// ];
  /// let nanos = clocks.map(|clock| clock.as_ref().map(Timelike::nanosecond));
  /// strict_test_support::ensure_eq(nanos, [Some(0), Some(12_345_678)], "fractional nanoseconds")
  ///   .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds may have seemingly out-of-range return values.
  /// You can reduce the range with `time.nanosecond() % 1_000_000_000`, or
  /// use the proper [formatting method](#method.format_with_pattern) to get a human-readable representation.
  ///
  /// ```
  /// # #[cfg(feature = "alloc")]
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveTime, Timelike};
  /// let leap = NaiveTime::from_hms_milli_opt(23, 59, 59, 1_000);
  /// let mut text = String::new();
  /// let reading = leap.map(|clock| {
  ///   (
  ///     clock.nanosecond(),
  ///     clock.format_with_pattern("%H:%M:%S%.9f").write_to(&mut text),
  ///   )
  /// });
  /// strict_test_support::ensure_eq(
  ///   (reading, text),
  ///   (
  ///     Some((1_000_000_000, Ok(()))),
  ///     String::from("23:59:60.000000000"),
  ///   ),
  ///   "the display moves the extra second out of the fraction",
  /// )
  /// .map(drop)
  /// # }
  /// # #[cfg(not(feature = "alloc"))]
  /// # fn main() {}
  /// ```
  #[inline]
  fn nanosecond(&self) -> u32 {
    self.fractional_nanos()
  }

  /// Makes a new `NaiveTime` with the hour number changed.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `hour` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clock = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678);
  /// strict_test_support::ensure_eq(
  ///   clock.map(|time| [time.with_hour(7), time.with_hour(24)]),
  ///   Some([NaiveTime::from_hms_nano_opt(7, 56, 4, 12_345_678), None]),
  ///   "an hour must be between zero and twenty-three",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_hour(&self, hour: u32) -> Option<Self> {
    self.with_hms(hour, self.minute(), self.second())
  }

  /// Makes a new `NaiveTime` with the minute number changed.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `minute` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clock = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678);
  /// strict_test_support::ensure_eq(
  ///   clock.map(|time| [time.with_minute(45), time.with_minute(60)]),
  ///   Some([NaiveTime::from_hms_nano_opt(23, 45, 4, 12_345_678), None]),
  ///   "a minute must be between zero and fifty-nine",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_minute(&self, min: u32) -> Option<Self> {
    self.with_hms(self.hour(), min, self.second())
  }

  /// Makes a new `NaiveTime` with the second number changed.
  ///
  /// As with the [`second`](#method.second) method,
  /// the input range is restricted to 0 through 59.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `second` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clock = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678);
  /// strict_test_support::ensure_eq(
  ///   clock.map(|time| [time.with_second(17), time.with_second(60)]),
  ///   Some([NaiveTime::from_hms_nano_opt(23, 56, 17, 12_345_678), None]),
  ///   "a second must be between zero and fifty-nine",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_second(&self, sec: u32) -> Option<Self> {
    self.with_hms(self.hour(), self.minute(), sec)
  }

  /// Makes a new `NaiveTime` with nanoseconds since the whole non-leap second changed.
  ///
  /// As with the [`nanosecond`](#method.nanosecond) method,
  /// the input range can exceed 1,000,000,000 for leap seconds.
  ///
  /// # Errors
  ///
  /// Returns `None` if `nanosecond >= 2,000,000,000`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clock = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678);
  /// strict_test_support::ensure_eq(
  ///   clock.map(|time| [time.with_nanosecond(333_333_333), time.with_nanosecond(2_000_000_000)]),
  ///   Some([NaiveTime::from_hms_nano_opt(23, 56, 4, 333_333_333), None]),
  ///   "a fraction must be less than two billion nanoseconds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds can theoretically follow *any* whole second.
  /// The following would be a proper leap second at the time zone offset of UTC-00:03:57
  /// (there are several historical examples comparable to this "non-sense" offset),
  /// and therefore is allowed.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveTime, Timelike};
  /// let leap = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678)
  ///   .and_then(|clock| clock.with_nanosecond(1_333_333_333));
  /// strict_test_support::ensure_that(leap, "a leap second can occur within the minute", |clock| {
  ///   clock.is_some_and(|time| (time.second(), time.nanosecond()) == (4, 1_333_333_333))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_nanosecond(&self, nano: u32) -> Option<Self> {
    if nano >= 2_000_000_000 {
      return None;
    }
    Some(Self {
      frac: nano,
      ..*self
    })
  }

  /// Returns the number of non-leap seconds past the last midnight.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveTime;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let clocks = [
  ///   NaiveTime::from_hms_opt(1, 2, 3),
  ///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
  ///   NaiveTime::from_hms_milli_opt(23, 59, 59, 1_000),
  /// ];
  /// strict_test_support::ensure_eq(
  ///   clocks.map(|clock| clock.as_ref().map(Timelike::num_seconds_from_midnight)),
  ///   [Some(3_723), Some(86_164), Some(86_399)],
  ///   "the count excludes fractions and the extra leap second",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn num_seconds_from_midnight(&self) -> u32 {
    self.whole_seconds()
  }
}

/// Add `TimeDelta` to `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the addition ignores integral number of days.
///
/// As a part of Chrono's [leap second handling], the addition assumes that **there is no leap
/// second ever**, except when the `NaiveTime` itself represents a leap second in which case the
/// assumption becomes that **there is exactly a single leap second ever**.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveTime;
/// use chrono::TimeDelta;
///
/// let cases = [
///   (0, 0),
///   (0, 1_000),
///   (0, -1_000),
///   (0, 64_000),
///   (0, 24_840_000),
///   (0, 80),
///   (950, 280),
///   (950, -980),
/// ];
/// let readings = cases.map(|(fraction, millis)| {
///   let clock = NaiveTime::from_hms_milli_opt(3, 5, 7, fraction)?;
///   Some(clock + TimeDelta::try_milliseconds(millis)?)
/// });
/// let expected = [
///   (3, 5, 7, 0),
///   (3, 5, 8, 0),
///   (3, 5, 6, 0),
///   (3, 6, 11, 0),
///   (9, 59, 7, 0),
///   (3, 5, 7, 80),
///   (3, 5, 8, 230),
///   (3, 5, 6, 970),
/// ]
/// .map(|(h, m, s, f)| NaiveTime::from_hms_milli_opt(h, m, s, f));
/// strict_test_support::ensure_eq(readings, expected, "adding whole and fractional seconds")
///   .map(drop)
/// # }
/// ```
///
/// The addition wraps around.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::{TimeDelta, NaiveTime};
/// let clock = NaiveTime::from_hms_opt(3, 5, 7);
/// let deltas = [TimeDelta::try_hours(22), TimeDelta::try_hours(-8), TimeDelta::try_days(800)];
/// let readings = deltas.map(|delta| clock.zip(delta).map(|(start, span)| start + span));
/// strict_test_support::ensure_eq(
///   readings,
///   [1, 19, 3].map(|hour| NaiveTime::from_hms_opt(hour, 5, 7)),
///   "adding hours can wrap across midnight",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds are handled, but the addition assumes that it is the only leap second happened.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::{TimeDelta, NaiveTime};
/// let leap = NaiveTime::from_hms_milli_opt(3, 5, 59, 1_300);
/// let readings = [0, -500, 500, 800, 10_000, -10_000, 86_400_000].map(|millis| {
///   leap
///     .zip(TimeDelta::try_milliseconds(millis))
///     .map(|(start, delta)| start + delta)
/// });
/// let expected = [
///   (5, 59, 1_300),
///   (5, 59, 800),
///   (5, 59, 1_800),
///   (6, 0, 100),
///   (6, 9, 300),
///   (5, 50, 300),
///   (5, 59, 300),
/// ]
/// .map(|(minute, second, millis)| NaiveTime::from_hms_milli_opt(3, minute, second, millis));
/// strict_test_support::ensure_eq(readings, expected, "adding time through a leap second").map(drop)
/// # }
/// ```
///
/// [leap second handling]: crate::NaiveTime#leap-second-handling
impl Add<TimeDelta> for NaiveTime {
  type Output = Self;

  #[inline]
  fn add(self, rhs: TimeDelta) -> Self {
    self.overflowing_add_signed(rhs).0
  }
}

/// Add `std::time::Duration` to `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the addition ignores integral number of days.
impl Add<Duration> for NaiveTime {
  type Output = Self;

  #[inline]
  fn add(self, rhs: Duration) -> Self {
    self.overflowing_add_signed(TimeDelta::for_wrapping_clock(rhs)).0
  }
}

/// Add `FixedOffset` to `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the addition ignores integral number of days.
impl Add<FixedOffset> for NaiveTime {
  type Output = Self;

  #[inline]
  fn add(self, rhs: FixedOffset) -> Self {
    self.overflowing_add_offset(rhs).0
  }
}

/// Subtract `TimeDelta` from `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the subtraction ignores integral number of days.
/// This is the same as addition with a negated `TimeDelta`.
///
/// As a part of Chrono's [leap second handling], the subtraction assumes that **there is no leap
/// second ever**, except when the `NaiveTime` itself represents a leap second in which case the
/// assumption becomes that **there is exactly a single leap second ever**.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveTime;
/// use chrono::TimeDelta;
///
/// let cases = [(0, 0), (0, 1_000), (0, 65_000), (0, 7_560_000), (0, 80), (950, 280)];
/// let readings = cases.map(|(fraction, millis)| {
///   let clock = NaiveTime::from_hms_milli_opt(3, 5, 7, fraction)?;
///   Some(clock - TimeDelta::try_milliseconds(millis)?)
/// });
/// let expected = [
///   (3, 5, 7, 0),
///   (3, 5, 6, 0),
///   (3, 4, 2, 0),
///   (0, 59, 7, 0),
///   (3, 5, 6, 920),
///   (3, 5, 7, 670),
/// ]
/// .map(|(h, m, s, f)| NaiveTime::from_hms_milli_opt(h, m, s, f));
/// strict_test_support::ensure_eq(
///   readings,
///   expected,
///   "subtracting whole and fractional seconds",
/// )
/// .map(drop)
/// # }
/// ```
///
/// The subtraction wraps around.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::{TimeDelta, NaiveTime};
/// let clock = NaiveTime::from_hms_opt(3, 5, 7);
/// let deltas = [TimeDelta::try_hours(8), TimeDelta::try_days(800)];
/// let readings = deltas.map(|delta| clock.zip(delta).map(|(start, span)| start - span));
/// strict_test_support::ensure_eq(
///   readings,
///   [19, 3].map(|hour| NaiveTime::from_hms_opt(hour, 5, 7)),
///   "subtracting hours can wrap across midnight",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds are handled, but the subtraction assumes that it is the only leap second happened.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::{TimeDelta, NaiveTime};
/// let leap = NaiveTime::from_hms_milli_opt(3, 5, 59, 1_300);
/// let readings = [0, 200, 500, 60_000, 86_400_000].map(|millis| {
///   leap
///     .zip(TimeDelta::try_milliseconds(millis))
///     .map(|(start, delta)| start - delta)
/// });
/// let expected = [(5, 59, 1_300), (5, 59, 1_100), (5, 59, 800), (5, 0, 300), (6, 0, 300)]
///   .map(|(minute, second, millis)| NaiveTime::from_hms_milli_opt(3, minute, second, millis));
/// strict_test_support::ensure_eq(readings, expected, "subtracting time through a leap second")
///   .map(drop)
/// # }
/// ```
///
/// [leap second handling]: crate::NaiveTime#leap-second-handling
impl Sub<TimeDelta> for NaiveTime {
  type Output = Self;

  #[inline]
  fn sub(self, rhs: TimeDelta) -> Self {
    self.overflowing_sub_signed(rhs).0
  }
}

/// Subtract `std::time::Duration` from `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the subtraction ignores integral number of days.
impl Sub<Duration> for NaiveTime {
  type Output = Self;

  #[inline]
  fn sub(self, rhs: Duration) -> Self {
    self.overflowing_sub_signed(TimeDelta::for_wrapping_clock(rhs)).0
  }
}

/// Assign the wrapped clock reading computed by the corresponding value operator.
///
/// Reuse the same operator for the in-place form so it shares the value form's handling
/// of midnight, whole days, and leap-second fractions.
macro_rules! wrapping_duration_assign {
  ($span:ty) => {
    /// Adds a duration in place, wrapping at midnight and ignoring whole days.
    impl AddAssign<$span> for NaiveTime {
      #[inline]
      fn add_assign(&mut self, rhs: $span) {
        *self = self.add(rhs);
      }
    }

    /// Subtracts a duration in place, wrapping at midnight and ignoring whole days.
    impl SubAssign<$span> for NaiveTime {
      #[inline]
      fn sub_assign(&mut self, rhs: $span) {
        *self = self.sub(rhs);
      }
    }
  };
}

wrapping_duration_assign!(TimeDelta);
wrapping_duration_assign!(Duration);

/// Subtract `FixedOffset` from `NaiveTime`.
///
/// This wraps around and never overflows or underflows.
/// In particular the subtraction ignores integral number of days.
impl Sub<FixedOffset> for NaiveTime {
  type Output = Self;

  #[inline]
  fn sub(self, rhs: FixedOffset) -> Self {
    self.overflowing_sub_offset(rhs).0
  }
}

/// Subtracts another `NaiveTime` from the current time.
/// Returns a `TimeDelta` within +/- 1 day.
/// This does not overflow or underflow at all.
///
/// As a part of Chrono's [leap second handling](#leap-second-handling),
/// the subtraction assumes that **there is no leap second ever**,
/// except when any of the `NaiveTime`s themselves represents a leap second
/// in which case the assumption becomes that
/// **there are exactly one (or two) leap second(s) ever**.
///
/// The implementation is a wrapper around
/// [`NaiveTime::signed_duration_since`](#method.signed_duration_since).
///
/// # Example
///
/// ```
/// use chrono::NaiveTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let end = "03:05:07.900".parse::<NaiveTime>();
/// let starts = [
///   "03:05:07.900", "03:05:07.875", "03:05:06.925", "03:05:00.900", "03:00:07.900", "00:05:07.900",
///   "04:05:07.900", "02:04:06.800",
/// ];
/// let differences =
///   starts.map(|start| -> Result<_, ParseError> { Ok(end? - start.parse::<NaiveTime>()?) });
/// let micros = [
///   0, 25_000, 975_000, 7_000_000, 300_000_000, 10_800_000_000, -3_600_000_000, 3_661_100_000,
/// ];
/// strict_test_support::ensure_eq(
///   differences,
///   micros.map(TimeDelta::microseconds).map(Ok),
///   "signed time differences",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds are handled, but the subtraction assumes that
/// there were no other leap seconds happened.
///
/// ```
/// use chrono::NaiveTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let parse = str::parse::<NaiveTime>;
/// let differences = || -> Result<_, ParseError> {
///   let leap = parse("03:00:60")?;
///   let previous_leap = parse("02:59:60")?;
///   Ok([
///     leap - parse("03:00:59")?,
///     parse("03:00:60.500")? - parse("03:00:59")?,
///     leap - parse("03:00:00")?,
///     parse("03:00:00")? - previous_leap,
///     leap - previous_leap,
///   ])
/// };
/// let expected =
///   [1_000_000, 1_500_000, 60_000_000, 1_000_000, 61_000_000].map(TimeDelta::microseconds);
/// strict_test_support::ensure_eq(
///   differences(),
///   Ok(expected),
///   "subtraction with one or two leap seconds",
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<Self> for NaiveTime {
  type Output = TimeDelta;

  #[inline]
  fn sub(self, rhs: Self) -> TimeDelta {
    self.signed_duration_since(rhs)
  }
}

/// The `Debug` output of the naive time `t` is the same as
/// [`t.format_with_pattern("%H:%M:%S%.f")`](crate::format::strftime).
///
/// The string printed can be readily parsed via the `parse` method on `str`.
///
/// It should be noted that, for leap seconds not on the minute boundary,
/// it may print a representation not distinguishable from non-leap seconds.
/// This doesn't matter in practice, since such leap seconds never happened.
/// (By the time of the first leap second on 1972-06-30,
/// every time zone offset around the world has standardized to the 5-minute alignment.)
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveTime;
///
/// let readings = [
///   NaiveTime::from_hms_opt(23, 56, 4),
///   NaiveTime::from_hms_milli_opt(23, 56, 4, 12),
///   NaiveTime::from_hms_micro_opt(23, 56, 4, 1_234),
///   NaiveTime::from_hms_nano_opt(23, 56, 4, 123_456),
/// ];
/// let rendered = readings.map(|clock| clock.map(|time| [format!("{time:?}"), time.to_string()]));
/// let expected = ["23:56:04", "23:56:04.012", "23:56:04.001234", "23:56:04.000123456"]
///   .map(|text| Some([text.to_owned(), text.to_owned()]));
/// strict_test_support::ensure_eq(
///   rendered,
///   expected,
///   "Debug and Display select fractional precision",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds may also be used.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::NaiveTime;
/// let rendered = NaiveTime::from_hms_milli_opt(6, 59, 59, 1_500)
///   .map(|time| [format!("{time:?}"), time.to_string()]);
/// strict_test_support::ensure_eq(
///   rendered,
///   Some(["06:59:60.500"; 2].map(str::to_owned)),
///   "a leap second on the minute boundary renders as second 60",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Debug for NaiveTime {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.write_hms(formatter, SecondsFormat::AutoSi)
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for NaiveTime {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    let (hour, minute, second, nanos) = self.display_parts();
    defmt::write!(formatter, "{:02}:{:02}:{:02}", hour, minute, second);
    match SecondsFormat::AutoSi.fraction(nanos) {
      Some((fraction, 3)) => defmt::write!(formatter, ".{:03}", fraction),
      Some((fraction, 6)) => defmt::write!(formatter, ".{:06}", fraction),
      Some((fraction, _)) => defmt::write!(formatter, ".{:09}", fraction),
      None => {}
    }
  }
}

/// Writes the same clock time as [`Debug`](fmt::Debug), including its fractional precision. See [leap-second handling](#leap-second-handling) for ambiguous representations at offsets with fractional minutes.
impl fmt::Display for NaiveTime {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

/// Parsing a `str` into a `NaiveTime` uses the same format,
/// [`%H:%M:%S%.f`](crate::format::strftime), as in `Debug` and `Display`.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveTime;
///
/// let inputs = ["23:56:04", "23:56:4.012345678", "23:59:60.23456789", "23:56", "foo"];
/// let readings = inputs.map(str::parse::<NaiveTime>);
/// let expected = [
///   NaiveTime::from_hms_opt(23, 56, 4),
///   NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678),
///   NaiveTime::from_hms_nano_opt(23, 59, 59, 1_234_567_890),
///   NaiveTime::from_hms_opt(23, 56, 0),
/// ];
/// strict_test_support::ensure_that(
///   readings,
///   "seconds are optional and can represent a leap second",
///   |[regular, fractional, leap, missing_seconds, invalid]| {
///     [regular, fractional, leap, missing_seconds]
///       .into_iter()
///       .zip(expected)
///       .all(|(result, clock)| result.as_ref().is_ok_and(|time| Some(*time) == clock))
///       && invalid.is_err()
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl str::FromStr for NaiveTime {
  type Err = ParseError;

  fn from_str(s: &str) -> ParseResult<Self> {
    const HOUR_AND_MINUTE: &[Item<'static>] = &[
      Item::Numeric(Numeric::Hour, Pad::Zero),
      Item::Space(""),
      Item::Literal(":"),
      Item::Numeric(Numeric::Minute, Pad::Zero),
    ];
    const SECOND_AND_NANOS: &[Item<'static>] = &[
      Item::Space(""),
      Item::Literal(":"),
      Item::Numeric(Numeric::Second, Pad::Zero),
      Item::Fixed(Fixed::Nanosecond),
      Item::Space(""),
    ];
    const TRAILING_WHITESPACE: [Item<'static>; 1] = [Item::Space("")];

    let mut parsed = Parsed::new();
    let after_minute = parse_and_remainder(&mut parsed, s, HOUR_AND_MINUTE.iter())?;
    // Seconds may be omitted. A colon commits to a seconds field, so a malformed field
    // must report its parse error instead of being treated as an omitted field.
    let remainder = if after_minute.trim_start().starts_with(':') {
      parse_and_remainder(&mut parsed, after_minute, SECOND_AND_NANOS.iter())?
    } else {
      after_minute
    };
    parse(&mut parsed, remainder, TRAILING_WHITESPACE.iter())?;
    parsed.resolve_naive_time()
  }
}

/// The default value for a `NaiveTime` is midnight, 00:00:00 exactly.
///
/// # Example
///
/// ```rust
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveTime;
///
/// let default_time = NaiveTime::default();
/// strict_test_support::ensure_eq(
///   Some(default_time),
///   NaiveTime::from_hms_opt(0, 0, 0),
///   "the default clock reads midnight",
/// )
/// .map(drop)
/// # }
/// ```
impl Default for NaiveTime {
  fn default() -> Self {
    Self::MIN
  }
}
