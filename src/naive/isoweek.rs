// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! ISO 8601 week.

use core::fmt;

use super::internals::YearFlags;

crate::ordered_archive! {
/// ISO 8601 week.
///
/// This type, combined with [`Weekday`](../enum.Weekday.html),
/// constitutes the ISO 8601 [week date](./struct.NaiveDate.html#week-date).
/// One can retrieve this type from the existing [`Datelike`](../trait.Datelike.html) types
/// via the [`Datelike::iso_week`](../trait.Datelike.html#tymethod.iso_week) method.
#[derive(PartialEq, Eq, PartialOrd, Ord, Copy, Clone, Hash)]
pub struct IsoWeek {
  /// Packed ISO year, week number, and Gregorian year flags.
  // Note that this allows for larger year range than `NaiveDate`.
  // This is crucial because we have an edge case for the first and last week supported,
  // which year number might not match the calendar year number.
  ywf: i32, // (year << 10) | (week << 4) | flag
}
}

impl IsoWeek {
  /// Returns the corresponding `IsoWeek` from the year and the `Of` internal value.
  // Internal use only. We don't expose the public constructor for `IsoWeek` for now
  // because the year range for the week date and the calendar date do not match, and
  // it is confusing to have a date that is out of range in one and not in another.
  // Currently we sidestep this issue by making `IsoWeek` fully dependent of `Datelike`.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps ISO year-boundary classification alongside the packed ISO week representation"
  )]
  pub(super) const fn from_yof(year: i32, ordinal: u32, year_flags: YearFlags) -> Self {
    // The packed calendar reserves enough headroom for both neighboring ISO years.
    let candidate = ordinal.saturating_add(year_flags.isoweek_delta()).div_euclid(7);
    let (iso_year, week, flags) = match candidate {
      0 => {
        let previous = year.saturating_sub(1);
        let previous_flags = YearFlags::from_year(previous);
        (previous, previous_flags.nisoweeks(), previous_flags)
      }
      number if number > year_flags.nisoweeks() => {
        let following = year.saturating_add(1);
        (following, 1, YearFlags::from_year(following))
      }
      number => (year, number, year_flags),
    };
    Self {
      ywf: (iso_year << 10) | ((week << 4) | flags.bits()).cast_signed(),
    }
  }

  #[must_use]
  /// Returns the year number for this ISO week.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  ///
  /// let year = NaiveDate::from_isoywd_opt(2015, 1, Weekday::Mon).map(|date| date.iso_week().year());
  /// strict_test_support::ensure_eq(year, Some(2015), "ISO week year").map(drop)
  /// # }
  /// ```
  ///
  /// This year number might not match the calendar year number.
  /// Continuing the example...
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, Datelike, Weekday};
  /// # let date = NaiveDate::from_isoywd_opt(2015, 1, Weekday::Mon);
  /// strict_test_support::ensure_eq(
  ///   (date.map(|day| day.year()), date),
  ///   (Some(2014), NaiveDate::from_ymd_opt(2014, 12, 29)),
  ///   "the first week of 2015 begins in the previous calendar year",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn year(self) -> i32 {
    self.ywf >> 10
  }

  #[must_use]
  /// Returns the ISO week number starting from 1.
  ///
  /// The return value ranges from 1 to 53. (The last week of year differs by years.)
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  ///
  /// let week = NaiveDate::from_isoywd_opt(2015, 15, Weekday::Mon).map(|date| {
  ///   let iso = date.iso_week();
  ///   (iso.week(), iso.week0())
  /// });
  /// strict_test_support::ensure_eq(week, Some((15, 14)), "ISO week in both numbering systems")
  ///   .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn week(self) -> u32 {
    (self.ywf.cast_unsigned() >> 4) & 0x3f
  }

  #[must_use]
  /// Returns the ISO week number starting from 0.
  ///
  /// The return value ranges from 0 to 52. (The last week of year differs by years.)
  ///
  /// See [`Self::week`] for the same week expressed in both numbering systems.
  #[inline]
  pub const fn week0(self) -> u32 {
    self.week().saturating_sub(1)
  }
}

