#[cfg(any(feature = "std", feature = "core-error"))]
use core::error::Error;
use core::fmt;

#[cfg(feature = "rkyv")]
use rkyv::Archive;
#[cfg(feature = "rkyv")]
use rkyv::Deserialize;
#[cfg(feature = "rkyv")]
use rkyv::Serialize;

use crate::OutOfRange;

/// The day of week.
///
/// The order of the days of week depends on the context.
/// (This is why this type does *not* implement `PartialOrd` or `Ord` traits.)
/// One should prefer `*_from_monday` or `*_from_sunday` methods to get the correct result.
///
/// # Example
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::Weekday;
///
/// let monday = "Monday".parse::<Weekday>();
/// let sunday = Weekday::try_from(6);
/// let numbers = sunday.map(|day| {
///   [
///     day.num_days_from_monday(),
///     day.number_from_monday(),
///     day.num_days_from_sunday(),
///     day.number_from_sunday(),
///   ]
/// });
/// let neighbors = sunday.map(|day| [day.succ(), day.pred()]);
/// strict_test_support::ensure_eq(
///   (monday, sunday, numbers, neighbors),
///   (
///     Ok(Weekday::Mon),
///     Ok(Weekday::Sun),
///     Ok([6, 7, 0, 1]),
///     Ok([Weekday::Mon, Weekday::Sat]),
///   ),
///   "Sunday's numbering and its neighbors",
/// )
/// .map(drop)
/// # }
/// ```
#[derive(PartialEq, Eq, Copy, Clone, Debug, Hash)]
#[cfg_attr(
  feature = "rkyv",
  derive(Archive, Deserialize, Serialize),
  rkyv(compare(PartialEq), derive(Clone, Copy, PartialEq, Eq, Debug, Hash))
)]
#[cfg_attr(all(feature = "arbitrary", feature = "std"), derive(arbitrary::Arbitrary))]
pub enum Weekday {
  /// Monday.
  Mon = 0,
  /// Tuesday.
  Tue = 1,
  /// Wednesday.
  Wed = 2,
  /// Thursday.
  Thu = 3,
  /// Friday.
  Fri = 4,
  /// Saturday.
  Sat = 5,
  /// Sunday.
  Sun = 6,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Weekday;
  Self::Mon => "Mon";
  Self::Tue => "Tue";
  Self::Wed => "Wed";
  Self::Thu => "Thu";
  Self::Fri => "Fri";
  Self::Sat => "Sat";
  Self::Sun => "Sun";
}

impl Weekday {
  /// Reference weekdays in Monday-first order for calendar and iterator tests.
  #[cfg(test)]
  pub(crate) const MONDAY_FIRST: [Self; 7] = [Self::Mon, Self::Tue, Self::Wed, Self::Thu, Self::Fri, Self::Sat, Self::Sun];

