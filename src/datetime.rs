// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! ISO 8601 date and time with time zone.

#[cfg(any(
  feature = "std",
  all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  )
))]
mod clock;
#[cfg(all(feature = "alloc", not(feature = "std"), not(test)))]
use alloc::string::String;
#[cfg(all(feature = "alloc", not(feature = "std"), not(test)))]
use alloc::string::ToString as _;
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt;
use core::fmt::Write as _;
use core::hash;
use core::ops::Add;
use core::ops::Sub;
use core::str;
use core::time::Duration;
#[cfg(feature = "std")]
use std::time::SystemTime;

#[cfg(feature = "now")]
pub use clock::ClockError;
#[cfg(any(
  feature = "std",
  all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  )
))]
pub use clock::DateTimeConversionError;
#[cfg(feature = "std")]
pub use clock::SystemTimeRangeError;
#[cfg(feature = "rkyv")]
use rkyv::Archive;
#[cfg(feature = "rkyv")]
use rkyv::Deserialize;
#[cfg(feature = "rkyv")]
use rkyv::Serialize;

use crate::Datelike;
use crate::Months;
use crate::TimeDelta;
use crate::Timelike;
use crate::Weekday;
#[cfg(feature = "alloc")]
use crate::format::DelayedFormat;
use crate::format::Fixed;
use crate::format::Item;
#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
use crate::format::Locale;
use crate::format::ParseError;
use crate::format::ParseResult;
use crate::format::Parsed;
#[cfg(any(feature = "alloc", feature = "serde"))]
use crate::format::SecondsFormat;
use crate::format::StrftimeItems;
use crate::format::parse;
use crate::format::parse_and_remainder;
use crate::format::parse_rfc3339;
#[cfg(feature = "alloc")]
use crate::format::write_rfc2822;
#[cfg(any(feature = "alloc", feature = "serde"))]
use crate::format::write_rfc3339;
use crate::naive::Days;
use crate::naive::IsoWeek;
use crate::naive::NaiveDate;
use crate::naive::NaiveDateTime;
use crate::naive::NaiveTime;
use crate::narrow_i32;
use crate::offset::FixedOffset;
#[cfg(feature = "clock")]
use crate::offset::Local;
use crate::offset::LocalResult;
use crate::offset::Offset as _;
use crate::offset::TimeZone;
use crate::offset::Utc;
use crate::try_opt;
use crate::wide_i32;

/// documented at re-export site
#[cfg(feature = "serde")]
pub mod serde;

#[cfg(test)]
mod tests;

/// ISO 8601 combined date and time with time zone.
///
/// There are some constructors implemented here (the `from_*` methods), but
/// the general-purpose constructors are all via the methods on the
/// [`TimeZone`](./offset/trait.TimeZone.html) implementations.
#[derive(Clone)]
#[cfg_attr(
  feature = "rkyv",
  derive(Archive, Deserialize, Serialize),
  rkyv(compare(PartialEq, PartialOrd))
)]
pub struct DateTime<Tz: TimeZone> {
  /// The instant's calendar reading in UTC.
  datetime: NaiveDateTime,
  /// Timezone offset applied to derive the local reading.
  offset:   Tz::Offset,
}

impl<Tz: TimeZone> DateTime<Tz> {
  /// Makes a new `DateTime` from its components: a `NaiveDateTime` in UTC and an `Offset`.
  ///
  /// This is a low-level method, intended for use cases such as deserializing a `DateTime` or
  /// passing it through FFI.
  ///
  /// For regular use you will probably want to use a method such as
  /// [`TimeZone::resolve_local_datetime`] or [`NaiveDateTime::and_local_timezone`] instead.
  ///
  /// # Example
  ///
  /// ```
  /// # #[cfg(feature = "clock")]
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::DateTime;
  /// use chrono::Local;
  ///
  /// let readings = Local::try_now().map(|original| {
  ///   let copy =
  ///     DateTime::<Local>::from_naive_utc_and_offset(original.naive_utc(), *original.offset());
  ///   (original, copy)
  /// });
  /// strict_test_support::ensure_that(readings, "rebuild the instant and its offset", |reading| {
  ///   reading
  ///     .as_ref()
  ///     .is_ok_and(|(original, copy)| original == copy && original.offset() == copy.offset())
  /// })
  /// .map(drop)
  /// # }
  /// # #[cfg(not(feature = "clock"))]
  /// # fn main() {}
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_naive_utc_and_offset(datetime: NaiveDateTime, offset: Tz::Offset) -> Self {
    Self {
      datetime,
      offset,
    }
  }

