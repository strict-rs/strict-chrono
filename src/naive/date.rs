// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! ISO 8601 calendar date without timezone.
//!
//! The implementation is optimized for determining year, month, day and day of week.
//!
//! Format of `NaiveDate`:
//! `YYYY_YYYY_YYYY_YYYY_YYYO_OOOO_OOOO_LWWW`
//! `Y`: Year
//! `O`: Ordinal
//! `L`: leap year flag (1 = common year, 0 is leap year)
//! `W`: weekday before the first day of the year
//! `LWWW`: will also be referred to as the year flags (`F`)

#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
use core::borrow::Borrow;
use core::fmt;
use core::iter::FusedIterator;
use core::num::NonZeroI32;
use core::num::NonZeroU32;
use core::ops::Add;
use core::ops::Sub;
use core::str;

/// L10n locales.
#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
use pure_rust_locales::Locale;

use super::internals::Mdf;
use super::internals::YearFlags;
use crate::DateTime;
use crate::Datelike;
use crate::TimeDelta;
use crate::Weekday;
#[cfg(all(feature = "unstable-locales", feature = "alloc"))]
use crate::format::DelayedFormat;
use crate::format::ISO_DATE_FIELDS;
use crate::format::Item;
use crate::format::ParseError;
use crate::format::ParseResult;
use crate::format::Parsed;
use crate::format::StrftimeItems;
use crate::format::parse;
use crate::format::parse_and_remainder;
use crate::month::Months;
use crate::naive::Days;
use crate::naive::IsoWeek;
use crate::naive::NaiveDateTime;
use crate::naive::NaiveTime;
use crate::naive::NaiveWeek;
use crate::narrow_i32;
use crate::try_opt;
use crate::wide_i32;

#[cfg(test)]
mod tests;

crate::ordered_archive! {
/// ISO 8601 calendar date without timezone.
/// Allows for every [proleptic Gregorian date] from Jan 1, 262145 BCE to Dec 31, 262143 CE.
/// Also supports the conversion from ISO 8601 ordinal and week date.
///
/// # Calendar Date
///
/// The ISO 8601 **calendar date** follows the proleptic Gregorian calendar.
/// It is like a normal civil calendar but note some slight differences:
///
/// * Dates before the Gregorian calendar's inception in 1582 are defined via the extrapolation. Be
///   careful, as historical dates are often noted in the Julian calendar and others and the
///   transition to Gregorian may differ across countries (as late as early 20C).
///
///   (Some example: Both Shakespeare from Britain and Cervantes from Spain seemingly died
///   on the same calendar date---April 23, 1616---but in the different calendar.
///   Britain used the Julian calendar at that time, so Shakespeare's death is later.)
///
/// * ISO 8601 calendars have the year 0, which is 1 BCE (a year before 1 CE). If you need a typical
///   BCE/BC and CE/AD notation for year numbers, use the [`Datelike::year_ce`] method.
///
/// # Week Date
///
/// The ISO 8601 **week date** is a triple of year number, week number
/// and [day of the week](Weekday) with the following rules:
///
/// * A week consists of Monday through Sunday, and is always numbered within some year. The week
///   number ranges from 1 to 52 or 53 depending on the year.
///
/// * The week 1 of given year is defined as the first week containing January 4 of that year, or
///   equivalently, the first week containing four or more days in that year.
///
/// * The year number in the week date may *not* correspond to the actual Gregorian year. For
///   example, January 3, 2016 (Sunday) was on the last (53rd) week of 2015.
///
/// Chrono's date types default to the ISO 8601 [calendar date](#calendar-date), but
/// [`Datelike::iso_week`] and [`Datelike::weekday`] methods can be used to get the corresponding
/// week date.
///
/// # Ordinal Date
///
/// The ISO 8601 **ordinal date** is a pair of year number and day of the year ("ordinal").
/// The ordinal number ranges from 1 to 365 or 366 depending on the year.
/// The year number is the same as that of the [calendar date](#calendar-date).
///
/// This is currently the internal format of Chrono's date types.
///
/// [proleptic Gregorian date]: crate::NaiveDate#calendar-date
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Copy, Clone)]
pub struct NaiveDate {
  /// Packed year, ordinal and Gregorian year flags. A valid ordinal keeps the word nonzero.
  yof: NonZeroI32,
}
}

#[cfg(all(feature = "arbitrary", feature = "std"))]
impl arbitrary::Arbitrary<'_> for NaiveDate {
  fn arbitrary(u: &mut arbitrary::Unstructured<'_>) -> arbitrary::Result<Self> {
    let year = u.int_in_range(MIN_YEAR..=MAX_YEAR)?;
    let max_days = YearFlags::from_year(year).ndays();
    let ord = u.int_in_range(1..=max_days)?;
    Self::from_yo_opt(year, ord).ok_or(arbitrary::Error::IncorrectFormat)
  }
}

impl NaiveDate {
  /// Number of complete or partial weeks since the year's first occurrence of `origin`.
  pub(crate) const fn weeks_from(self, origin: Weekday) -> i32 {
    self
      .packed_ordinal()
      .cast_signed()
      .saturating_sub(self.calendar_weekday().days_since(origin).cast_signed())
      .saturating_add(6)
      .div_euclid(7)
  }

  /// Makes a new `NaiveDate` from year, ordinal and flags.
  /// Does not check whether the flags are correct for the provided year.
  const fn from_ordinal_and_flags(year: i32, ordinal: u32, flags: YearFlags) -> Option<Self> {
    if year < MIN_YEAR || year > MAX_YEAR {
      return None; // Out-of-range
    }
    if ordinal == 0 || ordinal > flags.ndays() {
      return None; // Invalid
    }
    Some(Self::pack_ordinal0(year, ordinal.saturating_sub(1), flags))
  }

  /// Pack a validated year and zero-based ordinal. The first day contributes a nonzero bit at
  /// position four.
  const fn pack_ordinal0(year: i32, ordinal0: u32, flags: YearFlags) -> Self {
    const FIRST_DAY: NonZeroU32 = NonZeroU32::MIN.saturating_add(15);
    let components = (year << 13).cast_unsigned() | (ordinal0 << 4) | flags.bits();
    Self {
      yof: FIRST_DAY.saturating_add(components).cast_signed(),
    }
  }

  /// Year, one-based ordinal, and year flags for a day counted from January 1 of year zero.
  const fn gregorian_parts(adjusted_day: i32) -> (i32, u32, YearFlags) {
    let cycles = adjusted_day.div_euclid(146_097);
    let (within_cycle, ordinal) = cycle_to_yo(adjusted_day.rem_euclid(146_097).cast_unsigned());
    let year = cycles.saturating_mul(400).saturating_add(within_cycle.cast_signed());
    (year, ordinal, YearFlags::from_year(year))
  }