  /// The full English spelling accepted by the calendar-name parser.
  pub(crate) const fn name(self) -> &'static str {
    match self {
      Self::Mon => "Monday",
      Self::Tue => "Tuesday",
      Self::Wed => "Wednesday",
      Self::Thu => "Thursday",
      Self::Fri => "Friday",
      Self::Sat => "Saturday",
      Self::Sun => "Sunday",
    }
  }

  /// Decode a zero-based weekday ordinal, as used by calendar masks and numeric conversions.
  pub(crate) const fn from_monday_index(ordinal: u32) -> Option<Self> {
    if ordinal < 7 {
      Some(Self::days_after_monday(ordinal))
    } else {
      None
    }
  }

  /// Weekday reached after any number of whole days starting on Monday.
  pub(crate) const fn days_after_monday(days: u32) -> Self {
    match days.rem_euclid(7) {
      0 => Self::Mon,
      1 => Self::Tue,
      2 => Self::Wed,
      3 => Self::Thu,
      4 => Self::Fri,
      5 => Self::Sat,
      _ => Self::Sun,
    }
  }

  /// The next day in the week.
  ///
  /// `w`:        | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// ----------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.succ()`: | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun` | `Mon`
  #[inline]
  #[must_use]
  pub const fn succ(self) -> Self {
    Self::days_after_monday(self.number_from_monday())
  }

  /// The previous day in the week.
  ///
  /// `w`:        | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// ----------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.pred()`: | `Sun` | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat`
  #[inline]
  #[must_use]
  pub const fn pred(self) -> Self {
    Self::days_after_monday(self.num_days_from_monday().saturating_add(6))
  }

  /// Returns a day-of-week number starting from Monday = 1. (ISO 8601 weekday number)
  ///
  /// `w`:                      | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// ------------------------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.number_from_monday()`: | 1     | 2     | 3     | 4     | 5     | 6     | 7
  #[inline]
  #[must_use]
  pub const fn number_from_monday(self) -> u32 {
    self.num_days_from_monday().saturating_add(1)
  }

  /// Returns a day-of-week number starting from Sunday = 1.
  ///
  /// `w`:                      | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// ------------------------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.number_from_sunday()`: | 2     | 3     | 4     | 5     | 6     | 7     | 1
  #[inline]
  #[must_use]
  pub const fn number_from_sunday(self) -> u32 {
    self.num_days_from_sunday().saturating_add(1)
  }

  /// Returns a day-of-week number starting from Monday = 0.
  ///
  /// `w`:                        | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// --------------------------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.num_days_from_monday()`: | 0     | 1     | 2     | 3     | 4     | 5     | 6
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Weekday;
  /// # fn main() -> impl std::process::Termination {
  /// // MTWRFSU is occasionally used as a single-letter abbreviation of the weekdays.
  /// // Use `num_days_from_monday` to index into the array.
  /// const MTWRFSU: [char; 7] = ['M', 'T', 'W', 'R', 'F', 'S', 'U'];
  ///
  /// let position = usize::try_from(Weekday::Thu.num_days_from_monday()).ok();
  /// let abbreviation = position.and_then(|index| MTWRFSU.get(index)).copied();
  /// strict_test_support::ensure_eq(
  ///   abbreviation,
  ///   Some('R'),
  ///   "Thursday's one-letter abbreviation",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn num_days_from_monday(self) -> u32 {
    match self {
      Self::Mon => 0,
      Self::Tue => 1,
      Self::Wed => 2,
      Self::Thu => 3,
      Self::Fri => 4,
      Self::Sat => 5,
      Self::Sun => 6,
    }
  }

  /// Returns a day-of-week number starting from Sunday = 0.
  ///
  /// `w`:                        | `Mon` | `Tue` | `Wed` | `Thu` | `Fri` | `Sat` | `Sun`
  /// --------------------------- | ----- | ----- | ----- | ----- | ----- | ----- | -----
  /// `w.num_days_from_sunday()`: | 1     | 2     | 3     | 4     | 5     | 6     | 0
  #[inline]
  #[must_use]
  pub const fn num_days_from_sunday(self) -> u32 {
    self.days_since(Self::Sun)
  }

  /// The number of days since the given day.
  ///
  /// # Examples
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Weekday::Mon;
  /// use chrono::Weekday::Sun;
  /// use chrono::Weekday::Tue;
  /// use chrono::Weekday::Wed;
  /// strict_test_support::ensure_eq(
  ///   [Mon.days_since(Mon), Sun.days_since(Tue), Wed.days_since(Sun)],
  ///   [0, 5, 3],
  ///   "day counts wrap around the end of a week",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn days_since(self, other: Self) -> u32 {
    let ordinal = self.num_days_from_monday();
    let start = other.num_days_from_monday();
    let distance = ordinal.abs_diff(start);
    if ordinal < start {
      7_u32.saturating_sub(distance)
    } else {
      distance
    }
  }
}

impl fmt::Display for Weekday {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.pad(match *self {
      Self::Mon => "Mon",
      Self::Tue => "Tue",
      Self::Wed => "Wed",
      Self::Thu => "Thu",
      Self::Fri => "Fri",
      Self::Sat => "Sat",
      Self::Sun => "Sun",
    })
  }
}

/// Any weekday can be represented as an integer from 0 to 6, which equals to
/// [`Weekday::num_days_from_monday`](#method.num_days_from_monday) in this implementation.
/// Do not heavily depend on this though; use explicit methods whenever possible.
impl TryFrom<u8> for Weekday {
  type Error = OutOfRange;

  fn try_from(ordinal: u8) -> Result<Self, Self::Error> {
    Self::from_monday_index(u32::from(ordinal)).ok_or_else(OutOfRange::new)
  }
}

/// Any weekday can be represented as an integer from 0 to 6, which equals to
/// [`Weekday::num_days_from_monday`](#method.num_days_from_monday) in this implementation.
/// Do not heavily depend on this though; use explicit methods whenever possible.
impl num_traits::FromPrimitive for Weekday {
  #[inline]
  fn from_i64(ordinal: i64) -> Option<Self> {
    Self::try_from(u8::try_from(ordinal).ok()?).ok()
  }

  #[inline]
  fn from_u64(ordinal: u64) -> Option<Self> {
    Self::try_from(u8::try_from(ordinal).ok()?).ok()
  }
}

/// An error resulting from reading `Weekday` value with `FromStr`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseWeekdayError;

#[cfg(any(feature = "std", feature = "core-error"))]
impl Error for ParseWeekdayError {}

impl fmt::Display for ParseWeekdayError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("short or long weekday names expected")
  }
}