  /// Make a `DateTime` from a local calendar reading and the offset already known for that reading.
  ///
  /// # Errors
  ///
  /// Returns `None` if subtracting the offset would put the UTC instant outside the calendar range.
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "provides a direct local-to-UTC constructor for downstream timezone integrations that already know the offset"
  )]
  pub fn from_naive_local_and_offset(datetime: NaiveDateTime, offset: Tz::Offset) -> Option<Self> {
    let utc = datetime.checked_sub_offset(offset.fix())?;
    Some(Self::from_naive_utc_and_offset(utc, offset))
  }

  /// Retrieves the date component.
  ///
  /// Returns `None` if applying the UTC offset would put the date outside the range of
  /// [`NaiveDate`].
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::prelude::*;
  /// # fn main() -> impl std::process::Termination {
  /// let utc = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).single();
  /// let east =
  ///   FixedOffset::east_opt(23).and_then(|zone| zone.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).single());
  /// let readings = [
  ///   utc.and_then(|instant| instant.date_naive()),
  ///   east.and_then(|instant| instant.date_naive()),
  /// ];
  /// let january = NaiveDate::from_ymd_opt(2020, 1, 1);
  /// strict_test_support::ensure_eq(readings, [january, january], "local calendar day").map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub fn date_naive(&self) -> Option<NaiveDate> {
    Some(self.naive_local()?.date())
  }

  /// Retrieves the time component.
  #[inline]
  #[must_use]
  pub fn time(&self) -> NaiveTime {
    self.datetime.time().add(self.offset.fix())
  }

  /// Returns the number of non-leap seconds since January 1, 1970 0:00:00 UTC
  /// (aka "UNIX timestamp").
  ///
  /// The reverse operation of creating a [`DateTime`] from a timestamp can be performed
  /// using [`from_timestamp`](DateTime::from_timestamp) or [`TimeZone::timestamp_opt`].
  ///
  /// ```
  /// use chrono::DateTime;
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  /// # fn main() -> impl std::process::Termination {
  /// let observation = Utc.with_ymd_and_hms(2015, 5, 15, 0, 0, 0).single().map(|instant| {
  ///   (
  ///     instant,
  ///     instant.timestamp(),
  ///     DateTime::from_timestamp(instant.timestamp(), instant.timestamp_subsec_nanos()),
  ///   )
  /// });
  /// strict_test_support::ensure_that(observation, "Unix seconds round trip", |sample| {
  ///   sample.is_some_and(|(instant, seconds, decoded)| {
  ///     seconds == 1_431_648_000 && decoded == Some(instant)
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn timestamp(&self) -> i64 {
    let epoch_day = wide_i32(self.datetime.date().to_epoch_days());
    let within_day = wide_i32(self.datetime.time().whole_seconds().cast_signed());
    epoch_day.saturating_mul(86_400).saturating_add(within_day)
  }

  /// Returns the number of non-leap-milliseconds since January 1, 1970 UTC.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let counts = [(1970, 1, 1, 0, 0, 1, 444), (2001, 9, 9, 1, 46, 40, 555)].map(
  ///   |(year, month, day, hour, minute, second, fraction)| {
  ///     NaiveDate::from_ymd_opt(year, month, day).map(|calendar| {
  ///       let milli = calendar
  ///         .and_hms_milli_opt(hour, minute, second, fraction)
  ///         .map(|wall| wall.and_utc().timestamp_millis());
  ///       let micro = calendar
  ///         .and_hms_micro_opt(hour, minute, second, fraction)
  ///         .map(|wall| wall.and_utc().timestamp_micros());
  ///       (milli, micro)
  ///     })
  ///   },
  /// );
  /// strict_test_support::ensure_eq(
  ///   counts,
  ///   [
  ///     Some((Some(1_444), Some(1_000_444))),
  ///     Some((Some(1_000_000_000_555), Some(1_000_000_000_000_555))),
  ///   ],
  ///   "Unix counters report time in the selected unit",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn timestamp_millis(&self) -> i64 {
    self
      .timestamp()
      .saturating_mul(1_000)
      .saturating_add(wide_i32(self.timestamp_subsec_millis().cast_signed()))
  }

  /// Returns the number of non-leap-microseconds since January 1, 1970 UTC.
  ///
  /// See [`Self::timestamp_millis`] for a comparison of microsecond and millisecond readings.
  #[inline]
  #[must_use]
  pub const fn timestamp_micros(&self) -> i64 {
    self
      .timestamp()
      .saturating_mul(1_000_000)
      .saturating_add(wide_i32(self.timestamp_subsec_micros().cast_signed()))
  }

  /// Returns the number of non-leap-nanoseconds since January 1, 1970 UTC.
  ///
  /// # Errors
  ///
  /// An `i64` with nanosecond precision can span a range of ~584 years. This function returns
  /// `None` on an out of range `DateTime`.
  ///
  /// The dates that can be represented as nanoseconds are between 1677-09-21T00:12:43.145224192
  /// and 2262-04-11T23:47:16.854775807.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let fields = [
  ///   (1970, 1, 1, 0, 0, 1, 444),
  ///   (2001, 9, 9, 1, 46, 40, 555),
  ///   (1677, 9, 21, 0, 12, 43, 145_224_192),
  ///   (2262, 4, 11, 23, 47, 16, 854_775_807),
  ///   (1677, 9, 21, 0, 12, 43, 145_224_191),
  ///   (2262, 4, 11, 23, 47, 16, 854_775_808),
  /// ];
  /// let counts = fields.map(|(year, month, day, hour, minute, second, nanos)| {
  ///   NaiveDate::from_ymd_opt(year, month, day)
  ///     .and_then(|calendar| calendar.and_hms_nano_opt(hour, minute, second, nanos))
  ///     .map(|wall| wall.and_utc().timestamp_nanos_opt())
  /// });
  /// let expected = [
  ///   Some(1_000_000_444),
  ///   Some(1_000_000_000_000_000_555),
  ///   Some(i64::MIN),
  ///   Some(i64::MAX),
  ///   None,
  ///   None,
  /// ];
  /// strict_test_support::ensure_eq(counts, expected.map(Some), "nanosecond bounds").map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn timestamp_nanos_opt(&self) -> Option<i64> {
    let mut timestamp = self.timestamp();
    let mut subsec_nanos = wide_i32(self.timestamp_subsec_nanos().cast_signed());
    // `(timestamp * 1_000_000_000) + subsec_nanos` may create a temporary that underflows while
    // the final value can be represented as an `i64`.
    // As workaround we converting the negative case to:
    // `((timestamp + 1) * 1_000_000_000) + (ns - 1_000_000_000)``
    //
    // Also see <https://github.com/chronotope/chrono/issues/1289>.
    if timestamp < 0 {
      subsec_nanos = subsec_nanos.saturating_sub(1_000_000_000);
      timestamp = timestamp.saturating_add(1);
    }
    try_opt!(timestamp.checked_mul(1_000_000_000)).checked_add(subsec_nanos)
  }

  /// Returns the number of milliseconds since the last second boundary.
  ///
  /// In event of a leap second this may exceed 999.
  #[inline]
  #[must_use]
  pub const fn timestamp_subsec_millis(&self) -> u32 {
    self.timestamp_subsec_nanos().div_euclid(1_000_000)
  }

  /// Returns the number of microseconds since the last second boundary.
  ///
  /// In event of a leap second this may exceed 999,999.
  #[inline]
  #[must_use]
  pub const fn timestamp_subsec_micros(&self) -> u32 {
    self.timestamp_subsec_nanos().div_euclid(1_000)
  }

  /// Returns the number of nanoseconds since the last second boundary
  ///
  /// In event of a leap second this may exceed 999,999,999.
  #[inline]
  #[must_use]
  pub const fn timestamp_subsec_nanos(&self) -> u32 {
    self.datetime.time().fractional_nanos()
  }

  /// Retrieves an associated offset from UTC.
  #[inline]
  #[must_use]
  pub const fn offset(&self) -> &Tz::Offset {
    &self.offset
  }

  /// Retrieves an associated time zone.
  #[inline]
  #[must_use]
  pub fn timezone(&self) -> Tz {
    TimeZone::from_offset(&self.offset)
  }

  /// Changes the associated time zone.
  /// The returned `DateTime` references the same instant of time from the perspective of the
  /// provided time zone.
  ///
  /// # Errors
  ///
  /// Returns the destination timezone's error if its offset cannot be determined for this instant.
  #[inline]
  pub fn with_timezone<Tz2: TimeZone>(&self, tz: &Tz2) -> Result<DateTime<Tz2>, Tz2::OffsetError> {
    tz.resolve_utc_datetime(self.datetime)
  }

  /// Fix the offset from UTC to its current value, dropping the associated timezone information.
  /// This is useful for converting a generic `DateTime<Tz: Timezone>` to `DateTime<FixedOffset>`.
  #[inline]
  #[must_use]
  pub fn fixed_offset(&self) -> DateTime<FixedOffset> {
    DateTime::from_naive_utc_and_offset(self.datetime, self.offset.fix())
  }

  /// Turn this `DateTime` into a `DateTime<Utc>`, dropping the offset and associated timezone
  /// information.
  #[inline]
  #[must_use]
  pub const fn to_utc(&self) -> DateTime<Utc> {
    DateTime {
      datetime: self.datetime,
      offset:   Utc,
    }
  }

  /// Adds given `TimeDelta` to the current date and time.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date is out of range or its timezone offset is unavailable.
  #[inline]
  #[must_use]
  pub fn checked_add_signed(self, rhs: TimeDelta) -> Option<Self> {
    let datetime = self.datetime.checked_add_signed(rhs)?;
    let tz = self.timezone();
    tz.resolve_utc_datetime(datetime).ok()
  }

  /// Adds given `Months` to the current date and time.
  ///
  /// Uses the last day of the month if the day does not exist in the resulting month.
  ///
  /// See [`NaiveDate::checked_add_months`] for more details on behavior.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  /// - The resulting UTC datetime would be out of range.
  /// - The resulting local datetime would be out of range (unless `months` is zero).
  #[must_use]
  pub fn checked_add_months(self, months: Months) -> Option<Self> {
    // `NaiveDate::checked_add_months` has a fast path for `Months(0)` that does not validate
    // the resulting date, with which we can return `Some` even for an out of range local
    // datetime.
    self
      .overflowing_naive_local()
      .checked_add_months(months)?
      .and_local_timezone(&Tz::from_offset(&self.offset))
      .single()
  }

  /// Subtracts given `TimeDelta` from the current date and time.
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date is out of range or its timezone offset is unavailable.
  #[inline]
  #[must_use]
  pub fn checked_sub_signed(self, rhs: TimeDelta) -> Option<Self> {
    let datetime = self.datetime.checked_sub_signed(rhs)?;
    let tz = self.timezone();
    tz.resolve_utc_datetime(datetime).ok()
  }

  /// Subtracts given `Months` from the current date and time.
  ///
  /// Uses the last day of the month if the day does not exist in the resulting month.
  ///
  /// See [`NaiveDate::checked_sub_months`] for more details on behavior.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  /// - The resulting UTC datetime would be out of range.
  /// - The resulting local datetime would be out of range (unless `months` is zero).
  #[must_use]
  pub fn checked_sub_months(self, months: Months) -> Option<Self> {
    // `NaiveDate::checked_sub_months` has a fast path for `Months(0)` that does not validate
    // the resulting date, with which we can return `Some` even for an out of range local
    // datetime.
    self
      .overflowing_naive_local()
      .checked_sub_months(months)?
      .and_local_timezone(&Tz::from_offset(&self.offset))
      .single()
  }

  /// Add a duration in [`Days`] to the date part of the `DateTime`.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  /// - The resulting UTC datetime would be out of range.
  /// - The resulting local datetime would be out of range (unless `days` is zero).
  #[must_use]
  pub fn checked_add_days(self, days: Days) -> Option<Self> {
    if days == Days::new(0) {
      return Some(self);
    }
    // `NaiveDate::add_days` has a fast path if the result remains within the same year, that
    // does not validate the resulting date. This allows us to return `Some` even for an out of
    // range local datetime when adding `Days(0)`.
    self
      .overflowing_naive_local()
      .checked_add_days(days)
      .and_then(|dt| self.timezone().resolve_local_datetime(dt).single())
      .filter(|dt| dt <= &DateTime::<Utc>::MAX_UTC)
  }

  /// Subtract a duration in [`Days`] from the date part of the `DateTime`.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  /// - The resulting UTC datetime would be out of range.
  /// - The resulting local datetime would be out of range (unless `days` is zero).
  #[must_use]
  pub fn checked_sub_days(self, days: Days) -> Option<Self> {
    // `NaiveDate::add_days` has a fast path if the result remains within the same year, that
    // does not validate the resulting date. This allows us to return `Some` even for an out of
    // range local datetime when adding `Days(0)`.
    self
      .overflowing_naive_local()
      .checked_sub_days(days)
      .and_then(|dt| self.timezone().resolve_local_datetime(dt).single())
      .filter(|dt| dt >= &DateTime::<Utc>::MIN_UTC)
  }

  /// Subtracts another `DateTime` from the current date and time.
  /// This does not overflow or underflow at all.
  #[inline]
  #[must_use]
  pub fn signed_duration_since<Tz2: TimeZone>(self, rhs: impl Borrow<DateTime<Tz2>>) -> TimeDelta {
    self.datetime.signed_duration_since(rhs.borrow().datetime)
  }

  /// Returns a view to the naive UTC datetime.
  #[inline]
  #[must_use]
  pub const fn naive_utc(&self) -> NaiveDateTime {
    self.datetime
  }

  /// Returns a view to the naive local datetime.
  ///
  /// Returns `None` if applying the UTC offset would put the wall time outside the range of
  /// [`NaiveDateTime`].
  #[inline]
  #[must_use]
  pub fn naive_local(&self) -> Option<NaiveDateTime> {
    self.datetime.checked_add_offset(self.offset.fix())
  }

  /// Returns the naive local datetime.
  ///
  /// This makes use of the buffer space outside of the representable range of values of
  /// `NaiveDateTime`. The result can be used as intermediate value, but should never be exposed
  /// outside chrono.
  #[inline]
  #[must_use]
  pub(crate) fn overflowing_naive_local(&self) -> NaiveDateTime {
    self.datetime.overflowing_add_offset(self.offset.fix())
  }

  /// Retrieve the elapsed years from now to the given [`DateTime`].
  ///
  /// # Errors
  ///
  /// Returns `None` if `base > self`.
  #[must_use]
  pub fn years_since(&self, base: &Self) -> Option<u32> {
    let years = self.year().saturating_sub(base.year());
    let earlier_time = (self.month(), self.day(), self.time()) < (base.month(), base.day(), base.time());

    u32::try_from(years.saturating_sub(i32::from(earlier_time))).ok()
  }

  /// Returns an RFC 2822 date and time string such as `Tue, 1 Jul 2003 10:52:37 +0200`.
  ///
  /// # Errors
  ///
  /// Returns [`fmt::Error`] if the local year is outside `0..=9999` and cannot be written with four
  /// digits.
  #[cfg(feature = "alloc")]
  pub fn to_rfc2822(&self) -> Result<String, fmt::Error> {
    // Reserve room for the complete mail date. Benchmarking this path found that capacities
    // below 32 bytes made formatting approximately 20 percent slower.
    let mut result = String::with_capacity(32);
    write_rfc2822(&mut result, self.overflowing_naive_local(), self.offset.fix())?;
    Ok(result)
  }

  /// Returns an RFC 3339 and ISO 8601 date and time string such as `1996-12-19T16:39:57-08:00`.
  #[cfg(feature = "alloc")]
  #[must_use]
  pub fn to_rfc3339(&self) -> String {
    self.to_rfc3339_opts(SecondsFormat::AutoSi, false)
  }

  /// Return an RFC 3339 and ISO 8601 date and time string with subseconds
  /// formatted as per `SecondsFormat`.
  ///
  /// If `use_z` is true and the timezone is UTC (offset 0), uses `Z` as
  /// per [`Fixed::TimezoneOffsetColonZ`]. If `use_z` is false, uses
  /// [`Fixed::TimezoneOffsetColon`]
  ///
  /// # Examples
  ///
  /// ```rust
  /// use chrono::DateTime;
  /// use chrono::FixedOffset;
  /// use chrono::SecondsFormat;
  /// # fn main() -> impl std::process::Termination {
  /// let readings = ["2018-01-26T18:30:09.453829Z", "2018-01-26T10:30:09.453829+08:00"]
  ///   .map(str::parse::<DateTime<FixedOffset>>);
  /// let output = readings.map(|reading| {
  ///   reading.map(|instant| {
  ///     [
  ///       instant.to_rfc3339_opts(SecondsFormat::Millis, false),
  ///       instant.to_rfc3339_opts(SecondsFormat::Millis, true),
  ///       instant.to_rfc3339_opts(SecondsFormat::Secs, true),
  ///     ]
  ///   })
  /// });
  /// let expected = [
  ///   [
  ///     "2018-01-26T18:30:09.453+00:00",
  ///     "2018-01-26T18:30:09.453Z",
  ///     "2018-01-26T18:30:09Z",
  ///   ],
  ///   [
  ///     "2018-01-26T10:30:09.453+08:00",
  ///     "2018-01-26T10:30:09.453+08:00",
  ///     "2018-01-26T10:30:09+08:00",
  ///   ],
  /// ];
  /// strict_test_support::ensure_that(output, "precision and UTC spelling", |actual| {
  ///   actual
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(row, wanted)| row.as_ref().is_ok_and(|text| *text == wanted))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[cfg(feature = "alloc")]
  #[must_use]
  pub fn to_rfc3339_opts(&self, secform: SecondsFormat, use_z: bool) -> String {
    self.display_rfc3339(secform, use_z).to_string()
  }

  /// Format the validated calendar fields, forwarding errors from the destination writer.
  #[cfg(any(feature = "alloc", feature = "serde"))]
  fn display_rfc3339(&self, precision: SecondsFormat, use_z: bool) -> impl fmt::Display {
    fmt::from_fn(move |writer| write_rfc3339(writer, self.overflowing_naive_local(), self.offset.fix(), precision, use_z))
  }

  /// Replace the time of day on the current local date and resolve it in the same timezone.
  ///
  /// The new time can have a different UTC offset from the original time. A fold returns both
  /// matching instants in chronological order. A gap returns `LocalResult::None`, as does a
  /// replacement that would move the UTC instant beyond the calendar's supported range.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// use chrono::NaiveTime;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let noon = NaiveTime::from_hms_opt(12, 0, 0);
  /// let times = [noon, Some(NaiveTime::MIN)]
  ///   .map(|time| DateTime::UNIX_EPOCH.with_time(time?).single().map(|instant| instant.time()));
  /// strict_test_support::ensure_eq(
  ///   times,
  ///   [noon, Some(NaiveTime::MIN)],
  ///   "set noon and midnight on the same UTC date",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub fn with_time(&self, time: NaiveTime) -> LocalResult<Self> {
    self
      .timezone()
      .resolve_local_datetime(self.overflowing_naive_local().date().and_time(time))
  }

  /// The minimum possible `DateTime<Utc>`.
  pub const MIN_UTC: DateTime<Utc> = DateTime {
    datetime: NaiveDateTime::MIN,
    offset:   Utc,
  };
  /// The maximum possible `DateTime<Utc>`.
  pub const MAX_UTC: DateTime<Utc> = DateTime {
    datetime: NaiveDateTime::MAX,
    offset:   Utc,
  };
}

