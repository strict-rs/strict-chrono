// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! ISO 8601 date and time without timezone.

use core::fmt;
use core::fmt::Write as _;
use core::ops::Add;
use core::ops::Sub;
use core::str;
use core::time::Duration;

use crate::DateTime;
use crate::Datelike;
use crate::FixedOffset;
use crate::MappedLocalTime;
use crate::Months;
use crate::TimeDelta;
use crate::TimeZone;
use crate::Timelike;
use crate::Weekday;
use crate::format::ISO_DATE_FIELDS;
use crate::format::ISO_TIME_FIELDS;
use crate::format::Item;
use crate::format::ParseError;
use crate::format::ParseResult;
use crate::format::Parsed;
use crate::format::StrftimeItems;
use crate::format::parse;
use crate::format::parse_and_remainder;
use crate::naive::Days;
use crate::naive::IsoWeek;
use crate::naive::NaiveDate;
use crate::naive::NaiveTime;
use crate::offset::Utc;
use crate::try_opt;

/// Tools to help serializing/deserializing `NaiveDateTime`s
#[cfg(feature = "serde")]
pub mod serde;

#[cfg(test)]
mod tests;

crate::ordered_archive! {
/// ISO 8601 combined date and time without timezone.
///
/// # Example
///
/// `NaiveDateTime` is commonly created from [`NaiveDate`].
/// Bring [`Datelike`] and [`Timelike`] into scope to read its calendar and clock fields.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::Datelike;
/// use chrono::NaiveDate;
/// use chrono::Timelike;
/// use chrono::Weekday;
///
/// let datetime = NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|date| date.and_hms_opt(9, 10, 11));
/// let fields = datetime.map(|instant| (instant.weekday(), instant.num_seconds_from_midnight()));
/// strict_test_support::ensure_eq(
///   fields,
///   Some((Weekday::Fri, 33_011)),
///   "weekday and clock seconds",
/// )
/// .map(drop)
/// # }
/// ```
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Copy, Clone)]
#[cfg_attr(all(feature = "arbitrary", feature = "std"), derive(arbitrary::Arbitrary))]
pub struct NaiveDateTime {
  /// Gregorian date component of the naive timestamp.
  date: NaiveDate,
  /// Clock time within the calendar day, including a leap-second fraction.
  time: NaiveTime,
}
}