impl fmt::Debug for ParseWeekdayError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("ParseWeekdayError { .. }")
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for ParseWeekdayError {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "ParseWeekdayError {{ .. }}");
  }
}

// the actual `FromStr` implementation is in the `format` module to leverage the existing code

/// Serde support for English weekday names.
#[cfg(feature = "serde")]
mod weekday_serde {
  use super::Weekday;

  crate::serde::calendar_text_serde!(Weekday, "Weekday", |reading| reading);
}

#[cfg(test)]
mod tests {
  use core::iter::successors;

  use num_traits::FromPrimitive as _;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::Weekday;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::ArchiveFailure;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::check_archives;

  /// Monday-first ordering of the seven civil weekdays.
  const WEEK: [Weekday; 7] = Weekday::MONDAY_FIRST;

  /// Base, comparison day, observed distance, and independent expected distance.
  type Distances = Vec<(Weekday, Weekday, u32, u32)>;

  #[test]
  fn test_days_since() -> Result<(), PredicateFailure<Distances>> {
    let mut distances = Vec::new();
    for base in WEEK {
      distances.push((base, Weekday::Mon, base.num_days_from_monday(), base.days_since(Weekday::Mon)));
      distances.push((base, Weekday::Sun, base.num_days_from_sunday(), base.days_since(Weekday::Sun)));
      let forward = successors(Some(base), |day| Some(day.succ())).zip([0, 6, 5, 4, 3, 2, 1]);
      let backward = successors(Some(base), |day| Some(day.pred())).zip(0..7);
      distances.extend(
        forward
          .chain(backward)
          .map(|(other, expected)| (base, other, base.days_since(other), expected)),
      );
    }
    ensure_that(distances, "weekday distances in both directions", |observed| {
      observed.iter().all(|&(_, _, actual, expected)| actual == expected)
    })
    .map(drop)
  }

  #[test]
  fn numeric_conversions_reject_out_of_range_ordinals() -> crate::ComparisonTest<[Option<Weekday>; 6]> {
    let actual = [
      Weekday::from_i64(0),
      Weekday::from_u64(6),
      Weekday::from_i64(-1),
      Weekday::from_u64(7),
      Weekday::from_i64(i64::MIN),
      Weekday::from_u64(0x1_0000_0000),
    ];
    ensure_eq(
      actual,
      [Some(Weekday::Mon), Some(Weekday::Sun), None, None, None, None],
      "Monday-based weekday ordinal",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_formatting_alignment() -> crate::ComparisonTest<[String; 3], [&'static str; 3]> {
    let actual = [
      format!("{:x>7}", Weekday::Mon),
      format!("{:^7}", Weekday::Mon),
      format!("{:Z<7}", Weekday::Mon),
    ];
    ensure_eq(actual, ["xxxxMon", "  Mon  ", "MonZZZZ"], "weekday fill and alignment")
      .map(drop)
      .map_err(Box::new)
  }

  /// JSON spelling and alternate-name parsing for `Weekday`.
  #[cfg(feature = "serde")]
  mod serde_tests {
    use super::WEEK;
    use super::Weekday;
    use crate::serde::CalendarDecodingFailure;
    use crate::serde::CalendarEncodingFailure;
    use crate::serde::check_calendar_encoding;
    use crate::serde::check_calendar_name_aliases;

    #[test]
    fn test_serde_serialize() -> Result<(), CalendarEncodingFailure<Weekday>> {
      check_calendar_encoding(WEEK.into_iter().zip([
        r#""Mon""#, r#""Tue""#, r#""Wed""#, r#""Thu""#, r#""Fri""#, r#""Sat""#, r#""Sun""#,
      ]))
      .map(drop)
    }

    #[test]
    fn test_serde_deserialize() -> Result<(), CalendarDecodingFailure<Weekday>> {
      use Weekday::*;

      check_calendar_name_aliases(
        &[
          (Mon, &[r#""mon""#, r#""MONDAY""#, r#""MonDay""#, r#""mOn""#]),
          (Tue, &[r#""tue""#, r#""tuesday""#]),
          (Wed, &[r#""wed""#, r#""wednesday""#]),
          (Thu, &[r#""thu""#, r#""thursday""#]),
          (Fri, &[r#""fri""#, r#""friday""#]),
          (Sat, &[r#""sat""#, r#""saturday""#]),
          (Sun, &[r#""sun""#, r#""sunday""#]),
        ],
        [r#""not a weekday""#, r#""monDAYs""#, r#""mond""#, r#""thur""#, r#""thurs""#],
        "mon",
      )
      .map(drop)
    }
  }
  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn test_rkyv_validation() -> Result<(), ArchiveFailure<Weekday, 1>> {
    check_archives([Weekday::Mon], PartialEq::eq).map(drop)
  }
}