impl DateTime<Utc> {
  /// Converts a platform wall-clock sample without panicking on an out-of-range time.
  ///
  /// This does not acquire a new sample. Times on either side of the Unix epoch
  /// retain their full nanosecond precision. The platform's range and resolution
  /// still apply to the supplied [`SystemTime`].
  ///
  /// # Errors
  ///
  /// Returns [`DateTimeConversionError`] containing `sample` when its distance
  /// from the epoch or its calendar date is outside Chrono's supported range.
  ///
  /// ```
  /// # #[cfg(feature = "std")]
  /// # fn main() -> impl std::process::Termination {
  /// use std::time::UNIX_EPOCH;
  ///
  /// use chrono::DateTime;
  /// use chrono::Utc;
  ///
  /// let instant = DateTime::<Utc>::from_system_time(UNIX_EPOCH);
  /// strict_test_support::ensure_that(instant, "the native epoch is the UTC epoch", |value| {
  ///   value.as_ref().is_ok_and(|utc| *utc == DateTime::UNIX_EPOCH)
  /// })
  /// .map(drop)
  /// # }
  /// # #[cfg(not(feature = "std"))]
  /// # fn main() {}
  /// ```
  #[cfg(feature = "std")]
  #[allow(
    clippy::single_call_fn,
    reason = "provides a named checked conversion of a native clock sample and preserves the sample on range failure"
  )]
  pub fn from_system_time(sample: SystemTime) -> Result<Self, DateTimeConversionError> {
    Self::try_from(sample)
  }

  /// Converts a JavaScript date without treating an invalid date as the Unix epoch.
  ///
  /// JavaScript dates have integer millisecond precision. A valid date before
  /// the Unix epoch retains its sign. The date is sampled once; errors preserve
  /// both the object and the milliseconds observed at that moment.
  ///
  /// # Errors
  ///
  /// Returns [`DateTimeConversionError::JsDate`] for an invalid JavaScript date
  /// (`NaN`) or a date outside Chrono's calendar range.
  #[cfg(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  ))]
  pub fn from_js_date(sample: js_sys::Date) -> Result<Self, DateTimeConversionError> {
    Self::try_from(sample)
  }

  /// Makes a new `DateTime<Utc>` from the number of non-leap seconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp").
  ///
  /// This is a convenience wrapper around [`DateTime::from_timestamp`],
  /// which is useful in functions like [`Iterator::map`] to avoid a closure.
  ///
  /// This is guaranteed to round-trip with regard to [`timestamp`](DateTime::timestamp).
  ///
  /// If you need to create a `DateTime` with a [`TimeZone`] different from [`Utc`], use
  /// [`TimeZone::timestamp_opt`] or [`DateTime::with_timezone`]; if you need to create a
  /// `DateTime` with more precision, use [`DateTime::from_timestamp_micros`],
  /// [`DateTime::from_timestamp_millis`], or [`DateTime::from_timestamp_nanos`].
  ///
  /// # Errors
  ///
  /// Returns `None` on out-of-range number of seconds,
  /// otherwise returns `Some(DateTime {...})`.
  ///
  /// # Examples
  ///
  /// Using [`Option::and_then`]:
  ///
  /// ```
  /// # use chrono::DateTime;
  /// # fn main() -> impl std::process::Termination {
  /// let seconds = Some(1_431_648_000);
  /// let instant = seconds.and_then(DateTime::from_timestamp_secs);
  /// let displayed = instant.map(|clock| clock.to_string());
  /// strict_test_support::ensure_that(
  ///   (seconds, instant, displayed),
  ///   "Unix seconds resolve to the expected UTC reading",
  ///   |reading| reading.2.as_deref() == Some("2015-05-15 00:00:00 UTC"),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Using [`Iterator::map`]:
  ///
  /// ```
  /// # use chrono::{DateTime, Utc};
  /// # fn main() -> impl std::process::Termination {
  /// let source = [i64::MIN, 1_000_000_000, 1_234_567_890, i64::MAX];
  /// let timestamps: Vec<Option<DateTime<Utc>>> =
  ///   source.into_iter().map(DateTime::from_timestamp_secs).collect();
  /// let expected = ["2001-09-09T01:46:40Z", "2009-02-13T23:31:30Z"].map(DateTime::parse_from_rfc3339);
  /// strict_test_support::ensure_that(
  ///   (source, timestamps, expected),
  ///   "representable timestamps retain their instants and the extremes are absent",
  ///   |(_, actual, expected)| {
  ///     let [None, Some(first), Some(second), None] = actual.as_slice() else {
  ///       return false;
  ///     };
  ///     let [first_expected, second_expected] = expected;
  ///     first_expected.as_ref().is_ok_and(|instant| first == instant)
  ///       && second_expected.as_ref().is_ok_and(|instant| second == instant)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes checked whole-second timestamps without requiring a fractional count"
  )]
  pub const fn from_timestamp_secs(secs: i64) -> Option<Self> {
    Self::from_timestamp(secs, 0)
  }

  /// Makes a new `DateTime<Utc>` from the number of non-leap seconds
  /// since January 1, 1970 0:00:00 UTC (aka "UNIX timestamp")
  /// and the number of nanoseconds since the last whole non-leap second.
  ///
  /// This is guaranteed to round-trip with regard to [`timestamp`](DateTime::timestamp) and
  /// [`timestamp_subsec_nanos`](DateTime::timestamp_subsec_nanos).
  ///
  /// If you need to create a `DateTime` with a [`TimeZone`] different from [`Utc`], use
  /// [`TimeZone::timestamp_opt`] or [`DateTime::with_timezone`].
  ///
  /// The nanosecond part can exceed 1,000,000,000 in order to represent a
  /// [leap second](NaiveTime#leap-second-handling), but only when `secs % 60 == 59`.
  /// (The true "UNIX timestamp" cannot represent a leap second unambiguously.)
  ///
  /// # Errors
  ///
  /// Returns `None` on out-of-range number of seconds and/or
  /// invalid nanosecond, otherwise returns `Some(DateTime {...})`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// # fn main() -> impl std::process::Termination {
  /// let instant = DateTime::from_timestamp(1_431_648_000, 0);
  /// let round_trip = instant
  ///   .and_then(|clock| DateTime::from_timestamp(clock.timestamp(), clock.timestamp_subsec_nanos()));
  /// let rendered = instant.map(|clock| clock.to_string());
  /// strict_test_support::ensure_that(
  ///   (instant, round_trip, rendered),
  ///   "the UTC timestamp and fraction reconstruct the displayed instant",
  ///   |(original, reconstructed, text)| {
  ///     original == reconstructed && text.as_deref() == Some("2015-05-15 00:00:00 UTC")
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_timestamp(secs: i64, nsecs: u32) -> Option<Self> {
    let (days, within_day) = NaiveTime::split_day(secs);
    let calendar_day = try_opt!(NaiveDate::from_epoch_days(try_opt!(narrow_i32(days))));
    let time = try_opt!(NaiveTime::from_num_seconds_from_midnight_opt(within_day, nsecs));
    Some(calendar_day.and_time(time).and_utc())
  }

  /// Makes a new `DateTime<Utc>` from the number of non-leap milliseconds
  /// since January 1, 1970 0:00:00.000 UTC (aka "UNIX timestamp").
  ///
  /// This is guaranteed to round-trip with [`timestamp_millis`](DateTime::timestamp_millis).
  ///
  /// If you need to create a `DateTime` with a [`TimeZone`] different from [`Utc`], use
  /// [`TimeZone::timestamp_millis_opt`] or [`DateTime::with_timezone`].
  ///
  /// # Errors
  ///
  /// Returns `None` on out-of-range number of milliseconds, otherwise returns `Some(DateTime
  /// {...})`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// # fn main() -> impl std::process::Termination {
  /// let instant = DateTime::from_timestamp_millis(947_638_923_004);
  /// let round_trip =
  ///   instant.and_then(|clock| DateTime::from_timestamp_millis(clock.timestamp_millis()));
  /// let rendered = instant.map(|clock| clock.to_string());
  /// strict_test_support::ensure_that(
  ///   (instant, round_trip, rendered),
  ///   "the UTC timestamp preserves the millisecond fraction",
  ///   |(original, reconstructed, text)| {
  ///     original == reconstructed && text.as_deref() == Some("2000-01-12 01:02:03.004 UTC")
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_timestamp_millis(millis: i64) -> Option<Self> {
    let secs = millis.div_euclid(1000);
    let nsecs = try_opt!(narrow_i32(millis.rem_euclid(1000)))
      .cast_unsigned()
      .saturating_mul(1_000_000);
    Self::from_timestamp(secs, nsecs)
  }

  /// Creates a new `DateTime<Utc>` from the number of non-leap microseconds
  /// since January 1, 1970 0:00:00.000 UTC (aka "UNIX timestamp").
  ///
  /// This is guaranteed to round-trip with [`timestamp_micros`](DateTime::timestamp_micros).
  ///
  /// If you need to create a `DateTime` with a [`TimeZone`] different from [`Utc`], use
  /// [`TimeZone::timestamp_micros`] or [`DateTime::with_timezone`].
  ///
  /// # Errors
  ///
  /// Returns `None` if the number of microseconds would be out of range for a `NaiveDateTime`
  /// (more than ca. 262,000 years away from common era)
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// # fn main() -> impl std::process::Termination {
  /// let micros = [1_662_921_288_000_000, -2_208_936_075_000_000];
  /// let readings = micros.map(|count| (count, DateTime::from_timestamp_micros(count)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "positive and negative microseconds round trip",
  ///   |rows| {
  ///     rows
  ///       .iter()
  ///       .all(|&(count, instant)| instant.is_some_and(|clock| clock.timestamp_micros() == count))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_timestamp_micros(micros: i64) -> Option<Self> {
    let secs = micros.div_euclid(1_000_000);
    let nsecs = try_opt!(narrow_i32(micros.rem_euclid(1_000_000)))
      .cast_unsigned()
      .saturating_mul(1000);
    Self::from_timestamp(secs, nsecs)
  }

  /// Creates a new [`DateTime<Utc>`] from the number of non-leap nanoseconds
  /// since January 1, 1970 0:00:00.000 UTC (aka "UNIX timestamp").
  ///
  /// [`DateTime::timestamp_nanos_opt`] returns the original count as `Some(nanos)`.
  ///
  /// If you need to create a `DateTime` with a [`TimeZone`] different from [`Utc`], use
  /// [`TimeZone::timestamp_nanos`] or [`DateTime::with_timezone`].
  ///
  /// The UNIX epoch starts on midnight, January 1, 1970, UTC.
  ///
  /// An `i64` with nanosecond precision can span a range of ~584 years. Because all values can
  /// be represented as a `DateTime` this method never fails.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// # fn main() -> impl std::process::Termination {
  /// let nanos = [1_662_921_288_000_000_000, -2_208_936_075_000_000_000];
  /// let readings = nanos.map(|count| (count, DateTime::from_timestamp_nanos(count)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "positive and negative nanoseconds round trip",
  ///   |rows| {
  ///     rows
  ///       .iter()
  ///       .all(|&(count, instant)| instant.timestamp_nanos_opt() == Some(count))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn from_timestamp_nanos(nanos: i64) -> Self {
    NaiveDate::date_at_unix_nanos(nanos)
      .and_time(NaiveTime::time_at_unix_nanos(nanos))
      .and_utc()
  }

  /// The Unix Epoch, 1970-01-01 00:00:00 UTC.
  pub const UNIX_EPOCH: Self = Self::from_timestamp_nanos(0);
}