impl NaiveDateTime {
  /// Format the calendar date and time with the ISO 8601 `T` separator.
  fn iso8601(&self) -> impl fmt::Display + '_ {
    fmt::from_fn(|writer| write!(writer, "{}T{}", self.date, self.time))
  }

  #[must_use]
  /// Makes a new `NaiveDateTime` from date and time components.
  /// Equivalent to [`date.and_time(time)`](./struct.NaiveDate.html#method.and_time)
  /// and many other helper constructors on `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::NaiveDateTime;
  /// use chrono::NaiveTime;
  ///
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let time = NaiveTime::from_hms_milli_opt(12, 34, 56, 789);
  /// let combined = date.zip(time).map(|(date, time)| NaiveDateTime::new(date, time));
  /// strict_test_support::ensure_that(
  ///   combined,
  ///   "the datetime preserves both components",
  ///   |result| result.is_some_and(|instant| Some((instant.date(), instant.time())) == date.zip(time)),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn new(calendar_day: NaiveDate, time: NaiveTime) -> Self {
    Self {
      date: calendar_day,
      time,
    }
  }

  /// Creates a new [`NaiveDateTime`] from milliseconds since the UNIX epoch.
  ///
  /// The UNIX epoch starts on midnight, January 1, 1970, UTC.
  ///
  /// # Errors
  ///
  /// Returns `None` if the number of milliseconds would be out of range for a `NaiveDateTime`
  /// (more than ca. 262,000 years away from common era)
  #[deprecated(since = "0.4.35", note = "use `DateTime::from_timestamp_millis` instead")]
  #[inline]
  #[must_use]
  pub const fn from_timestamp_millis(millis: i64) -> Option<Self> {
    Some(try_opt!(DateTime::from_timestamp_millis(millis)).naive_utc())
  }

  /// Creates a new [`NaiveDateTime`] from microseconds since the UNIX epoch.
  ///
  /// The UNIX epoch starts on midnight, January 1, 1970, UTC.
  ///
  /// # Errors
  ///
  /// Returns `None` if the number of microseconds would be out of range for a `NaiveDateTime`
  /// (more than ca. 262,000 years away from common era)
  #[deprecated(since = "0.4.35", note = "use `DateTime::from_timestamp_micros` instead")]
  #[inline]
  #[must_use]
  pub const fn from_timestamp_micros(micros: i64) -> Option<Self> {
    Some(try_opt!(DateTime::from_timestamp_micros(micros)).naive_utc())
  }

  /// Creates a new [`NaiveDateTime`] from nanoseconds since the UNIX epoch.
  ///
  /// The UNIX epoch starts on midnight, January 1, 1970, UTC.
  ///
  /// Every `i64` nanosecond timestamp fits in the supported calendar.
  #[deprecated(since = "0.4.35", note = "use `DateTime::from_timestamp_nanos` instead")]
  #[inline]
  #[must_use]
  pub const fn from_timestamp_nanos(nanos: i64) -> Self {
    DateTime::from_timestamp_nanos(nanos).naive_utc()
  }

  /// Makes a new `NaiveDateTime` corresponding to a UTC date and time,
  /// from the number of non-leap seconds
  /// since the midnight UTC on January 1, 1970 (aka "UNIX timestamp")
  /// and the number of nanoseconds since the last whole non-leap second.
  ///
  /// The nanosecond part can exceed 1,000,000,000 in order to represent a
  /// [leap second](NaiveTime#leap-second-handling), but only when `secs % 60 == 59`.
  /// (The true "UNIX timestamp" cannot represent a leap second unambiguously.)
  ///
  /// # Errors
  ///
  /// Returns `None` if the seconds lie outside the calendar range or the nanosecond field is
  /// invalid for the specified second.
  #[deprecated(since = "0.4.35", note = "use `DateTime::from_timestamp` instead")]
  #[inline]
  #[must_use]
  pub const fn from_timestamp_opt(secs: i64, nsecs: u32) -> Option<Self> {
    Some(try_opt!(DateTime::from_timestamp(secs, nsecs)).naive_utc())
  }

  /// Parses a string with the specified format string and returns a new `NaiveDateTime`.
  /// See the [`format::strftime` module](crate::format::strftime)
  /// on the supported escape sequences.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::NaiveDateTime;
  ///
  /// let inputs = [
  ///   ("2015-09-05 23:56:04", "%Y-%m-%d %H:%M:%S"),
  ///   ("5sep2015pm012345.6789", "%d%b%Y%p%I%M%S%.f"),
  /// ];
  /// let parsed = inputs.map(|(text, pattern)| NaiveDateTime::parse_from_str(text, pattern));
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 5);
  /// let expected = [
  ///   date.and_then(|day| day.and_hms_opt(23, 56, 4)),
  ///   date.and_then(|day| day.and_hms_micro_opt(13, 23, 45, 678_900)),
  /// ];
  /// strict_test_support::ensure_that(parsed, "read both 24-hour and AM/PM datetimes", |results| {
  ///   results
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(result, expected)| result.as_ref().is_ok_and(|instant| Some(*instant) == expected))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Offset is ignored for the purpose of parsing.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDateTime, NaiveDate};
  /// let parsed = NaiveDateTime::parse_from_str("2014-5-17T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z");
  /// let expected = NaiveDate::from_ymd_opt(2014, 5, 17).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "ignore the offset and preserve the wall time",
  ///   |result| result.as_ref().is_ok_and(|instant| Some(*instant) == expected),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// [Leap seconds](./struct.NaiveTime.html#leap-second-handling) are correctly handled by
  /// treating any time of the form `hh:mm:60` as a leap second.
  /// (This equally applies to the formatting, so the round trip is possible.)
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDateTime, NaiveDate};
  /// let parsed = NaiveDateTime::parse_from_str("2015-07-01 08:59:60.123", "%Y-%m-%d %H:%M:%S%.f");
  /// let expected =
  ///   NaiveDate::from_ymd_opt(2015, 7, 1).and_then(|date| date.and_hms_milli_opt(8, 59, 59, 1_123));
  /// strict_test_support::ensure_that(parsed, "read second 60 as an extended fraction", |result| {
  ///   result.as_ref().is_ok_and(|instant| Some(*instant) == expected)
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Missing seconds are assumed to be zero,
  /// but out-of-bound times or insufficient fields are errors otherwise.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDateTime, NaiveDate};
  /// let inputs = [
  ///   ("94/9/4 7:15", "%y/%m/%d %H:%M"),
  ///   ("04m33s", "%Mm%Ss"),
  ///   ("94/9/4 12", "%y/%m/%d %H"),
  ///   ("94/9/4 17:60", "%y/%m/%d %H:%M"),
  ///   ("94/9/4 24:00:00", "%y/%m/%d %H:%M:%S"),
  /// ];
  /// let parsed = inputs.map(|(text, pattern)| NaiveDateTime::parse_from_str(text, pattern));
  /// let expected = NaiveDate::from_ymd_opt(1994, 9, 4).and_then(|date| date.and_hms_opt(7, 15, 0));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "seconds can be omitted from a valid hour and minute",
  ///   |[valid, no_date, no_minute, bad_minute, bad_hour]| {
  ///     valid.as_ref().is_ok_and(|instant| Some(*instant) == expected)
  ///       && [no_date, no_minute, bad_minute, bad_hour].into_iter().all(Result::is_err)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// All parsed fields should be consistent to each other, otherwise it's an error.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDateTime;
  /// let pattern = "%Y-%m-%d %H:%M:%S = UNIX timestamp %s";
  /// let parsed = [
  ///   "2001-09-09 01:46:39 = UNIX timestamp 999999999",
  ///   "1970-01-01 00:00:00 = UNIX timestamp 1",
  /// ]
  /// .map(|text| NaiveDateTime::parse_from_str(text, pattern));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "calendar fields must agree with the epoch count",
  ///   |[valid, invalid]| valid.is_ok() && invalid.is_err(),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Years before 1 BCE or after 9999 CE, require an initial sign
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDateTime;
  /// let parsed = ["10000-09-09 01:46:39", "+10000-09-09 01:46:39"]
  ///   .map(|text| NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S"));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "an extended year requires a sign",
  ///   |[unsigned, signed]| unsigned.is_err() && signed.is_ok(),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the input does not match the entire format or its fields do not
  /// determine a valid date and time.
  pub fn parse_from_str(input: &str, fmt: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_naive_datetime_with_offset(0) // no offset adjustment
  }

  /// Parses a string with the specified format string and returns a new `NaiveDateTime`, and a
  /// slice with the remaining portion of the string.
  /// See the [`format::strftime` module](crate::format::strftime)
  /// on the supported escape sequences.
  ///
  /// Similar to [`parse_from_str`](#method.parse_from_str).
  ///
  /// # Example
  ///
  /// ```rust
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, NaiveDateTime};
  /// let parsed =
  ///   NaiveDateTime::parse_and_remainder("2015-02-18 23:16:09 trailing text", "%Y-%m-%d %H:%M:%S");
  /// let expected = NaiveDate::from_ymd_opt(2015, 2, 18).and_then(|date| date.and_hms_opt(23, 16, 9));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "the complete datetime leaves the suffix unconsumed",
  ///   |result| {
  ///     result
  ///       .as_ref()
  ///       .is_ok_and(|(instant, tail)| Some(*instant) == expected && *tail == " trailing text")
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the matched prefix is malformed or its fields do not determine a
  /// valid date and time.
  #[allow(
    clippy::single_call_fn,
    reason = "exposes prefix parsing of a zone-free calendar reading while preserving the untouched suffix"
  )]
  pub fn parse_and_remainder<'a>(input: &'a str, fmt: &str) -> ParseResult<(Self, &'a str)> {
    let mut parsed = Parsed::new();
    let remainder = parse_and_remainder(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed
      .resolve_naive_datetime_with_offset(0)
      .map(|wall_time| (wall_time, remainder)) // no offset adjustment
  }

  #[must_use]
  /// Retrieves a date component.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let date = NaiveDate::from_ymd_opt(2016, 7, 8);
  /// let datetime = date.and_then(|day| day.and_hms_opt(9, 10, 11));
  /// strict_test_support::ensure_that(datetime, "extract the original date", |result| {
  ///   result.is_some_and(|instant| Some(instant.date()) == date)
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the calendar component without exposing the storage layout of a naive datetime"
  )]
  pub const fn date(self) -> NaiveDate {
    self.date
  }

  #[must_use]
  /// Retrieves a time component.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::NaiveTime;
  ///
  /// let datetime = NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|day| day.and_hms_opt(9, 10, 11));
  /// strict_test_support::ensure_that(datetime, "extract the original time", |result| {
  ///   result.is_some_and(|instant| Some(instant.time()) == NaiveTime::from_hms_opt(9, 10, 11))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn time(self) -> NaiveTime {
    self.time
  }

  /// Returns the number of non-leap seconds since the midnight on January 1, 1970.
  ///
  /// Note that this does *not* account for the timezone!
  /// The true "UNIX timestamp" would count seconds since the midnight *UTC* on the epoch.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp(self) -> i64 {
    self.and_utc().timestamp()
  }

  /// Returns the number of non-leap *milliseconds* since midnight on January 1, 1970.
  ///
  /// Note that this does *not* account for the timezone!
  /// The true "UNIX timestamp" would count seconds since the midnight *UTC* on the epoch.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp_millis()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp_millis(self) -> i64 {
    self.and_utc().timestamp_millis()
  }

  /// Returns the number of non-leap *microseconds* since midnight on January 1, 1970.
  ///
  /// Note that this does *not* account for the timezone!
  /// The true "UNIX timestamp" would count seconds since the midnight *UTC* on the epoch.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp_micros()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp_micros(self) -> i64 {
    self.and_utc().timestamp_micros()
  }

  /// Returns the number of non-leap *nanoseconds* since midnight on January 1, 1970.
  ///
  /// Note that this does *not* account for the timezone!
  /// The true "UNIX timestamp" would count seconds since the midnight *UTC* on the epoch.
  ///
  /// # Errors
  ///
  /// An `i64` with nanosecond precision can span a range of ~584 years. This function returns
  /// `None` on an out of range `NaiveDateTime`.
  ///
  /// The dates that can be represented as nanoseconds are between 1677-09-21T00:12:43.145224192
  /// and 2262-04-11T23:47:16.854775807.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp_nanos_opt()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp_nanos_opt(self) -> Option<i64> {
    self.and_utc().timestamp_nanos_opt()
  }

  /// Returns the number of milliseconds since the last whole non-leap second.
  ///
  /// The return value ranges from 0 to 999,
  /// or for [leap seconds](./struct.NaiveTime.html#leap-second-handling), to 1,999.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp_subsec_millis()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp_subsec_millis(self) -> u32 {
    self.and_utc().timestamp_subsec_millis()
  }

  /// Returns the number of microseconds since the last whole non-leap second.
  ///
  /// The return value ranges from 0 to 999,999,
  /// or for [leap seconds](./struct.NaiveTime.html#leap-second-handling), to 1,999,999.
  #[deprecated(since = "0.4.35", note = "use `.and_utc().timestamp_subsec_micros()` instead")]
  #[inline]
  #[must_use]
  pub const fn timestamp_subsec_micros(self) -> u32 {
    self.and_utc().timestamp_subsec_micros()
  }

  #[must_use]
  /// Returns the number of nanoseconds since the last whole non-leap second.
  ///
  /// The return value ranges from 0 to 999,999,999,
  /// or for [leap seconds](./struct.NaiveTime.html#leap-second-handling), to 1,999,999,999.
  #[deprecated(since = "0.4.36", note = "use `.and_utc().timestamp_subsec_nanos()` instead")]
  pub const fn timestamp_subsec_nanos(self) -> u32 {
    self.and_utc().timestamp_subsec_nanos()
  }

  /// Adds given `TimeDelta` to the current date and time.
  ///
  /// As a part of Chrono's [leap second handling](./struct.NaiveTime.html#leap-second-handling),
  /// the addition assumes that **there is no leap second ever**,
  /// except when the `NaiveDateTime` itself represents a leap second
  /// in which case the assumption becomes that **there is exactly a single leap second ever**.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  ///
  /// let readings = [(0, 0), (0, 1_000), (0, -1_000), (0, 3_660_000), (0, 86_400_000), (980, 450)]
  ///   .map(|(fraction, millis)| {
  ///     let start = NaiveDate::from_ymd_opt(2016, 7, 8)?.and_hms_milli_opt(3, 5, 7, fraction)?;
  ///     start.checked_add_signed(TimeDelta::try_milliseconds(millis)?)
  ///   });
  /// let expected = [
  ///   (8, 3, 5, 7, 0),
  ///   (8, 3, 5, 8, 0),
  ///   (8, 3, 5, 6, 0),
  ///   (8, 4, 6, 7, 0),
  ///   (9, 3, 5, 7, 0),
  ///   (8, 3, 5, 8, 430),
  /// ]
  /// .map(|(day, h, m, s, fraction)| {
  ///   NaiveDate::from_ymd_opt(2016, 7, day)?.and_hms_milli_opt(h, m, s, fraction)
  /// });
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   expected,
  ///   "add elapsed time across clock and date boundaries",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Overflow returns `None`.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{TimeDelta, NaiveDate};
  /// let start = NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|date| date.and_hms_opt(3, 5, 7));
  /// let result = start
  ///   .zip(TimeDelta::try_days(1_000_000_000))
  ///   .map(|(instant, span)| instant.checked_add_signed(span));
  /// strict_test_support::ensure_eq(
  ///   result,
  ///   Some(None),
  ///   "the shifted date is beyond the calendar",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds are handled,
  /// but the addition assumes that it is the only leap second happened.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{TimeDelta, NaiveDate};
  /// let leap =
  ///   NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|date| date.and_hms_milli_opt(3, 5, 59, 1_300));
  /// let readings = [0, -500, 500, 800, 10_000, -10_000, 86_400_000]
  ///   .map(|millis| leap?.checked_add_signed(TimeDelta::try_milliseconds(millis)?));
  /// let expected = [
  ///   (8, 5, 59, 1_300),
  ///   (8, 5, 59, 800),
  ///   (8, 5, 59, 1_800),
  ///   (8, 6, 0, 100),
  ///   (8, 6, 9, 300),
  ///   (8, 5, 50, 300),
  ///   (9, 5, 59, 300),
  /// ]
  /// .map(|(day, minute, second, millis)| {
  ///   NaiveDate::from_ymd_opt(2016, 7, day)?.and_hms_milli_opt(3, minute, second, millis)
  /// });
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   expected,
  ///   "addition counts the starting leap second",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_add_signed(self, rhs: TimeDelta) -> Option<Self> {
    let (time, carry_seconds) = self.time.overflowing_add_signed(rhs);
    let remainder = try_opt!(TimeDelta::try_seconds(carry_seconds));
    Some(Self::new(try_opt!(self.date.checked_add_signed(remainder)), time))
  }

  /// Adds given `Months` to the current date and time.
  ///
  /// Uses the last day of the month if the day does not exist in the resulting month.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Months;
  /// use chrono::NaiveDate;
  ///
  /// let start = NaiveDate::from_ymd_opt(2014, 1, 1).and_then(|date| date.and_hms_opt(1, 0, 0));
  /// let february = NaiveDate::from_ymd_opt(2014, 2, 1).and_then(|date| date.and_hms_opt(1, 0, 0));
  /// strict_test_support::ensure_eq(
  ///   start.map(|instant| {
  ///     [
  ///       instant.checked_add_months(Months::new(1)),
  ///       instant.checked_add_months(Months::new(2_147_483_648)),
  ///     ]
  ///   }),
  ///   Some([february, None]),
  ///   "adding months preserves the time of day and checks range",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_add_months(self, rhs: Months) -> Option<Self> {
    Some(Self {
      date: try_opt!(self.date.checked_add_months(rhs)),
      time: self.time,
    })
  }

  /// Adds given `FixedOffset` to the current datetime.
  /// Returns `None` if the result would be outside the valid range for [`NaiveDateTime`].
  ///
  /// This method is similar to [`checked_add_signed`](#method.checked_add_offset), but preserves
  /// leap seconds.
  #[must_use]
  pub const fn checked_add_offset(self, rhs: FixedOffset) -> Option<Self> {
    self.checked_offset_shift(self.time.overflowing_add_offset(rhs))
  }

  #[must_use]
  /// Subtracts given `FixedOffset` from the current datetime.
  /// Returns `None` if the result would be outside the valid range for [`NaiveDateTime`].
  ///
  /// This method is similar to [`checked_sub_signed`](#method.checked_sub_signed), but preserves
  /// leap seconds.
  pub const fn checked_sub_offset(self, rhs: FixedOffset) -> Option<Self> {
    self.checked_offset_shift(self.time.overflowing_sub_offset(rhs))
  }

  /// Apply the possible one-day carry of a civil offset to the calendar.
  const fn date_after_carry(self, days: i32) -> Option<NaiveDate> {
    match days {
      -1 => self.date.pred_opt(),
      1 => self.date.succ_opt(),
      _ => Some(self.date),
    }
  }

  /// A public offset shift must keep the date within the supported calendar.
  const fn checked_offset_shift(self, (time, days): (NaiveTime, i32)) -> Option<Self> {
    Some(Self::new(try_opt!(self.date_after_carry(days)), time))
  }

  /// An internal local projection may use one adjacent date at either UTC boundary.
  fn buffered_offset_shift(self, (time, days): (NaiveTime, i32)) -> Self {
    let adjacent = if days < 0 {
      NaiveDate::BEFORE_MIN
    } else {
      NaiveDate::AFTER_MAX
    };
    Self::new(self.date_after_carry(days).unwrap_or(adjacent), time)
  }

  /// Adds given `FixedOffset` to the current datetime.
  /// The resulting value may be outside the valid range of [`NaiveDateTime`].
  ///
  /// This can be useful for intermediate values, but the resulting out-of-range `NaiveDate`
  /// should not be exposed to library users.
  #[must_use]
  pub(crate) fn overflowing_add_offset(self, rhs: FixedOffset) -> Self {
    self.buffered_offset_shift(self.time.overflowing_add_offset(rhs))
  }

  /// Subtracts given `FixedOffset` from the current datetime.
  /// The resulting value may be outside the valid range of [`NaiveDateTime`].
  ///
  /// This can be useful for intermediate values, but the resulting out-of-range `NaiveDate`
  /// should not be exposed to library users.
  #[must_use]
  #[cfg(all(feature = "clock", any(windows, test)))]
  pub(crate) fn overflowing_sub_offset(self, rhs: FixedOffset) -> Self {
    self.buffered_offset_shift(self.time.overflowing_sub_offset(rhs))
  }

  /// Subtracts given `TimeDelta` from the current date and time.
  ///
  /// As a part of Chrono's [leap second handling](./struct.NaiveTime.html#leap-second-handling),
  /// the subtraction assumes that **there is no leap second ever**,
  /// except when the `NaiveDateTime` itself represents a leap second
  /// in which case the assumption becomes that **there is exactly a single leap second ever**.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [(0, 0), (0, 1_000), (0, -1_000), (0, 3_660_000), (0, 86_400_000), (450, 670)]
  ///   .map(|(fraction, millis)| {
  ///     let start = NaiveDate::from_ymd_opt(2016, 7, 8)?.and_hms_milli_opt(3, 5, 7, fraction)?;
  ///     start.checked_sub_signed(TimeDelta::try_milliseconds(millis)?)
  ///   });
  /// let expected = [
  ///   (8, 3, 5, 7, 0),
  ///   (8, 3, 5, 6, 0),
  ///   (8, 3, 5, 8, 0),
  ///   (8, 2, 4, 7, 0),
  ///   (7, 3, 5, 7, 0),
  ///   (8, 3, 5, 6, 780),
  /// ]
  /// .map(|(day, h, m, s, fraction)| {
  ///   NaiveDate::from_ymd_opt(2016, 7, day)?.and_hms_milli_opt(h, m, s, fraction)
  /// });
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   expected,
  ///   "subtract time across clock and date boundaries",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Overflow returns `None`.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{TimeDelta, NaiveDate};
  /// let start = NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|date| date.and_hms_opt(3, 5, 7));
  /// let result = start
  ///   .zip(TimeDelta::try_days(1_000_000_000))
  ///   .map(|(instant, span)| instant.checked_sub_signed(span));
  /// strict_test_support::ensure_eq(result, Some(None), "the shifted date precedes the calendar")
  ///   .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds are handled,
  /// but the subtraction assumes that it is the only leap second happened.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{TimeDelta, NaiveDate};
  /// let leap =
  ///   NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|date| date.and_hms_milli_opt(3, 5, 59, 1_300));
  /// let readings = [0, 200, 500, 60_000, 86_400_000]
  ///   .map(|millis| leap?.checked_sub_signed(TimeDelta::try_milliseconds(millis)?));
  /// let expected = [
  ///   (8, 5, 59, 1_300),
  ///   (8, 5, 59, 1_100),
  ///   (8, 5, 59, 800),
  ///   (8, 5, 0, 300),
  ///   (7, 6, 0, 300),
  /// ]
  /// .map(|(day, minute, second, millis)| {
  ///   NaiveDate::from_ymd_opt(2016, 7, day)?.and_hms_milli_opt(3, minute, second, millis)
  /// });
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   expected,
  ///   "subtraction counts the starting leap second",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_sub_signed(self, rhs: TimeDelta) -> Option<Self> {
    let (time, carry_seconds) = self.time.overflowing_sub_signed(rhs);
    let remainder = try_opt!(TimeDelta::try_seconds(carry_seconds));
    Some(Self::new(try_opt!(self.date.checked_sub_signed(remainder)), time))
  }

  /// Subtracts given `Months` from the current date and time.
  ///
  /// Uses the last day of the month if the day does not exist in the resulting month.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Months;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let start = NaiveDate::from_ymd_opt(2014, 1, 1).and_then(|date| date.and_hms_opt(1, 0, 0));
  /// let december = NaiveDate::from_ymd_opt(2013, 12, 1).and_then(|date| date.and_hms_opt(1, 0, 0));
  /// strict_test_support::ensure_eq(
  ///   start.map(|instant| {
  ///     [
  ///       instant.checked_sub_months(Months::new(1)),
  ///       instant.checked_sub_months(Months::new(2_147_483_648)),
  ///     ]
  ///   }),
  ///   Some([december, None]),
  ///   "subtracting months preserves the time of day and checks range",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_sub_months(self, rhs: Months) -> Option<Self> {
    Some(Self {
      date: try_opt!(self.date.checked_sub_months(rhs)),
      time: self.time,
    })
  }

  /// Add a duration in [`Days`] to the date part of the `NaiveDateTime`
  ///
  /// Returns `None` if the resulting date would be out of range.
  #[must_use]
  pub const fn checked_add_days(self, days: Days) -> Option<Self> {
    Some(Self {
      date: try_opt!(self.date.checked_add_days(days)),
      ..self
    })
  }

  /// Subtract a duration in [`Days`] from the date part of the `NaiveDateTime`
  ///
  /// Returns `None` if the resulting date would be out of range.
  #[must_use]
  pub const fn checked_sub_days(self, days: Days) -> Option<Self> {
    Some(Self {
      date: try_opt!(self.date.checked_sub_days(days)),
      ..self
    })
  }

  /// Subtracts another `NaiveDateTime` from the current date and time.
  /// This does not overflow or underflow at all.
  ///
  /// As a part of Chrono's [leap second handling](./struct.NaiveTime.html#leap-second-handling),
  /// the subtraction assumes that **there is no leap second ever**,
  /// except when any of the `NaiveDateTime`s themselves represents a leap second
  /// in which case the assumption becomes that
  /// **there are exactly one (or two) leap second(s) ever**.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  /// # fn main() -> impl std::process::Termination {
  /// let elapsed = || {
  ///   let july = NaiveDate::from_ymd_opt(2016, 7, 8)?;
  ///   let year_start = NaiveDate::from_ymd_opt(2016, 1, 1)?.and_hms_opt(0, 0, 0)?;
  ///   Some([
  ///     july.and_hms_opt(3, 5, 7)?.signed_duration_since(july.and_hms_opt(2, 4, 6)?),
  ///     july.and_hms_milli_opt(0, 7, 6, 500)?.signed_duration_since(year_start),
  ///   ])
  /// };
  /// let expected = [3_661_000_000, 16_330_026_500_000].map(TimeDelta::microseconds);
  /// strict_test_support::ensure_eq(
  ///   elapsed(),
  ///   Some(expected),
  ///   "elapsed time within a day and across dates",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Leap seconds are handled, but the subtraction assumes that
  /// there were no other leap seconds happened.
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  /// # fn main() -> impl std::process::Termination {
  /// let elapsed = || {
  ///   let june = NaiveDate::from_ymd_opt(2015, 6, 30)?;
  ///   let leap = june.and_hms_milli_opt(23, 59, 59, 1_500)?;
  ///   let after = NaiveDate::from_ymd_opt(2015, 7, 1)?.and_hms_opt(1, 0, 0)?;
  ///   Some([
  ///     leap.signed_duration_since(june.and_hms_opt(23, 0, 0)?),
  ///     after.signed_duration_since(leap),
  ///   ])
  /// };
  /// let expected = [3_600_500_000, 3_599_500_000].map(TimeDelta::microseconds);
  /// strict_test_support::ensure_eq(elapsed(), Some(expected), "halfway through the leap second")
  ///   .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn signed_duration_since(self, rhs: Self) -> TimeDelta {
    self.time.difference_with_days(rhs.time, self.date.days_since(rhs.date))
  }

  #[cfg(feature = "alloc")]
  naive_formatters!(
    self,
    Some(self.date),
    Some(self.time),
    "Formats the combined date and time with the specified formatting items.",
    "Formats the combined date and time with the specified format string.\n\n`%Y-%m-%d %H:%M:%S` renders the calendar and clock fields \
     together. Literal text can be mixed with directives, so `around %l %p on %b %-d` can render `around 11 PM on Sep 5`."
  );

  /// Converts the `NaiveDateTime` into a timezone-aware `DateTime<Tz>` with the provided
  /// time zone.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::FixedOffset;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let zone = FixedOffset::east_opt(18_000);
  /// let wall = NaiveDate::from_ymd_opt(2015, 9, 5).and_then(|day| day.and_hms_opt(23, 56, 4));
  /// let reading = wall.zip(zone).map(|(clock, offset)| clock.and_local_timezone(&offset));
  /// strict_test_support::ensure_that(
  ///   reading,
  ///   "the wall time resolves with the supplied timezone",
  ///   |mapping| {
  ///     mapping.is_some_and(|result| {
  ///       result
  ///         .single()
  ///         .is_some_and(|instant| Some(instant.timezone()) == zone && instant.naive_local() == wall)
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub fn and_local_timezone<Tz: TimeZone>(self, tz: &Tz) -> MappedLocalTime<DateTime<Tz>> {
    tz.resolve_local_datetime(self)
  }

  /// Converts the `NaiveDateTime` into the timezone-aware `DateTime<Utc>`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Utc;
  /// let datetime = NaiveDate::from_ymd_opt(2023, 1, 30).and_then(|date| date.and_hms_opt(19, 32, 33));
  /// let utc = datetime.map(|instant| instant.and_utc());
  /// strict_test_support::ensure_that(
  ///   utc,
  ///   "interpret the original clock reading as UTC",
  ///   |result| {
  ///     result
  ///       .is_some_and(|instant| instant.timezone() == Utc && Some(instant.naive_utc()) == datetime)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes an explicit interpretation of naive calendar fields as UTC while preserving those fields"
  )]
  pub const fn and_utc(self) -> DateTime<Utc> {
    DateTime::from_naive_utc_and_offset(self, Utc)
  }

  /// The minimum possible `NaiveDateTime`.
  pub const MIN: Self = Self {
    date: NaiveDate::MIN,
    time: NaiveTime::MIN,
  };

  /// The maximum possible `NaiveDateTime`.
  pub const MAX: Self = Self {
    date: NaiveDate::MAX,
    time: NaiveTime::MAX,
  };

  /// The datetime of the Unix Epoch, 1970-01-01 00:00:00.
  ///
  /// Note that while this may look like the UNIX epoch, it is missing the
  /// time zone. The actual UNIX epoch cannot be expressed by this type,
  /// however it is available as [`DateTime::UNIX_EPOCH`].
  #[deprecated(since = "0.4.41", note = "use `DateTime::UNIX_EPOCH` instead")]
  pub const UNIX_EPOCH: Self = DateTime::UNIX_EPOCH.naive_utc();
}

