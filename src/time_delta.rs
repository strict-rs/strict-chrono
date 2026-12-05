// Copyright 2012-2014 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Temporal quantification

#[cfg(all(not(feature = "std"), feature = "core-error"))]
use core::error::Error;
use core::fmt;
use core::iter::Sum;
use core::ops::Add;
use core::ops::Div;
use core::ops::Mul;
use core::ops::Neg;
use core::ops::Sub;
use core::time::Duration;
#[cfg(feature = "std")]
use std::error::Error;

use crate::try_opt;
use crate::wide_i32;

/// The number of nanoseconds in a microsecond.
const NANOS_PER_MICRO: i32 = 1000;
/// The number of nanoseconds in a millisecond.
const NANOS_PER_MILLI: i32 = 1_000_000;
/// The number of nanoseconds in seconds.
const NANOS_PER_SEC: i32 = 1_000_000_000;
/// The number of microseconds per second.
const MICROS_PER_SEC: i64 = 1_000_000;
/// The number of milliseconds per second.
const MILLIS_PER_SEC: i64 = 1000;
/// The number of seconds in a minute.
const SECS_PER_MINUTE: i64 = 60;
/// The number of seconds in an hour.
const SECS_PER_HOUR: i64 = 3600;
/// The number of (non-leap) seconds in days.
const SECS_PER_DAY: i64 = 86_400;
/// The number of (non-leap) seconds in a week.
const SECS_PER_WEEK: i64 = 604_800;

crate::ordered_archive! {
/// Time duration with nanosecond precision.
///
/// This also allows for negative durations; see individual methods for details.
///
/// A `TimeDelta` is represented internally as a complement of seconds and
/// nanoseconds. The range is restricted to that of `i64` milliseconds, with the
/// minimum value notably being set to `-i64::MAX` rather than allowing the full
/// range of `i64::MIN`. This is to allow easy flipping of sign, so that for
/// instance `abs()` can be called without any checks.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct TimeDelta {
  /// Whole seconds in floor form, including for negative spans.
  secs:  i64,
  /// Nonnegative nanoseconds following the stored whole second.
  nanos: i32,
}
}

#[cfg(feature = "defmt")]
crate::defmt_fields!(TimeDelta, "TimeDelta {{ secs: {=i64:?}, nanos: {=i32:?} }}", secs, nanos);

/// Largest permitted absolute duration, shared by both signed endpoints.
const MAX_MAGNITUDE: Duration = Duration::from_millis(i64::MAX.cast_unsigned());

impl TimeDelta {
  #[must_use]
  /// Makes a new `TimeDelta` with given number of seconds and nanoseconds.
  ///
  /// # Errors
  ///
  /// Returns `None` when the duration is out of bounds, or if `nanos` ≥ 1,000,000,000.
  pub const fn new(secs: i64, nanos: u32) -> Option<Self> {
    if secs < Self::MIN.secs
      || secs > Self::MAX.secs
      || nanos >= 1_000_000_000
      || (secs == Self::MAX.secs && nanos > Self::MAX.nanos.cast_unsigned())
      || (secs == Self::MIN.secs && nanos < Self::MIN.nanos.cast_unsigned())
    {
      return None;
    }
    Some(Self {
      secs,
      nanos: nanos.cast_signed(),
    })
  }

  /// Convert a magnitude known to fit the signed millisecond domain into floor seconds and
  /// nanoseconds. That bound keeps the whole seconds within `i64` and makes negation safe at
  /// either endpoint.
  const fn from_bounded_magnitude(magnitude: Duration, negative: bool) -> Self {
    let positive = Self {
      secs:  magnitude.as_secs().cast_signed(),
      nanos: magnitude.subsec_nanos().cast_signed(),
    };
    if negative { positive.negated() } else { positive }
  }

  /// Enforce the same symmetric bound for standard conversions and arithmetic.
  const fn from_magnitude(magnitude: Duration, negative: bool) -> Option<Self> {
    if magnitude.as_nanos() > MAX_MAGNITUDE.as_nanos() {
      return None;
    }
    Some(Self::from_bounded_magnitude(magnitude, negative))
  }

  /// The standard library's unsigned duration for this span, retaining all nanoseconds.
  pub(crate) const fn unsigned_magnitude(self) -> Duration {
    let positive = self.abs();
    Duration::new(positive.secs.cast_unsigned(), positive.nanos.cast_unsigned())
  }

  /// Combine signed calendar days, whole seconds and fractional nanoseconds.
  /// Even the full range of all three `i32` components fits inside the signed millisecond range.
  pub(crate) const fn from_calendar_parts(days: i32, seconds: i32, nanos: i32) -> Self {
    Self {
      secs:  wide_i32(days)
        .saturating_mul(SECS_PER_DAY)
        .saturating_add(wide_i32(seconds))
        .saturating_add(wide_i32(nanos.div_euclid(NANOS_PER_SEC))),
      nanos: nanos.rem_euclid(NANOS_PER_SEC),
    }
  }

