// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! The time zone which has a fixed offset from UTC.

use core::convert::Infallible;
use core::fmt;

#[cfg(feature = "rkyv")]
use rkyv::Archive;
#[cfg(feature = "rkyv")]
use rkyv::Deserialize;
#[cfg(feature = "rkyv")]
use rkyv::Serialize;

use super::MappedLocalTime;
use super::Offset;
use super::TimeZone;
use crate::naive::NaiveDateTime;

/// The time zone with fixed offset, from UTC-23:59:59 to UTC+23:59:59.
///
/// Using the [`TimeZone`](./trait.TimeZone.html) methods
/// on a `FixedOffset` struct is the preferred way to construct
/// `DateTime<FixedOffset>` instances. See the [`east_opt`](#method.east_opt) and
/// [`west_opt`](#method.west_opt) methods for examples.
#[derive(PartialEq, Eq, Hash, Copy, Clone)]
#[cfg_attr(
  feature = "rkyv",
  derive(Archive, Deserialize, Serialize),
  rkyv(compare(PartialEq), derive(Clone, Copy, PartialEq, Eq, Hash, Debug))
)]
pub struct FixedOffset {
  /// Seconds added to UTC to obtain local time, strictly within one day.
  local_minus_utc: i32,
}

impl FixedOffset {
  /// UTC expressed as a fixed offset.
  pub(super) const UTC: Self = Self {
    local_minus_utc: 0
  };

  /// Makes a new `FixedOffset` for the Eastern Hemisphere with given timezone difference.
  /// The negative `secs` means the Western Hemisphere.
  ///
  /// Returns `None` on the out-of-bound `secs`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::FixedOffset;
  /// use chrono::TimeZone;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = FixedOffset::east_opt(18_000)
  ///   .and_then(|zone| zone.with_ymd_and_hms(2016, 11, 8, 0, 0, 0).single());
  /// # #[cfg(feature = "alloc")]
  /// # let (actual, expected) = (datetime.map(|instant| instant.to_rfc3339()), "2016-11-08T00:00:00+05:00".to_owned());
  /// # #[cfg(not(feature = "alloc"))]
  /// let (actual, expected) = (datetime.map(|instant| instant.offset().local_minus_utc()), 18_000);
  /// strict_test_support::ensure_eq(actual, Some(expected), "five hours east of UTC").map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn east_opt(seconds: i32) -> Option<Self> {
    if seconds.unsigned_abs() < 86_400 {
      Some(Self {
        local_minus_utc: seconds
      })
    } else {
      None
    }
  }

  /// Makes a new `FixedOffset` for the Western Hemisphere with given timezone difference.
  /// The negative `secs` means the Eastern Hemisphere.
  ///
  /// Returns `None` on the out-of-bound `secs`.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::FixedOffset;
  /// use chrono::TimeZone;
  /// # fn main() -> impl std::process::Termination {
  /// let datetime = FixedOffset::west_opt(18_000)
  ///   .and_then(|zone| zone.with_ymd_and_hms(2016, 11, 8, 0, 0, 0).single());
  /// # #[cfg(feature = "alloc")]
  /// # let (actual, expected) = (datetime.map(|instant| instant.to_rfc3339()), "2016-11-08T00:00:00-05:00".to_owned());
  /// # #[cfg(not(feature = "alloc"))]
  /// let (actual, expected) = (datetime.map(|instant| instant.offset().local_minus_utc()), -18_000);
  /// strict_test_support::ensure_eq(actual, Some(expected), "five hours west of UTC").map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn west_opt(seconds: i32) -> Option<Self> {
    match seconds.checked_neg() {
      Some(east) => Self::east_opt(east),
      None => None,
    }
  }

  /// Returns the number of seconds to add to convert from UTC to the local time.
  #[inline]
  #[must_use]
  pub const fn local_minus_utc(self) -> i32 {
    self.local_minus_utc
  }

  /// Returns the number of seconds to add to convert from the local time to UTC.
  #[inline]
  #[must_use]
  pub const fn utc_minus_local(self) -> i32 {
    self.local_minus_utc.saturating_neg()
  }

  /// Return the sign and the absolute hour, minute, and second components.
  ///
  /// Keep the sign separate from the hours so an offset such as `-00:30` remains negative.
  /// A representable offset is less than 24 hours in either direction.
  pub(crate) const fn components(self) -> (char, u32, u32, u32) {
    let sign = if self.local_minus_utc.is_negative() { '-' } else { '+' };
    let seconds = self.local_minus_utc.unsigned_abs();
    let minutes = seconds.div_euclid(60);
    (sign, minutes.div_euclid(60), minutes.rem_euclid(60), seconds.rem_euclid(60))
  }
}

impl TimeZone for FixedOffset {
  type Offset = Self;
  type OffsetError = Infallible;

  fn from_offset(offset: &Self) -> Self {
    *offset
  }