impl From<NaiveDate> for NaiveDateTime {
  /// Converts a `NaiveDate` to a `NaiveDateTime` of the same date but at midnight.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::{NaiveDate, NaiveDateTime};
  ///
  /// let date = NaiveDate::from_ymd_opt(2016, 5, 28);
  /// let datetime = date.map(NaiveDateTime::from);
  /// strict_test_support::ensure_that(datetime, "the datetime begins at midnight", |result| {
  ///   result.is_some_and(|instant| Some(instant) == date.and_then(|day| day.and_hms_opt(0, 0, 0)))
  /// })
  /// .map(drop)
  /// # }
  fn from(calendar_day: NaiveDate) -> Self {
    calendar_day.and_time(NaiveTime::MIN)
  }
}

impl Datelike for NaiveDateTime {
  /// Returns the year number in the [calendar date](./struct.NaiveDate.html#calendar-date).
  ///
  /// See also the [`NaiveDate::year`](./struct.NaiveDate.html#method.year) method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(datetime.as_ref().map(Datelike::year), Some(2015), "year")
  ///   .map(drop)
  /// # }
  /// ```
  #[inline]
  fn year(&self) -> i32 {
    self.date.year()
  }

  /// Returns the month number starting from 1.
  ///
  /// The return value ranges from 1 to 12.
  ///
  /// See also the [`NaiveDate::month`](./struct.NaiveDate.html#method.month) method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(datetime.as_ref().map(Datelike::month), Some(9), "month").map(drop)
  /// # }
  /// ```
  #[inline]
  fn month(&self) -> u32 {
    self.date.month()
  }

