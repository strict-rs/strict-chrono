use crate::IsoWeek;
use crate::Weekday;

/// The common set of methods for date component.
///
/// Methods such as [`year`], [`month`], [`day`] and [`weekday`] can be used to get basic
/// information about the date.
///
/// The `with_*` methods can change the date.
///
/// # Warning
///
/// The `with_*` methods can be convenient to change a single component of a date, but they must be
/// used with some care. Examples to watch out for:
///
/// - [`with_year`] changes the year component of a year-month-day value. Don't use this method if
///   you want the ordinal to stay the same after changing the year, of if you want the week and
///   weekday values to stay the same.
/// - Don't combine two `with_*` methods to change two components of the date. For example to change
///   both the year and month components of a date. This could fail because an intermediate value
///   does not exist, while the final date would be valid.
///
/// For more complex changes to a date, it is best to use the methods on [`NaiveDate`] to create a
/// new value instead of altering an existing date.
///
/// [`year`]: Datelike::year
/// [`month`]: Datelike::month
/// [`day`]: Datelike::day
/// [`weekday`]: Datelike::weekday
/// [`with_year`]: Datelike::with_year
/// [`NaiveDate`]: crate::NaiveDate
pub trait Datelike: Sized {
  /// Returns the year number in the [calendar date](./naive/struct.NaiveDate.html#calendar-date).
  fn year(&self) -> i32;

  /// Returns the absolute year number starting from 1 with a boolean flag,
  /// which is false when the year predates the epoch (BCE/BC) and true otherwise (CE/AD).
  #[inline]
  fn year_ce(&self) -> (bool, u32) {
    let year = self.year();
    if year < 1 {
      (false, year.unsigned_abs().saturating_add(1))
    } else {
      (true, year.cast_unsigned())
    }
  }

  /// Returns the quarter number starting from 1.
  ///
  /// The return value ranges from 1 to 4.
  #[inline]
  fn quarter(&self) -> u32 {
    self.month0().div_euclid(3).saturating_add(1)
  }

  /// Returns the month number starting from 1.
  ///
  /// The return value ranges from 1 to 12.
  fn month(&self) -> u32;

  /// Returns the month number starting from 0.
  ///
  /// The return value ranges from 0 to 11.
  fn month0(&self) -> u32;

  /// Returns the day of month starting from 1.
  ///
  /// The return value ranges from 1 to 31. (The last day of month differs by months.)
  fn day(&self) -> u32;

  /// Returns the day of month starting from 0.
  ///
  /// The return value ranges from 0 to 30. (The last day of month differs by months.)
  fn day0(&self) -> u32;

  /// Returns the day of year starting from 1.
  ///
  /// The return value ranges from 1 to 366. (The last day of year differs by years.)
  fn ordinal(&self) -> u32;

  /// Returns the day of year starting from 0.
  ///
  /// The return value ranges from 0 to 365. (The last day of year differs by years.)
  fn ordinal0(&self) -> u32;

  /// Returns the day of week.
  fn weekday(&self) -> Weekday;

  /// Returns the ISO week.
  fn iso_week(&self) -> IsoWeek;

  /// Makes a new value with the year number changed, while keeping the same month and day.
  ///
  /// This method assumes you want to work on the date as a year-month-day value. Don't use it if
  /// you want the ordinal to stay the same after changing the year, of if you want the week and
  /// weekday values to stay the same.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (February 29 in a non-leap year).
  /// - The year is out of range for [`NaiveDate`].
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  ///
  /// [`NaiveDate`]: crate::NaiveDate
  /// [`DateTime<Tz>`]: crate::DateTime
  ///
  /// # Examples
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// let regular = NaiveDate::from_ymd_opt(2020, 5, 13).and_then(|date| date.with_year(2023));
  /// let leap_day = NaiveDate::from_ymd_opt(2020, 2, 29).map(|date| date.with_year(2023));
  /// let moved_ordinal = NaiveDate::from_yo_opt(2020, 100)
  ///   .and_then(|date| date.with_year(2023))
  ///   .map(|date| date.ordinal());
  /// strict_test_support::ensure_eq(
  ///   (regular, leap_day, moved_ordinal),
  ///   (NaiveDate::from_ymd_opt(2023, 5, 13), Some(None), Some(99)),
  ///   "changing the year keeps month and day, even when the ordinal changes",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn with_year(&self, year: i32) -> Option<Self>;

