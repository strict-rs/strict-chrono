#[cfg(any(feature = "std", feature = "core-error"))]
use core::error::Error;
use core::fmt;

use crate::OutOfRange;
use crate::naive::NaiveDate;

crate::ordered_archive! {
/// The month of the year.
///
/// This enum is just a convenience implementation.
/// The month in dates created by `DateLike` objects does not return this enum.
///
/// It is possible to convert from a date to a month independently
/// ```
/// use chrono::prelude::*;
/// # fn main() -> impl std::process::Termination {
/// let reading = Utc.with_ymd_and_hms(2019, 10, 28, 9, 10, 11).single();
/// let month = reading
///   .and_then(|instant| u8::try_from(instant.month()).ok())
///   .and_then(|number| Month::try_from(number).ok());
/// strict_test_support::ensure_eq(month, Some(Month::October), "October's calendar number").map(drop)
/// # }
/// ```
/// Or from a Month to an integer usable by dates
/// ```
/// use chrono::prelude::*;
/// # fn main() -> impl std::process::Termination {
/// let january = Month::January.number_from_month();
/// let fields = Utc
///   .with_ymd_and_hms(2019, january, 28, 9, 10, 11)
///   .single()
///   .map(|instant| (instant.year(), instant.month(), instant.day()));
/// strict_test_support::ensure_eq(fields, Some((2019, 1, 28)), "January date").map(drop)
/// # }
/// ```
/// Allows mapping from and to month, from 1-January to 12-December.
/// Can be Serialized/Deserialized with serde
// Actual implementation is zero-indexed, API intended as 1-indexed for more intuitive behavior.
#[derive(PartialEq, Eq, Copy, Clone, Debug, Hash, PartialOrd, Ord)]
#[cfg_attr(all(feature = "arbitrary", feature = "std"), derive(arbitrary::Arbitrary))]
pub enum Month {
  /// January
  January   = 0,
  /// February
  February  = 1,
  /// March
  March     = 2,
  /// April
  April     = 3,
  /// May
  May       = 4,
  /// June
  June      = 5,
  /// July
  July      = 6,
  /// August
  August    = 7,
  /// September
  September = 8,
  /// October
  October   = 9,
  /// November
  November  = 10,
  /// December
  December  = 11,
}
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Month;
  Self::January => "January";
  Self::February => "February";
  Self::March => "March";
  Self::April => "April";
  Self::May => "May";
  Self::June => "June";
  Self::July => "July";
  Self::August => "August";
  Self::September => "September";
  Self::October => "October";
  Self::November => "November";
  Self::December => "December";
}

impl Month {
  /// Month reached after any number of whole months starting in January.
  const fn months_after_january(months: u32) -> Self {
    match months.rem_euclid(12) {
      0 => Self::January,
      1 => Self::February,
      2 => Self::March,
      3 => Self::April,
      4 => Self::May,
      5 => Self::June,
      6 => Self::July,
      7 => Self::August,
      8 => Self::September,
      9 => Self::October,
      10 => Self::November,
      _ => Self::December,
    }
  }

  /// The next month.
  ///
  /// `m`:        | `January`  | `February` | `...` | `December`
  /// ----------- | ---------  | ---------- | --- | ---------
  /// `m.succ()`: | `February` | `March`    | `...` | `January`
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "provides public forward calendar iteration with December-to-January wraparound"
  )]
  pub const fn succ(self) -> Self {
    Self::months_after_january(self.number_from_month())
  }

  /// The previous month.
  ///
  /// `m`:        | `January`  | `February` | `...` | `December`
  /// ----------- | ---------  | ---------- | --- | ---------
  /// `m.pred()`: | `December` | `January`  | `...` | `November`
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "provides public backward calendar iteration with January-to-December wraparound"
  )]
  pub const fn pred(self) -> Self {
    Self::months_after_january(self.number_from_month().saturating_add(10))
  }

  /// Returns a month-of-year number starting from January = 1.
  ///
  /// `m`:                     | `January` | `February` | `...` | `December`
  /// -------------------------| --------- | ---------- | --- | -----
  /// `m.number_from_month()`: | 1         | 2          | `...` | 12
  #[inline]
  #[must_use]
  pub const fn number_from_month(self) -> u32 {
    match self {
      Self::January => 1,
      Self::February => 2,
      Self::March => 3,
      Self::April => 4,
      Self::May => 5,
      Self::June => 6,
      Self::July => 7,
      Self::August => 8,
      Self::September => 9,
      Self::October => 10,
      Self::November => 11,
      Self::December => 12,
    }
  }

  /// Get the name of the month
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Month;
  ///
  /// strict_test_support::ensure_eq(Month::January.name(), "January", "month name").map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::January => "January",
      Self::February => "February",
      Self::March => "March",
      Self::April => "April",
      Self::May => "May",
      Self::June => "June",
      Self::July => "July",
      Self::August => "August",
      Self::September => "September",
      Self::October => "October",
      Self::November => "November",
      Self::December => "December",
    }
  }

  /// Get the length in days of the month.
  ///
  /// Yields `None` if `year` is out of range for `NaiveDate`.
  #[must_use]
  pub const fn num_days(self, year: i32) -> Option<u8> {
    NaiveDate::month_length(year, self.number_from_month())
  }
}