  /// Returns the month number starting from 0.
  ///
  /// The return value ranges from 0 to 11.
  ///
  /// See also the [`NaiveDate::month0`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::month0),
  ///   Some(8),
  ///   "zero-based month",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn month0(&self) -> u32 {
    self.date.month0()
  }

  /// Returns the day of month starting from 1.
  ///
  /// The return value ranges from 1 to 31. (The last day of month differs by months.)
  ///
  /// See also the [`NaiveDate::day`](./struct.NaiveDate.html#method.day) method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::day),
  ///   Some(25),
  ///   "day of month",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn day(&self) -> u32 {
    self.date.day()
  }

  /// Returns the day of month starting from 0.
  ///
  /// The return value ranges from 0 to 30. (The last day of month differs by months.)
  ///
  /// See also the [`NaiveDate::day0`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::day0),
  ///   Some(24),
  ///   "zero-based day",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn day0(&self) -> u32 {
    self.date.day0()
  }

  /// Returns the day of year starting from 1.
  ///
  /// The return value ranges from 1 to 366. (The last day of year differs by years.)
  ///
  /// See also the [`NaiveDate::ordinal`](./struct.NaiveDate.html#method.ordinal) method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::ordinal),
  ///   Some(268),
  ///   "ordinal day",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn ordinal(&self) -> u32 {
    self.date.ordinal()
  }

  /// Returns the day of year starting from 0.
  ///
  /// The return value ranges from 0 to 365. (The last day of year differs by years.)
  ///
  /// See also the [`NaiveDate::ordinal0`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::ordinal0),
  ///   Some(267),
  ///   "zero-based ordinal",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn ordinal0(&self) -> u32 {
    self.date.ordinal0()
  }

  /// Returns the day of week.
  ///
  /// See also the [`NaiveDate::weekday`](./struct.NaiveDate.html#method.weekday) method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = NaiveDate::from_ymd_opt(2015, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   datetime.as_ref().map(Datelike::weekday),
  ///   Some(Weekday::Fri),
  ///   "weekday",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn weekday(&self) -> Weekday {
    self.date.weekday()
  }

  #[inline]
  fn iso_week(&self) -> IsoWeek {
    self.date.iso_week()
  }

  /// Makes a new `NaiveDateTime` with the year number changed, while keeping the same month and
  /// day.
  ///
  /// See also the [`NaiveDate::with_year`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (February 29 in a non-leap year).
  /// - The year is out of range for a `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time =
  ///   |year| NaiveDate::from_ymd_opt(year, 9, 25).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// let source = at_time(2015);
  /// let years = [2016, -308];
  /// strict_test_support::ensure_eq(
  ///   years.map(|year| source.and_then(|instant| instant.with_year(year))),
  ///   years.map(at_time),
  ///   "changing the year preserves the other fields",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_year(&self, year: i32) -> Option<Self> {
    self.date.with_year(year).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the month number (starting from 1) changed.
  ///
  /// Don't combine multiple `Datelike::with_*` methods. The intermediate value may not exist.
  ///
  /// See also the [`NaiveDate::with_month`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `month(4)` when day of the month is 31).
  /// - The value for `month` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time =
  ///   |month| NaiveDate::from_ymd_opt(2015, month, 30).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   at_time(9)
  ///     .map(|instant| [instant.with_month(10), instant.with_month(13), instant.with_month(2)]),
  ///   Some([at_time(10), None, None]),
  ///   "the month and the target date must be valid",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_month(&self, month: u32) -> Option<Self> {
    self.date.with_month(month).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the month number (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_month0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `month0(3)` when day of the month is 31).
  /// - The value for `month0` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time =
  ///   |month| NaiveDate::from_ymd_opt(2015, month, 30).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   at_time(9)
  ///     .map(|instant| [instant.with_month0(9), instant.with_month0(12), instant.with_month0(1)]),
  ///   Some([at_time(10), None, None]),
  ///   "changing a zero-based month checks the target date",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_month0(&self, month0: u32) -> Option<Self> {
    self.date.with_month0(month0).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the day of month (starting from 1) changed.
  ///
  /// See also the [`NaiveDate::with_day`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `day(31)` in April).
  /// - The value for `day` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time =
  ///   |day| NaiveDate::from_ymd_opt(2015, 9, day).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   at_time(8).map(|instant| [instant.with_day(30), instant.with_day(31)]),
  ///   Some([at_time(30), None]),
  ///   "one-based days must fit within the month",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_day(&self, day: u32) -> Option<Self> {
    self.date.with_day(day).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the day of month (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_day0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `day(30)` in April).
  /// - The value for `day0` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time =
  ///   |day| NaiveDate::from_ymd_opt(2015, 9, day).and_then(|date| date.and_hms_opt(12, 34, 56));
  /// strict_test_support::ensure_eq(
  ///   at_time(8).map(|instant| [instant.with_day0(29), instant.with_day0(30)]),
  ///   Some([at_time(30), None]),
  ///   "zero-based days must fit within the month",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_day0(&self, day0: u32) -> Option<Self> {
    self.date.with_day0(day0).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the day of year (starting from 1) changed.
  ///
  /// See also the [`NaiveDate::with_ordinal`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (`with_ordinal(366)` in a non-leap year).
  /// - The value for `ordinal` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time = |year, month, day| {
  ///   NaiveDate::from_ymd_opt(year, month, day).and_then(|date| date.and_hms_opt(12, 34, 56))
  /// };
  /// let changed = [2015, 2016].map(|year| {
  ///   at_time(year, 9, 8).map(|instant| [instant.with_ordinal(60), instant.with_ordinal(366)])
  /// });
  /// strict_test_support::ensure_eq(
  ///   changed,
  ///   [
  ///     Some([at_time(2015, 3, 1), None]),
  ///     Some([at_time(2016, 2, 29), at_time(2016, 12, 31)]),
  ///   ],
  ///   "one-based ordinal replacement accounts for leap years",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_ordinal(&self, ordinal: u32) -> Option<Self> {
    self.date.with_ordinal(ordinal).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the day of year (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_ordinal0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (`with_ordinal0(365)` in a non-leap year).
  /// - The value for `ordinal0` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let at_time = |year, month, day| {
  ///   NaiveDate::from_ymd_opt(year, month, day).and_then(|date| date.and_hms_opt(12, 34, 56))
  /// };
  /// let changed = [2015, 2016].map(|year| {
  ///   at_time(year, 9, 8).map(|instant| [instant.with_ordinal0(59), instant.with_ordinal0(365)])
  /// });
  /// strict_test_support::ensure_eq(
  ///   changed,
  ///   [
  ///     Some([at_time(2015, 3, 1), None]),
  ///     Some([at_time(2016, 2, 29), at_time(2016, 12, 31)]),
  ///   ],
  ///   "zero-based ordinal replacement accounts for leap years",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_ordinal0(&self, ordinal0: u32) -> Option<Self> {
    self.date.with_ordinal0(ordinal0).map(|calendar_day| Self {
      date: calendar_day,
      ..*self
    })
  }
}