  /// An i64 nanosecond count covers only years 1677 through 2262, so both its epoch day and its
  /// packed date always fit.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the bounded epoch-day conversion and packed Gregorian representation in the date module"
  )]
  pub(crate) const fn date_at_unix_nanos(timestamp: i64) -> Self {
    let signed_days = timestamp.div_euclid(NaiveTime::NANOS_PER_DAY);
    let [least, second, third, most, ..] = signed_days.to_le_bytes();
    let epoch_day = i32::from_le_bytes([least, second, third, most]);
    let (year, ordinal, flags) = Self::gregorian_parts(epoch_day.saturating_add(UNIX_EPOCH_DAY).saturating_add(365));
    Self::pack_ordinal0(year, ordinal.saturating_sub(1), flags)
  }

  /// Makes a new `NaiveDate` from year and packed month-day-flags.
  /// Does not check whether the flags are correct for the provided year.
  const fn from_mdf(year: i32, mdf: Mdf) -> Option<Self> {
    if year < MIN_YEAR || year > MAX_YEAR {
      return None; // Out-of-range
    }
    Self::from_yof((year << 13) | try_opt!(mdf.ordinal_and_flags()))
  }

  /// Makes a new `NaiveDate` from the [calendar date](#calendar-date)
  /// (year, month and day).
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The specified calendar day does not exist (for example 2023-04-31).
  /// - The value for `month` or `day` is invalid.
  /// - `year` is out of range for `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// let inputs = [
  ///   (2015, 3, 14),
  ///   (2015, 0, 14),
  ///   (2015, 2, 29),
  ///   (-4, 2, 29),
  ///   (400_000, 1, 1),
  ///   (-400_000, 1, 1),
  /// ];
  /// let dates = inputs.map(|(year, month, day)| NaiveDate::from_ymd_opt(year, month, day));
  /// strict_test_support::ensure_that(
  ///   dates,
  ///   "valid calendar dates include leap days in BCE years",
  ///   |[regular, month_zero, common_year, leap_year, too_late, too_early]| {
  ///     regular.is_some_and(|date| (date.year(), date.month(), date.day()) == (2015, 3, 14))
  ///       && leap_year.is_some_and(|date| (date.year(), date.month(), date.day()) == (-4, 2, 29))
  ///       && [month_zero, common_year, too_late, too_early].into_iter().all(Option::is_none)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn from_ymd_opt(year: i32, month: u32, day: u32) -> Option<Self> {
    let flags = YearFlags::from_year(year);

    if let Some(mdf) = Mdf::new(month, day, flags) {
      Self::from_mdf(year, mdf)
    } else {
      None
    }
  }

  /// Makes a new `NaiveDate` from the [ordinal date](#ordinal-date)
  /// (year and day of the year).
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The specified ordinal day does not exist (for example 2023-366).
  /// - The value for `ordinal` is invalid (for example: `0`, `400`).
  /// - `year` is out of range for `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let inputs = [
  ///   (2015, 100),
  ///   (2015, 0),
  ///   (2015, 365),
  ///   (2015, 366),
  ///   (-4, 366),
  ///   (400_000, 1),
  ///   (-400_000, 1),
  /// ];
  /// let dates = inputs.map(|(year, ordinal)| NaiveDate::from_yo_opt(year, ordinal));
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   [
  ///     NaiveDate::from_ymd_opt(2015, 4, 10),
  ///     None,
  ///     NaiveDate::from_ymd_opt(2015, 12, 31),
  ///     None,
  ///     NaiveDate::from_ymd_opt(-4, 12, 31),
  ///     None,
  ///     None,
  ///   ],
  ///   "ordinal dates have 366 days only in leap years",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn from_yo_opt(year: i32, ordinal: u32) -> Option<Self> {
    let flags = YearFlags::from_year(year);
    Self::from_ordinal_and_flags(year, ordinal, flags)
  }

  /// Makes a new `NaiveDate` from the [ISO week date](#week-date)
  /// (year, week number and day of the week).
  /// The resulting `NaiveDate` may have a different year from the input year.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The specified week does not exist in that year (for example 2023 week 53).
  /// - The value for `week` is invalid (for example: `0`, `60`).
  /// - If the resulting date is out of range for `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  ///
  /// let inputs = [
  ///   (2015, 0, Weekday::Sun),
  ///   (2015, 10, Weekday::Sun),
  ///   (2015, 30, Weekday::Mon),
  ///   (2015, 60, Weekday::Mon),
  ///   (400_000, 10, Weekday::Fri),
  ///   (-400_000, 10, Weekday::Sat),
  /// ];
  /// let dates = inputs.map(|(year, week, day)| NaiveDate::from_isoywd_opt(year, week, day));
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   [
  ///     None,
  ///     NaiveDate::from_ymd_opt(2015, 3, 8),
  ///     NaiveDate::from_ymd_opt(2015, 7, 20),
  ///     None,
  ///     None,
  ///     None,
  ///   ],
  ///   "ISO week dates validate the year and week number",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// The year number of ISO week date may differ from that of the calendar date.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, Weekday};
  /// //           Mo Tu We Th Fr Sa Su
  /// // 2014-W52  22 23 24 25 26 27 28    has 4+ days of new year,
  /// // 2015-W01  29 30 31  1  2  3  4 <- so this is the first week
  /// let first_turn = [(2014, 52, Weekday::Sun), (2014, 53, Weekday::Mon), (2015, 1, Weekday::Mon)];
  ///
  /// // 2015-W52  21 22 23 24 25 26 27    has 4+ days of old year,
  /// // 2015-W53  28 29 30 31  1  2  3 <- so this is the last week
  /// // 2016-W01   4  5  6  7  8  9 10
  /// let second_turn = [
  ///   (2015, 52, Weekday::Sun),
  ///   (2015, 53, Weekday::Sun),
  ///   (2015, 54, Weekday::Mon),
  ///   (2016, 1, Weekday::Mon),
  /// ];
  /// let dates = first_turn
  ///   .into_iter()
  ///   .chain(second_turn)
  ///   .map(|(year, week, day)| NaiveDate::from_isoywd_opt(year, week, day))
  ///   .collect::<Vec<_>>();
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   vec![
  ///     NaiveDate::from_ymd_opt(2014, 12, 28),
  ///     None,
  ///     NaiveDate::from_ymd_opt(2014, 12, 29),
  ///     NaiveDate::from_ymd_opt(2015, 12, 27),
  ///     NaiveDate::from_ymd_opt(2016, 1, 3),
  ///     None,
  ///     NaiveDate::from_ymd_opt(2016, 1, 4),
  ///   ],
  ///   "an ISO week can start or end in an adjacent calendar year",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes checked ISO week-date construction including dates that fall in an adjacent Gregorian year"
  )]
  pub const fn from_isoywd_opt(year: i32, week: u32, weekday: Weekday) -> Option<Self> {
    let flags = YearFlags::from_year(year);
    if week == 0 || week > flags.nisoweeks() {
      return None;
    }
    let week_ordinal = week.saturating_mul(7).saturating_add(weekday.num_days_from_monday());
    let delta = flags.isoweek_delta();
    // ISO week one can start in the preceding Gregorian year. A nonpositive ordinal
    // relative to January 1 is counted back from the preceding December 31.
    if week_ordinal <= delta {
      let previous = try_opt!(year.checked_sub(1));
      let previous_flags = YearFlags::from_year(previous);
      let ordinal = previous_flags.ndays().saturating_sub(delta.saturating_sub(week_ordinal));
      return Self::from_ordinal_and_flags(previous, ordinal, previous_flags);
    }
    let ordinal = week_ordinal.saturating_sub(delta);
    // The final ISO week can likewise extend into January of the next Gregorian year.
    if ordinal > flags.ndays() {
      let next = try_opt!(year.checked_add(1));
      return Self::from_ordinal_and_flags(next, ordinal.saturating_sub(flags.ndays()), YearFlags::from_year(next));
    }
    Self::from_ordinal_and_flags(year, ordinal, flags)
  }

  /// Makes a new `NaiveDate` from a day's number in the proleptic Gregorian calendar, with
  /// January 1, 1 being day 1.
  ///
  /// # Errors
  ///
  /// Returns `None` if the date is out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let days = [730_000, 1, 0, -1, 100_000_000, -100_000_000];
  /// strict_test_support::ensure_eq(
  ///   days.map(NaiveDate::from_num_days_from_ce_opt),
  ///   [
  ///     NaiveDate::from_ymd_opt(1999, 9, 3),
  ///     NaiveDate::from_ymd_opt(1, 1, 1),
  ///     NaiveDate::from_ymd_opt(0, 12, 31),
  ///     NaiveDate::from_ymd_opt(0, 12, 30),
  ///     None,
  ///     None,
  ///   ],
  ///   "day one is January 1 in year one",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn from_num_days_from_ce_opt(days: i32) -> Option<Self> {
    let adjusted = try_opt!(days.checked_add(365)); // Day zero of the cycle is January 1 of year zero.
    let (year, ordinal, flags) = Self::gregorian_parts(adjusted);
    Self::from_ordinal_and_flags(year, ordinal, flags)
  }

  /// Makes a new `NaiveDate` from a day's number in the proleptic Gregorian calendar, with
  /// January 1, 1970 being day 0.
  ///
  /// # Errors
  ///
  /// Returns `None` if the date is out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let days = [-719_162, 1, 0, -1, 13_036, 100_000_000, -100_000_000];
  /// strict_test_support::ensure_eq(
  ///   days.map(NaiveDate::from_epoch_days),
  ///   [
  ///     NaiveDate::from_ymd_opt(1, 1, 1),
  ///     NaiveDate::from_ymd_opt(1970, 1, 2),
  ///     NaiveDate::from_ymd_opt(1970, 1, 1),
  ///     NaiveDate::from_ymd_opt(1969, 12, 31),
  ///     NaiveDate::from_ymd_opt(2005, 9, 10),
  ///     None,
  ///     None,
  ///   ],
  ///   "day zero is the Unix epoch",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "provides checked calendar construction from signed Unix epoch days independently of timestamp conversion"
  )]
  pub const fn from_epoch_days(days: i32) -> Option<Self> {
    let ce_days = try_opt!(days.checked_add(UNIX_EPOCH_DAY));
    Self::from_num_days_from_ce_opt(ce_days)
  }

  /// Makes a new `NaiveDate` by counting the number of occurrences of a particular day-of-week
  /// since the beginning of the given month. For instance, if you want the 2nd Friday of March
  /// 2017, use `NaiveDate::from_weekday_of_month_opt(2017, 3, Weekday::Fri, 2)`.
  ///
  /// `n` is 1-indexed.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The specified day does not exist in that month (for example the 5th Monday of Apr. 2023).
  /// - The value for `month` or `n` is invalid.
  /// - `year` is out of range for `NaiveDate`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  /// strict_test_support::ensure_eq(
  ///   NaiveDate::from_weekday_of_month_opt(2017, 3, Weekday::Fri, 2),
  ///   NaiveDate::from_ymd_opt(2017, 3, 10),
  ///   "the second Friday in March 2017",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes checked calendar lookup by weekday occurrence for recurrence calculations"
  )]
  pub const fn from_weekday_of_month_opt(year: i32, month: u32, weekday: Weekday, occurrence: u8) -> Option<Self> {
    let week_start: u32 = match occurrence {
      1 => 1,
      2 => 8,
      3 => 15,
      4 => 22,
      5 => 29,
      _ => return None,
    };
    let first = try_opt!(Self::from_ymd_opt(year, month, 1)).calendar_weekday();
    Self::from_ymd_opt(year, month, week_start.saturating_add(weekday.days_since(first)))
  }

  /// Parses a string with the specified format string and returns a new `NaiveDate`.
  /// See the [`format::strftime` module](crate::format::strftime)
  /// on the supported escape sequences.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let expected = NaiveDate::from_ymd_opt(2015, 9, 5);
  /// let dates = [("2015-09-05", "%Y-%m-%d"), ("5sep2015", "%d%b%Y")]
  ///   .map(|(text, pattern)| NaiveDate::parse_from_str(text, pattern));
  /// strict_test_support::ensure_that(dates, "both forms parse to September 5", |results| {
  ///   results
  ///     .iter()
  ///     .all(|result| result.as_ref().is_ok_and(|date| Some(date) == expected.as_ref()))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Time and offset is ignored for the purpose of parsing.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  /// let parsed = NaiveDate::parse_from_str("2014-5-17T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z");
  /// strict_test_support::ensure_that(parsed, "time and offset do not change the date", |result| {
  ///   result
  ///     .as_ref()
  ///     .is_ok_and(|date| Some(*date) == NaiveDate::from_ymd_opt(2014, 5, 17))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Out-of-bound dates or insufficient fields are errors.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  /// let inputs = [("2015/9", "%Y/%m"), ("2015/9/31", "%Y/%m/%d")];
  /// let dates = inputs.map(|(text, pattern)| NaiveDate::parse_from_str(text, pattern));
  /// strict_test_support::ensure_that(dates, "missing or invalid day", |results| {
  ///   results.iter().all(Result::is_err)
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// All parsed fields should be consistent to each other, otherwise it's an error.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  /// let parsed = NaiveDate::parse_from_str("Sat, 09 Aug 2013", "%a, %d %b %Y");
  /// strict_test_support::ensure_that(parsed, "August 9, 2013 was a Friday", Result::is_err).map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the input does not match the entire format or its fields do not
  /// determine a valid date.
  #[allow(
    clippy::single_call_fn,
    reason = "exposes whole-input parsing for a calendar date with field consistency and the user-selected format"
  )]
  pub fn parse_from_str(input: &str, fmt: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_naive_date()
  }

  /// Parses a string from a user-specified format into a new `NaiveDate` value, and a slice with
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
  /// # use chrono::{NaiveDate};
  /// let reading = NaiveDate::parse_and_remainder("2015-02-18 trailing text", "%Y-%m-%d");
  /// strict_test_support::ensure_that(reading, "the suffix is returned unconsumed", |result| {
  ///   result.as_ref().is_ok_and(|(date, remainder)| {
  ///     Some(*date) == NaiveDate::from_ymd_opt(2015, 2, 18) && *remainder == " trailing text"
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns a parse error if the matched prefix is malformed or its fields do not determine a
  /// valid date.
  pub fn parse_and_remainder<'a>(input: &'a str, fmt: &str) -> ParseResult<(Self, &'a str)> {
    let mut parsed = Parsed::new();
    let remainder = parse_and_remainder(&mut parsed, input, StrftimeItems::new(fmt))?;
    parsed.resolve_naive_date().map(|calendar_day| (calendar_day, remainder))
  }

  /// Add a duration in [`Months`] to the date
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
  /// # use chrono::{NaiveDate, Months};
  /// let february = NaiveDate::from_ymd_opt(2022, 2, 20);
  /// let july_end = NaiveDate::from_ymd_opt(2022, 7, 31);
  /// let advanced = [
  ///   february.and_then(|date| date.checked_add_months(Months::new(6))),
  ///   july_end.and_then(|date| date.checked_add_months(Months::new(2))),
  /// ];
  /// strict_test_support::ensure_eq(
  ///   advanced,
  ///   [NaiveDate::from_ymd_opt(2022, 8, 20), NaiveDate::from_ymd_opt(2022, 9, 30)],
  ///   "moving to a shorter month clamps to its last day",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_add_months(self, months: Months) -> Option<Self> {
    self.shift_months(months, false)
  }

  /// Subtract a duration in [`Months`] from the date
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
  /// # use chrono::{NaiveDate, Months};
  /// let regular =
  ///   NaiveDate::from_ymd_opt(2022, 2, 20).and_then(|date| date.checked_sub_months(Months::new(6)));
  /// let out_of_range = NaiveDate::from_ymd_opt(2014, 1, 1)
  ///   .map(|date| date.checked_sub_months(Months::new(2_147_483_648)));
  /// strict_test_support::ensure_eq(
  ///   (regular, out_of_range),
  ///   (NaiveDate::from_ymd_opt(2021, 8, 20), Some(None)),
  ///   "subtract months across the year boundary and report range failures",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_sub_months(self, months: Months) -> Option<Self> {
    self.shift_months(months, true)
  }

  /// Shift by a calendar month count, preserving the buffered endpoint for a zero shift.
  ///
  /// Convert the destination month back with Euclidean division so negative years keep
  /// a one-based month. Clamp the original day to the destination month's length before
  /// constructing the new date.
  const fn shift_months(self, months: Months, backwards: bool) -> Option<Self> {
    if months.0 == 0 {
      return Some(self);
    }
    // Even the reserved years fit in an i32 when counted in months.
    let fields = self.mdf();
    let index = self
      .packed_year()
      .saturating_mul(12)
      .saturating_add(fields.month().cast_signed().saturating_sub(1));
    let destination = try_opt!(if backwards {
      index.checked_sub_unsigned(months.0)
    } else {
      index.checked_add_unsigned(months.0)
    });
    let year = destination.div_euclid(12);
    let month = destination.rem_euclid(12).cast_unsigned().saturating_add(1);
    let last_day = u32::from_le_bytes([try_opt!(Self::month_length(year, month)), 0, 0, 0]);
    let original = fields.day();
    let day = if original > last_day { last_day } else { original };
    Self::from_ymd_opt(year, month, day)
  }

  /// Number of days in a month of a representable Gregorian year.
  pub(crate) const fn month_length(year: i32, month: u32) -> Option<u8> {
    if year < MIN_YEAR || year > MAX_YEAR {
      return None;
    }
    match month {
      2 => Some(if YearFlags::from_year(year).ndays() == 366 {
        29
      } else {
        28
      }),
      4 | 6 | 9 | 11 => Some(30),
      1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
      _ => None,
    }
  }

  /// Add a duration in [`Days`] to the date
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, Days};
  /// let february = NaiveDate::from_ymd_opt(2022, 2, 20);
  /// let july_end = NaiveDate::from_ymd_opt(2022, 7, 31);
  /// let advanced = (
  ///   february.and_then(|date| date.checked_add_days(Days::new(9))),
  ///   july_end.and_then(|date| date.checked_add_days(Days::new(2))),
  ///   july_end.map(|date| date.checked_add_days(Days::new(1_000_000_000_000))),
  /// );
  /// strict_test_support::ensure_eq(
  ///   advanced,
  ///   (
  ///     NaiveDate::from_ymd_opt(2022, 3, 1),
  ///     NaiveDate::from_ymd_opt(2022, 8, 2),
  ///     Some(None),
  ///   ),
  ///   "adding days crosses month boundaries within the calendar's range",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_add_days(self, days: Days) -> Option<Self> {
    self.add_days(try_opt!(days.to_i32()))
  }

  /// Subtract a duration in [`Days`] from the date
  ///
  /// # Errors
  ///
  /// Returns `None` if the resulting date would be out of range.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, Days};
  /// let original = NaiveDate::from_ymd_opt(2022, 2, 20);
  /// let regular = original.and_then(|date| date.checked_sub_days(Days::new(6)));
  /// let too_early = original.map(|date| date.checked_sub_days(Days::new(1_000_000_000_000)));
  /// strict_test_support::ensure_eq(
  ///   (regular, too_early),
  ///   (NaiveDate::from_ymd_opt(2022, 2, 14), Some(None)),
  ///   "subtract days and report range failures",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_sub_days(self, days: Days) -> Option<Self> {
    self.add_days(try_opt!(days.to_i32()).saturating_neg())
  }

  /// Add a duration of `i32` days to the date.
  pub(crate) const fn add_days(self, days: i32) -> Option<Self> {
    // Fast path if the result is within the same year.
    // Also `DateTime::checked_(add|sub)_days` relies on this path, because if the value remains
    // within the year it doesn't do a check if the year is in range.
    // This way `DateTime:checked_(add|sub)_days(Days::new(0))` can be a no-op on dates were the
    // local datetime is beyond `NaiveDate::{MIN, MAX}.
    if let Some(ordinal) = ((self.yof() & ORDINAL_MASK) >> 4).checked_add(days)
      && ordinal > 0
      && ordinal <= self.year_flags().ndays().cast_signed()
    {
      let year_and_flags = self.yof() & !ORDINAL_MASK;
      return Self::from_yof(year_and_flags | (ordinal << 4));
    }
    Self::from_num_days_from_ce_opt(try_opt!(self.common_era_day().checked_add(days)))
  }

  /// Makes a new `NaiveDateTime` from the current date and given `NaiveTime`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::NaiveTime;
  ///
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let time = NaiveTime::from_hms_milli_opt(12, 34, 56, 789);
  ///
  /// let combined = date.zip(time).map(|(date, time)| date.and_time(time));
  /// strict_test_support::ensure_that(combined, "the datetime preserves both inputs", |result| {
  ///   result.is_some_and(|instant| Some((instant.date(), instant.time())) == date.zip(time))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn and_time(self, time: NaiveTime) -> NaiveDateTime {
    NaiveDateTime::new(self, time)
  }

  /// Makes a new `NaiveDateTime` from the current date, hour, minute and second.
  ///
  /// No [leap second](./struct.NaiveTime.html#leap-second-handling) is allowed here;
  /// use `NaiveDate::and_hms_*_opt` methods with a subsecond parameter instead.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute and/or second.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// let inputs = [(12, 34, 56), (12, 34, 60), (12, 60, 56), (24, 34, 56)];
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let readings = date.map(|day| inputs.map(|(h, m, s)| day.and_hms_opt(h, m, s)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "hour, minute, and second range checks",
  ///   |results| {
  ///     results.as_ref().is_some_and(|[regular, second, minute, hour]| {
  ///       regular.is_some_and(|instant| {
  ///         (instant.hour(), instant.minute(), instant.second()) == (12, 34, 56)
  ///           && Some(instant.date()) == date
  ///       }) && [second, minute, hour].into_iter().all(Option::is_none)
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn and_hms_opt(self, hour: u32, min: u32, sec: u32) -> Option<NaiveDateTime> {
    let time = try_opt!(NaiveTime::from_hms_opt(hour, min, sec));
    Some(self.and_time(time))
  }

  /// Makes a new `NaiveDateTime` from the current date, hour, minute, second and millisecond.
  ///
  /// The millisecond part is allowed to exceed 1,000 in order to represent a [leap second](
  /// ./struct.NaiveTime.html#leap-second-handling), but only when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or millisecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (12, 34, 56, 789),
  ///   (12, 34, 59, 1_789),
  ///   (12, 34, 59, 2_789),
  ///   (12, 34, 60, 789),
  ///   (12, 60, 56, 789),
  ///   (24, 34, 56, 789),
  /// ];
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let readings =
  ///   date.map(|day| inputs.map(|(h, m, s, millis)| day.and_hms_milli_opt(h, m, s, millis)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "millisecond fields include leap seconds",
  ///   |results| {
  ///     results
  ///       .as_ref()
  ///       .is_some_and(|[regular, leap, too_large, second, minute, hour]| {
  ///         regular.is_some_and(|instant| instant.nanosecond() == 789_000_000)
  ///           && leap.is_some_and(|instant| instant.nanosecond() == 1_789_000_000)
  ///           && [too_large, second, minute, hour].into_iter().all(Option::is_none)
  ///       })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn and_hms_milli_opt(self, hour: u32, min: u32, sec: u32, milli: u32) -> Option<NaiveDateTime> {
    let time = try_opt!(NaiveTime::from_hms_milli_opt(hour, min, sec, milli));
    Some(self.and_time(time))
  }

  /// Makes a new `NaiveDateTime` from the current date, hour, minute, second and microsecond.
  ///
  /// The microsecond part is allowed to exceed 1,000,000 in order to represent a [leap second](
  /// ./struct.NaiveTime.html#leap-second-handling), but only when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or microsecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (12, 34, 56, 789_012),
  ///   (12, 34, 59, 1_789_012),
  ///   (12, 34, 59, 2_789_012),
  ///   (12, 34, 60, 789_012),
  ///   (12, 60, 56, 789_012),
  ///   (24, 34, 56, 789_012),
  /// ];
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let readings =
  ///   date.map(|day| inputs.map(|(h, m, s, micros)| day.and_hms_micro_opt(h, m, s, micros)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "microsecond fields include leap seconds",
  ///   |results| {
  ///     results
  ///       .as_ref()
  ///       .is_some_and(|[regular, leap, too_large, second, minute, hour]| {
  ///         regular.is_some_and(|instant| instant.nanosecond() == 789_012_000)
  ///           && leap.is_some_and(|instant| instant.nanosecond() == 1_789_012_000)
  ///           && [too_large, second, minute, hour].into_iter().all(Option::is_none)
  ///       })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn and_hms_micro_opt(self, hour: u32, min: u32, sec: u32, micro: u32) -> Option<NaiveDateTime> {
    let time = try_opt!(NaiveTime::from_hms_micro_opt(hour, min, sec, micro));
    Some(self.and_time(time))
  }

  /// Makes a new `NaiveDateTime` from the current date, hour, minute, second and nanosecond.
  ///
  /// The nanosecond part is allowed to exceed 1,000,000,000 in order to represent a [leap second](
  /// ./struct.NaiveTime.html#leap-second-handling), but only when `sec == 59`.
  ///
  /// # Errors
  ///
  /// Returns `None` on invalid hour, minute, second and/or nanosecond.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::Timelike;
  ///
  /// let inputs = [
  ///   (12, 34, 56, 789_012_345),
  ///   (12, 34, 59, 1_789_012_345),
  ///   (12, 34, 59, 2_789_012_345),
  ///   (12, 34, 60, 789_012_345),
  ///   (12, 60, 56, 789_012_345),
  ///   (24, 34, 56, 789_012_345),
  /// ];
  /// let date = NaiveDate::from_ymd_opt(2015, 6, 3);
  /// let readings =
  ///   date.map(|day| inputs.map(|(h, m, s, nanos)| day.and_hms_nano_opt(h, m, s, nanos)));
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "nanosecond fields include leap seconds",
  ///   |results| {
  ///     results
  ///       .as_ref()
  ///       .is_some_and(|[regular, leap, too_large, second, minute, hour]| {
  ///         regular.is_some_and(|instant| instant.nanosecond() == 789_012_345)
  ///           && leap.is_some_and(|instant| instant.nanosecond() == 1_789_012_345)
  ///           && [too_large, second, minute, hour].into_iter().all(Option::is_none)
  ///       })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn and_hms_nano_opt(self, hour: u32, min: u32, sec: u32, nano: u32) -> Option<NaiveDateTime> {
    let time = try_opt!(NaiveTime::from_hms_nano_opt(hour, min, sec, nano));
    Some(self.and_time(time))
  }

  /// Returns the packed month-day-flags.
  #[inline]
  const fn mdf(self) -> Mdf {
    Mdf::from_ordinal(self.packed_ordinal(), self.year_flags())
  }

  /// Makes a new `NaiveDate` with the packed month-day-flags changed.
  ///
  /// Returns `None` when the resulting `NaiveDate` would be invalid.
  #[inline]
  const fn with_mdf(self, mdf: Mdf) -> Option<Self> {
    if self.year_flags().0 != mdf.year_flags().0 {
      return None;
    }
    let ordinal = try_opt!(mdf.ordinal());
    Some(Self::pack_ordinal0(
      self.packed_year(),
      ordinal.saturating_sub(1),
      self.year_flags(),
    ))
  }

  /// Makes a new `NaiveDate` for the next calendar date.
  ///
  /// # Errors
  ///
  /// Returns `None` when `self` is the last representable date.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let next = NaiveDate::from_ymd_opt(2015, 6, 3).and_then(NaiveDate::succ_opt);
  /// strict_test_support::ensure_eq(
  ///   (next, NaiveDate::MAX.succ_opt()),
  ///   (NaiveDate::from_ymd_opt(2015, 6, 4), None),
  ///   "the last representable day has no successor",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the direct next-calendar-day operation and checks the upper representable boundary"
  )]
  pub const fn succ_opt(self) -> Option<Self> {
    let new_ol = (self.yof() & OL_MASK).saturating_add(1 << 4);
    if new_ol <= MAX_OL {
      Self::from_yof(self.yof() & !OL_MASK | new_ol)
    } else {
      Self::from_yo_opt(self.packed_year().saturating_add(1), 1)
    }
  }

  /// Makes a new `NaiveDate` for the previous calendar date.
  ///
  /// # Errors
  ///
  /// Returns `None` when `self` is the first representable date.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let previous = NaiveDate::from_ymd_opt(2015, 6, 3).and_then(NaiveDate::pred_opt);
  /// strict_test_support::ensure_eq(
  ///   (previous, NaiveDate::MIN.pred_opt()),
  ///   (NaiveDate::from_ymd_opt(2015, 6, 2), None),
  ///   "the first representable day has no predecessor",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  #[must_use]
  pub const fn pred_opt(self) -> Option<Self> {
    let new_shifted_ordinal = (self.yof() & ORDINAL_MASK).saturating_sub(1 << 4);
    if new_shifted_ordinal > 0 {
      Self::from_yof(self.yof() & !ORDINAL_MASK | new_shifted_ordinal)
    } else {
      Self::from_ymd_opt(self.packed_year().saturating_sub(1), 12, 31)
    }
  }

  /// Adds the number of whole days in the given `TimeDelta` to the current date.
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
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 5);
  /// let shifted = [40, -40, 1_000_000_000, -1_000_000_000].map(|days| {
  ///   date
  ///     .zip(TimeDelta::try_days(days))
  ///     .map(|(start, delta)| start.checked_add_signed(delta))
  /// });
  /// let past_end = TimeDelta::try_days(1).map(|day| NaiveDate::MAX.checked_add_signed(day));
  /// strict_test_support::ensure_eq(
  ///   (shifted, past_end),
  ///   (
  ///     [
  ///       Some(NaiveDate::from_ymd_opt(2015, 10, 15)),
  ///       Some(NaiveDate::from_ymd_opt(2015, 7, 27)),
  ///       Some(None),
  ///       Some(None),
  ///     ],
  ///     Some(None),
  ///   ),
  ///   "addition accepts signed durations and checks the calendar bounds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_add_signed(self, rhs: TimeDelta) -> Option<Self> {
    self.add_days(try_opt!(narrow_i32(rhs.num_days())))
  }

  /// Subtracts the number of whole days in the given `TimeDelta` from the current date.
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
  /// let date = NaiveDate::from_ymd_opt(2015, 9, 5);
  /// let shifted = [40, -40, 1_000_000_000, -1_000_000_000].map(|days| {
  ///   date
  ///     .zip(TimeDelta::try_days(days))
  ///     .map(|(start, delta)| start.checked_sub_signed(delta))
  /// });
  /// let before_start = TimeDelta::try_days(1).map(|day| NaiveDate::MIN.checked_sub_signed(day));
  /// strict_test_support::ensure_eq(
  ///   (shifted, before_start),
  ///   (
  ///     [
  ///       Some(NaiveDate::from_ymd_opt(2015, 7, 27)),
  ///       Some(NaiveDate::from_ymd_opt(2015, 10, 15)),
  ///       Some(None),
  ///       Some(None),
  ///     ],
  ///     Some(None),
  ///   ),
  ///   "subtraction accepts signed durations and checks the calendar bounds",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_sub_signed(self, rhs: TimeDelta) -> Option<Self> {
    self.add_days(try_opt!(narrow_i32(rhs.num_days().saturating_neg())))
  }

  /// Subtracts another `NaiveDate` from the current date.
  /// Returns a `TimeDelta` of integral numbers.
  ///
  /// This does not overflow or underflow at all,
  /// as all possible output fits in the range of `TimeDelta`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::TimeDelta;
  ///
  /// let anchor = NaiveDate::from_ymd_opt(2014, 1, 1);
  /// let inputs = [
  ///   (2014, 1, 1),
  ///   (2013, 12, 31),
  ///   (2014, 1, 2),
  ///   (2013, 9, 23),
  ///   (2013, 1, 1),
  ///   (2010, 1, 1),
  ///   (1614, 1, 1),
  /// ];
  /// let spans = inputs.map(|(year, month, day)| {
  ///   anchor
  ///     .zip(NaiveDate::from_ymd_opt(year, month, day))
  ///     .map(|(end, start)| end.signed_duration_since(start))
  /// });
  /// strict_test_support::ensure_eq(
  ///   spans,
  ///   [0, 1, -1, 100, 365, 1_461, 146_097].map(TimeDelta::try_days),
  ///   "signed spans in whole days include Gregorian leap days",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn signed_duration_since(self, rhs: Self) -> TimeDelta {
    TimeDelta::from_calendar_parts(self.days_since(rhs), 0, 0)
  }

  /// The entire supported civil range, including the offset buffer, spans fewer than `i32::MAX`
  /// days.
  pub(super) const fn days_since(self, earlier: Self) -> i32 {
    self.common_era_day().saturating_sub(earlier.common_era_day())
  }

  #[must_use]
  /// Returns the absolute difference between two `NaiveDate`s measured as the number of days.
  ///
  /// This is always an integer, non-negative number, similar to `abs_diff` in `std`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{Days, NaiveDate};
  /// let readings = ["2020-01-01", "2020-01-31"].map(str::parse::<NaiveDate>);
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "absolute difference is symmetric",
  ///   |[start, end]| {
  ///     start.as_ref().is_ok_and(|first| {
  ///       end
  ///         .as_ref()
  ///         .is_ok_and(|last| [last.abs_diff(*first), first.abs_diff(*last)] == [Days::new(30); 2])
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn abs_diff(self, rhs: Self) -> Days {
    Days::new(wide_i32(self.common_era_day()).abs_diff(wide_i32(rhs.common_era_day())))
  }

  /// Returns the number of whole years from the given `base` until `self`.
  ///
  /// # Errors
  ///
  /// Returns `None` if `base > self`.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  /// let base = NaiveDate::from_ymd_opt(2025, 1, 1);
  /// let date = NaiveDate::from_ymd_opt(2030, 1, 1);
  /// let elapsed = base
  ///   .zip(date)
  ///   .map(|(start, end)| [end.years_since(start), start.years_since(end)]);
  /// strict_test_support::ensure_eq(elapsed, Some([Some(5), None]), "whole years since the base")
  ///   .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn years_since(self, base: Self) -> Option<u32> {
    let mut years = self.packed_year().saturating_sub(base.packed_year());
    if self.mdf().month_and_day() < base.mdf().month_and_day() {
      years = years.saturating_sub(1);
    }

    if years >= 0 { Some(years.cast_unsigned()) } else { None }
  }

  #[cfg(feature = "alloc")]
  naive_formatters!(
    self,
    Some(self),
    None,
    "Formats the date with the specified formatting items.",
    "Formats the date with the specified format string.\n\n`%Y-%m-%d` renders a numeric calendar date such as `2015-09-05`. Use `%A, %-d \
     %B, %C%y` for a written date such as `Saturday, 5 September, 2015`."
  );

  /// Formats the date with the specified formatting items and locale.
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  #[inline]
  #[must_use]
  pub const fn format_localized_with_items<'a, I, B>(self, items: I, locale: Locale) -> DelayedFormat<I>
  where
    I: Iterator<Item = B> + Clone,
    B: Borrow<Item<'a>>,
  {
    DelayedFormat::new_with_locale(Some(self), None, items, locale)
  }

  /// Formats the date with the specified format string and locale.
  ///
  /// See the [`crate::format::strftime`] module on the supported escape
  /// sequences.
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  #[inline]
  #[must_use]
  pub const fn format_localized(self, fmt: &str, locale: Locale) -> DelayedFormat<StrftimeItems<'_>> {
    self.format_localized_with_items(StrftimeItems::new_with_locale(fmt, locale), locale)
  }

  #[must_use]
  /// Iterate by days from this date up to, but excluding, [`NaiveDate::MAX`].
  /// Use `take(n).rev()` to visit the first `n` days in reverse order.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  ///
  /// let expected = [(2, 27), (2, 28), (2, 29), (3, 1)]
  ///   .map(|(month, day)| NaiveDate::from_ymd_opt(2016, month, day));
  /// let forward = NaiveDate::from_ymd_opt(2016, 2, 27)
  ///   .map(|day| day.iter_days().take(4).map(Some).collect::<Vec<_>>());
  /// let backward = NaiveDate::from_ymd_opt(2016, 2, 27)
  ///   .map(|day| day.iter_days().take(4).rev().map(Some).collect::<Vec<_>>());
  ///
  /// strict_test_support::ensure_eq(
  ///   (forward, backward),
  ///   (
  ///     Some(expected.to_vec()),
  ///     Some(expected.into_iter().rev().collect::<Vec<_>>()),
  ///   ),
  ///   "each direction visits February 29",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn iter_days(self) -> NaiveDateDaysIterator {
    NaiveDateDaysIterator {
      dates: CalendarSteps {
        front:     self,
        remaining: Self::MAX.days_since(self).unsigned_abs(),
      },
    }
  }

  #[must_use]
  /// Iterate by whole weeks from this date. The exclusive end is the last occurrence
  /// of the starting weekday on or before [`NaiveDate::MAX`].
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  ///
  /// let expected = [(2, 27), (3, 5), (3, 12), (3, 19)]
  ///   .map(|(month, day)| NaiveDate::from_ymd_opt(2016, month, day));
  /// let forward = NaiveDate::from_ymd_opt(2016, 2, 27)
  ///   .map(|day| day.iter_weeks().take(4).map(Some).collect::<Vec<_>>());
  /// let backward = NaiveDate::from_ymd_opt(2016, 2, 27)
  ///   .map(|day| day.iter_weeks().take(4).rev().map(Some).collect::<Vec<_>>());
  ///
  /// strict_test_support::ensure_eq(
  ///   (forward, backward),
  ///   (
  ///     Some(expected.to_vec()),
  ///     Some(expected.into_iter().rev().collect::<Vec<_>>()),
  ///   ),
  ///   "each direction visits Saturdays seven days apart",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  pub const fn iter_weeks(self) -> NaiveDateWeeksIterator {
    NaiveDateWeeksIterator {
      dates: CalendarSteps {
        front:     self,
        remaining: Self::MAX.days_since(self).unsigned_abs().div_euclid(7),
      },
    }
  }

  #[must_use]
  /// Returns the [`NaiveWeek`] that the date belongs to, starting with the [`Weekday`]
  /// specified.
  #[inline]
  pub const fn week(self, start: Weekday) -> NaiveWeek {
    NaiveWeek::new(self, start)
  }

  #[must_use]
  /// Returns `true` if this is a leap year.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::NaiveDate;
  /// let years = [2000, 2001, 2002, 2003, 2004, 2100];
  /// let leap = years.map(|year| NaiveDate::from_ymd_opt(year, 1, 1).map(NaiveDate::leap_year));
  /// strict_test_support::ensure_eq(
  ///   leap,
  ///   [true, false, false, false, true, false].map(Some),
  ///   "centuries are leap years only when divisible by four hundred",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn leap_year(self) -> bool {
    self.yof() & (0b1000) == 0
  }

  /// Extract the signed Gregorian year from the packed date.
  #[inline]
  const fn packed_year(self) -> i32 {
    self.yof() >> 13
  }

  /// Returns the day of year starting from 1.
  #[inline]
  const fn packed_ordinal(self) -> u32 {
    (self.yof() & ORDINAL_MASK).cast_unsigned() >> 4
  }

  /// Returns the day of week.
  #[inline]
  pub(super) const fn calendar_weekday(self) -> Weekday {
    Weekday::days_after_monday(
      self
        .packed_ordinal()
        .saturating_add((self.yof() & WEEKDAY_FLAGS_MASK).cast_unsigned()),
    )
  }

  /// Extract the low four Gregorian classification bits.
  #[inline]
  const fn year_flags(self) -> YearFlags {
    let [flags, ..] = (self.yof() & YEAR_FLAGS_MASK).to_le_bytes();
    YearFlags(flags)
  }

  /// Counts the days in the proleptic Gregorian calendar, with January 1, Year 1 (CE) as day 1.
  const fn common_era_day(self) -> i32 {
    let year = self.packed_year();
    let within_cycle = yo_to_cycle(year.rem_euclid(400).cast_unsigned(), self.packed_ordinal());
    year
      .div_euclid(400)
      .saturating_mul(146_097)
      .saturating_add(within_cycle.cast_signed())
      .saturating_sub(365)
  }

  /// Resolve an arbitrary `Datelike` year in its Gregorian cycle, then check the signed day
  /// count. External implementations can supply years beyond this type's packed range.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps Gregorian cycle arithmetic in the calendar module for external Datelike implementations whose years exceed the packed \
              range"
  )]
  pub(crate) fn checked_common_era_day(year: i32, ordinal: u32) -> Option<i32> {
    // Use the matching year in the 400-year Gregorian cycle to validate the ordinal. Every
    // complete cycle contributes 146,097 days, even for years outside NaiveDate's packed
    // representation. Accumulate in i64 before checking the final i32 day count.
    let within = Self::from_yo_opt(year.rem_euclid(400), ordinal)?.common_era_day();
    let cycles = i64::from(year.div_euclid(400));
    i32::try_from(cycles.saturating_mul(146_097).saturating_add(i64::from(within))).ok()
  }

  #[must_use]
  /// Counts the days in the proleptic Gregorian calendar, with January 1, Year 1970 as day 0.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  ///
  /// let dates = [(1, 1, 1), (1970, 1, 1), (2005, 9, 10)];
  /// let days = dates.map(|(year, month, day)| {
  ///   NaiveDate::from_ymd_opt(year, month, day).map(NaiveDate::to_epoch_days)
  /// });
  /// strict_test_support::ensure_eq(days, [-719_162, 0, 13_036].map(Some), "Unix epoch days").map(drop)
  /// # }
  /// ```
  pub const fn to_epoch_days(self) -> i32 {
    self.common_era_day().saturating_sub(UNIX_EPOCH_DAY)
  }

  /// Create a new `NaiveDate` from a raw year-ordinal-flags `i32`.
  ///
  /// Callers validate the year, ordinal, and flags when constructing the packed word.
  /// A zero word cannot inhabit the date's nonzero representation.
  #[inline]
  const fn from_yof(packed: i32) -> Option<Self> {
    Some(Self {
      yof: try_opt!(NonZeroI32::new(packed)),
    })
  }

  /// Get the raw year-ordinal-flags `i32`.
  #[inline]
  const fn yof(self) -> i32 {
    self.yof.get()
  }

  /// The minimum possible `NaiveDate` (January 1, 262144 BCE).
  pub const MIN: Self = Self::pack_ordinal0(MIN_YEAR, 0, YearFlags::from_year(MIN_YEAR));
  /// The maximum possible `NaiveDate` (December 31, 262142 CE).
  pub const MAX: Self = Self::pack_ordinal0(
    MAX_YEAR,
    YearFlags::from_year(MAX_YEAR).ndays().saturating_sub(1),
    YearFlags::from_year(MAX_YEAR),
  );

  /// One day before the minimum possible `NaiveDate` (December 31, 262145 BCE).
  pub(crate) const BEFORE_MIN: Self = {
    let year = MIN_YEAR.saturating_sub(1);
    let flags = YearFlags::from_year(year);
    Self::pack_ordinal0(year, flags.ndays().saturating_sub(1), flags)
  };
  /// One day after the maximum possible `NaiveDate` (January 1, 262143 CE).
  pub(crate) const AFTER_MAX: Self = {
    let year = MAX_YEAR.saturating_add(1);
    Self::pack_ordinal0(year, 0, YearFlags::from_year(year))
  };
}