  /// Makes a new value with the month number (starting from 1) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (for example `month(4)` when day of the month is 31).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `month` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  ///
  /// # Examples
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// let regular = NaiveDate::from_ymd_opt(2023, 5, 12).and_then(|date| date.with_month(9));
  /// let month_end = NaiveDate::from_ymd_opt(2023, 5, 31).map(|date| date.with_month(9));
  /// strict_test_support::ensure_eq(
  ///   (regular, month_end),
  ///   (NaiveDate::from_ymd_opt(2023, 9, 12), Some(None)),
  ///   "changing the month rejects a day missing from the target month",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// Don't combine multiple `Datelike::with_*` methods. The intermediate value may not exist.
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// fn with_year_month(date: NaiveDate, year: i32, month: u32) -> Option<NaiveDate> {
  ///   date.with_year(year)?.with_month(month)
  /// }
  /// let leap_day = NaiveDate::from_ymd_opt(2020, 2, 29);
  /// let sequential = leap_day.map(|date| with_year_month(date, 2019, 1));
  /// let combined = leap_day.and_then(|date| NaiveDate::from_ymd_opt(2019, 1, date.day()));
  /// strict_test_support::ensure_eq(
  ///   (sequential, combined),
  ///   (Some(None), NaiveDate::from_ymd_opt(2019, 1, 29)),
  ///   "building the target date in one step avoids the invalid intermediate leap day",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn with_month(&self, month: u32) -> Option<Self>;

  /// Makes a new value with the month number (starting from 0) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (for example `month0(3)` when day of the month is 31).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `month0` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  fn with_month0(&self, month0: u32) -> Option<Self>;

  /// Makes a new value with the day of month (starting from 1) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (for example `day(31)` in April).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `day` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  fn with_day(&self, day: u32) -> Option<Self>;

  /// Makes a new value with the day of month (starting from 0) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (for example `day0(30)` in April).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `day0` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  fn with_day0(&self, day0: u32) -> Option<Self>;

  /// Makes a new value with the day of year (starting from 1) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (`with_ordinal(366)` in a non-leap year).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `ordinal` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  fn with_ordinal(&self, ordinal: u32) -> Option<Self>;

  /// Makes a new value with the day of year (starting from 0) changed.
  ///
  /// # Errors
  ///
  /// Returns `None` when:
  ///
  /// - The resulting date does not exist (`with_ordinal0(365)` in a non-leap year).
  /// - In case of [`DateTime<Tz>`] if the resulting date and time fall within a timezone transition
  ///   such as from DST to standard time.
  /// - The value for `ordinal0` is out of range.
  ///
  /// [`DateTime<Tz>`]: crate::DateTime
  fn with_ordinal0(&self, ordinal0: u32) -> Option<Self>;

  /// Counts the days in the proleptic Gregorian calendar, with January 1, Year 1 (CE) as day 1.
  ///
  /// # Errors
  ///
  /// Returns `None` for an invalid ordinal or a day count outside the range of `i32`.
  ///
  /// # Examples
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let counts = [1970, 2, 1, 0]
  ///   .map(|year| NaiveDate::from_ymd_opt(year, 1, 1).and_then(|day| day.num_days_from_ce()));
  /// strict_test_support::ensure_eq(
  ///   counts,
  ///   [Some(719_163), Some(366), Some(1), Some(-365)],
  ///   "January 1 across the Common Era",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  fn num_days_from_ce(&self) -> Option<i32> {
    crate::NaiveDate::checked_common_era_day(self.year(), self.ordinal())
  }

  /// Get the length of the current calendar month.
  ///
  /// # Errors
  ///
  /// Returns `None` when the month or local year is outside the range of [`crate::NaiveDate`].
  fn num_days_in_month(&self) -> Option<u8> {
    crate::NaiveDate::month_length(self.year(), self.month())
  }
}

/// The common set of methods for time component.
pub trait Timelike: Sized {
  /// Returns the hour number from 0 to 23.
  fn hour(&self) -> u32;

  /// Returns the hour number from 1 to 12 with a boolean flag,
  /// which is false for AM and true for PM.
  #[inline]
  fn hour12(&self) -> (bool, u32) {
    let hour = self.hour();
    let mut hour12 = hour.rem_euclid(12);
    if hour12 == 0 {
      hour12 = 12;
    }
    (hour >= 12, hour12)
  }

  /// Returns the minute number from 0 to 59.
  fn minute(&self) -> u32;

  /// Returns the second number from 0 to 59.
  fn second(&self) -> u32;

  /// Returns the number of nanoseconds since the whole non-leap second.
  /// The range from 1,000,000,000 to 1,999,999,999 represents
  /// the [leap second](./naive/struct.NaiveTime.html#leap-second-handling).
  fn nanosecond(&self) -> u32;

  /// Makes a new value with the hour number changed.
  ///
  /// Returns `None` when the resulting value would be invalid.
  fn with_hour(&self, hour: u32) -> Option<Self>;

  /// Makes a new value with the minute number changed.
  ///
  /// Returns `None` when the resulting value would be invalid.
  fn with_minute(&self, min: u32) -> Option<Self>;

  /// Makes a new value with the second number changed.
  ///
  /// Returns `None` when the resulting value would be invalid.
  /// As with the [`second`](#tymethod.second) method,
  /// the input range is restricted to 0 through 59.
  fn with_second(&self, sec: u32) -> Option<Self>;

  /// Makes a new value with nanoseconds since the whole non-leap second changed.
  ///
  /// Returns `None` when the resulting value would be invalid.
  /// As with the [`nanosecond`](#tymethod.nanosecond) method,
  /// the input range can exceed 1,000,000,000 for leap seconds.
  fn with_nanosecond(&self, nano: u32) -> Option<Self>;