impl Timelike for NaiveDateTime {
  /// Returns the hour number from 0 to 23.
  ///
  /// See also the [`NaiveTime::hour`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let reading = date.and_then(|day| day.and_hms_milli_opt(12, 34, 56, 789));
  /// strict_test_support::ensure_eq(reading.as_ref().map(Timelike::hour), Some(12), "hour").map(drop)
  /// # }
  /// ```
  #[inline]
  fn hour(&self) -> u32 {
    self.time.hour()
  }

  /// Returns the minute number from 0 to 59.
  ///
  /// See also the [`NaiveTime::minute`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let reading = date.and_then(|day| day.and_hms_milli_opt(12, 34, 56, 789));
  /// strict_test_support::ensure_eq(reading.as_ref().map(Timelike::minute), Some(34), "minute")
  ///   .map(drop)
  /// # }
  /// ```
  #[inline]
  fn minute(&self) -> u32 {
    self.time.minute()
  }

  /// Returns the second number from 0 to 59.
  ///
  /// See also the [`NaiveTime::second`] method.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let reading = date.and_then(|day| day.and_hms_milli_opt(12, 34, 56, 789));
  /// strict_test_support::ensure_eq(reading.as_ref().map(Timelike::second), Some(56), "second")
  ///   .map(drop)
  /// # }
  /// ```
  #[inline]
  fn second(&self) -> u32 {
    self.time.second()
  }