  /// Reduce a standard duration for wrapping time-of-day arithmetic, retaining one full day when
  /// the clock must leave a leap second.
  pub(crate) const fn for_wrapping_clock(duration: Duration) -> Self {
    let whole = duration.as_secs();
    let within_day = whole.rem_euclid(86_400);
    let seconds = if whole >= 86_400 {
      within_day.saturating_add(86_400)
    } else {
      within_day
    };
    Self::from_bounded_magnitude(Duration::new(seconds, duration.subsec_nanos()), false)
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of weeks.
  ///
  /// Equivalent to `TimeDelta::try_seconds(weeks * 7 * 24 * 60 * 60)` with
  /// overflow checks.
  ///
  /// # Errors
  ///
  /// Returns `None` when the `TimeDelta` would be out of bounds.
  #[inline]
  pub const fn try_weeks(weeks: i64) -> Option<Self> {
    Self::try_seconds(try_opt!(weeks.checked_mul(SECS_PER_WEEK)))
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of days.
  ///
  /// Equivalent to `TimeDelta::try_seconds(days * 24 * 60 * 60)` with overflow
  /// checks.
  ///
  /// # Errors
  ///
  /// Returns `None` when the `TimeDelta` would be out of bounds.
  #[inline]
  pub const fn try_days(days: i64) -> Option<Self> {
    Self::try_seconds(try_opt!(days.checked_mul(SECS_PER_DAY)))
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of hours.
  ///
  /// Equivalent to `TimeDelta::try_seconds(hours * 60 * 60)` with overflow checks.
  ///
  /// # Errors
  ///
  /// Returns `None` when the `TimeDelta` would be out of bounds.
  #[inline]
  pub const fn try_hours(hours: i64) -> Option<Self> {
    Self::try_seconds(try_opt!(hours.checked_mul(SECS_PER_HOUR)))
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of minutes.
  ///
  /// Equivalent to `TimeDelta::try_seconds(minutes * 60)` with overflow checks.
  ///
  /// # Errors
  ///
  /// Returns `None` when the `TimeDelta` would be out of bounds.
  #[inline]
  pub const fn try_minutes(minutes: i64) -> Option<Self> {
    Self::try_seconds(try_opt!(minutes.checked_mul(SECS_PER_MINUTE)))
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of seconds.
  ///
  /// # Errors
  ///
  /// Returns `None` when `seconds` is more than `i64::MAX / 1_000` or less than
  /// `-i64::MAX / 1_000` (in this context, this is the same as `i64::MIN / 1_000` due to
  /// rounding).
  #[inline]
  pub const fn try_seconds(seconds: i64) -> Option<Self> {
    Self::new(seconds, 0)
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of milliseconds.
  ///
  /// # Errors
  ///
  /// Returns `None` for `i64::MIN`. Every other `i64` millisecond count lies in the symmetric
  /// interval from `-i64::MAX` through `i64::MAX`.
  #[inline]
  pub const fn try_milliseconds(milliseconds: i64) -> Option<Self> {
    Self::from_magnitude(Duration::from_millis(milliseconds.unsigned_abs()), milliseconds.is_negative())
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of microseconds.
  ///
  /// The number of microseconds acceptable by this constructor is less than
  /// the total number that can actually be stored in a `TimeDelta`, so it is
  /// not possible to specify a value that would be out of bounds. This
  /// function is therefore infallible.
  #[inline]
  pub const fn microseconds(microseconds: i64) -> Self {
    Self::from_bounded_magnitude(Duration::from_micros(microseconds.unsigned_abs()), microseconds.is_negative())
  }

  #[must_use]
  /// Makes a new `TimeDelta` with the given number of nanoseconds.
  ///
  /// The number of nanoseconds acceptable by this constructor is less than
  /// the total number that can actually be stored in a `TimeDelta`, so it is
  /// not possible to specify a value that would be out of bounds. This
  /// function is therefore infallible.
  #[inline]
  pub const fn nanoseconds(nanos: i64) -> Self {
    Self::from_bounded_magnitude(Duration::from_nanos(nanos.unsigned_abs()), nanos.is_negative())
  }

  #[must_use]
  /// Returns the total number of whole weeks in the `TimeDelta`.
  #[inline]
  pub const fn num_weeks(self) -> i64 {
    self.num_days().wrapping_div(7)
  }

  #[must_use]
  /// Returns the total number of whole days in the `TimeDelta`.
  #[inline]
  pub const fn num_days(self) -> i64 {
    self.num_seconds().wrapping_div(SECS_PER_DAY)
  }

  #[must_use]
  /// Returns the total number of whole hours in the `TimeDelta`.
  #[inline]
  pub const fn num_hours(self) -> i64 {
    self.num_seconds().wrapping_div(SECS_PER_HOUR)
  }

  #[must_use]
  /// Returns the total number of whole minutes in the `TimeDelta`.
  #[inline]
  pub const fn num_minutes(self) -> i64 {
    self.num_seconds().wrapping_div(SECS_PER_MINUTE)
  }

  #[must_use]
  /// Returns the total number of whole seconds in the `TimeDelta`.
  pub const fn num_seconds(self) -> i64 {
    // If secs is negative, nanos should be subtracted from the duration.
    if self.secs < 0 && self.nanos > 0 {
      self.secs.saturating_add(1)
    } else {
      self.secs
    }
  }

  #[must_use]
  /// Returns the fractional number of seconds in the `TimeDelta`.
  pub const fn as_seconds_f64(self) -> f64 {
    let magnitude = self.unsigned_magnitude().as_secs_f64();
    magnitude.copysign(if self.secs.is_negative() { -1.0 } else { 1.0 })
  }

  #[must_use]
  /// Returns the fractional number of seconds in the `TimeDelta`.
  pub const fn as_seconds_f32(self) -> f32 {
    let magnitude = self.unsigned_magnitude().as_secs_f32();
    magnitude.copysign(if self.secs.is_negative() { -1.0 } else { 1.0 })
  }

  #[must_use]
  /// Returns the total number of whole milliseconds in the `TimeDelta`.
  pub const fn num_milliseconds(self) -> i64 {
    // Both terms have the same sign and their sum fits by the millisecond range invariant.
    self
      .num_seconds()
      .saturating_mul(MILLIS_PER_SEC)
      .saturating_add(wide_i32(self.subsec_nanos()).wrapping_div(1_000_000))
  }

  #[must_use]
  /// Returns the number of milliseconds in the fractional part of the duration.
  ///
  /// This is the number of milliseconds such that
  /// `subsec_millis() + num_seconds() * 1_000` is the truncated number of
  /// milliseconds in the duration.
  pub const fn subsec_millis(self) -> i32 {
    self.subsec_nanos().wrapping_div(NANOS_PER_MILLI)
  }

  #[must_use]
  /// Returns the total number of whole microseconds in the `TimeDelta`,
  /// or `None` on overflow (exceeding 2^63 microseconds in either direction).
  pub const fn num_microseconds(self) -> Option<i64> {
    self.checked_ticks(MICROS_PER_SEC, 1_000)
  }

  #[must_use]
  /// Returns the number of microseconds in the fractional part of the duration.
  ///
  /// This is the number of microseconds such that
  /// `subsec_micros() + num_seconds() * 1_000_000` is the truncated number of
  /// microseconds in the duration.
  pub const fn subsec_micros(self) -> i32 {
    self.subsec_nanos().wrapping_div(NANOS_PER_MICRO)
  }

  #[must_use]
  /// Returns the total number of whole nanoseconds in the `TimeDelta`,
  /// or `None` on overflow (exceeding 2^63 nanoseconds in either direction).
  pub const fn num_nanoseconds(self) -> Option<i64> {
    self.checked_ticks(1_000_000_000, 1)
  }

  /// Add the signed fractional ticks only after the whole-second contribution fits.
  const fn checked_ticks(self, per_second: i64, nanos_per_tick: i64) -> Option<i64> {
    let whole = try_opt!(self.num_seconds().checked_mul(per_second));
    whole.checked_add(try_opt!(wide_i32(self.subsec_nanos()).checked_div(nanos_per_tick)))
  }

  #[must_use]
  /// Returns the number of nanoseconds in the fractional part of the duration.
  ///
  /// This is the number of nanoseconds such that
  /// `subsec_nanos() + num_seconds() * 1_000_000_000` is the total number of
  /// nanoseconds in the `TimeDelta`.
  pub const fn subsec_nanos(self) -> i32 {
    if self.secs < 0 && self.nanos > 0 {
      self.nanos.saturating_sub(NANOS_PER_SEC)
    } else {
      self.nanos
    }
  }

  /// Add two `TimeDelta`s, returning `None` if overflow occurred.
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "owns checked duration addition for callers and shares the overflow contract with the addition operator and iterator sum"
  )]
  pub const fn checked_add(self, rhs: Self) -> Option<Self> {
    let mut secs = try_opt!(self.secs.checked_add(rhs.secs));
    let mut nanos = try_opt!(self.nanos.checked_add(rhs.nanos));
    if nanos >= NANOS_PER_SEC {
      nanos = try_opt!(nanos.checked_sub(NANOS_PER_SEC));
      secs = try_opt!(secs.checked_add(1));
    }
    Self::new(secs, nanos.cast_unsigned())
  }

  /// Subtract two `TimeDelta`s, returning `None` if overflow occurred.
  #[must_use]
  pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
    let mut secs = try_opt!(self.secs.checked_sub(rhs.secs));
    let mut nanos = try_opt!(self.nanos.checked_sub(rhs.nanos));
    if nanos < 0 {
      nanos = try_opt!(nanos.checked_add(NANOS_PER_SEC));
      secs = try_opt!(secs.checked_sub(1));
    }
    Self::new(secs, nanos.cast_unsigned())
  }

  /// Multiply a `TimeDelta` with a i32, returning `None` if overflow occurred.
  #[must_use]
  pub const fn checked_mul(self, rhs: i32) -> Option<Self> {
    let magnitude = try_opt!(self.unsigned_magnitude().checked_mul(rhs.unsigned_abs()));
    Self::from_magnitude(magnitude, self.secs.is_negative() != rhs.is_negative())
  }

  /// Divide a `TimeDelta` with a i32, returning `None` if dividing by 0.
  #[must_use]
  pub const fn checked_div(self, rhs: i32) -> Option<Self> {
    let magnitude = try_opt!(self.unsigned_magnitude().checked_div(rhs.unsigned_abs()));
    Self::from_magnitude(magnitude, self.secs.is_negative() != rhs.is_negative())
  }

  #[must_use]
  /// Returns the `TimeDelta` as an absolute (non-negative) value.
  #[inline]
  pub const fn abs(self) -> Self {
    if self.secs.is_negative() { self.negated() } else { self }
  }

  #[must_use]
  /// The minimum possible `TimeDelta`: `-i64::MAX` milliseconds.
  #[deprecated(since = "0.4.39", note = "Use `TimeDelta::MIN` instead")]
  #[inline]
  pub const fn min_value() -> Self {
    Self::MIN
  }

  #[must_use]
  /// The maximum possible `TimeDelta`: `i64::MAX` milliseconds.
  #[deprecated(since = "0.4.39", note = "Use `TimeDelta::MAX` instead")]
  #[inline]
  pub const fn max_value() -> Self {
    Self::MAX
  }

  #[must_use]
  /// A `TimeDelta` where the stored seconds and nanoseconds are equal to zero.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the additive identity to const callers and initializes checked sums with the same value"
  )]
  pub const fn zero() -> Self {
    Self {
      secs: 0, nanos: 0
    }
  }

  #[must_use]
  /// Returns `true` if the `TimeDelta` equals `TimeDelta::zero()`.
  #[inline]
  pub const fn is_zero(self) -> bool {
    self.secs == 0 && self.nanos == 0
  }

  /// Creates a `TimeDelta` from a standard library duration.
  ///
  /// # Errors
  ///
  /// Returns `OutOfRangeError` when the duration exceeds `TimeDelta::MAX`.
  pub const fn from_std(duration: Duration) -> Result<Self, OutOfRangeError> {
    match Self::from_magnitude(duration, false) {
      Some(span) => Ok(span),
      None => Err(OutOfRangeError(())),
    }
  }

  /// Converts a nonnegative span into a standard library duration.
  ///
  /// # Errors
  ///
  /// Returns `OutOfRangeError` for a negative span.
  #[allow(
    clippy::single_call_fn,
    reason = "provides the public conversion to an unsigned standard duration and owns the negative-span check"
  )]
  pub const fn to_std(self) -> Result<Duration, OutOfRangeError> {
    if self.secs < 0 {
      return Err(OutOfRangeError(()));
    }
    Ok(Duration::new(self.secs.cast_unsigned(), self.nanos.cast_unsigned()))
  }