impl Datelike for NaiveDate {
  fn num_days_from_ce(&self) -> Option<i32> {
    Some(self.common_era_day())
  }

  /// Returns the year number in the [calendar date](#calendar-date).
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let years = dates.map(|date| date.as_ref().map(Datelike::year));
  /// strict_test_support::ensure_eq(years, [Some(2015), Some(-308)], "years in CE and BCE").map(drop)
  /// # }
  /// ```
  #[inline]
  fn year(&self) -> i32 {
    self.packed_year()
  }

  /// Returns the month number starting from 1.
  ///
  /// The return value ranges from 1 to 12.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let months = dates.map(|date| date.as_ref().map(Datelike::month));
  /// strict_test_support::ensure_eq(months, [Some(9), Some(3)], "one-based months").map(drop)
  /// # }
  /// ```
  #[inline]
  fn month(&self) -> u32 {
    self.mdf().month()
  }

  /// Returns the month number starting from 0.
  ///
  /// The return value ranges from 0 to 11.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let months = dates.map(|date| date.as_ref().map(Datelike::month0));
  /// strict_test_support::ensure_eq(months, [Some(8), Some(2)], "zero-based months").map(drop)
  /// # }
  /// ```
  #[inline]
  fn month0(&self) -> u32 {
    self.month().saturating_sub(1)
  }