  /// Returns the number of nanoseconds since the whole non-leap second.
  /// The range from 1,000,000,000 to 1,999,999,999 represents
  /// the [leap second](./struct.NaiveTime.html#leap-second-handling).
  ///
  /// See also [`NaiveTime::nanosecond`].
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let reading = date.and_then(|day| day.and_hms_milli_opt(12, 34, 56, 789));
  /// strict_test_support::ensure_eq(
  ///   reading.as_ref().map(Timelike::nanosecond),
  ///   Some(789_000_000),
  ///   "fraction in nanoseconds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn nanosecond(&self) -> u32 {
    self.time.nanosecond()
  }

  /// Makes a new `NaiveDateTime` with the hour number changed.
  ///
  /// See also the [`NaiveTime::with_hour`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `hour` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let at_hour = |hour| date.and_then(|day| day.and_hms_milli_opt(hour, 34, 56, 789));
  /// strict_test_support::ensure_eq(
  ///   at_hour(12).map(|instant| [instant.with_hour(7), instant.with_hour(24)]),
  ///   Some([at_hour(7), None]),
  ///   "changing the hour preserves the date and validates the hour",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_hour(&self, hour: u32) -> Option<Self> {
    self.time.with_hour(hour).map(|clock_time| Self {
      time: clock_time,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the minute number changed.
  ///
  /// See also the [`NaiveTime::with_minute`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `minute` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let at_minute = |minute| date.and_then(|day| day.and_hms_milli_opt(12, minute, 56, 789));
  /// strict_test_support::ensure_eq(
  ///   at_minute(34).map(|instant| [instant.with_minute(45), instant.with_minute(60)]),
  ///   Some([at_minute(45), None]),
  ///   "changing the minute preserves the other fields",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_minute(&self, min: u32) -> Option<Self> {
    self.time.with_minute(min).map(|clock_time| Self {
      time: clock_time,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with the second number changed.
  ///
  /// As with the [`second`](#method.second) method,
  /// the input range is restricted to 0 through 59.
  ///
  /// See also the [`NaiveTime::with_second`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if the value for `second` is invalid.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let at_second = |second| date.and_then(|day| day.and_hms_milli_opt(12, 34, second, 789));
  /// strict_test_support::ensure_eq(
  ///   at_second(56).map(|instant| [instant.with_second(17), instant.with_second(60)]),
  ///   Some([at_second(17), None]),
  ///   "whole seconds must remain below sixty",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_second(&self, sec: u32) -> Option<Self> {
    self.time.with_second(sec).map(|clock_time| Self {
      time: clock_time,
      ..*self
    })
  }

  /// Makes a new `NaiveDateTime` with nanoseconds since the whole non-leap second changed.
  ///
  /// Returns `None` when the resulting `NaiveDateTime` would be invalid.
  /// As with the [`NaiveDateTime::nanosecond`] method,
  /// the input range can exceed 1,000,000,000 for leap seconds.
  ///
  /// See also the [`NaiveTime::with_nanosecond`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if `nanosecond >= 2,000,000,000`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let at_fraction = |nanos| date.and_then(|day| day.and_hms_nano_opt(12, 34, 59, nanos));
  /// strict_test_support::ensure_eq(
  ///   at_fraction(789_000_000).map(|instant| {
  ///     [333_333_333, 1_333_333_333, 2_000_000_000].map(|nanos| instant.with_nanosecond(nanos))
  ///   }),
  ///   Some([at_fraction(333_333_333), at_fraction(1_333_333_333), None]),
  ///   "the fraction can represent one extra second",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_nanosecond(&self, nano: u32) -> Option<Self> {
    self.time.with_nanosecond(nano).map(|clock_time| Self {
      time: clock_time,
      ..*self
    })
  }
}

/// Add a signed time difference to the naive datetime.
///
/// Returns `None` if the resulting datetime is outside the calendar range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2016-07-08T03:05:07", 0, "2016-07-08T03:05:07"),
///   ("2016-07-08T03:05:07", 1_000_000, "2016-07-08T03:05:08"),
///   ("2016-07-08T03:05:07", -1_000_000, "2016-07-08T03:05:06"),
///   ("2016-07-08T03:05:07", 3_660_000_000, "2016-07-08T04:06:07"),
///   ("2016-07-08T03:05:07", 86_400_000_000, "2016-07-09T03:05:07"),
///   (
///     "2016-07-08T03:05:07", 31_536_000_000_000, "2017-07-08T03:05:07",
///   ),
///   (
///     "2016-07-08T03:05:07.980", 450_000, "2016-07-08T03:05:08.430",
///   ),
/// ];
/// let readings = cases.map(|(input, micros, expected)| -> Result<_, ParseError> {
///   Ok((
///     input.parse::<NaiveDateTime>()? + TimeDelta::microseconds(micros),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   readings,
///   "shift the calendar by signed microseconds",
///   |rows| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///   },
/// )
/// .map(drop)
/// # }
/// ```
///
/// When the input represents a leap second, arithmetic accounts for that one leap second.
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2016-07-08T03:05:60.300", 0, "2016-07-08T03:05:60.300"),
///   (
///     "2016-07-08T03:05:60.300", -500_000, "2016-07-08T03:05:59.800",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 500_000, "2016-07-08T03:05:60.800",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 800_000, "2016-07-08T03:06:00.100",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 10_000_000, "2016-07-08T03:06:09.300",
///   ),
///   (
///     "2016-07-08T03:05:60.300", -10_000_000, "2016-07-08T03:05:50.300",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 86_400_000_000, "2016-07-09T03:05:59.300",
///   ),
/// ];
/// let readings = cases.map(|(input, micros, expected)| -> Result<_, ParseError> {
///   Ok((
///     input.parse::<NaiveDateTime>()? + TimeDelta::microseconds(micros),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   readings,
///   "shift the calendar by signed microseconds",
///   |rows| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl Add<TimeDelta> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn add(self, duration: TimeDelta) -> Self::Output {
    self.checked_add_signed(duration)
  }
}

