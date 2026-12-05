//! Date and time types unconcerned with timezones.
//!
//! They are primarily building blocks for other types
//! (e.g. [`TimeZone`](../offset/trait.TimeZone.html)),
//! but can be also used for the simpler date and time handling.

use core::fmt;
use core::hash::Hash;
use core::hash::Hasher;
use core::ops::RangeInclusive;

use crate::Weekday;
use crate::try_opt;

/// Build the two formatting entry points from the civil fields each naive type holds.
#[cfg(feature = "alloc")]
macro_rules! naive_formatters {
  ($receiver:ident, $date:expr, $time:expr, $items_description:literal, $pattern_description:literal) => {
    #[doc = $items_description]
    ///
    /// See [`Self::format_with_pattern`] for formatting directly from a pattern string.
    /// The item iterator must be `Clone` because a delayed formatter can be rendered repeatedly.
    /// The [`DelayedFormat` examples](crate::format::DelayedFormat#examples) show both writer APIs.
    #[inline]
    #[must_use]
    pub const fn format_with_items<'a, I, B>($receiver, items: I) -> $crate::format::DelayedFormat<I>
    where
      I: Iterator<Item = B> + Clone,
      B: core::borrow::Borrow<$crate::format::Item<'a>>,
    {
      $crate::format::DelayedFormat::new($date, $time, items)
    }

    #[doc = $pattern_description]
    ///
    /// See [`format::strftime`](crate::format::strftime) for the supported escape sequences.
    /// The pattern is evaluated when writing. Use [`DelayedFormat::write_to`](crate::format::DelayedFormat::write_to)
    /// to handle invalid directives and writer errors explicitly.
    #[inline]
    #[must_use]
    #[allow(clippy::single_call_fn, reason = "exposes pattern-based delayed formatting on this naive type alongside the iterator-based formatting API")]
    pub const fn format_with_pattern(self, fmt: &str) -> $crate::format::DelayedFormat<$crate::format::StrftimeItems<'_>> {
      self.format_with_items($crate::format::StrftimeItems::new(fmt))
    }
  };
}

pub(crate) mod date;
pub(crate) mod datetime;
mod internals;
pub(crate) mod isoweek;
pub(crate) mod time;

/// ISO 8601 calendar or week year, with an explicit sign outside the four-digit range.
struct IsoYear(i32);

impl fmt::Display for IsoYear {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    let year = self.0;
    if (0..=9999).contains(&year) {
      write!(formatter, "{year:04}")
    } else {
      write!(formatter, "{year:+05}")
    }
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for IsoYear {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    let year = self.0;
    if (0..=9999).contains(&year) {
      defmt::write!(formatter, "{:04}", year);
    } else {
      let sign = if year.is_negative() { '-' } else { '+' };
      defmt::write!(formatter, "{}{:04}", sign, year.unsigned_abs());
    }
  }
}

pub use self::date::NaiveDate;
pub use self::date::NaiveDateDaysIterator;
pub use self::date::NaiveDateWeeksIterator;
pub use self::datetime::NaiveDateTime;
#[cfg(feature = "__internal_bench")]
#[doc(hidden)]
pub use self::internals::YearFlags as __BenchYearFlags;
pub use self::isoweek::IsoWeek;
pub use self::time::NaiveTime;

/// First representable calendar date.
#[deprecated(since = "0.4.20", note = "Use NaiveDate::MIN instead")]
pub const MIN_DATE: NaiveDate = NaiveDate::MIN;
/// Last representable calendar date.
#[deprecated(since = "0.4.20", note = "Use NaiveDate::MAX instead")]
pub const MAX_DATE: NaiveDate = NaiveDate::MAX;
/// First representable naive datetime.
#[deprecated(since = "0.4.20", note = "Use NaiveDateTime::MIN instead")]
pub const MIN_DATETIME: NaiveDateTime = NaiveDateTime::MIN;
/// Last representable naive datetime.
#[deprecated(since = "0.4.20", note = "Use NaiveDateTime::MAX instead")]
pub const MAX_DATETIME: NaiveDateTime = NaiveDateTime::MAX;

/// A week represented by a [`NaiveDate`] and a [`Weekday`] which is the first
/// day of the week.
#[derive(Clone, Copy, Debug, Eq)]
pub struct NaiveWeek {
  /// A representable date within this week.
  anchor: NaiveDate,
  /// Weekday chosen as the start of the interval.
  start:  Weekday,
}