  /// Returns the day of month starting from 1.
  ///
  /// The return value ranges from 1 to 31. (The last day of month differs by months.)
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let days = dates.map(|date| date.as_ref().map(Datelike::day));
  /// strict_test_support::ensure_eq(days, [Some(8), Some(14)], "one-based days").map(drop)
  /// # }
  /// ```
  ///
  /// Combined with [`NaiveDate::pred_opt`](#method.pred_opt),
  /// one can determine the number of days in a particular month.
  /// This calculation requires the first day of the following month to be representable.
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::Months;
  /// use chrono::NaiveDate;
  ///
  /// fn days_in_month(year: i32, month: u32) -> Option<u32> {
  ///   let first = NaiveDate::from_ymd_opt(year, month, 1)?;
  ///   let last = first.checked_add_months(Months::new(1))?.pred_opt()?;
  ///   Some(last.day())
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let inputs = [(2015, 8), (2015, 9), (2015, 12), (2016, 2), (2017, 2), (2017, 13)];
  /// strict_test_support::ensure_eq(
  ///   inputs.map(|(year, month)| days_in_month(year, month)),
  ///   [Some(31), Some(30), Some(31), Some(29), Some(28), None],
  ///   "month lengths and invalid month numbers",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn day(&self) -> u32 {
    self.mdf().day()
  }

  /// Returns the day of month starting from 0.
  ///
  /// The return value ranges from 0 to 30. (The last day of month differs by months.)
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let days = dates.map(|date| date.as_ref().map(Datelike::day0));
  /// strict_test_support::ensure_eq(days, [Some(7), Some(13)], "zero-based days").map(drop)
  /// # }
  /// ```
  #[inline]
  fn day0(&self) -> u32 {
    self.day().saturating_sub(1)
  }

  /// Returns the day of year starting from 1.
  ///
  /// The return value ranges from 1 to 366. (The last day of year differs by years.)
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let ordinals = dates.map(|date| date.as_ref().map(Datelike::ordinal));
  /// strict_test_support::ensure_eq(ordinals, [Some(251), Some(74)], "one-based ordinals").map(drop)
  /// # }
  /// ```
  ///
  /// Combined with [`NaiveDate::pred_opt`](#method.pred_opt),
  /// one can determine the number of days in a particular year.
  /// This calculation requires the first day of the following year to be representable.
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// fn days_in_year(year: i32) -> Option<u32> {
  ///   let first = NaiveDate::from_ymd_opt(year.checked_add(1)?, 1, 1)?;
  ///   Some(first.pred_opt()?.ordinal())
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let years = [2015, 2016, 2017, 2000, 2100, i32::MAX];
  /// strict_test_support::ensure_eq(
  ///   years.map(days_in_year),
  ///   [Some(365), Some(366), Some(365), Some(366), Some(365), None],
  ///   "year lengths and the representable range",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn ordinal(&self) -> u32 {
    self.packed_ordinal()
  }

  /// Returns the day of year starting from 0.
  ///
  /// The return value ranges from 0 to 365. (The last day of year differs by years.)
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let ordinals = dates.map(|date| date.as_ref().map(Datelike::ordinal0));
  /// strict_test_support::ensure_eq(ordinals, [Some(250), Some(73)], "zero-based ordinals").map(drop)
  /// # }
  /// ```
  #[inline]
  fn ordinal0(&self) -> u32 {
    self.ordinal().saturating_sub(1)
  }

  /// Returns the day of week.
  ///
  /// # Example
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [NaiveDate::from_ymd_opt(2015, 9, 8), NaiveDate::from_ymd_opt(-308, 3, 14)];
  /// let days = dates.map(|date| date.as_ref().map(Datelike::weekday));
  /// strict_test_support::ensure_eq(days, [Some(Weekday::Tue), Some(Weekday::Fri)], "weekdays")
  ///   .map(drop)
  /// # }
  /// ```
  #[inline]
  fn weekday(&self) -> Weekday {
    self.calendar_weekday()
  }

  #[inline]
  fn iso_week(&self) -> IsoWeek {
    IsoWeek::from_yof(self.year(), self.ordinal(), self.year_flags())
  }

  /// Makes a new `NaiveDate` with the year number changed, while keeping the same month and day.
  ///
  /// This method assumes you want to work on the date as a year-month-day value. Don't use it if
  /// you want the ordinal to stay the same after changing the year, of if you want the week and
  /// weekday values to stay the same.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (February 29 in a non-leap year).
  /// - The year is out of range for a `NaiveDate`.
  ///
  /// # Examples
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let source = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let years = [2016, -308];
  /// strict_test_support::ensure_eq(
  ///   years.map(|year| source.and_then(|date| date.with_year(year))),
  ///   years.map(|year| NaiveDate::from_ymd_opt(year, 9, 8)),
  ///   "changing the year keeps September 8",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// A leap day (February 29) is a case where this method can return `None`.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{NaiveDate, Datelike};
  /// let leap_day = NaiveDate::from_ymd_opt(2016, 2, 29);
  /// strict_test_support::ensure_eq(
  ///   leap_day.map(|date| [date.with_year(2015), date.with_year(2020)]),
  ///   Some([None, NaiveDate::from_ymd_opt(2020, 2, 29)]),
  ///   "February 29 requires another leap year",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Don't use `with_year` if you want the ordinal date to stay the same:
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{Datelike, NaiveDate};
  /// let ordinal = NaiveDate::from_yo_opt(2020, 100)
  ///   .and_then(|date| date.with_year(2023))
  ///   .map(|date| date.ordinal());
  /// strict_test_support::ensure_eq(ordinal, Some(99), "the calendar date stays April 9").map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_year(&self, year: i32) -> Option<Self> {
    // we need to operate with `mdf` since we should keep the month and day number as is
    Self::from_mdf(year, self.mdf().with_flags(YearFlags::from_year(year)))
  }

  /// Makes a new `NaiveDate` with the month number (starting from 1) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` if:
  /// - The resulting date does not exist (for example `month(4)` when day of the month is 31).
  /// - The value for `month` is invalid.
  ///
  /// # Examples
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let source = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let october = source.and_then(|date| date.with_month(10));
  /// let month_thirteen = source.map(|date| date.with_month(13));
  /// let february_end = NaiveDate::from_ymd_opt(2015, 9, 30).map(|date| date.with_month(2));
  /// strict_test_support::ensure_eq(
  ///   (october, month_thirteen, february_end),
  ///   (NaiveDate::from_ymd_opt(2015, 10, 8), Some(None), Some(None)),
  ///   "month and target day must both be valid",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// See [`Datelike::with_month`] for an example of constructing the target date directly when a
  /// series of changes could produce an invalid intermediate date.
  #[inline]
  fn with_month(&self, month: u32) -> Option<Self> {
    self.with_mdf(self.mdf().with_month(month)?)
  }

  /// Makes a new `NaiveDate` with the month number (starting from 0) changed.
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
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let source = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// let october = source.and_then(|date| date.with_month0(9));
  /// let month_twelve = source.map(|date| date.with_month0(12));
  /// let february_end = NaiveDate::from_ymd_opt(2015, 9, 30).map(|date| date.with_month0(1));
  /// strict_test_support::ensure_eq(
  ///   (october, month_twelve, february_end),
  ///   (NaiveDate::from_ymd_opt(2015, 10, 8), Some(None), Some(None)),
  ///   "zero-based month numbers are limited to zero through eleven",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_month0(&self, month0: u32) -> Option<Self> {
    let month = month0.checked_add(1)?;
    self.with_mdf(self.mdf().with_month(month)?)
  }

  /// Makes a new `NaiveDate` with the day of month (starting from 1) changed.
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
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let source = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// strict_test_support::ensure_eq(
  ///   source.map(|date| [date.with_day(30), date.with_day(31)]),
  ///   Some([NaiveDate::from_ymd_opt(2015, 9, 30), None]),
  ///   "the last day of September is day 30",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_day(&self, day: u32) -> Option<Self> {
    self.with_mdf(self.mdf().with_day(day)?)
  }

  /// Makes a new `NaiveDate` with the day of month (starting from 0) changed.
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
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let source = NaiveDate::from_ymd_opt(2015, 9, 8);
  /// strict_test_support::ensure_eq(
  ///   source.map(|date| [date.with_day0(29), date.with_day0(30)]),
  ///   Some([NaiveDate::from_ymd_opt(2015, 9, 30), None]),
  ///   "the last day of September has zero-based index 29",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_day0(&self, day0: u32) -> Option<Self> {
    let day = day0.checked_add(1)?;
    self.with_mdf(self.mdf().with_day(day)?)
  }

  /// Makes a new `NaiveDate` with the day of year (starting from 1) changed.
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
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [2015, 2016].map(|year| {
  ///   NaiveDate::from_ymd_opt(year, 1, 1)
  ///     .map(|start| [start.with_ordinal(60), start.with_ordinal(366)])
  /// });
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   [
  ///     Some([NaiveDate::from_ymd_opt(2015, 3, 1), None]),
  ///     Some([NaiveDate::from_ymd_opt(2016, 2, 29), NaiveDate::from_ymd_opt(2016, 12, 31)]),
  ///   ],
  ///   "ordinals account for leap days",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_ordinal(&self, ordinal: u32) -> Option<Self> {
    let flags = self.year_flags();
    if ordinal == 0 || ordinal > flags.ndays() {
      return None;
    }
    Some(Self::pack_ordinal0(self.year(), ordinal.saturating_sub(1), flags))
  }

  /// Makes a new `NaiveDate` with the day of year (starting from 0) changed.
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
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let dates = [2015, 2016].map(|year| {
  ///   NaiveDate::from_ymd_opt(year, 1, 1)
  ///     .map(|start| [start.with_ordinal0(59), start.with_ordinal0(365)])
  /// });
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   [
  ///     Some([NaiveDate::from_ymd_opt(2015, 3, 1), None]),
  ///     Some([NaiveDate::from_ymd_opt(2016, 2, 29), NaiveDate::from_ymd_opt(2016, 12, 31)]),
  ///   ],
  ///   "the last zero-based ordinal is 365 in a leap year",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[inline]
  fn with_ordinal0(&self, ordinal0: u32) -> Option<Self> {
    let ordinal = ordinal0.checked_add(1)?;
    self.with_ordinal(ordinal)
  }
}

/// Add the whole days in a signed duration, truncating toward zero. Returns `None` outside the
/// calendar range.
///
/// ```
/// use chrono::NaiveDate;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let start = NaiveDate::from_ymd_opt(2014, 1, 1);
/// let spans = [
///   Some(TimeDelta::zero()),
///   TimeDelta::try_seconds(86_399),
///   TimeDelta::try_seconds(-86_399),
///   TimeDelta::try_days(1),
///   TimeDelta::try_days(-1),
///   TimeDelta::try_days(364),
///   TimeDelta::try_days(1_461),
///   TimeDelta::try_days(146_097),
/// ];
/// let dates = spans.map(|span| start? + span?);
/// let expected = [
///   (2014, 1, 1),
///   (2014, 1, 1),
///   (2014, 1, 1),
///   (2014, 1, 2),
///   (2013, 12, 31),
///   (2014, 12, 31),
///   (2018, 1, 1),
///   (2414, 1, 1),
/// ]
/// .map(|(year, month, day)| NaiveDate::from_ymd_opt(year, month, day));
/// strict_test_support::ensure_eq(dates, expected, "add signed spans in whole calendar days")
///   .map(drop)
/// # }
/// ```
impl Add<TimeDelta> for NaiveDate {
  type Output = Option<Self>;

  fn add(self, span: TimeDelta) -> Self::Output {
    self.checked_add_signed(span)
  }
}

/// Add calendar months, clamping the day to the last day of the destination month.
/// Returns `None` when the destination lies outside the calendar.
///
/// ```
/// use chrono::Months;
/// use chrono::NaiveDate;
/// # fn main() -> impl std::process::Termination {
/// let shifted = [
///   (2014, 1, 1),
///   (2014, 1, 11),
///   (2014, 1, 12),
///   (2014, 1, 13),
///   (2014, 31, 1),
///   (2020, 31, 1),
/// ]
/// .map(|(year, day, months)| NaiveDate::from_ymd_opt(year, 1, day)? + Months::new(months));
/// let expected = [
///   (2014, 2, 1),
///   (2014, 12, 1),
///   (2015, 1, 1),
///   (2015, 2, 1),
///   (2014, 2, 28),
///   (2020, 2, 29),
/// ]
/// .map(|(year, month, day)| NaiveDate::from_ymd_opt(year, month, day));
/// strict_test_support::ensure_eq(shifted, expected, "month-end clamping across years").map(drop)
/// # }
/// ```
impl Add<Months> for NaiveDate {
  type Output = Option<Self>;

  fn add(self, months: Months) -> Self::Output {
    self.checked_add_months(months)
  }
}

/// Subtract calendar months, clamping the day as in [`NaiveDate::checked_sub_months`].
/// Returns `None` when the destination lies outside the calendar.
///
/// ```
/// use chrono::Months;
/// use chrono::NaiveDate;
/// # fn main() -> impl std::process::Termination {
/// let start = NaiveDate::from_ymd_opt(2014, 1, 1);
/// let shifted = [11, 12, 13].map(|months| start? - Months::new(months));
/// let expected =
///   [(2013, 2), (2013, 1), (2012, 12)].map(|(year, month)| NaiveDate::from_ymd_opt(year, month, 1));
/// strict_test_support::ensure_eq(shifted, expected, "subtract months across New Year's Day")
///   .map(drop)
/// # }
/// ```
impl Sub<Months> for NaiveDate {
  type Output = Option<Self>;

  fn sub(self, months: Months) -> Self::Output {
    self.checked_sub_months(months)
  }
}

/// Advance by calendar days, returning `None` past [`NaiveDate::MAX`].
impl Add<Days> for NaiveDate {
  type Output = Option<Self>;

  fn add(self, days: Days) -> Self::Output {
    self.checked_add_days(days)
  }
}

/// Move backward by calendar days, returning `None` before [`NaiveDate::MIN`].
impl Sub<Days> for NaiveDate {
  type Output = Option<Self>;

  fn sub(self, days: Days) -> Self::Output {
    self.checked_sub_days(days)
  }
}

/// Subtract the whole days in a signed duration, truncating toward zero.
/// Returns `None` outside the calendar range.
///
/// ```
/// use chrono::NaiveDate;
/// use chrono::TimeDelta;
/// # fn main() -> impl std::process::Termination {
/// let start = NaiveDate::from_ymd_opt(2014, 1, 1);
/// let spans = [
///   Some(TimeDelta::zero()),
///   TimeDelta::try_seconds(86_399),
///   TimeDelta::try_seconds(-86_399),
///   TimeDelta::try_days(1),
///   TimeDelta::try_days(-1),
///   TimeDelta::try_days(364),
///   TimeDelta::try_days(1_461),
///   TimeDelta::try_days(146_097),
/// ];
/// let dates = spans.map(|span| start? - span?);
/// let expected = [
///   (2014, 1, 1),
///   (2014, 1, 1),
///   (2014, 1, 1),
///   (2013, 12, 31),
///   (2014, 1, 2),
///   (2013, 1, 2),
///   (2010, 1, 1),
///   (1614, 1, 1),
/// ]
/// .map(|(year, month, day)| NaiveDate::from_ymd_opt(year, month, day));
/// strict_test_support::ensure_eq(
///   dates,
///   expected,
///   "subtract signed spans in whole calendar days",
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<TimeDelta> for NaiveDate {
  type Output = Option<Self>;

  fn sub(self, span: TimeDelta) -> Self::Output {
    self.checked_sub_signed(span)
  }
}

/// Subtracts another `NaiveDate` from the current date.
/// Returns a `TimeDelta` of integral numbers.
///
/// This does not overflow or underflow at all,
/// as all possible output fits in the range of `TimeDelta`.
///
/// The implementation is a wrapper around
/// [`NaiveDate::signed_duration_since`](#method.signed_duration_since).
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
/// use chrono::TimeDelta;
///
/// let anchor = NaiveDate::from_ymd_opt(2014, 1, 1);
/// let inputs = [
///   (2014, 1, 1),
///   (2013, 12, 31),
///   (2014, 1, 2),
///   (2013, 9, 23),
///   (2013, 1, 1),
///   (2010, 1, 1),
///   (1614, 1, 1),
/// ];
/// let spans = inputs.map(|(year, month, day)| {
///   anchor
///     .zip(NaiveDate::from_ymd_opt(year, month, day))
///     .map(|(end, start)| end - start)
/// });
/// strict_test_support::ensure_eq(
///   spans,
///   [0, 1, -1, 100, 365, 1_461, 146_097].map(TimeDelta::try_days),
///   "subtracting two dates yields a signed duration",
/// )
/// .map(drop)
/// # }
/// ```
impl Sub<Self> for NaiveDate {
  type Output = TimeDelta;

  #[inline]
  fn sub(self, rhs: Self) -> TimeDelta {
    self.signed_duration_since(rhs)
  }
}

impl From<NaiveDateTime> for NaiveDate {
  fn from(naive_datetime: NaiveDateTime) -> Self {
    naive_datetime.date()
  }
}

/// Both ends consume the same whole steps. The count fits in `u32` even on a 16-bit target.
#[derive(Debug, Clone, Hash, PartialEq, PartialOrd, Eq, Ord)]
struct CalendarSteps<const DAYS: u32> {
  /// First date still available from the front.
  front:     NaiveDate,
  /// Number of full steps from the front to the exclusive end.
  remaining: u32,
}

impl<const DAYS: u32> CalendarSteps<DAYS> {
  /// Advance one whole step and retain the previous front.
  fn advance(&mut self) -> Option<NaiveDate> {
    let remaining = self.remaining.checked_sub(1)?;
    let first = self.front;
    self.front = first.checked_add_days(Days::new(u64::from(DAYS)))?;
    self.remaining = remaining;
    Some(first)
  }

  /// Consume the skipped suffix and the next date from the back in constant time.
  fn nth_back(&mut self, skip: usize) -> Option<NaiveDate> {
    self.remaining = self.remaining.saturating_sub(u32::try_from(skip).unwrap_or(u32::MAX));
    self.remaining = self.remaining.checked_sub(1)?;
    let offset = u64::from(self.remaining).saturating_mul(u64::from(DAYS));
    self.front.checked_add_days(Days::new(offset))
  }

  /// Report an exact length when the target can represent it.
  fn size_hint(&self) -> (usize, Option<usize>) {
    let exact = usize::try_from(self.remaining).ok();
    (exact.unwrap_or(usize::MAX), exact)
  }
}

/// Iterator over `NaiveDate` with a step size of one day.
#[derive(Debug, Clone, Hash, PartialEq, PartialOrd, Eq, Ord)]
pub struct NaiveDateDaysIterator {
  /// Unconsumed daily range.
  dates: CalendarSteps<1>,
}

impl Iterator for NaiveDateDaysIterator {
  type Item = NaiveDate;

  fn next(&mut self) -> Option<Self::Item> {
    self.dates.advance()
  }

  fn size_hint(&self) -> (usize, Option<usize>) {
    self.dates.size_hint()
  }
}

// The full calendar contains more than 65,535 days.
#[cfg(not(target_pointer_width = "16"))]
impl ExactSizeIterator for NaiveDateDaysIterator {}

impl DoubleEndedIterator for NaiveDateDaysIterator {
  fn next_back(&mut self) -> Option<Self::Item> {
    self.dates.nth_back(0)
  }

  fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
    self.dates.nth_back(n)
  }
}

impl FusedIterator for NaiveDateDaysIterator {}

/// Iterator over `NaiveDate` with a step size of one week.
#[derive(Debug, Clone, Hash, PartialEq, PartialOrd, Eq, Ord)]
pub struct NaiveDateWeeksIterator {
  /// Unconsumed range on the starting weekday.
  dates: CalendarSteps<7>,
}

impl Iterator for NaiveDateWeeksIterator {
  type Item = NaiveDate;

  fn next(&mut self) -> Option<Self::Item> {
    self.dates.advance()
  }

  fn size_hint(&self) -> (usize, Option<usize>) {
    self.dates.size_hint()
  }
}

// The full calendar also contains more than 65,535 weeks.
#[cfg(not(target_pointer_width = "16"))]
impl ExactSizeIterator for NaiveDateWeeksIterator {}

impl DoubleEndedIterator for NaiveDateWeeksIterator {
  fn next_back(&mut self) -> Option<Self::Item> {
    self.dates.nth_back(0)
  }

  fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
    self.dates.nth_back(n)
  }
}

impl FusedIterator for NaiveDateWeeksIterator {}

/// The `Debug` output of the naive date `d` is the same as
/// [`d.format_with_pattern("%Y-%m-%d")`](crate::format::strftime).
///
/// The string printed can be readily parsed via the `parse` method on `str`.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
///
/// let input = [(2015, 9, 5), (0, 1, 1), (9999, 12, 31)];
/// let rendered = input.map(|(year, month, day)| {
///   NaiveDate::from_ymd_opt(year, month, day).map(|date| [format!("{date:?}"), date.to_string()])
/// });
/// strict_test_support::ensure_eq(
///   rendered,
///   ["2015-09-05", "0000-01-01", "9999-12-31"].map(|text| Some([text.to_owned(), text.to_owned()])),
///   "Debug and Display write four-digit years alike",
/// )
/// .map(drop)
/// # }
/// ```
///
/// ISO 8601 requires an explicit sign for years before 1 BCE or after 9999 CE.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::NaiveDate;
/// let input = [(-1, 1, 1), (10_000, 12, 31)];
/// let rendered = input.map(|(year, month, day)| {
///   NaiveDate::from_ymd_opt(year, month, day).map(|date| [format!("{date:?}"), date.to_string()])
/// });
/// strict_test_support::ensure_eq(
///   rendered,
///   ["-0001-01-01", "+10000-12-31"].map(|text| Some([text.to_owned(), text.to_owned()])),
///   "extended years carry an explicit sign",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Debug for NaiveDate {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mdf = self.mdf();
    write!(f, "{}-{:02}-{:02}", super::IsoYear(self.year()), mdf.month(), mdf.day())
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for NaiveDate {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    let mdf = self.mdf();
    defmt::write!(fmt, "{}-{:02}-{:02}", super::IsoYear(self.year()), mdf.month(), mdf.day());
  }
}

/// Writes the same ISO 8601 calendar date as [`Debug`](fmt::Debug), including the sign on years outside `0000..=9999`. The text can be parsed back into a `NaiveDate`.
impl fmt::Display for NaiveDate {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self, f)
  }
}