/// Add a standard duration to the naive datetime.
///
/// Returns `None` if the duration or resulting datetime is outside the supported range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl Add<Duration> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn add(self, duration: Duration) -> Self::Output {
    self.checked_add_signed(TimeDelta::from_std(duration).ok()?)
  }
}

/// Add a fixed displacement to the naive datetime.
///
/// Returns `None` if the shifted datetime falls outside the calendar range.
impl Add<FixedOffset> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn add(self, displacement: FixedOffset) -> Self::Output {
    self.checked_add_offset(displacement)
  }
}

/// Add whole calendar months to a local datetime, retaining its time of day.
///
/// The day is clamped to the last day of the destination month. Returns `None` if the calendar
/// shift is out of range.
///
/// # Examples
///
/// ```
/// use chrono::Months;
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2014-01-01T01:00:00", 1, "2014-02-01T01:00:00"),
///   ("2014-01-01T00:02:00", 11, "2014-12-01T00:02:00"),
///   ("2014-01-01T00:00:03", 12, "2015-01-01T00:00:03"),
///   ("2014-01-01T00:00:04", 13, "2015-02-01T00:00:04"),
///   ("2014-01-31T00:05:00", 1, "2014-02-28T00:05:00"),
///   ("2020-01-31T06:00:00", 1, "2020-02-29T06:00:00"),
/// ];
/// let observations = cases.map(|(source, count, expected)| -> Result<_, ParseError> {
///   Ok((
///     source.parse::<NaiveDateTime>()? + Months::new(count),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   (observations, NaiveDateTime::MAX + Months::new(1)),
///   "calendar months preserve wall time and report overflow",
///   |(rows, overflow)| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///       && overflow.is_none()
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl Add<Months> for NaiveDateTime {
  type Output = Option<Self>;

  fn add(self, months: Months) -> Self::Output {
    self.checked_add_months(months)
  }
}

/// Subtract a signed time difference from the naive datetime.
///
/// Returns `None` if the resulting datetime is outside the calendar range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
///
/// # Examples
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2016-07-08T03:05:07", 0, "2016-07-08T03:05:07"),
///   ("2016-07-08T03:05:07", 1_000_000, "2016-07-08T03:05:06"),
///   ("2016-07-08T03:05:07", -1_000_000, "2016-07-08T03:05:08"),
///   ("2016-07-08T03:05:07", 3_660_000_000, "2016-07-08T02:04:07"),
///   ("2016-07-08T03:05:07", 86_400_000_000, "2016-07-07T03:05:07"),
///   (
///     "2016-07-08T03:05:07", 31_536_000_000_000, "2015-07-09T03:05:07",
///   ),
///   (
///     "2016-07-08T03:05:07.450", 670_000, "2016-07-08T03:05:06.780",
///   ),
/// ];
/// let readings = cases.map(|(input, micros, expected)| -> Result<_, ParseError> {
///   Ok((
///     input.parse::<NaiveDateTime>()? - TimeDelta::microseconds(micros),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   readings,
///   "shift the calendar by signed microseconds",
///   |rows| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///   },
/// )
/// .map(drop)
/// # }
/// ```
///
/// When the input represents a leap second, arithmetic accounts for that one leap second.
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2016-07-08T03:05:60.300", 0, "2016-07-08T03:05:60.300"),
///   (
///     "2016-07-08T03:05:60.300", 200_000, "2016-07-08T03:05:60.100",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 500_000, "2016-07-08T03:05:59.800",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 60_000_000, "2016-07-08T03:05:00.300",
///   ),
///   (
///     "2016-07-08T03:05:60.300", 86_400_000_000, "2016-07-07T03:06:00.300",
///   ),
/// ];
/// let readings = cases.map(|(input, micros, expected)| -> Result<_, ParseError> {
///   Ok((
///     input.parse::<NaiveDateTime>()? - TimeDelta::microseconds(micros),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   readings,
///   "shift the calendar by signed microseconds",
///   |rows| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<TimeDelta> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, duration: TimeDelta) -> Self::Output {
    self.checked_sub_signed(duration)
  }
}

/// Subtract a standard duration from the naive datetime.
///
/// Returns `None` if the duration or resulting datetime is outside the supported range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl Sub<Duration> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, duration: Duration) -> Self::Output {
    self.checked_sub_signed(TimeDelta::from_std(duration).ok()?)
  }
}

/// Subtract a fixed displacement from the naive datetime.
///
/// Returns `None` if the shifted datetime falls outside the calendar range.
impl Sub<FixedOffset> for NaiveDateTime {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, displacement: FixedOffset) -> Self::Output {
    self.checked_sub_offset(displacement)
  }
}