  /// Reverse the sign while keeping a nonnegative fractional part.
  pub(crate) const fn negated(self) -> Self {
    if self.nanos == 0 {
      Self {
        secs:  self.secs.saturating_neg(),
        nanos: 0,
      }
    } else {
      Self {
        secs:  self.secs.saturating_add(1).saturating_neg(),
        nanos: NANOS_PER_SEC.saturating_sub(self.nanos),
      }
    }
  }

  /// The minimum possible `TimeDelta`: `-i64::MAX` milliseconds.
  pub const MIN: Self = Self::MAX.negated();

  /// The maximum possible `TimeDelta`: `i64::MAX` milliseconds.
  pub const MAX: Self = Self::from_bounded_magnitude(MAX_MAGNITUDE, false);
}

impl Neg for TimeDelta {
  type Output = Self;

  #[inline]
  fn neg(self) -> Self {
    self.negated()
  }
}

/// Addition reports an unrepresentable sum as `None`.
impl Add for TimeDelta {
  type Output = Option<Self>;

  fn add(self, rhs: Self) -> Self::Output {
    self.checked_add(rhs)
  }
}

/// Subtraction reports an unrepresentable difference as `None`.
impl Sub for TimeDelta {
  type Output = Option<Self>;

  fn sub(self, rhs: Self) -> Self::Output {
    self.checked_sub(rhs)
  }
}