impl Default for DateTime<Utc> {
  fn default() -> Self {
    Self::UNIX_EPOCH
  }
}

impl Default for DateTime<FixedOffset> {
  fn default() -> Self {
    DateTime::UNIX_EPOCH.fixed_offset()
  }
}

/// Convert a `DateTime<Utc>` instance into a `DateTime<FixedOffset>` instance.
impl From<DateTime<Utc>> for DateTime<FixedOffset> {
  /// Convert this `DateTime<Utc>` instance into a `DateTime<FixedOffset>` instance.
  ///
  /// The returned instant has a fixed offset of zero.
  fn from(src: DateTime<Utc>) -> Self {
    src.fixed_offset()
  }
}

/// Convert a `DateTime<Utc>` instance into a `DateTime<Local>` instance.
#[cfg(feature = "clock")]
impl TryFrom<DateTime<Utc>> for DateTime<Local> {
  type Error = crate::LocalOffsetError;

  /// Convert this `DateTime<Utc>` instance into a `DateTime<Local>` instance.
  ///
  /// Conversion is performed via [`DateTime::with_timezone`], accounting for the difference in
  /// timezones.
  fn try_from(src: DateTime<Utc>) -> Result<Self, Self::Error> {
    src.with_timezone(&Local)
  }
}

/// Convert a `DateTime<FixedOffset>` instance into a `DateTime<Utc>` instance.
impl From<DateTime<FixedOffset>> for DateTime<Utc> {
  /// Convert this `DateTime<FixedOffset>` instance into a `DateTime<Utc>` instance.
  ///
  /// The stored UTC instant already accounts for the source offset.
  fn from(src: DateTime<FixedOffset>) -> Self {
    src.to_utc()
  }
}