/// Subtract whole calendar months from a local datetime, retaining its time of day.
///
/// The day is clamped to the last day of the destination month. Returns `None` if the calendar
/// shift is out of range.
///
/// # Examples
///
/// ```
/// use chrono::Months;
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// # fn main() -> impl std::process::Termination {
/// let cases = [
///   ("2014-01-01T01:00:00", 11, "2013-02-01T01:00:00"),
///   ("2014-01-01T00:02:00", 12, "2013-01-01T00:02:00"),
///   ("2014-01-01T00:00:03", 13, "2012-12-01T00:00:03"),
/// ];
/// let observations = cases.map(|(source, count, expected)| -> Result<_, ParseError> {
///   Ok((
///     source.parse::<NaiveDateTime>()? - Months::new(count),
///     expected.parse::<NaiveDateTime>()?,
///   ))
/// });
/// strict_test_support::ensure_that(
///   (observations, NaiveDateTime::MIN - Months::new(1)),
///   "calendar months preserve wall time and report overflow",
///   |(rows, overflow)| {
///     rows
///       .iter()
///       .all(|row| row.as_ref().is_ok_and(|(actual, expected)| *actual == Some(*expected)))
///       && overflow.is_none()
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<Months> for NaiveDateTime {
  type Output = Option<Self>;

  fn sub(self, months: Months) -> Self::Output {
    self.checked_sub_months(months)
  }
}

/// Subtracts another `NaiveDateTime` from the current date and time.
/// This does not overflow or underflow at all.
///
/// As a part of Chrono's [leap second handling](./struct.NaiveTime.html#leap-second-handling),
/// the subtraction assumes that **there is no leap second ever**,
/// except when any of the `NaiveDateTime`s themselves represents a leap second
/// in which case the assumption becomes that
/// **there are exactly one (or two) leap second(s) ever**.
///
/// The implementation is a wrapper around [`NaiveDateTime::signed_duration_since`].
///
/// # Example
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let parse = str::parse::<NaiveDateTime>;
/// let differences = || -> Result<_, ParseError> {
///   Ok([
///     parse("2016-07-08T03:05:07")? - parse("2016-07-08T02:04:06")?,
///     parse("2016-07-08T00:07:06.500")? - parse("2016-01-01T00:00:00")?,
///   ])
/// };
/// let expected = [3_661_000_000, 16_330_026_500_000].map(TimeDelta::microseconds);
/// strict_test_support::ensure_eq(
///   differences(),
///   Ok(expected),
///   "calendar and fractional differences",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds are handled, but the subtraction assumes that no other leap
/// seconds happened.
///
/// ```
/// use chrono::NaiveDateTime;
/// use chrono::ParseError;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let parse = str::parse::<NaiveDateTime>;
/// let differences = || -> Result<_, ParseError> {
///   let leap = parse("2015-06-30T23:59:60.500")?;
///   Ok([leap - parse("2015-06-30T23:00:00")?, parse("2015-07-01T01:00:00")? - leap])
/// };
/// let expected = [3_600_500_000, 3_599_500_000].map(TimeDelta::microseconds);
/// strict_test_support::ensure_eq(
///   differences(),
///   Ok(expected),
///   "subtraction on both sides of a leap second",
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<Self> for NaiveDateTime {
  type Output = TimeDelta;

  #[inline]
  fn sub(self, rhs: Self) -> TimeDelta {
    self.signed_duration_since(rhs)
  }
}

/// Add `Days` to `NaiveDateTime`.
///
/// Returns `None` if the resulting date would be outside the calendar range.
impl Add<Days> for NaiveDateTime {
  type Output = Option<Self>;

  fn add(self, days: Days) -> Self::Output {
    self.checked_add_days(days)
  }
}

/// Subtract `Days` from `NaiveDateTime`.
///
/// Returns `None` if the resulting date would be outside the calendar range.
impl Sub<Days> for NaiveDateTime {
  type Output = Option<Self>;

  fn sub(self, days: Days) -> Self::Output {
    self.checked_sub_days(days)
  }
}

/// The `Debug` output of the naive date and time `dt` is the same as
/// [`dt.format_with_pattern("%Y-%m-%dT%H:%M:%S%.f")`](crate::format::strftime).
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
/// use chrono::NaiveDate;
///
/// let rendered = NaiveDate::from_ymd_opt(2016, 11, 15)
///   .and_then(|date| date.and_hms_opt(7, 39, 24))
///   .map(|instant| format!("{instant:?}"));
/// strict_test_support::ensure_eq(
///   rendered,
///   Some("2016-11-15T07:39:24".to_owned()),
///   "ISO 8601 datetime",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds may also be used.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::NaiveDate;
/// let rendered = NaiveDate::from_ymd_opt(2015, 6, 30)
///   .and_then(|date| date.and_hms_milli_opt(23, 59, 59, 1_500))
///   .map(|instant| format!("{instant:?}"));
/// strict_test_support::ensure_eq(
///   rendered,
///   Some("2015-06-30T23:59:60.500".to_owned()),
///   "ISO 8601 leap second",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Debug for NaiveDateTime {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.iso8601(), f)
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for NaiveDateTime {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "{}T{}", self.date, self.time);
  }
}

/// The `Display` output of the naive date and time `dt` is the same as
/// [`dt.format_with_pattern("%Y-%m-%d %H:%M:%S%.f")`](crate::format::strftime).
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
/// use chrono::NaiveDate;
///
/// let rendered = NaiveDate::from_ymd_opt(2016, 11, 15)
///   .and_then(|date| date.and_hms_opt(7, 39, 24))
///   .map(|instant| instant.to_string());
/// strict_test_support::ensure_eq(
///   rendered,
///   Some("2016-11-15 07:39:24".to_owned()),
///   "display separates date and time with a space",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Leap seconds may also be used.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::NaiveDate;
/// let rendered = NaiveDate::from_ymd_opt(2015, 6, 30)
///   .and_then(|date| date.and_hms_milli_opt(23, 59, 59, 1_500))
///   .map(|instant| instant.to_string());
/// strict_test_support::ensure_eq(
///   rendered,
///   Some("2015-06-30 23:59:60.500".to_owned()),
///   "display preserves the leap second",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Display for NaiveDateTime {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.date.fmt(f)?;
    f.write_char(' ')?;
    self.time.fmt(f)
  }
}

/// Parsing a `str` into a `NaiveDateTime` uses the same format,
/// [`%Y-%m-%dT%H:%M:%S%.f`](crate::format::strftime), as in `Debug`.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
/// use chrono::NaiveDateTime;
///
/// let readings =
///   ["2015-09-18T23:56:04", "+12345-6-7T7:59:60.5", "foo"].map(str::parse::<NaiveDateTime>);
/// let regular = NaiveDate::from_ymd_opt(2015, 9, 18).and_then(|date| date.and_hms_opt(23, 56, 4));
/// let leap =
///   NaiveDate::from_ymd_opt(12_345, 6, 7).and_then(|date| date.and_hms_milli_opt(7, 59, 59, 1_500));
/// strict_test_support::ensure_that(
///   readings,
///   "read ISO 8601 with extended years and leap seconds",
///   |[plain, extended, invalid]| {
///     plain.as_ref().is_ok_and(|instant| Some(*instant) == regular)
///       && extended.as_ref().is_ok_and(|instant| Some(*instant) == leap)
///       && invalid.is_err()
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl str::FromStr for NaiveDateTime {
  type Err = ParseError;

  fn from_str(s: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    // This civil spelling uses an uppercase `T`. The relaxed RFC 3339 parser accepts a
    // broader set of separators and handles the offset separately.
    let fields = ISO_DATE_FIELDS
      .iter()
      .chain([&Item::Space(""), &Item::Literal("T")])
      .chain(ISO_TIME_FIELDS.iter());
    parse(&mut parsed, s, fields)?;
    parsed.resolve_naive_datetime_with_offset(0)
  }
}

/// The default value for a `NaiveDateTime` is 1st of January 1970 at 00:00:00.
///
/// Note that while this may look like the UNIX epoch, it is missing the
/// time zone. The actual UNIX epoch cannot be expressed by this type,
/// however it is available as [`DateTime::UNIX_EPOCH`].
impl Default for NaiveDateTime {
  fn default() -> Self {
    DateTime::UNIX_EPOCH.naive_utc()
  }
}