/// Parsing a `str` into a `NaiveDate` uses the same format,
/// [`%Y-%m-%d`](crate::format::strftime), as in `Debug` and `Display`.
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
///
/// let readings = ["2015-09-18", "+12345-6-7", "foo"].map(str::parse::<NaiveDate>);
/// strict_test_support::ensure_that(
///   readings,
///   "date parsing accepts signed extended years",
///   |[regular, extended, invalid]| {
///     regular
///       .as_ref()
///       .is_ok_and(|date| Some(*date) == NaiveDate::from_ymd_opt(2015, 9, 18))
///       && extended
///         .as_ref()
///         .is_ok_and(|date| Some(*date) == NaiveDate::from_ymd_opt(12_345, 6, 7))
///       && invalid.is_err()
///   },
/// )
/// .map(drop)
/// # }
/// ```
impl str::FromStr for NaiveDate {
  type Err = ParseError;

  fn from_str(s: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    parse(&mut parsed, s, ISO_DATE_FIELDS.iter().chain([&Item::Space("")]))?;
    parsed.resolve_naive_date()
  }
}

/// The default value for a `NaiveDate` is 1st of January 1970.
///
/// # Example
///
/// ```rust
/// # fn main() -> impl std::process::Termination {
/// use chrono::NaiveDate;
///
/// let default_date = NaiveDate::default();
/// strict_test_support::ensure_eq(
///   Some(default_date),
///   NaiveDate::from_ymd_opt(1970, 1, 1),
///   "the default date is the Unix epoch",
/// )
/// .map(drop)
/// # }
/// ```
impl Default for NaiveDate {
  fn default() -> Self {
    DateTime::UNIX_EPOCH.naive_utc().date()
  }
}