/// Convert a `DateTime<FixedOffset>` instance into a `DateTime<Local>` instance.
#[cfg(feature = "clock")]
impl TryFrom<DateTime<FixedOffset>> for DateTime<Local> {
  type Error = crate::LocalOffsetError;

  /// Convert this `DateTime<FixedOffset>` instance into a `DateTime<Local>` instance.
  ///
  /// A failed lookup retains the source instant and its original offset.
  fn try_from(src: DateTime<FixedOffset>) -> Result<Self, Self::Error> {
    Local::offset_at(src).map(|offset| Self::from_naive_utc_and_offset(src.naive_utc(), offset))
  }
}

/// Convert a `DateTime<Local>` instance into a `DateTime<Utc>` instance.
#[cfg(feature = "clock")]
impl From<DateTime<Local>> for DateTime<Utc> {
  /// Convert this `DateTime<Local>` instance into a `DateTime<Utc>` instance.
  ///
  /// The stored UTC instant already accounts for the source offset.
  fn from(src: DateTime<Local>) -> Self {
    src.to_utc()
  }
}

/// Convert a `DateTime<Local>` instance into a `DateTime<FixedOffset>` instance.
#[cfg(feature = "clock")]
impl From<DateTime<Local>> for DateTime<FixedOffset> {
  /// Convert this `DateTime<Local>` instance into a `DateTime<FixedOffset>` instance.
  ///
  /// Preserves the offset observed in the source instant.
  fn from(src: DateTime<Local>) -> Self {
    src.fixed_offset()
  }
}

/// Maps the local datetime to other datetime with given conversion function.
fn map_local<Tz: TimeZone, F>(dt: &DateTime<Tz>, mut f: F) -> Option<DateTime<Tz>>
where
  F: FnMut(NaiveDateTime) -> Option<NaiveDateTime>,
{
  f(dt.overflowing_naive_local())
    .and_then(|datetime| dt.timezone().resolve_local_datetime(datetime).single())
    .filter(|instant| instant >= &DateTime::<Utc>::MIN_UTC && instant <= &DateTime::<Utc>::MAX_UTC)
}