/// The `Debug` output of the ISO week `w` is the same as
/// [`d.format_with_pattern("%G-W%V")`](../format/strftime/index.html)
/// where `d` is any `NaiveDate` value in that week.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::Datelike;
/// use chrono::NaiveDate;
///
/// let text = [(2015, 9, 5), (0, 1, 3), (9999, 12, 31)].map(|(year, month, day)| {
///   NaiveDate::from_ymd_opt(year, month, day).map(|date| format!("{:?}", date.iso_week()))
/// });
/// strict_test_support::ensure_eq(
///   text,
///   ["2015-W36", "0000-W01", "9999-W52"].map(|expected| Some(expected.to_owned())),
///   "four-digit ISO week years",
/// )
/// .map(drop)
/// # }
/// ```
///
/// ISO 8601 requires an explicit sign for years before 1 BCE or after 9999 CE.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::{NaiveDate, Datelike};
/// let text = [(0, 1, 2), (10_000, 12, 31)].map(|(year, month, day)| {
///   NaiveDate::from_ymd_opt(year, month, day).map(|date| format!("{:?}", date.iso_week()))
/// });
/// strict_test_support::ensure_eq(
///   text,
///   ["-0001-W52", "+10000-W52"].map(|expected| Some(expected.to_owned())),
///   "ISO week years outside the four-digit range carry a sign",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Debug for IsoWeek {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}-W{:02}", super::IsoYear(self.year()), self.week())
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for IsoWeek {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "{}-W{:02}", super::IsoYear(self.year()), self.week());
  }
}

#[cfg(test)]
mod tests {
  use crate::Datelike as _;
  use crate::format::DisplayReading;
  use crate::naive::date::MAX_YEAR;
  use crate::naive::date::MIN_YEAR;
  use crate::naive::date::NaiveDate;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::ArchiveFailure;
  #[cfg(feature = "rkyv-validation")]
  use crate::rkyv::check_archives;

  /// ISO week at a calendar limit and the independent public spelling.
  type WeekLimit = (super::IsoWeek, i32, &'static str, Vec<DisplayReading>);

  #[test]
  fn test_iso_week_extremes() -> Result<(), strict_test_support::PredicateFailure<[WeekLimit; 2]>> {
    let limits = [
      (NaiveDate::MIN, MIN_YEAR, "-262143-W01"),
      (NaiveDate::MAX, MAX_YEAR.saturating_add(1), "+262143-W01"),
    ]
    .map(|(calendar, year, expected)| {
      let iso = calendar.iso_week();
      #[cfg(feature = "alloc")]
      let text = vec![
        DisplayReading::record(&format_args!("{iso:?}")),
        DisplayReading::record(&calendar.format_with_pattern("%G-W%V")),
      ];
      #[cfg(not(feature = "alloc"))]
      let text = vec![DisplayReading::record(&format_args!("{iso:?}"))];
      (iso, year, expected, text)
    });
    strict_test_support::ensure_that(
      limits,
      "ISO year, one- and zero-based weeks and text agree at the calendar limits",
      |samples| {
        samples.iter().all(|&(week, year, expected, ref forms)| {
          week.year() == year && (week.week(), week.week0()) == (1, 0) && forms.iter().all(|form| form.matches(expected))
        })
      },
    )
    .map(drop)
  }

  /// The ISO week readings on both sides of a Gregorian year boundary.
  type YearBoundaryWeeks = Option<(super::IsoWeek, super::IsoWeek)>;

  #[test]
  fn iso_week_equality_and_order_span_the_calendar_year() -> crate::PredicateTest<[YearBoundaryWeeks; 2]> {
    let samples =
      [((2024, 12, 30), (2025, 1, 3)), ((2026, 12, 28), (2027, 1, 1))].map(|((year, month, day), (next_year, next_month, next_day))| {
        let monday = NaiveDate::from_ymd_opt(year, month, day)?.iso_week();
        let friday = NaiveDate::from_ymd_opt(next_year, next_month, next_day)?.iso_week();
        Some((monday, friday))
      });
    strict_test_support::ensure_that(
      samples,
      "Monday and Friday on opposite sides of New Year have an equal ISO week and ordering",
      |cases| {
        cases
          .iter()
          .all(|pair| pair.is_some_and(|(monday, friday)| monday == friday && monday.cmp(&friday).is_eq()))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn test_rkyv_validation() -> Result<(), ArchiveFailure<super::IsoWeek, 2>> {
    check_archives([NaiveDate::MIN.iso_week(), NaiveDate::MAX.iso_week()], PartialEq::eq).map(drop)
  }
}