impl TryFrom<u8> for Month {
  type Error = OutOfRange;

  fn try_from(ordinal: u8) -> Result<Self, Self::Error> {
    if (1..=12).contains(&ordinal) {
      Ok(Self::months_after_january(u32::from(ordinal).saturating_sub(1)))
    } else {
      Err(OutOfRange::new())
    }
  }
}

impl num_traits::FromPrimitive for Month {
  /// Convert a one-based month number, rejecting values outside the calendar year.
  #[inline]
  fn from_u64(ordinal: u64) -> Option<Self> {
    Self::try_from(u8::try_from(ordinal).ok()?).ok()
  }

  #[inline]
  fn from_i64(ordinal: i64) -> Option<Self> {
    Self::try_from(u8::try_from(ordinal).ok()?).ok()
  }
}

/// A duration in calendar months
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, PartialOrd, Ord)]
#[cfg_attr(all(feature = "arbitrary", feature = "std"), derive(arbitrary::Arbitrary))]
pub struct Months(pub(crate) u32);

#[cfg(feature = "defmt")]
crate::defmt_fields!(Months, "Months({=u32})", 0);

impl Months {
  /// Construct a new `Months` from a number of months
  #[must_use]
  pub const fn new(num: u32) -> Self {
    Self(num)
  }

  /// Returns the total number of months in the `Months` instance.
  #[inline]
  #[must_use]
  pub const fn as_u32(self) -> u32 {
    self.0
  }
}

/// An error resulting from reading `<Month>` value with `FromStr`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseMonthError;

#[cfg(any(feature = "std", feature = "core-error"))]
impl Error for ParseMonthError {}

impl fmt::Display for ParseMonthError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("short (3-letter) or full month names expected")
  }
}

impl fmt::Debug for ParseMonthError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("ParseMonthError { .. }")
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for ParseMonthError {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "ParseMonthError {{ .. }}");
  }
}

/// Serde support for English month names.
#[cfg(feature = "serde")]
mod month_serde {
  use super::Month;

  crate::serde::calendar_text_serde!(Month, "Month", |reading| reading.name());
}

#[cfg(test)]
mod tests {
  use core::cmp::Ordering;

  use num_traits::FromPrimitive as _;
  use strict_test_support::ComparisonFailure;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::Month;
  use crate::DateTime;
  use crate::Datelike as _;
  use crate::Months;
  use crate::OutOfRange;
  use crate::TimeZone as _;
  use crate::Utc;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::ArchiveFailure;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::check_archives;

  /// Checked one-based calendar conversions.
  type Converted = [Result<Month, OutOfRange>; 5];

  #[test]
  fn test_month_enum_try_from() -> Result<(), ComparisonFailure<Converted, Converted>> {
    let actual = [0, 1, 2, 12, 13].map(Month::try_from);
    let expected = [
      Err(OutOfRange::new()),
      Ok(Month::January),
      Ok(Month::February),
      Ok(Month::December),
      Err(OutOfRange::new()),
    ];
    ensure_eq(actual, expected, "one-based month boundaries").map(drop)
  }

  /// Signed and unsigned primitive conversions, including numbers whose low bits look like a month.
  type PrimitiveMonths = [Option<Month>; 8];

  #[test]
  fn test_month_enum_primitive_parse() -> Result<(), ComparisonFailure<PrimitiveMonths, PrimitiveMonths>> {
    let actual = [
      Month::from_u32(1),
      Month::from_u64(2),
      Month::from_i64(12),
      Month::from_u32(13),
      Month::from_u64(0x1_0000_0001),
      Month::from_i64(-4_294_967_295),
      Month::from_u64(u64::MAX),
      Month::from_i64(i64::MIN),
    ];
    let expected = [
      Some(Month::January),
      Some(Month::February),
      Some(Month::December),
      None,
      None,
      None,
      None,
      None,
    ];
    ensure_eq(actual, expected, "numeric months must fit before conversion").map(drop)
  }

  /// Both instants and both conversions from October's calendar field.
  type CalendarMonths = (
    Option<DateTime<Utc>>,
    Option<Result<Month, OutOfRange>>,
    Option<Month>,
    Option<DateTime<Utc>>,
  );