impl DateTime<FixedOffset> {
  /// Parse an RFC 3339 timestamp, retaining its numeric UTC offset.
  ///
  /// The date uses four year digits and a calendar month and day. A `T`, `t`, or space separates
  /// it from the time. A fractional second can have any number of digits. The first nine determine
  /// the nanoseconds. A leap second is represented as second 59 with an extra billion nanoseconds.
  /// The required offset is `Z` or a signed hour and minute between `-23:59` and `+23:59`.
  ///
  /// # Errors
  ///
  /// Returns a [`ParseError`] for an invalid date, time, fraction or offset, missing input, or
  /// trailing text.
  #[allow(
    clippy::single_call_fn,
    reason = "provides a public entry point for the complete RFC 3339 timestamp grammar and preserves its numeric offset"
  )]
  pub fn parse_from_rfc3339(input: &str) -> ParseResult<Self> {
    parse_rfc3339(input)
  }

  /// Parses an RFC 2822 date-and-time string into a `DateTime<FixedOffset>` value.
  ///
  /// This parses valid RFC 2822 datetime strings (such as `Tue, 1 Jul 2003 10:52:37 +0200`)
  /// and returns a new [`DateTime`] instance with the parsed timezone as the [`FixedOffset`].
  ///
  /// RFC 2822 is the internet message standard that specifies the representation of times in HTTP
  /// and email headers. It is the 2001 revision of RFC 822, and is itself revised as RFC 5322 in
  /// 2008.
  ///
  /// # Support for the obsolete date format
  ///
  /// - A 2-digit year is interpreted to be a year in 1950-2049.
  /// - The standard allows comments and whitespace between many of the tokens. See [4.3] and
  ///   [Appendix A.5]
  /// - Single letter 'military' time zone names are parsed as a `-0000` offset. They were defined
  ///   with the wrong sign in RFC 822 and corrected in RFC 2822. But because the meaning is now
  ///   ambiguous, the standard says they should be considered as `-0000` unless there is
  ///   out-of-band information confirming their meaning. The exception is `Z`, which remains
  ///   identical to `+0000`.
  ///
  /// [4.3]: https://www.rfc-editor.org/rfc/rfc2822#section-4.3
  /// [Appendix A.5]: https://www.rfc-editor.org/rfc/rfc2822#appendix-A.5
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// use chrono::Datelike;
  /// use chrono::Timelike;
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = DateTime::parse_from_rfc2822("Wed, 18 Feb 2015 23:16:09 GMT");
  /// let fields = parsed.map(|instant| {
  ///   (
  ///     instant.year(),
  ///     instant.month(),
  ///     instant.day(),
  ///     instant.hour(),
  ///     instant.minute(),
  ///     instant.second(),
  ///     instant.offset().local_minus_utc(),
  ///   )
  /// });
  /// strict_test_support::ensure_eq(
  ///   fields,
  ///   Ok((2015, 2, 18, 23, 16, 9, 0)),
  ///   "mail date calendar fields",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error for malformed RFC 2822 input or calendar, time, and offset fields that
  /// cannot form an instant.
  pub fn parse_from_rfc2822(input: &str) -> ParseResult<Self> {
    const ITEMS: &[Item<'static>] = &[Item::Fixed(Fixed::RFC2822)];
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, ITEMS.iter())?;
    parsed.resolve_datetime()
  }

  /// Parses a string from a user-specified format into a `DateTime<FixedOffset>` value.
  ///
  /// Note that this method *requires a timezone* in the input string. See
  /// [`NaiveDateTime::parse_from_str`](./naive/struct.NaiveDateTime.html#method.parse_from_str)
  /// for a version that does not require a timezone in the to-be-parsed str. The returned
  /// [`DateTime`] value will have a [`FixedOffset`] reflecting the parsed timezone.
  ///
  /// See the [`format::strftime` module](crate::format::strftime) for supported format
  /// sequences.
  ///
  /// # Example
  ///
  /// ```rust
  /// use chrono::DateTime;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let parsed =
  ///   DateTime::parse_from_str("1983 Apr 13 12:09:14.274 +0000", "%Y %b %d %H:%M:%S%.3f %z");
  /// let expected =
  ///   NaiveDate::from_ymd_opt(1983, 4, 13).and_then(|day| day.and_hms_milli_opt(12, 9, 14, 274));
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "calendar fields, milliseconds and offset",
  ///   |reading| {
  ///     reading.as_ref().is_ok_and(|instant| {
  ///       instant.naive_local() == expected && instant.offset().local_minus_utc() == 0
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the input does not match the entire format or its fields do not
  /// determine a valid date, time, and UTC offset.
  pub fn parse_from_str(input: &str, fmt: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_datetime()
  }

  /// Parses a string from a user-specified format into a `DateTime<FixedOffset>` value, and a
  /// slice with the remaining portion of the string.
  ///
  /// Note that this method *requires a timezone* in the input string. See
  /// [`NaiveDateTime::parse_and_remainder`] for a version that does not
  /// require a timezone in `s`. The returned [`DateTime`] value will have a [`FixedOffset`]
  /// reflecting the parsed timezone.
  ///
  /// See the [`format::strftime` module](./format/strftime/index.html) for supported format
  /// sequences.
  ///
  /// Similar to [`parse_from_str`](#method.parse_from_str).
  ///
  /// # Example
  ///
  /// ```rust
  /// use chrono::DateTime;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = DateTime::parse_and_remainder(
  ///   "2015-02-18 23:16:09 +0200 trailing text",
  ///   "%Y-%m-%d %H:%M:%S %z",
  /// );
  /// let expected = NaiveDate::from_ymd_opt(2015, 2, 18).and_then(|day| day.and_hms_opt(23, 16, 9));
  /// strict_test_support::ensure_that(parsed, "matched datetime and untouched suffix", |result| {
  ///   result.as_ref().is_ok_and(|(instant, rest)| {
  ///     instant.naive_local() == expected
  ///       && instant.offset().local_minus_utc() == 7_200
  ///       && *rest == " trailing text"
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the matched prefix is malformed or its fields do not determine a
  /// valid date, time, and UTC offset.
  #[allow(
    clippy::single_call_fn,
    reason = "exposes offset-aware prefix parsing and returns the unconsumed input to downstream parsers"
  )]
  pub fn parse_and_remainder<'a>(input: &'a str, fmt: &str) -> ParseResult<(Self, &'a str)> {
    let mut parsed = Parsed::new();
    let remainder = parse_and_remainder(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_datetime().map(|instant| (instant, remainder))
  }
}

impl<Tz: TimeZone> DateTime<Tz>
where
  Tz::Offset: fmt::Display,
{
  /// Formats the combined date and time with the specified formatting items.
  #[cfg(feature = "alloc")]
  #[inline]
  #[must_use]
  pub fn format_with_items<'a, I, B>(&self, items: I) -> DelayedFormat<I>
  where
    I: Iterator<Item = B> + Clone,
    B: Borrow<Item<'a>>,
  {
    let local = self.overflowing_naive_local();
    DelayedFormat::new_with_offset(Some(local.date()), Some(local.time()), &self.offset, items)
  }

  /// Formats the combined date and time per the specified format string.
  ///
  /// See the [`crate::format::strftime`] module for the supported escape sequences.
  /// Use [`DelayedFormat::write_to`] to handle an invalid pattern or a rejected write.
  ///
  /// # Example
  /// ```rust
  /// use chrono::TimeZone;
  /// use chrono::Utc;
  /// # fn main() -> impl std::process::Termination {
  /// let instant = Utc.with_ymd_and_hms(2017, 4, 2, 12, 50, 32).single();
  /// let mut text = String::new();
  /// let written =
  ///   instant.map(|reading| reading.format_with_pattern("%d/%m/%Y %H:%M").write_to(&mut text));
  /// strict_test_support::ensure_that(
  ///   (instant, written, text),
  ///   "formatted calendar and time",
  ///   |(_, result, text)| *result == Some(Ok(())) && text == "02/04/2017 12:50",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[cfg(feature = "alloc")]
  #[inline]
  #[must_use]
  pub fn format_with_pattern<'a>(&self, fmt: &'a str) -> DelayedFormat<StrftimeItems<'a>> {
    self.format_with_items(StrftimeItems::new(fmt))
  }

  /// Formats the combined date and time with the specified formatting items and locale.
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  #[inline]
  #[must_use]
  pub fn format_localized_with_items<'a, I, B>(&self, items: I, locale: Locale) -> DelayedFormat<I>
  where
    I: Iterator<Item = B> + Clone,
    B: Borrow<Item<'a>>,
  {
    let local = self.overflowing_naive_local();
    DelayedFormat::new_with_offset_and_locale(Some(local.date()), Some(local.time()), &self.offset, items, locale)
  }

  /// Formats the combined date and time per the specified format string and
  /// locale.
  ///
  /// See the [`crate::format::strftime`] module on the supported escape
  /// sequences.
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  #[inline]
  #[must_use]
  pub fn format_localized<'a>(&self, fmt: &'a str, locale: Locale) -> DelayedFormat<StrftimeItems<'a>> {
    self.format_localized_with_items(StrftimeItems::new_with_locale(fmt, locale), locale)
  }
}