#[cfg(feature = "defmt")]
crate::defmt_fields!(NaiveWeek, "NaiveWeek {{ anchor: {:?}, start: {:?} }}", anchor, start);

impl NaiveWeek {
  /// The week containing `anchor`, using `start` as its first weekday.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps NaiveWeek's anchor and first-weekday representation private while allowing NaiveDate to construct it"
  )]
  pub(crate) const fn new(anchor: NaiveDate, start: Weekday) -> Self {
    Self {
      anchor,
      start,
    }
  }

  /// Distance from the first weekday to the anchor, in the inclusive range zero through six.
  const fn days_since_start(self) -> i32 {
    self.anchor.calendar_weekday().days_since(self.start).cast_signed()
  }

  /// The mathematical start day relative to the Unix epoch, including the six days just before the
  /// calendar range.
  const fn first_epoch_day(self) -> i32 {
    self.anchor.to_epoch_days().saturating_sub(self.days_since_start())
  }

  /// Returns the first day, or `None` if it precedes [`NaiveDate::MIN`].
  ///
  /// ```
  /// use chrono::NaiveDate;
  /// use chrono::Weekday;
  /// # fn main() -> impl std::process::Termination {
  /// let anchor = NaiveDate::from_ymd_opt(2022, 4, 18);
  /// let endpoints = anchor.map(|day| {
  ///   let week = day.week(Weekday::Mon);
  ///   (week.checked_first_day(), week.checked_last_day())
  /// });
  /// strict_test_support::ensure_eq(
  ///   endpoints,
  ///   Some((
  ///     NaiveDate::from_ymd_opt(2022, 4, 18),
  ///     NaiveDate::from_ymd_opt(2022, 4, 24),
  ///   )),
  ///   "Monday starts the week and Sunday ends it",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_first_day(self) -> Option<NaiveDate> {
    // Calculate from the anchor directly. The last day can lie beyond NaiveDate::MAX while
    // the first day is still representable.
    self.anchor.add_days(self.days_since_start().saturating_neg())
  }

  /// Returns the last day, or `None` if it follows [`NaiveDate::MAX`].
  ///
  /// See [`Self::checked_first_day`] for an example of obtaining both endpoints.
  #[must_use]
  pub const fn checked_last_day(self) -> Option<NaiveDate> {
    // The first day can precede NaiveDate::MIN. The anchor still gives the distance to the
    // independently representable last day.
    self.anchor.add_days(6_i32.saturating_sub(self.days_since_start()))
  }

  /// Returns the inclusive seven-day range when both endpoints fit in [`NaiveDate`].
  ///
  /// ```
  /// use chrono::Datelike;
  /// use chrono::NaiveDate;
  /// # fn main() -> impl std::process::Termination {
  /// let maximum = NaiveDate::MAX;
  /// let range = maximum.week(maximum.weekday()).checked_days();
  /// strict_test_support::ensure_eq(
  ///   range,
  ///   None,
  ///   "a week starting at the last date extends beyond the calendar",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn checked_days(self) -> Option<RangeInclusive<NaiveDate>> {
    Some(try_opt!(self.checked_first_day())..=try_opt!(self.checked_last_day()))
  }
}

impl PartialEq for NaiveWeek {
  fn eq(&self, other: &Self) -> bool {
    self.first_epoch_day() == other.first_epoch_day()
  }
}

impl Hash for NaiveWeek {
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.first_epoch_day().hash(state);
  }
}

/// A duration in calendar days.
///
/// Across a timezone transition, adding a calendar day to a `DateTime` preserves the local clock time when it exists. A day constructed with [`TimeDelta::try_days`](crate::TimeDelta::try_days) represents exactly 86,400 seconds.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub struct Days(pub(crate) u64);

#[cfg(feature = "defmt")]
crate::defmt_fields!(Days, "Days({=u64})", 0);

impl Days {
  /// An unsigned day count that fits a signed calendar displacement.
  const fn to_i32(self) -> Option<i32> {
    let count = try_opt!(crate::narrow_i32(self.0.cast_signed()));
    if count.is_negative() { None } else { Some(count) }
  }

  #[must_use]
  /// Construct a new `Days` from a number of days
  pub const fn new(num: u64) -> Self {
    Self(num)
  }
}