/// Number of leap days in the complete years before a given year of a Gregorian cycle.
const fn leap_days_before(year: u32) -> u32 {
  year
    .div_ceil(4)
    .saturating_sub(year.div_ceil(100))
    .saturating_add(year.div_ceil(400))
}

/// Convert a zero-based day of a 400-year cycle to its Gregorian year and one-based ordinal.
#[allow(
  clippy::single_call_fn,
  reason = "isolates the leap-day correction that inverts the Gregorian cycle's day numbering"
)]
const fn cycle_to_yo(cycle: u32) -> (u32, u32) {
  let estimate = cycle.div_euclid(365);
  let offset = cycle.rem_euclid(365);
  let leap_days = leap_days_before(estimate);
  if offset < leap_days {
    let previous = estimate.saturating_sub(1);
    (previous, offset.saturating_add(366).saturating_sub(leap_days_before(previous)))
  } else {
    (estimate, offset.saturating_sub(leap_days).saturating_add(1))
  }
}

/// Convert the year and its one-based ordinal to a zero-based day in the same Gregorian cycle.
#[allow(
  clippy::single_call_fn,
  reason = "keeps the forward Gregorian cycle mapping paired with its inverse, separate from signed era arithmetic"
)]
const fn yo_to_cycle(year_mod_400: u32, ordinal: u32) -> u32 {
  year_mod_400
    .saturating_mul(365)
    .saturating_add(leap_days_before(year_mod_400))
    .saturating_add(ordinal.saturating_sub(1))
}