  /// Returns the number of non-leap seconds past the last midnight.
  ///
  /// Every value in 00:00:00-23:59:59 maps to an integer in 0-86399.
  ///
  /// This method is not intended to provide the real number of seconds since midnight on a given
  /// day. It does not take things like DST transitions into account.
  #[inline]
  fn num_seconds_from_midnight(&self) -> u32 {
    self
      .hour()
      .saturating_mul(3600)
      .saturating_add(self.minute().saturating_mul(60))
      .saturating_add(self.second())
  }
}

#[cfg(test)]
mod tests {
  use super::Datelike as _;
  use super::Timelike as _;
  use crate::DateTime;
  use crate::Days;
  use crate::FixedOffset;
  use crate::NaiveDate;

  /// Each zoned instant with its era, Common Era day count and seconds since local midnight.
  type EraReadings = Option<[(DateTime<FixedOffset>, (bool, u32), Option<i32>, u32); 2]>;

  #[test]
  fn trait_defaults_follow_the_local_calendar_across_the_common_era() -> crate::PredicateTest<EraReadings> {
    let observations = (|| {
      let utc = NaiveDate::from_ymd_opt(1, 1, 1)?.and_hms_opt(0, 30, 0)?.and_utc();
      let before = utc.with_timezone(&FixedOffset::west_opt(3600)?).ok()?;
      let after = utc.fixed_offset();
      Some([before, after].map(|clock| (clock, clock.year_ce(), clock.num_days_from_ce(), clock.num_seconds_from_midnight())))
    })();
    strict_test_support::ensure_that(
      observations,
      "the same instant falls on the last BCE day west of UTC and the first CE day in UTC",
      |readings| {
        readings.as_ref().is_some_and(
          |&[
            (before, earlier_era, earlier_day, earlier_seconds),
            (after, later_era, later_day, later_seconds),
          ]| {
            before.to_utc() == after.to_utc()
              && before.date_naive() == NaiveDate::from_ymd_opt(0, 12, 31)
              && after.date_naive() == NaiveDate::from_ymd_opt(1, 1, 1)
              && (earlier_era, earlier_day, earlier_seconds) == ((false, 1), Some(0), 84_600)
              && (later_era, later_day, later_seconds) == ((true, 1), Some(1), 1_800)
          },
        )
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// January and midyear dates retain both their library counts and the independent Gregorian
  /// calculation.
  type CommonEraYear = (i32, [Option<(NaiveDate, Option<i32>, i64)>; 2]);

  #[test]
  fn test_num_days_from_ce_against_alternative_impl() -> Result<(), strict_test_support::PredicateFailure<CommonEraYear>> {
    let reference = |day: NaiveDate| {
      // Count complete years and Gregorian leap days before this ordinal, including years BCE.
      let completed = i64::from(day.year()).saturating_sub(1);
      completed
        .saturating_mul(365)
        .saturating_add(completed.div_euclid(4))
        .saturating_sub(completed.div_euclid(100))
        .saturating_add(completed.div_euclid(400))
        .saturating_add(i64::from(day.ordinal()))
    };
    (NaiveDate::MIN.year()..=NaiveDate::MAX.year()).try_for_each(|year| {
      let january = NaiveDate::from_ymd_opt(year, 1, 1);
      let samples = [january, january.and_then(|first| first + Days::new(133))]
        .map(|day| day.map(|calendar_day| (calendar_day, calendar_day.num_days_from_ce(), reference(calendar_day))));
      strict_test_support::ensure_that(
        (year, samples),
        "both dates agree with independent Gregorian leap-day counts",
        |&(_, days)| {
          days
            .iter()
            .all(|day| day.is_some_and(|(_, actual, expected)| actual.map(i64::from) == Some(expected)))
        },
      )
      .map(drop)
    })
  }

  #[test]
  fn test_num_days_in_month() -> crate::ComparisonTest<[Option<u8>; 5]> {
    let february = NaiveDate::from_ymd_opt(2004, 2, 1);
    let following = february.and_then(|day| day.with_year(2005));
    let march = following.and_then(|day| day.with_month(3));
    let outside = |utc: DateTime<crate::Utc>, seconds| {
      let offset = FixedOffset::east_opt(seconds)?;
      let Ok(zoned) = utc.with_timezone(&offset);
      zoned.num_days_in_month()
    };
    let actual = [
      february.and_then(|day| day.num_days_in_month()),
      following.and_then(|day| day.num_days_in_month()),
      march.and_then(|day| day.num_days_in_month()),
      outside(DateTime::<crate::Utc>::MIN_UTC, -1),
      outside(DateTime::<crate::Utc>::MAX_UTC, 1),
    ];
    strict_test_support::ensure_eq(
      actual,
      [Some(29), Some(28), Some(31), None, None],
      "month lengths and both out-of-range local years",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