/// Serialization/Deserialization of `NaiveDateTime` in alternate formats
///
/// The various modules in here are intended to be used with serde's [`with` annotation] to
/// serialize as something other than the default ISO 8601 format.
///
/// [`with` annotation]: https://serde.rs/field-attrs.html#with
#[cfg(feature = "serde")]
pub use self::datetime::serde;

#[cfg(test)]
mod tests {
  //! Unsigned calendar shifts and weekday-relative boundaries, equality, and hashing throughout the
  //! supported calendar.
  use core::hash::BuildHasher as _;
  use core::hash::BuildHasherDefault;
  use core::ops::RangeInclusive;
  use std::collections::HashSet;
  use std::collections::hash_map::DefaultHasher;

  use strict_test_support::ensure_that;

  use super::NaiveWeek;
  use super::internals::YearFlags;
  use crate::Datelike as _;
  use crate::Days;
  use crate::NaiveDate;
  use crate::Weekday;

  /// The requested day count and both outcomes from shifting the same anchor.
  type DayShifts = (u64, Option<(Option<NaiveDate>, Option<NaiveDate>)>);

  #[test]
  fn unsigned_day_shifts_reject_counts_that_could_wrap_to_small_deltas() -> crate::ComparisonTest<[DayShifts; 4]> {
    let anchor = NaiveDate::from_ymd_opt(2024, 2, 29);
    let counts = [
      (0, Some((anchor, anchor))),
      (1, Some((NaiveDate::from_ymd_opt(2024, 3, 1), NaiveDate::from_ymd_opt(2024, 2, 28)))),
      (4_294_967_297, Some((None, None))),
      (u64::MAX, Some((None, None))),
    ];
    let observed = counts.map(|(count, _)| {
      let days = Days::new(count);
      (count, anchor.map(|day| (day.checked_add_days(days), day.checked_sub_days(days))))
    });
    strict_test_support::ensure_eq(
      observed,
      counts,
      "an unsigned day count must never wrap to a different calendar displacement",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Reference year, packed dominical flags, January 1 weekday, February length, and ISO weeks.
  pub(super) type YearClass = (i32, YearFlags, Weekday, u32, u32);

  /// One reference year for each combination of weekday and leap status.
  pub(super) const YEAR_CLASSES: [YearClass; 14] = [
    (2006, YearFlags(0o15), Weekday::Sun, 28, 52),
    (2005, YearFlags(0o14), Weekday::Sat, 28, 52),
    (2010, YearFlags(0o13), Weekday::Fri, 28, 52),
    (2009, YearFlags(0o12), Weekday::Thu, 28, 53),
    (2003, YearFlags(0o11), Weekday::Wed, 28, 52),
    (2002, YearFlags(0o17), Weekday::Tue, 28, 52),
    (2001, YearFlags(0o16), Weekday::Mon, 28, 52),
    (2012, YearFlags(0o05), Weekday::Sun, 29, 52),
    (2000, YearFlags(0o04), Weekday::Sat, 29, 52),
    (2016, YearFlags(0o03), Weekday::Fri, 29, 52),
    (2004, YearFlags(0o02), Weekday::Thu, 29, 53),
    (2020, YearFlags(0o01), Weekday::Wed, 29, 53),
    (2008, YearFlags(0o07), Weekday::Tue, 29, 52),
    (2024, YearFlags(0o06), Weekday::Mon, 29, 52),
  ];

  /// The input and the three public boundary observations for a week.
  #[derive(Debug)]
  struct WeekBounds {
    /// Representable day used to select the week.
    anchor: NaiveDate,
    /// Requested first weekday.
    origin: Weekday,
    /// First representable endpoint, if available.
    first:  Option<NaiveDate>,
    /// Last representable endpoint, if available.
    last:   Option<NaiveDate>,
    /// Range returned by the public seven-day query.
    range:  Option<RangeInclusive<NaiveDate>>,
  }

  impl WeekBounds {
    /// Read all three boundary queries through the public constructor.
    fn observe(anchor: NaiveDate, origin: Weekday) -> Self {
      let week = anchor.week(origin);
      Self {
        anchor,
        origin,
        first: week.checked_first_day(),
        last: week.checked_last_day(),
        range: week.checked_days(),
      }
    }

    /// Compare each endpoint, the full range and its relation to the anchor.
    fn agrees(&self, first: Option<NaiveDate>, last: Option<NaiveDate>) -> bool {
      self.first == first
        && self.last == last
        && self.range == first.zip(last).map(|(start, end)| start..=end)
        && self.first.is_none_or(|start| start.weekday() == self.origin)
        && self.range.as_ref().is_none_or(|range| range.contains(&self.anchor))
    }
  }

  /// Observed week and the two expected calendar dates.
  type BoundaryCase = (Option<WeekBounds>, Option<NaiveDate>, Option<NaiveDate>);

  #[test]
  fn week_starts_on_each_selected_weekday() -> crate::PredicateTest<[BoundaryCase; 7]> {
    let anchor = NaiveDate::from_ymd_opt(2022, 5, 18);
    let cases = [
      (Weekday::Mon, 16, 22),
      (Weekday::Tue, 17, 23),
      (Weekday::Wed, 18, 24),
      (Weekday::Thu, 12, 18),
      (Weekday::Fri, 13, 19),
      (Weekday::Sat, 14, 20),
      (Weekday::Sun, 15, 21),
    ]
    .map(|(origin, first, last)| {
      (
        anchor.map(|day| WeekBounds::observe(day, origin)),
        NaiveDate::from_ymd_opt(2022, 5, first),
        NaiveDate::from_ymd_opt(2022, 5, last),
      )
    });
    ensure_that(cases, "all seven week origins bound the anchor", |rows| {
      rows.iter().all(|&(ref observed, first, last)| {
        first.is_some() && last.is_some() && observed.as_ref().is_some_and(|week| week.agrees(first, last))
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// A week anchored at a calendar limit and its independently available endpoints.
  type EndpointCase = (WeekBounds, Option<NaiveDate>, Option<NaiveDate>);

  #[test]
  fn week_boundaries_at_calendar_endpoints_are_independent() -> crate::PredicateTest<[EndpointCase; 4]> {
    let minimum = NaiveDate::MIN;
    let maximum = NaiveDate::MAX;
    let cases = [
      (
        WeekBounds::observe(minimum, minimum.weekday()),
        Some(minimum),
        minimum + Days::new(6),
      ),
      (WeekBounds::observe(minimum, minimum.weekday().pred()), None, minimum + Days::new(5)),
      (
        WeekBounds::observe(maximum, maximum.weekday().succ()),
        maximum - Days::new(6),
        Some(maximum),
      ),
      (WeekBounds::observe(maximum, maximum.weekday()), Some(maximum), None),
    ];
    ensure_that(
      cases,
      "each week endpoint remains available when the other exceeds the calendar",
      |rows| rows.iter().all(|&(ref observed, first, last)| observed.agrees(first, last)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Each pair, its expected identity, both hash results and the number of distinct keys.
  type Identity = (NaiveWeek, NaiveWeek, bool, [u64; 2], usize);

  #[test]
  fn equality_and_hashing_use_the_first_calendar_day_even_outside_the_range() -> crate::PredicateTest<Option<[Identity; 5]>> {
    let observe = || {
      let hasher = BuildHasherDefault::<DefaultHasher>::default();
      let thursday = NaiveDate::from_ymd_opt(2025, 4, 3)?;
      let friday = NaiveDate::from_ymd_opt(2025, 4, 4)?;
      let monday = thursday.week(Weekday::Mon);
      let next = friday.week(Weekday::Mon);
      let sunday = thursday.week(Weekday::Sun);
      let minimum = NaiveDate::MIN;
      let start = minimum.weekday().pred();
      let clipped = minimum.week(start);
      let same = (minimum + Days::new(1))?.week(start);
      let different = minimum.week(start.pred());
      Some(
        [
          (monday, next, true),
          (monday, sunday, false),
          (next, sunday, false),
          (clipped, same, true),
          (clipped, different, false),
        ]
        .map(|(left, right, equal)| {
          let digests = [left, right].map(|week| hasher.hash_one(week));
          let keys: HashSet<_, BuildHasherDefault<DefaultHasher>> = [left, right].into_iter().collect();
          (left, right, equal, digests, keys.len())
        }),
      )
    };
    let identical = |&(left, right, equal, [left_hash, right_hash], keys): &Identity| {
      (left == right) == equal && (!equal || left_hash == right_hash) && keys == if equal { 1 } else { 2 }
    };
    ensure_that(observe(), "weeks with the same start are equal hash keys", |rows| {
      rows.as_ref().is_some_and(|cases| cases.iter().all(identical))
    })
    .map(drop)
    .map_err(Box::new)
  }
}