/// Multiplication respects the symmetric millisecond range of `TimeDelta`.
impl Mul<i32> for TimeDelta {
  type Output = Option<Self>;

  fn mul(self, rhs: i32) -> Self::Output {
    self.checked_mul(rhs)
  }
}

/// Division truncates toward zero at nanosecond precision. A zero divisor yields `None`.
impl Div<i32> for TimeDelta {
  type Output = Option<Self>;

  fn div(self, rhs: i32) -> Self::Output {
    self.checked_div(rhs)
  }
}

/// Sum signed spans in iteration order and stop at the first unrepresentable partial sum.
impl Sum<TimeDelta> for Option<TimeDelta> {
  fn sum<Spans: Iterator<Item = TimeDelta>>(mut spans: Spans) -> Self {
    spans.try_fold(TimeDelta::zero(), TimeDelta::checked_add)
  }
}

impl<'a> Sum<&'a TimeDelta> for Option<TimeDelta> {
  fn sum<Spans: Iterator<Item = &'a TimeDelta>>(spans: Spans) -> Self {
    spans.copied().sum()
  }
}

impl fmt::Display for TimeDelta {
  /// Format a `TimeDelta` using the [ISO 8601] format
  ///
  /// [ISO 8601]: https://en.wikipedia.org/wiki/ISO_8601#Durations
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if self.is_zero() {
      return formatter.write_str("P0D");
    }
    let sign = if self.secs.is_negative() { "-" } else { "" };
    let magnitude = self.unsigned_magnitude();
    write!(formatter, "{sign}PT{}", magnitude.as_secs())?;
    let mut fraction = magnitude.subsec_nanos();
    if fraction != 0 {
      let mut width = 9_usize;
      while fraction.is_multiple_of(10) {
        fraction = fraction.div_euclid(10);
        width = width.saturating_sub(1);
      }
      write!(formatter, ".{fraction:0width$}")?;
    }
    formatter.write_str("S")
  }
}

/// Represents error when converting `TimeDelta` to/from a standard library
/// implementation
///
/// The `std::time::Duration` supports a range from zero to `u64::MAX`
/// *seconds*, while this module supports signed range of up to
/// `i64::MAX` of *milliseconds*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfRangeError(());

#[cfg(feature = "defmt")]
impl defmt::Format for OutOfRangeError {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    defmt::write!(formatter, "OutOfRangeError(())");
  }
}

impl fmt::Display for OutOfRangeError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("Source duration value is out of range for the target type")
  }
}

#[cfg(any(feature = "std", feature = "core-error"))]
impl Error for OutOfRangeError {
  fn description(&self) -> &'static str {
    "out of range error"
  }
}

#[cfg(all(feature = "arbitrary", feature = "std"))]
impl arbitrary::Arbitrary<'_> for TimeDelta {
  fn arbitrary(input: &mut arbitrary::Unstructured<'_>) -> arbitrary::Result<Self> {
    let secs = input.int_in_range(Self::MIN.secs..=Self::MAX.secs)?;
    let nanos = input.int_in_range(0_u32..=999_999_999)?;
    Self::new(secs, nanos).ok_or(arbitrary::Error::IncorrectFormat)
  }
}