/// `MAX_YEAR` is one year less than the type is capable of representing. Internally we may
/// sometimes use the headroom, notably to handle cases where the offset of a `DateTime` constructed
/// with `NaiveDate::MAX` pushes it beyond the valid, representable range.
pub(super) const MAX_YEAR: i32 = (i32::MAX >> 13) - 1;

/// `MIN_YEAR` is one year more than the type is capable of representing. Internally we may
/// sometimes use the headroom, notably to handle cases where the offset of a `DateTime` constructed
/// with `NaiveDate::MIN` pushes it beyond the valid, representable range.
pub(super) const MIN_YEAR: i32 = (i32::MIN >> 13) + 1;

/// January 1, 1970 expressed in Gregorian days with January 1, year 1 as day one.
const UNIX_EPOCH_DAY: i32 = 719_163;

/// Nine-bit ordinal field in the packed date.
const ORDINAL_MASK: i32 = 0b1_1111_1111_0000;

/// The common-year bit in the packed date's year flags.
const LEAP_YEAR_MASK: i32 = 0b1000;

/// Mask for the ordinal and common-year bit used to validate the last day of the year.
// OL: ordinal and leap year flag.
// With only these parts of the date an ordinal 366 in a common year would be encoded as
// `((366 << 1) | 1) << 3`, and in a leap year as `((366 << 1) | 0) << 3`, which is less.
// This allows for efficiently checking the ordinal exists depending on whether this is a leap year.
const OL_MASK: i32 = ORDINAL_MASK | LEAP_YEAR_MASK;
/// Largest valid ordinal and common-year combination, representing day 366 of a leap year.
const MAX_OL: i32 = 366 << 4;