impl<Tz: TimeZone> Datelike for DateTime<Tz> {
  #[inline]
  fn year(&self) -> i32 {
    self.overflowing_naive_local().year()
  }
  #[inline]
  fn month(&self) -> u32 {
    self.overflowing_naive_local().month()
  }
  #[inline]
  fn month0(&self) -> u32 {
    self.overflowing_naive_local().month0()
  }
  #[inline]
  fn day(&self) -> u32 {
    self.overflowing_naive_local().day()
  }
  #[inline]
  fn day0(&self) -> u32 {
    self.overflowing_naive_local().day0()
  }
  #[inline]
  fn ordinal(&self) -> u32 {
    self.overflowing_naive_local().ordinal()
  }
  #[inline]
  fn ordinal0(&self) -> u32 {
    self.overflowing_naive_local().ordinal0()
  }
  #[inline]
  fn weekday(&self) -> Weekday {
    self.overflowing_naive_local().weekday()
  }
  #[inline]
  fn iso_week(&self) -> IsoWeek {
    self.overflowing_naive_local().iso_week()
  }

  #[inline]
  /// Makes a new `DateTime` with the year number changed, while keeping the same month and day.
  ///
  /// See also the [`NaiveDate::with_year`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (February 29 in a non-leap year).
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  /// - The resulting UTC datetime would be out of range.
  /// - The resulting local datetime would be out of range (unless the year remains the same).
  fn with_year(&self, year: i32) -> Option<Self> {
    map_local(self, |dt| {
      if dt.year() == year {
        Some(dt)
      } else {
        dt.with_year(year)
      }
    })
  }

  /// Makes a new `DateTime` with the month number (starting from 1) changed.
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
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_month(&self, month: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_month(month))
  }

  /// Makes a new `DateTime` with the month number (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_month0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `month0(3)` when day of the month is 31).
  /// - The value for `month0` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_month0(&self, month0: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_month0(month0))
  }

  /// Makes a new `DateTime` with the day of month (starting from 1) changed.
  ///
  /// See also the [`NaiveDate::with_day`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `day(31)` in April).
  /// - The value for `day` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_day(&self, day: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_day(day))
  }

  /// Makes a new `DateTime` with the day of month (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_day0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `day(30)` in April).
  /// - The value for `day0` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_day0(&self, day0: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_day0(day0))
  }

  /// Makes a new `DateTime` with the day of year (starting from 1) changed.
  ///
  /// See also the [`NaiveDate::with_ordinal`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (`with_ordinal(366)` in a non-leap year).
  /// - The value for `ordinal` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_ordinal(&self, ordinal: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_ordinal(ordinal))
  }

  /// Makes a new `DateTime` with the day of year (starting from 0) changed.
  ///
  /// See also the [`NaiveDate::with_ordinal0`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (`with_ordinal0(365)` in a non-leap year).
  /// - The value for `ordinal0` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_ordinal0(&self, ordinal0: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_ordinal0(ordinal0))
  }
}

impl<Tz: TimeZone> Timelike for DateTime<Tz> {
  #[inline]
  fn hour(&self) -> u32 {
    self.overflowing_naive_local().hour()
  }
  #[inline]
  fn minute(&self) -> u32 {
    self.overflowing_naive_local().minute()
  }
  #[inline]
  fn second(&self) -> u32 {
    self.overflowing_naive_local().second()
  }
  #[inline]
  fn nanosecond(&self) -> u32 {
    self.overflowing_naive_local().nanosecond()
  }

  /// Makes a new `DateTime` with the hour number changed.
  ///
  /// See also the [`NaiveTime::with_hour`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The value for `hour` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_hour(&self, hour: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_hour(hour))
  }

  /// Makes a new `DateTime` with the minute number changed.
  ///
  /// See also the [`NaiveTime::with_minute`] method.
  ///
  /// # Errors
  ///
  /// - The value for `minute` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_minute(&self, min: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_minute(min))
  }

  /// Makes a new `DateTime` with the second number changed.
  ///
  /// As with the [`second`](#method.second) method,
  /// the input range is restricted to 0 through 59.
  ///
  /// See also the [`NaiveTime::with_second`] method.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The value for `second` is invalid.
  /// - The local time at the resulting date does not exist or is ambiguous, for example during a
  ///   daylight saving time transition.
  #[inline]
  fn with_second(&self, sec: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_second(sec))
  }

  /// Makes a new `DateTime` with nanoseconds since the whole non-leap second changed.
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
  #[inline]
  fn with_nanosecond(&self, nano: u32) -> Option<Self> {
    map_local(self, |datetime| datetime.with_nanosecond(nano))
  }
}

// We don't store a field with the `Tz` type, so it doesn't need to influence whether `DateTime` can
// be `Copy`. Implement it manually if the two types we do have are `Copy`.
impl<Tz: TimeZone> Copy for DateTime<Tz>
where
  <Tz as TimeZone>::Offset: Copy,
  NaiveDateTime: Copy,
{
}

impl<Tz: TimeZone, Tz2: TimeZone> PartialEq<DateTime<Tz2>> for DateTime<Tz> {
  fn eq(&self, other: &DateTime<Tz2>) -> bool {
    self.datetime == other.datetime
  }
}

impl<Tz: TimeZone> Eq for DateTime<Tz> {}

impl<Tz: TimeZone, Tz2: TimeZone> PartialOrd<DateTime<Tz2>> for DateTime<Tz> {
  /// Compare two `DateTimes` based on their true time, ignoring time zones
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::DateTime;
  /// use chrono::FixedOffset;
  /// # fn main() -> impl std::process::Termination {
  /// let readings = ["2015-05-15T01:00:00-01:00", "2015-05-14T22:00:00-05:00"]
  ///   .map(str::parse::<DateTime<FixedOffset>>);
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "ordering compares instants across offsets",
  ///   |pair| {
  ///     let [Ok(earlier), Ok(later)] = pair else {
  ///       return false;
  ///     };
  ///     earlier < later
  ///       && earlier.to_string() == "2015-05-15 01:00:00 -01:00"
  ///       && later.to_string() == "2015-05-14 22:00:00 -05:00"
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn partial_cmp(&self, other: &DateTime<Tz2>) -> Option<Ordering> {
    self.datetime.partial_cmp(&other.datetime)
  }
}

impl<Tz: TimeZone> Ord for DateTime<Tz> {
  fn cmp(&self, other: &Self) -> Ordering {
    self.datetime.cmp(&other.datetime)
  }
}

impl<Tz: TimeZone> hash::Hash for DateTime<Tz> {
  fn hash<H: hash::Hasher>(&self, state: &mut H) {
    self.datetime.hash(state);
  }
}

/// Add a signed time difference to the UTC instant and resolve the resulting timezone offset.
///
/// Returns `None` if the resulting datetime is outside the calendar range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl<Tz: TimeZone> Add<TimeDelta> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn add(self, duration: TimeDelta) -> Self::Output {
    self.checked_add_signed(duration)
  }
}

/// Add a standard duration to the UTC instant and resolve the resulting timezone offset.
///
/// Returns `None` if the duration or resulting datetime is outside the supported range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl<Tz: TimeZone> Add<Duration> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn add(self, duration: Duration) -> Self::Output {
    self.checked_add_signed(TimeDelta::from_std(duration).ok()?)
  }
}

/// Add a fixed displacement to the stored UTC instant, preserving its timezone offset.
///
/// Returns `None` if the shifted datetime falls outside the calendar range.
impl<Tz: TimeZone> Add<FixedOffset> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn add(self, displacement: FixedOffset) -> Self::Output {
    Some(Self::from_naive_utc_and_offset(
      self.datetime.checked_add_offset(displacement)?,
      self.offset,
    ))
  }
}

/// Add `Months` to `DateTime`.
///
/// The result will be clamped to valid days in the resulting month, see `checked_add_months` for
/// details.
///
/// Returns `None` if the calendar shift is out of range or the local time has no unique offset.
impl<Tz: TimeZone> Add<Months> for DateTime<Tz> {
  type Output = Option<Self>;

  fn add(self, rhs: Months) -> Self::Output {
    self.checked_add_months(rhs)
  }
}

/// Subtract a signed time difference from the UTC instant and resolve the resulting timezone
/// offset.
///
/// Returns `None` if the resulting datetime is outside the calendar range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl<Tz: TimeZone> Sub<TimeDelta> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, duration: TimeDelta) -> Self::Output {
    self.checked_sub_signed(duration)
  }
}

/// Subtract a standard duration from the UTC instant and resolve the resulting timezone offset.
///
/// Returns `None` if the duration or resulting datetime is outside the supported range.
/// The [leap-second rules](crate::NaiveTime#leap-second-handling) account for a leap second represented by the input.
impl<Tz: TimeZone> Sub<Duration> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, duration: Duration) -> Self::Output {
    self.checked_sub_signed(TimeDelta::from_std(duration).ok()?)
  }
}