#[cfg(feature = "serde")]
mod serde {
  //! Signed durations use the pair of floor seconds and subsecond nanoseconds on the wire.
  use serde::Deserialize;
  use serde::Deserializer;
  use serde::Serialize;
  use serde::Serializer;
  use serde::de::Error;

  use super::TimeDelta;

  impl Serialize for TimeDelta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      <(i64, i32) as Serialize>::serialize(&(self.secs, self.nanos), serializer)
    }
  }

  impl<'de> Deserialize<'de> for TimeDelta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      let (secs, nanos) = <(i64, i32) as Deserialize>::deserialize(deserializer)?;
      u32::try_from(nanos)
        .ok()
        .and_then(|fraction| Self::new(secs, fraction))
        .ok_or_else(|| Error::custom("TimeDelta out of bounds"))
    }
  }

  #[cfg(test)]
  mod tests {
    //! The JSON tuple preserves floor seconds and a nonnegative nanosecond fraction.
    use serde::Deserialize as _;
    use serde_json::Value;
    use strict_test_support::ensure_that;

    use super::TimeDelta;

    /// Keep the original duration, expected wire value, encoding and round trip.
    type RoundTrip = (TimeDelta, Value, serde_json::Result<Value>, Option<serde_json::Result<TimeDelta>>);

    #[test]
    fn json_preserves_floor_seconds_and_nanoseconds() -> crate::PredicateTest<[RoundTrip; 5]> {
      let cases = [
        (TimeDelta::zero(), [0, 0]),
        (TimeDelta::nanoseconds(123_000_000_456), [123, 456]),
        (TimeDelta::nanoseconds(-1), [-1, 999_999_999]),
        (TimeDelta::MIN, [-9_223_372_036_854_776, 193_000_000]),
        (TimeDelta::MAX, [9_223_372_036_854_775, 807_000_000]),
      ]
      .map(|(span, fields): (TimeDelta, [i64; 2])| {
        let expected = Value::Array(fields.map(Value::from).into());
        let encoded = serde_json::to_value(span);
        let decoded = encoded.as_ref().ok().map(TimeDelta::deserialize);
        (span, expected, encoded, decoded)
      });
      let round_trips = |&(span, ref expected, ref encoded, ref decoded): &RoundTrip| {
        encoded.as_ref().is_ok_and(|wire| wire == expected) && matches!(*decoded, Some(Ok(value)) if value == span)
      };
      ensure_that(cases, "signed spans keep both tuple fields", |rows| rows.iter().all(round_trips))
        .map(drop)
        .map_err(Box::new)
    }

    /// Each invalid wire value and the native decoder result.
    type InvalidTuple = (Value, serde_json::Result<TimeDelta>);

    #[test]
    fn json_rejects_invalid_fractions_and_out_of_range_spans() -> crate::PredicateTest<[InvalidTuple; 5]> {
      let cases = [
        [0_i64, -1],
        [0, 1_000_000_000],
        [9_223_372_036_854_776, 0],
        [9_223_372_036_854_775, 807_000_001],
        [-9_223_372_036_854_776, 192_999_999],
      ]
      .map(|fields| {
        let wire = Value::Array(fields.map(Value::from).into());
        let decoded = TimeDelta::deserialize(&wire);
        (wire, decoded)
      });
      let rejected = |sample: &InvalidTuple| {
        sample
          .1
          .as_ref()
          .is_err_and(|error| error.is_data() && error.to_string() == "TimeDelta out of bounds")
      };
      ensure_that(cases, "invalid duration tuples return a data error", |rows| {
        rows.iter().all(rejected)
      })
      .map(drop)
      .map_err(Box::new)
    }
  }
}

#[cfg(test)]
mod tests {
  //! Signed duration arithmetic, conversions, formatting, and boundary tests.
  use core::time::Duration;

  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::OutOfRangeError;
  use super::TimeDelta;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::ArchiveFailure;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::check_archives;