/// The low three bits giving the weekday before January 1.
// Weekday of the last day in the preceding year.
// Allows for quick day of week calculation from the 1-based ordinal.
const WEEKDAY_FLAGS_MASK: i32 = 0b111;

/// Mask selecting all four Gregorian year flags.
const YEAR_FLAGS_MASK: i32 = LEAP_YEAR_MASK | WEEKDAY_FLAGS_MASK;

/// Serde support for the proleptic Gregorian date string.
#[cfg(feature = "serde")]
mod serde {
  use super::NaiveDate;

  // Text is also used in binary formats.
  crate::serde::calendar_text_serde!(NaiveDate, "a formatted date string", |reading| reading);

  #[cfg(test)]
  mod tests {
    use serde_json::error::Category;

    use crate::BinaryReading;
    use crate::NaiveDate;
    use crate::check_binary;
    use crate::serde::CalendarDecodingFailure;
    use crate::serde::CalendarEncodingFailure;
    use crate::serde::check_calendar_decoding;
    use crate::serde::check_calendar_encoding;

    /// Calendar samples and their canonical JSON string encodings.
    fn canonical_readings() -> [(Option<NaiveDate>, &'static str); 5] {
      [
        (NaiveDate::from_ymd_opt(2014, 7, 24), r#""2014-07-24""#),
        (NaiveDate::from_ymd_opt(0, 1, 1), r#""0000-01-01""#),
        (NaiveDate::from_ymd_opt(-1, 12, 31), r#""-0001-12-31""#),
        (Some(NaiveDate::MIN), r#""-262143-01-01""#),
        (Some(NaiveDate::MAX), r#""+262142-12-31""#),
      ]
    }

    #[test]
    fn test_serde_serialize() -> Result<(), CalendarEncodingFailure<NaiveDate>> {
      check_calendar_encoding(canonical_readings()).map(drop)
    }

    #[test]
    fn test_serde_deserialize() -> Result<(), CalendarDecodingFailure<NaiveDate>> {
      let accepted = canonical_readings()
        .map(|(expected, input)| (input, expected))
        .into_iter()
        .chain([
          (r#""2016-07-08""#, NaiveDate::from_ymd_opt(2016, 7, 8)),
          (r#""2016-7-8""#, NaiveDate::from_ymd_opt(2016, 7, 8)),
          (r#""+002016-07-08""#, NaiveDate::from_ymd_opt(2016, 7, 8)),
          (r#""0-1-1""#, NaiveDate::from_ymd_opt(0, 1, 1)),
        ]);
      let rejected = [
        r#""""#, r#""20001231""#, r#""2000-00-00""#, r#""2000-02-30""#, r#""2001-02-29""#, r#""2002-002-28""#, r#""yyyy-mm-dd""#, "0",
        "20.01", "-2147483648", "2147483647", "-9223372036854775808", "9223372036854775807", "{}",
      ]
      .map(|input| (input, Category::Data));
      check_calendar_decoding(accepted, rejected).map(drop)
    }

    #[test]
    fn test_serde_bincode() -> crate::PredicateTest<BinaryReading<NaiveDate>> {
      check_binary(NaiveDate::from_ymd_opt(2014, 7, 24), PartialEq::eq).map(drop)
    }
  }
}