  #[test]
  fn month_ordinals_interoperate_with_calendar_dates() -> Result<(), PredicateFailure<CalendarMonths>> {
    let october = Utc.with_ymd_and_hms(2019, 10, 28, 9, 10, 11).single();
    let by_byte = october
      .and_then(|instant| u8::try_from(instant.month()).ok())
      .map(Month::try_from);
    let by_primitive = october.and_then(|instant| Month::from_u32(instant.month()));
    let january = Utc
      .with_ymd_and_hms(2019, Month::January.number_from_month(), 28, 9, 10, 11)
      .single();
    ensure_that(
      (october, by_byte, by_primitive, january),
      "months round-trip through a UTC calendar field",
      |observed| {
        observed.0.is_some()
          && observed.1 == Some(Ok(Month::October))
          && observed.2 == Some(Month::October)
          && observed
            .3
            .is_some_and(|instant| (instant.year(), instant.month(), instant.day()) == (2019, 1, 28))
      },
    )
    .map(drop)
  }

  #[test]
  fn test_month_enum_succ_pred() -> crate::ComparisonTest<[Vec<Month>; 2]> {
    let calendar = [
      Month::January,
      Month::February,
      Month::March,
      Month::April,
      Month::May,
      Month::June,
      Month::July,
      Month::August,
      Month::September,
      Month::October,
      Month::November,
      Month::December,
    ];
    let following = calendar.into_iter().cycle().skip(1).take(calendar.len()).collect();
    let preceding = calendar
      .into_iter()
      .cycle()
      .skip(calendar.len().saturating_sub(1))
      .take(calendar.len())
      .collect();
    ensure_eq(
      [Vec::from(calendar.map(Month::succ)), Vec::from(calendar.map(Month::pred))],
      [following, preceding],
      "each month advances and retreats in calendar order, including the year boundary",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_month_partial_ord() -> crate::ComparisonTest<[Ordering; 5]> {
    let comparisons = [
      (Month::January, Month::January),
      (Month::January, Month::February),
      (Month::January, Month::December),
      (Month::July, Month::May),
      (Month::September, Month::March),
    ]
    .map(|(left, right)| left.cmp(&right));
    ensure_eq(
      comparisons,
      [
        Ordering::Equal,
        Ordering::Less,
        Ordering::Less,
        Ordering::Greater,
        Ordering::Greater,
      ],
      "calendar month order",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_months_as_u32() -> crate::ComparisonTest<[u32; 3]> {
    let counts = [0, 1, u32::MAX];
    ensure_eq(
      counts.map(|count| Months::new(count).as_u32()),
      counts,
      "calendar month counts retain their full range",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// JSON spelling and alternate-name parsing for `Month`.
  #[cfg(feature = "serde")]
  mod serde_tests {
    use super::Month;
    use crate::serde::CalendarDecodingFailure;
    use crate::serde::CalendarEncodingFailure;
    use crate::serde::check_calendar_encoding;
    use crate::serde::check_calendar_name_aliases;

    #[test]
    fn test_serde_serialize() -> Result<(), CalendarEncodingFailure<Month>> {
      check_calendar_encoding([
        (Month::January, r#""January""#),
        (Month::February, r#""February""#),
        (Month::March, r#""March""#),
        (Month::April, r#""April""#),
        (Month::May, r#""May""#),
        (Month::June, r#""June""#),
        (Month::July, r#""July""#),
        (Month::August, r#""August""#),
        (Month::September, r#""September""#),
        (Month::October, r#""October""#),
        (Month::November, r#""November""#),
        (Month::December, r#""December""#),
      ])
      .map(drop)
    }

    #[test]
    fn test_serde_deserialize() -> Result<(), CalendarDecodingFailure<Month>> {
      use Month::*;

      check_calendar_name_aliases(
        &[
          (January, &[r#""january""#, r#""jan""#]),
          (February, &[r#""FeB""#]),
          (March, &[r#""MAR""#, r#""mar""#]),
          (April, &[r#""april""#]),
          (May, &[r#""may""#]),
          (June, &[r#""june""#]),
          (July, &[r#""JULY""#]),
          (August, &[r#""august""#]),
          (September, &[r#""september""#]),
          (October, &[r#""October""#]),
          (November, &[r#""November""#]),
          (December, &[r#""DECEmbEr""#]),
        ],
        [r#""not a month""#, r#""ja""#, r#""Dece""#, r#""Augustin""#],
        "Dec",
      )
      .map(drop)
    }
  }
  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn test_rkyv_validation() -> Result<(), ArchiveFailure<Month, 1>> {
    check_archives([Month::January], PartialEq::eq).map(drop)
  }

  #[test]
  fn num_days() -> crate::ComparisonTest<[Option<u8>; 8]> {
    let actual = [
      (Month::January, 2020),
      (Month::February, 2020),
      (Month::February, 2019),
      (Month::April, 2020),
      (Month::February, 2100),
      (Month::February, i32::MAX),
      (Month::January, i32::MIN),
      (Month::April, i32::MAX),
    ]
    .map(|(month, year)| month.num_days(year));
    ensure_eq(
      actual,
      [Some(31), Some(29), Some(28), Some(30), Some(28), None, None, None],
      "month length and leap-year limits",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