  #[cfg(all(feature = "arbitrary", feature = "std"))]
  #[test]
  fn arbitrary_duration_validates_the_pair_at_the_lower_limit() -> crate::ComparisonTest<[arbitrary::Result<TimeDelta>; 2]> {
    use arbitrary::Arbitrary as _;
    use arbitrary::Error;
    use arbitrary::Unstructured;

    // Empty entropy chooses the smallest floor second with zero nanoseconds, outside the
    // symmetric range. An offset of one in the seconds field chooses the first whole second
    // within that range. Both fixtures choose zero for the fraction.
    let entropy: [&[u8]; 2] = [&[], &[0, 0, 0, 0, 0, 0, 1]];
    let readings = entropy.map(|bytes| TimeDelta::arbitrary(&mut Unstructured::new(bytes)));
    let first_whole = TimeDelta::try_seconds(-9_223_372_036_854_775).ok_or(Error::IncorrectFormat);
    ensure_eq(
      readings,
      [Err(Error::IncorrectFormat), first_whole],
      "the arbitrary decoder respects the signed duration limit",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Exact mathematical nanoseconds represented by the two archive fields.
  fn raw_nanos(span: TimeDelta) -> i128 {
    i128::from(span.secs)
      .saturating_mul(1_000_000_000)
      .saturating_add(i128::from(span.nanos))
  }

  /// Reference range in nanoseconds from the documented symmetric millisecond limit.
  fn representable(total: i128) -> Option<i128> {
    let limit = i128::from(i64::MAX).saturating_mul(1_000_000);
    (total.unsigned_abs() <= limit.unsigned_abs()).then_some(total)
  }

  /// Native public projections of a span, retained alongside its original representation.
  #[derive(Debug)]
  struct Counts {
    /// Span producing these measurements.
    span:     TimeDelta,
    /// Whole weeks, days, hours, minutes, seconds, and milliseconds.
    whole:    [i64; 6],
    /// Whole microseconds and nanoseconds if each count fits.
    fine:     [Option<i64>; 2],
    /// Signed subsecond milliseconds, microseconds, and nanoseconds.
    fraction: [i32; 3],
  }

  impl Counts {
    /// Observe every public integer projection.
    fn of(span: TimeDelta) -> Self {
      Self {
        span,
        whole: [
          span.num_weeks(),
          span.num_days(),
          span.num_hours(),
          span.num_minutes(),
          span.num_seconds(),
          span.num_milliseconds(),
        ],
        fine: [span.num_microseconds(), span.num_nanoseconds()],
        fraction: [span.subsec_millis(), span.subsec_micros(), span.subsec_nanos()],
      }
    }

    /// Compare floor-normalized storage and truncating getters with a wide integer oracle.
    fn matches(&self, total: i128) -> bool {
      let units = [
        604_800_000_000_000, 86_400_000_000_000, 3_600_000_000_000, 60_000_000_000, 1_000_000_000, 1_000_000,
      ];
      let remainder = total.checked_rem(1_000_000_000);
      raw_nanos(self.span) == total
        && (0..1_000_000_000).contains(&self.span.nanos)
        && self
          .whole
          .iter()
          .zip(units)
          .all(|(&actual, unit)| Some(i128::from(actual)) == total.checked_div(unit))
        && self.fine
          == [
            total.checked_div(1_000).and_then(|count| i64::try_from(count).ok()),
            i64::try_from(total).ok(),
          ]
        && self
          .fraction
          .iter()
          .zip([1_000_000, 1_000, 1])
          .all(|(&actual, unit)| Some(i128::from(actual)) == remainder.and_then(|part| part.checked_div(unit)))
    }
  }

  /// Unit, input, observed span and expected mathematical nanoseconds.
  type Constructions = Vec<(&'static str, i64, Option<Counts>, Option<i128>)>;
  /// A constructor and the nanoseconds represented by one unit.
  type Constructor = (&'static str, i128, fn(i64) -> Option<TimeDelta>);

  #[test]
  fn constructors_and_integer_projections_cover_both_limits() -> Result<(), PredicateFailure<Constructions>> {
    let units: [Constructor; 8] = [
      ("weeks", 604_800_000_000_000, TimeDelta::try_weeks),
      ("days", 86_400_000_000_000, TimeDelta::try_days),
      ("hours", 3_600_000_000_000, TimeDelta::try_hours),
      ("minutes", 60_000_000_000, TimeDelta::try_minutes),
      ("seconds", 1_000_000_000, TimeDelta::try_seconds),
      ("milliseconds", 1_000_000, TimeDelta::try_milliseconds),
      ("microseconds", 1_000, |ticks| Some(TimeDelta::microseconds(ticks))),
      ("nanoseconds", 1, |ticks| Some(TimeDelta::nanoseconds(ticks))),
    ];
    let mut samples = Vec::new();
    let limit = i128::from(i64::MAX).saturating_mul(1_000_000);
    for (name, scale, construct) in units {
      let edge = limit
        .checked_div(scale)
        .and_then(|count| i64::try_from(count).ok())
        .unwrap_or(i64::MAX);
      let day_micros = i64::MAX.wrapping_div(86_400_000_000);
      let day_nanos = i64::MAX.wrapping_div(86_400_000_000_000);
      for ticks in [
        0,
        1,
        -1,
        999,
        -999,
        1001,
        -1001,
        86_399,
        -86_399,
        86_401,
        -86_401,
        1_000_001,
        1_001_999,
        1_000_000_001,
        1_000_001_999,
        i64::from(i32::MAX),
        i64::from(i32::MIN),
        i64::MIN,
        i64::MAX,
        edge,
        edge.saturating_neg(),
        edge.saturating_sub(1),
        edge.saturating_add(1),
        edge.saturating_neg().saturating_sub(1),
        day_micros,
        day_micros.saturating_add(1),
        day_micros.saturating_neg(),
        day_micros.saturating_neg().saturating_sub(1),
        day_nanos,
        day_nanos.saturating_add(1),
        day_nanos.saturating_neg(),
        day_nanos.saturating_neg().saturating_sub(1),
      ] {
        let expected = representable(i128::from(ticks).saturating_mul(scale));
        samples.push((name, ticks, construct(ticks).map(Counts::of), expected));
      }
    }
    ensure_that(samples, "every unit honors the signed range and truncates toward zero", |cases| {
      cases
        .iter()
        .all(|&(_, _, ref actual, expected)| match (actual.as_ref(), expected) {
          (Some(measured), Some(total)) => measured.matches(total),
          (None, None) => true,
          _ => false,
        })
    })
    .map(drop)
  }

  /// Span outcomes for named and operator forms, along with an independent wide result.
  type Math<Input> = Vec<(Input, Option<TimeDelta>, Option<TimeDelta>, Option<i128>)>;

  /// Compare both checked entrypoints while retaining inputs and results in a failure.
  fn check_math<Input>(cases: Math<Input>) -> Result<Math<Input>, PredicateFailure<Math<Input>>> {
    ensure_that(cases, "checked methods and operators preserve the nanosecond result", |readings| {
      readings
        .iter()
        .all(|&(_, named, operator, expected)| named == operator && named.map(raw_nanos) == expected)
    })
  }

  /// Durations covering signed nanosecond and microsecond limits and signed millisecond storage
  /// bounds.
  fn operands() -> Vec<TimeDelta> {
    let mut spans = vec![TimeDelta::MIN, TimeDelta::MAX, TimeDelta::default(), TimeDelta::zero()];
    spans.extend(
      [
        i64::MIN,
        i64::MAX,
        -1,
        1,
        30,
        70_000_000_000,
        1_000_000_002,
        -1_000_000_002,
        123_456_789,
        -123_456_789,
        1_500_000_000,
        -1_500_000_000,
        4_000_000_000,
        -4_000_000_000,
        1_234_567_890,
        86_399_000_000_000,
        86_400_000_000_000,
        172_800_000_000_000,
        86_401_000_000_001,
        864_000_000_000_000,
        1_000_000_000_000_000,
      ]
      .map(TimeDelta::nanoseconds),
    );
    spans.extend([i64::MIN, i64::MAX, -1, 1, 999, 1_999, -999, -1_999].map(TimeDelta::microseconds));
    spans
  }

  #[test]
  fn addition_and_subtraction_report_overflow() -> crate::PredicateTest<Math<(TimeDelta, TimeDelta)>> {
    let spans = operands();
    let mut cases = Vec::new();
    for &left in &spans {
      for &right in &spans {
        let lhs = raw_nanos(left);
        let rhs = raw_nanos(right);
        cases.push((
          (left, right),
          left.checked_add(right),
          left + right,
          representable(lhs.saturating_add(rhs)),
        ));
        cases.push((
          (left, right),
          left.checked_sub(right),
          left - right,
          representable(lhs.saturating_sub(rhs)),
        ));
      }
    }
    check_math(cases).map(drop).map_err(Box::new)
  }

  #[test]
  fn multiplication_and_division_preserve_signed_precision() -> crate::PredicateTest<Math<(TimeDelta, i32)>> {
    let mut cases = Vec::new();
    for span in operands() {
      for factor in [
        i32::MIN,
        -1_000_000_000,
        -3,
        -2,
        -1,
        0,
        1,
        2,
        3,
        2000,
        333_333_333,
        1_000_000_000,
        i32::MAX,
      ] {
        let total = raw_nanos(span);
        cases.push((
          (span, factor),
          span.checked_mul(factor),
          span * factor,
          total.checked_mul(i128::from(factor)).and_then(representable),
        ));
        cases.push((
          (span, factor),
          span.checked_div(factor),
          span / factor,
          total.checked_div(i128::from(factor)).and_then(representable),
        ));
      }
    }
    check_math(cases).map(drop).map_err(Box::new)
  }

  /// A duration's fine counts and the mathematical count at the representability boundary.
  type FineCount = (Option<Counts>, i128);

  #[test]
  fn fine_getters_reject_the_adjacent_unrepresentable_count() -> crate::PredicateTest<Vec<FineCount>> {
    let mut cases = Vec::new();
    for unit in [1_i128, 1_000] {
      let (min, max, step) = if unit == 1 {
        (
          TimeDelta::nanoseconds(i64::MIN),
          TimeDelta::nanoseconds(i64::MAX),
          TimeDelta::nanoseconds(1),
        )
      } else {
        (
          TimeDelta::microseconds(i64::MIN),
          TimeDelta::microseconds(i64::MAX),
          TimeDelta::microseconds(1),
        )
      };
      cases.push((
        (min - step).map(Counts::of),
        i128::from(i64::MIN).saturating_sub(1).saturating_mul(unit),
      ));
      cases.push((
        (max + step).map(Counts::of),
        i128::from(i64::MAX).saturating_add(1).saturating_mul(unit),
      ));
    }
    ensure_that(cases, "duration storage remains valid beyond the count getter's limits", |rows| {
      rows
        .iter()
        .all(|&(ref measured, expected)| measured.as_ref().is_some_and(|counts| counts.matches(expected)))
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Original spans and both forms of their iterator sum.
  type Sums = Vec<(Vec<TimeDelta>, Option<TimeDelta>, Option<TimeDelta>, Option<TimeDelta>)>;

  #[test]
  fn owned_and_borrowed_sums_report_the_first_overflow() -> Result<(), PredicateFailure<Sums>> {
    let unit = TimeDelta::nanoseconds(1);
    let cases = [
      (vec![], Some(TimeDelta::zero())),
      (vec![TimeDelta::zero(), unit], Some(unit)),
      (
        vec![TimeDelta::zero(), unit, TimeDelta::nanoseconds(6), TimeDelta::nanoseconds(10)],
        Some(TimeDelta::nanoseconds(17)),
      ),
      (vec![TimeDelta::MAX, unit, -unit], None),
      (vec![TimeDelta::MIN, -unit, unit], None),
    ]
    .map(|(spans, expected)| {
      let borrowed = spans.iter().sum();
      let owned = spans.iter().copied().sum();
      (spans, borrowed, owned, expected)
    });
    ensure_that(Vec::from(cases), "checked iterator sums", |rows: &Sums| {
      rows
        .iter()
        .all(|&(_, borrowed, owned, expected)| borrowed == expected && owned == expected)
    })
    .map(drop)
  }

  #[test]
  fn sign_and_order_follow_the_signed_nanosecond_total() -> Result<(), PredicateFailure<Vec<TimeDelta>>> {
    let mut spans = operands();
    spans.extend(
      [
        -1700_i64, -1300, -1000, -700, -300, 0, 300, 1000, 1300, 1001, 1002, -1001, -1002,
      ]
      .map(|millis| TimeDelta::microseconds(millis.saturating_mul(1_000))),
    );
    ensure_that(spans, "signed duration order, negation and absolute magnitude", |all| {
      all.iter().all(|&span| {
        let total = raw_nanos(span);
        raw_nanos(span.abs()) == total.abs()
          && raw_nanos(-span) == total.saturating_neg()
          && span.is_zero() == (total == 0)
          && all.iter().all(|other| span.cmp(other) == total.cmp(&raw_nanos(*other)))
      })
    })
    .map(drop)
  }

  #[test]
  fn fractional_seconds_use_the_sign_of_the_entire_span() -> Result<(), PredicateFailure<Vec<TimeDelta>>> {
    let spans =
      [1_000_i64, -1_000, 100_000, -100_000, 500, -500, 1_500, -1_500].map(|millis| TimeDelta::microseconds(millis.saturating_mul(1000)));
    ensure_that(Vec::from(spans), "exact binary fractions in floating seconds", |readings| {
      readings
        .iter()
        .zip([1.0_f32, -1.0, 100.0, -100.0, 0.5, -0.5, 1.5, -1.5])
        .all(|(&span, expected)| {
          span.as_seconds_f32().to_bits() == expected.to_bits() && span.as_seconds_f64().to_bits() == f64::from(expected).to_bits()
        })
    })
    .map(drop)
  }

  /// Native standard-library conversions observed in both directions.
  type Standard = Vec<(
    Duration,
    Result<TimeDelta, OutOfRangeError>,
    Option<Result<Duration, OutOfRangeError>>,
    Option<i128>,
  )>;

  #[test]
  fn standard_duration_conversions_keep_nanoseconds_and_enforce_range() -> Result<(), PredicateFailure<Standard>> {
    let cases = [
      Duration::ZERO,
      Duration::from_secs(1),
      Duration::from_secs(86_401),
      Duration::from_millis(123),
      Duration::from_millis(123_765),
      Duration::from_nanos(777),
      Duration::new(9_223_372_036_854_775, 807_000_000),
      Duration::new(9_223_372_036_854_776, 0),
      Duration::new(9_223_372_036_854_775, 807_000_001),
      Duration::MAX,
    ]
    .map(|source| {
      let expected = i128::try_from(source.as_nanos()).ok().and_then(representable);
      let decoded = TimeDelta::from_std(source);
      let roundtrip = decoded.as_ref().ok().copied().map(TimeDelta::to_std);
      (source, decoded, roundtrip, expected)
    });
    ensure_that(Vec::from(cases), "standard duration conversions", |rows: &Standard| {
      rows
        .iter()
        .all(|&(source, decoded, roundtrip, expected)| decoded.ok().map(raw_nanos) == expected && roundtrip == expected.map(|_| Ok(source)))
    })
    .map(drop)
  }

  #[test]
  fn negative_standard_durations_are_rejected() -> crate::ComparisonTest<[Result<Duration, OutOfRangeError>; 2]> {
    let rejected = Err(OutOfRangeError(()));
    ensure_eq(
      [
        TimeDelta::microseconds(-1_000_000).to_std(),
        TimeDelta::microseconds(-1000).to_std(),
      ],
      [rejected, rejected],
      "standard durations are unsigned",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Duration, observed display output, and the expected ISO duration spelling.
  type DurationDisplay = (Option<TimeDelta>, Option<String>, &'static str);

  #[test]
  fn display_formats_sign_and_trims_fractional_zeros() -> crate::PredicateTest<Vec<DurationDisplay>> {
    let samples = [
      (Some(TimeDelta::zero()), "P0D"),
      (TimeDelta::try_days(42), "PT3628800S"),
      (TimeDelta::try_days(-42), "-PT3628800S"),
      (TimeDelta::try_seconds(42), "PT42S"),
      (TimeDelta::try_milliseconds(42), "PT0.042S"),
      (Some(TimeDelta::microseconds(42)), "PT0.000042S"),
      (Some(TimeDelta::nanoseconds(42)), "PT0.000000042S"),
      (TimeDelta::new(604_806, 543_000_000), "PT604806.543S"),
      (TimeDelta::try_seconds(-86_401), "-PT86401S"),
      (Some(TimeDelta::nanoseconds(-1)), "-PT0.000000001S"),
    ];
    let mut readings: Vec<_> = samples
      .map(|(span, expected)| (span, span.map(|duration| duration.to_string()), expected))
      .into();
    let padded = TimeDelta::new(86_402, 345_000_000);
    readings.push((padded, padded.map(|duration| format!("{duration:30}")), "PT86402.345S"));
    ensure_that(readings, "ISO duration display", |rows| {
      rows
        .iter()
        .all(|&(_, ref actual, expected)| actual.as_deref() == Some(expected))
    })
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn const_constructors_combine_exactly() -> crate::PredicateTest<[Option<TimeDelta>; 8]> {
    const UNITS: [Option<TimeDelta>; 8] = [
      TimeDelta::try_weeks(1),
      TimeDelta::try_days(1),
      TimeDelta::try_hours(1),
      TimeDelta::try_minutes(1),
      TimeDelta::try_seconds(1),
      TimeDelta::try_milliseconds(1),
      Some(TimeDelta::microseconds(1)),
      Some(TimeDelta::nanoseconds(1)),
    ];
    ensure_that(UNITS, "all eight const constructors contribute to the sum", |parts| {
      parts.iter().all(|part| part.is_some_and(|duration| !duration.is_zero()))
        && parts.iter().copied().try_fold(TimeDelta::zero(), |total, part| total + part?) == TimeDelta::new(694_861, 1_001_001)
    })
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn test_rkyv_validation() -> Result<(), ArchiveFailure<TimeDelta, 1>> {
    check_archives([TimeDelta::nanoseconds(1_000_000_000)], PartialEq::eq).map(drop)
  }
}