/// Subtract a fixed displacement from the stored UTC instant, preserving its timezone offset.
///
/// Returns `None` if the shifted datetime falls outside the calendar range.
impl<Tz: TimeZone> Sub<FixedOffset> for DateTime<Tz> {
  type Output = Option<Self>;

  #[inline]
  fn sub(self, displacement: FixedOffset) -> Self::Output {
    Some(Self::from_naive_utc_and_offset(
      self.datetime.checked_sub_offset(displacement)?,
      self.offset,
    ))
  }
}

/// Subtract `Months` from `DateTime`.
///
/// The result will be clamped to valid days in the resulting month, see
/// [`DateTime<Tz>::checked_sub_months`] for details.
///
/// Returns `None` if the calendar shift is out of range or the local time has no unique offset.
impl<Tz: TimeZone> Sub<Months> for DateTime<Tz> {
  type Output = Option<Self>;

  fn sub(self, rhs: Months) -> Self::Output {
    self.checked_sub_months(rhs)
  }
}

impl<Tz: TimeZone> Sub<Self> for DateTime<Tz> {
  type Output = TimeDelta;

  #[inline]
  fn sub(self, rhs: Self) -> TimeDelta {
    self.signed_duration_since(rhs)
  }
}

impl<Tz: TimeZone> Sub<&Self> for DateTime<Tz> {
  type Output = TimeDelta;

  #[inline]
  fn sub(self, rhs: &Self) -> TimeDelta {
    self.signed_duration_since(rhs)
  }
}

/// Add `Days` to the local calendar date of a `DateTime`.
///
/// Returns `None` if the calendar shift is out of range or the local time has no unique offset.
impl<Tz: TimeZone> Add<Days> for DateTime<Tz> {
  type Output = Option<Self>;

  fn add(self, days: Days) -> Self::Output {
    self.checked_add_days(days)
  }
}

/// Subtract `Days` from `DateTime`.
///
/// Returns `None` if the calendar shift is out of range or the local time has no unique offset.
impl<Tz: TimeZone> Sub<Days> for DateTime<Tz> {
  type Output = Option<Self>;

  fn sub(self, days: Days) -> Self::Output {
    self.checked_sub_days(days)
  }
}

impl<Tz: TimeZone> fmt::Debug for DateTime<Tz> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.overflowing_naive_local().fmt(f)?;
    self.offset.fmt(f)
  }
}

#[cfg(feature = "defmt")]
impl<Tz: TimeZone> defmt::Format for DateTime<Tz>
where
  Tz::Offset: defmt::Format,
{
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "{}{}", self.overflowing_naive_local(), self.offset);
  }
}

// `fmt::Debug` is hand implemented for the `rkyv::Archive` variant of `DateTime` because
// deriving a trait recursively does not propagate trait defined associated types with their own
// constraints:
// In our case `<<Tz as offset::TimeZone>::Offset as Archive>::Archived`
// cannot be formatted using `{:?}` because it doesn't implement `Debug`.
// See below for further discussion:
// * https://github.com/rust-lang/rust/issues/26925
// * https://github.com/rkyv/rkyv/issues/333
// * https://github.com/dtolnay/syn/issues/370
#[cfg(feature = "rkyv")]
impl<Tz> fmt::Debug for ArchivedDateTime<Tz>
where
  Tz: TimeZone + Archive,
  <Tz as Archive>::Archived: fmt::Debug,
  <<Tz as TimeZone>::Offset as Archive>::Archived: fmt::Debug,
  <Tz as TimeZone>::Offset: fmt::Debug + Archive,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ArchivedDateTime")
      .field("datetime", &self.datetime)
      .field("offset", &self.offset)
      .finish()
  }
}

impl<Tz: TimeZone> fmt::Display for DateTime<Tz>
where
  Tz::Offset: fmt::Display,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.overflowing_naive_local().fmt(f)?;
    f.write_char(' ')?;
    self.offset.fmt(f)
  }
}

/// Accepts a relaxed form of RFC3339.
/// A space or a 'T' are accepted as the separator between the date and time
/// parts.
///
/// All of these examples are equivalent:
/// ```
/// # use chrono::{DateTime, Utc};
/// "2012-12-12T12:12:12Z".parse::<DateTime<Utc>>()?;
/// "2012-12-12 12:12:12Z".parse::<DateTime<Utc>>()?;
/// "2012-12-12 12:12:12+0000".parse::<DateTime<Utc>>()?;
/// "2012-12-12 12:12:12+00:00".parse::<DateTime<Utc>>()?;
/// # Ok::<(), chrono::ParseError>(())
/// ```
impl str::FromStr for DateTime<Utc> {
  type Err = ParseError;

  fn from_str(s: &str) -> ParseResult<Self> {
    s.parse::<DateTime<FixedOffset>>().map(Self::from)
  }
}

/// Accepts a relaxed form of RFC3339.
/// A space or a 'T' are accepted as the separator between the date and time
/// parts.
///
/// All of these examples are equivalent:
/// ```
/// # use chrono::{DateTime, Local};
/// "2012-12-12T12:12:12Z".parse::<DateTime<Local>>()?;
/// "2012-12-12 12:12:12Z".parse::<DateTime<Local>>()?;
/// "2012-12-12 12:12:12+0000".parse::<DateTime<Local>>()?;
/// "2012-12-12 12:12:12+00:00".parse::<DateTime<Local>>()?;
/// # Ok::<(), chrono::ZonedParseError<chrono::LocalOffsetError>>(())
/// ```
#[cfg(feature = "clock")]
impl str::FromStr for DateTime<Local> {
  type Err = crate::ZonedParseError<crate::LocalOffsetError>;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    let instant = s.parse::<DateTime<FixedOffset>>()?;
    Self::try_from(instant).map_err(|source| crate::ZonedParseError::Offset {
      instant: instant.to_utc(),
      source,
    })
  }
}

#[cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]
impl TryFrom<js_sys::Date> for DateTime<Utc> {
  type Error = DateTimeConversionError;

  fn try_from(sample: js_sys::Date) -> Result<Self, Self::Error> {
    use num_traits::ToPrimitive;

    let milliseconds = sample.get_time();
    milliseconds
      .to_i64()
      .and_then(Self::from_timestamp_millis)
      .ok_or(DateTimeConversionError::JsDate {
        sample,
        milliseconds,
      })
  }
}

#[cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]
impl TryFrom<&js_sys::Date> for DateTime<Utc> {
  type Error = DateTimeConversionError;

  fn try_from(sample: &js_sys::Date) -> Result<Self, Self::Error> {
    Self::from_js_date(sample.clone())
  }
}

#[cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]
impl From<DateTime<Utc>> for js_sys::Date {
  /// Converts a `DateTime<Utc>` to a JS `Date`. The resulting value may be lossy,
  /// any values that have a millisecond timestamp value greater/less than ±8,640,000,000,000,000
  /// (April 20, 271821 BCE ~ September 13, 275760 CE) will become invalid dates in JS.
  fn from(instant: DateTime<Utc>) -> Self {
    // Every valid Chrono millisecond is a safe JavaScript integer. Counts outside that domain also
    // exceed Date's time clip.
    let millis = js_sys::Number::try_from(instant.timestamp_millis())
      .map_or_else(|_| wasm_bindgen::JsValue::from_f64(f64::NAN), wasm_bindgen::JsValue::from);
    Self::new(&millis)
  }
}

// Note that implementation of Arbitrary cannot be simply derived for DateTime<Tz>, due to
// the nontrivial bound <Tz as TimeZone>::Offset: Arbitrary.
#[cfg(all(feature = "arbitrary", feature = "std"))]
impl<'a, Tz> arbitrary::Arbitrary<'a> for DateTime<Tz>
where
  Tz: TimeZone,
  <Tz as TimeZone>::Offset: arbitrary::Arbitrary<'a>,
{
  fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
    let datetime = NaiveDateTime::arbitrary(u)?;
    let offset = <Tz as TimeZone>::Offset::arbitrary(u)?;
    Ok(Self::from_naive_utc_and_offset(datetime, offset))
  }
}