  fn offset_from_local_datetime(&self, _local: NaiveDateTime) -> MappedLocalTime<Self> {
    MappedLocalTime::Single(*self)
  }

  fn offset_from_utc_datetime(&self, _utc: NaiveDateTime) -> Result<Self, Self::OffsetError> {
    Ok(*self)
  }
}

impl Offset for FixedOffset {
  fn fix(&self) -> Self {
    *self
  }
}

impl fmt::Debug for FixedOffset {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (sign, hours, minutes, seconds) = self.components();
    if seconds == 0 {
      write!(formatter, "{sign}{hours:02}:{minutes:02}")
    } else {
      write!(formatter, "{sign}{hours:02}:{minutes:02}:{seconds:02}")
    }
  }
}

impl fmt::Display for FixedOffset {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, formatter)
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for FixedOffset {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    let (sign, hours, minutes, seconds) = self.components();
    if seconds == 0 {
      defmt::write!(formatter, "{}{:02}:{:02}", sign, hours, minutes);
    } else {
      defmt::write!(formatter, "{}{:02}:{:02}:{:02}", sign, hours, minutes, seconds);
    }
  }
}

#[cfg(all(feature = "arbitrary", feature = "std"))]
impl arbitrary::Arbitrary<'_> for FixedOffset {
  fn arbitrary(input: &mut arbitrary::Unstructured<'_>) -> arbitrary::Result<Self> {
    let seconds = input.int_in_range(-86_399..=86_399)?;
    Self::east_opt(seconds).ok_or(arbitrary::Error::IncorrectFormat)
  }
}

#[cfg(test)]
mod tests {
  //! Fixed offset bounds, text representations and archive round trips.
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::FixedOffset;
  use crate::DateTime;
  use crate::MappedLocalTime;
  use crate::ParseError;
  use crate::TimeZone as _;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::ArchiveFailure;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::check_archives;

  /// Keep the original offset and the complete local-time mapping alongside its expected
  /// representation.
  type ZonedCase = (Option<FixedOffset>, Option<MappedLocalTime<DateTime<FixedOffset>>>, &'static str);

  #[test]
  fn date_extreme_offsets_keep_seconds_and_hemisphere() -> crate::PredicateTest<[ZonedCase; 4]> {
    let cases = [
      (FixedOffset::east_opt(86_399), 2, 29, "2012-02-29T05:06:07+23:59:59"),
      (FixedOffset::east_opt(-86_399), 2, 29, "2012-02-29T05:06:07-23:59:59"),
      (FixedOffset::west_opt(86_399), 3, 4, "2012-03-04T05:06:07-23:59:59"),
      (FixedOffset::west_opt(-86_399), 3, 4, "2012-03-04T05:06:07+23:59:59"),
    ]
    .map(|(offset, month, day, expected)| {
      let mapped = offset.map(|zone| zone.with_ymd_and_hms(2012, month, day, 5, 6, 7));
      (offset, mapped, expected)
    });
    ensure_that(cases, "extreme fixed offsets map uniquely and retain their seconds", |rows| {
      rows.iter().all(|& (offset, mapping, expected)| {
        matches!(mapping, Some(MappedLocalTime::Single(instant)) if Some(*instant.offset()) == offset && format!("{instant:?}") == expected)
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Both directional constructors at a rejected displacement.
  type Directions = [Option<FixedOffset>; 2];

  #[test]
  fn offsets_reject_a_full_day_and_integer_extremes() -> crate::ComparisonTest<[Directions; 4]> {
    let results = [-86_400, 86_400, i32::MIN, i32::MAX].map(|seconds| [FixedOffset::east_opt(seconds), FixedOffset::west_opt(seconds)]);
    ensure_eq(results, [[None; 2]; 4], "offsets must be strictly within a day")
      .map(drop)
      .map_err(Box::new)
  }

  /// Parsed offsets retain the native success or parse error.
  type ParsedOffset = (&'static str, Result<FixedOffset, ParseError>, i32);

  #[test]
  fn parses_signed_offsets_with_and_without_a_colon() -> Result<(), PredicateFailure<[ParsedOffset; 3]>> {
    let cases =
      [("-0500", -18_000), ("-08:00", -28_800), ("+06:30", 23_400)].map(|(input, seconds)| (input, input.parse::<FixedOffset>(), seconds));
    ensure_that(cases, "text offsets retain the signed seconds", |rows| {
      rows.iter().all(|&(_, ref decoded, seconds)| {
        decoded
          .as_ref()
          .is_ok_and(|offset| offset.local_minus_utc() == seconds && offset.utc_minus_local() == seconds.saturating_neg())
      })
    })
    .map(drop)
  }

  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn archive_preserves_signed_seconds() -> Result<(), ArchiveFailure<FixedOffset, 1>> {
    let offset = FixedOffset {
      local_minus_utc: -18_000
    };
    check_archives([offset], PartialEq::eq).map(drop)
  }
}
