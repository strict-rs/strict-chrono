use core::fmt;
use core::fmt::Debug;
use core::iter::FusedIterator;

use crate::Weekday;

/// A collection of [`Weekday`]s stored as a single byte.
///
/// This type is `Copy` and provides efficient set-like and slice-like operations.
/// Many operations are `const` as well.
///
/// Bit positions zero through six correspond to Monday through Sunday. The high bit is zero.
#[derive(Clone, Copy, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
#[must_use]
pub struct WeekdaySet(u8);

impl WeekdaySet {
  /// Create a `WeekdaySet` from an array of [`Weekday`]s.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let sets = [
  ///   WeekdaySet::from_array([]),
  ///   WeekdaySet::from_array([Mon]),
  ///   WeekdaySet::from_array([Mon, Tue, Wed, Thu, Fri, Sat, Sun]),
  /// ];
  /// let expected = [WeekdaySet::EMPTY, WeekdaySet::single(Mon), WeekdaySet::ALL];
  /// strict_test_support::ensure_eq(sets, expected, "empty, singleton, and full week").map(drop)
  /// # }
  /// ```
  pub const fn from_array<const COUNT: usize>(days: [Weekday; COUNT]) -> Self {
    let mut set = Self::EMPTY;
    let mut remaining = days.as_slice();
    while let Some((&weekday, tail)) = remaining.split_first() {
      set = set.union(Self::single(weekday));
      remaining = tail;
    }
    set
  }

  /// Create a `WeekdaySet` from a single [`Weekday`].
  pub const fn single(weekday: Weekday) -> Self {
    Self(1_u8.wrapping_shl(weekday.num_days_from_monday()))
  }

  /// Returns `Some(day)` if this collection contains exactly one day.
  ///
  /// Returns `None` otherwise.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let sets = [
  ///   WeekdaySet::single(Mon),
  ///   WeekdaySet::from_array([Mon, Tue]),
  ///   WeekdaySet::EMPTY,
  ///   WeekdaySet::ALL,
  /// ];
  /// strict_test_support::ensure_eq(
  ///   sets.map(WeekdaySet::single_day),
  ///   [Some(Mon), None, None, None],
  ///   "a set has a single day only when its size is one",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn single_day(self) -> Option<Weekday> {
    if self.0.is_power_of_two() { self.first() } else { None }
  }

  /// Adds a day to the collection.
  ///
  /// Returns `true` if the day was new to the collection.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let mut weekdays = WeekdaySet::single(Mon);
  /// let inserted = [weekdays.insert(Tue), weekdays.insert(Tue)];
  /// strict_test_support::ensure_eq(
  ///   (inserted, weekdays),
  ///   ([true, false], WeekdaySet::from_array([Mon, Tue])),
  ///   "inserting the same day twice changes the set once",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn insert(&mut self, day: Weekday) -> bool {
    if self.contains(day) {
      return false;
    }

    self.0 |= Self::single(day).0;
    true
  }

  /// Removes a day from the collection.
  ///
  /// Returns `true` if the collection did contain the day.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let mut weekdays = WeekdaySet::single(Mon);
  /// let removed = [weekdays.remove(Mon), weekdays.remove(Mon)];
  /// strict_test_support::ensure_eq(
  ///   (removed, weekdays),
  ///   ([true, false], WeekdaySet::EMPTY),
  ///   "removing the same day twice changes the set once",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn remove(&mut self, day: Weekday) -> bool {
    if self.contains(day) {
      self.0 &= !Self::single(day).0;
      return true;
    }

    false
  }

  /// Returns `true` if `other` contains all days in `self`.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Weekday::Mon;
  /// use chrono::Weekday::Tue;
  /// use chrono::WeekdaySet;
  /// let monday = WeekdaySet::single(Mon);
  /// let subsets = [
  ///   monday.is_subset(WeekdaySet::ALL),
  ///   monday.is_subset(WeekdaySet::EMPTY),
  ///   WeekdaySet::EMPTY.is_subset(monday),
  /// ];
  /// let present = [
  ///   monday.contains(Mon),
  ///   WeekdaySet::from_array([Mon, Tue]).contains(Tue),
  ///   monday.contains(Tue),
  /// ];
  /// strict_test_support::ensure_eq(
  ///   (subsets, present),
  ///   ([true, false, true], [true, true, false]),
  ///   "membership for whole subsets and individual days",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn is_subset(self, other: Self) -> bool {
    self.intersection(other).0 == self.0
  }

  /// Returns days that are in both `self` and `other`.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::Weekday::Mon;
  /// use chrono::Weekday::Tue;
  /// use chrono::WeekdaySet;
  /// let monday = WeekdaySet::single(Mon);
  /// let cases = [
  ///   (monday, monday),
  ///   (monday, WeekdaySet::single(Tue)),
  ///   (WeekdaySet::ALL, monday),
  ///   (WeekdaySet::ALL, WeekdaySet::EMPTY),
  /// ];
  /// let results = cases.map(|(left, right)| (left.intersection(right), left.union(right)));
  /// strict_test_support::ensure_eq(
  ///   results,
  ///   [
  ///     (monday, monday),
  ///     (WeekdaySet::EMPTY, WeekdaySet::from_array([Mon, Tue])),
  ///     (monday, WeekdaySet::ALL),
  ///     (WeekdaySet::EMPTY, WeekdaySet::ALL),
  ///   ],
  ///   "days in both sets and days in either set",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn intersection(self, other: Self) -> Self {
    Self(self.0 & other.0)
  }

  /// Returns days that are in either `self` or `other`.
  ///
  /// See [`Self::intersection`] for an example comparing both operations.
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the union of two weekday sets and folds iterated weekdays with the same set operation"
  )]
  pub const fn union(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }

  /// Returns days that are in `self` or `other` but not in both.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let monday = WeekdaySet::single(Mon);
  /// let exclusive = [
  ///   monday.symmetric_difference(monday),
  ///   monday.symmetric_difference(WeekdaySet::single(Tue)),
  ///   WeekdaySet::ALL.symmetric_difference(monday),
  ///   WeekdaySet::ALL.symmetric_difference(WeekdaySet::EMPTY),
  /// ];
  /// let expected = [
  ///   WeekdaySet::EMPTY,
  ///   WeekdaySet::from_array([Mon, Tue]),
  ///   WeekdaySet::from_array([Tue, Wed, Thu, Fri, Sat, Sun]),
  ///   WeekdaySet::ALL,
  /// ];
  /// strict_test_support::ensure_eq(exclusive, expected, "days present in exactly one set").map(drop)
  /// # }
  /// ```
  pub const fn symmetric_difference(self, other: Self) -> Self {
    Self(self.0 ^ other.0)
  }

  /// Returns days that are in `self` but not in `other`.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let monday = WeekdaySet::single(Mon);
  /// let difference = [
  ///   monday.difference(monday),
  ///   monday.difference(WeekdaySet::single(Tue)),
  ///   WeekdaySet::EMPTY.difference(monday),
  /// ];
  /// strict_test_support::ensure_eq(
  ///   difference,
  ///   [WeekdaySet::EMPTY, monday, WeekdaySet::EMPTY],
  ///   "days remaining after set subtraction",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub const fn difference(self, other: Self) -> Self {
    Self(self.0 & !other.0)
  }

  /// Get the first day in the collection, starting from Monday.
  ///
  /// Returns `None` if the collection is empty.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let sets = [
  ///   WeekdaySet::single(Mon),
  ///   WeekdaySet::single(Tue),
  ///   WeekdaySet::single(Sun),
  ///   WeekdaySet::from_array([Mon, Tue]),
  ///   WeekdaySet::ALL,
  ///   WeekdaySet::EMPTY,
  /// ];
  /// strict_test_support::ensure_eq(
  ///   sets.map(|set| (set.first(), set.last())),
  ///   [
  ///     (Some(Mon), Some(Mon)),
  ///     (Some(Tue), Some(Tue)),
  ///     (Some(Sun), Some(Sun)),
  ///     (Some(Mon), Some(Tue)),
  ///     (Some(Mon), Some(Sun)),
  ///     (None, None),
  ///   ],
  ///   "first and last days in Monday-first order",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn first(self) -> Option<Weekday> {
    Weekday::from_monday_index(self.0.trailing_zeros())
  }

  /// Get the last day in the collection, starting from Sunday.
  ///
  /// Returns `None` if the collection is empty.
  ///
  /// See [`Self::first`] for an example of both ends of the same collections.
  #[must_use]
  pub const fn last(self) -> Option<Weekday> {
    match self.0.checked_ilog2() {
      Some(index) => Weekday::from_monday_index(index),
      None => None,
    }
  }

  /// Split the collection in two at the given day.
  ///
  /// Returns a tuple `(before, after)`. `before` contains all days starting from Monday
  /// up to but __not__ including `weekday`. `after` contains all days starting from `weekday`
  /// up to and including Sunday.
  const fn split_at(self, weekday: Weekday) -> (Self, Self) {
    let days_before = Self::single(weekday).0.wrapping_sub(1);
    let days_after = Self::ALL.0 & !days_before;
    (Self(self.0 & days_before), Self(self.0 & days_after))
  }

  /// Iterate over the [`Weekday`]s in the collection starting from a given day.
  ///
  /// Forward iteration wraps from Sunday to Monday if necessary. Reverse iteration visits
  /// the same sequence from its end. Both directions consume the same remaining days, so
  /// alternating them never yields a day twice. The iterator's length counts the days still
  /// available from either end.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let weekdays = WeekdaySet::from_array([Mon, Wed, Fri]);
  /// let mut iter = weekdays.iter(Wed);
  /// strict_test_support::ensure_eq(
  ///   [iter.next(), iter.next(), iter.next(), iter.next()],
  ///   [Some(Wed), Some(Fri), Some(Mon), None],
  ///   "iteration wraps once and then ends",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn iter(self, start: Weekday) -> WeekdaySetIter {
    WeekdaySetIter {
      days: self,
      start,
    }
  }

  /// Returns `true` if the collection contains the given day.
  ///
  /// See [`Self::is_subset`] for examples of checking individual days and subsets.
  #[must_use]
  pub const fn contains(self, day: Weekday) -> bool {
    self.0 & Self::single(day).0 != 0
  }

  /// Returns `true` if the collection is empty.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::{Weekday, WeekdaySet};
  /// let sets = [WeekdaySet::EMPTY, WeekdaySet::single(Weekday::Mon)];
  /// strict_test_support::ensure_eq(sets.map(WeekdaySet::is_empty), [true, false], "empty set")
  ///   .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn is_empty(self) -> bool {
    self.0 == 0
  }
  /// Returns the number of days in the collection.
  ///
  /// # Example
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// # use chrono::WeekdaySet;
  /// use chrono::Weekday::*;
  /// let sets = [
  ///   WeekdaySet::single(Mon),
  ///   WeekdaySet::from_array([Mon, Wed, Fri]),
  ///   WeekdaySet::ALL,
  /// ];
  /// strict_test_support::ensure_eq(sets.map(WeekdaySet::len), [1, 3, 7], "set size").map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn len(self) -> u8 {
    let mut bits = self.0;
    let mut count = 0_u8;
    while bits != 0 {
      bits &= bits.wrapping_sub(1);
      count = count.saturating_add(1);
    }
    count
  }

  /// An empty `WeekdaySet`.
  pub const EMPTY: Self = Self(0b000_0000);
  /// A `WeekdaySet` containing all seven `Weekday`s.
  pub const ALL: Self = Self(0b111_1111);
}

/// Print the underlying bitmask, padded to 7 bits.
///
/// # Example
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::WeekdaySet;
/// use chrono::Weekday::*;
/// let sets = [WeekdaySet::single(Mon), WeekdaySet::single(Tue), WeekdaySet::ALL];
/// strict_test_support::ensure_eq(
///   sets.map(|days| format!("{days:?}")),
///   ["WeekdaySet(0000001)", "WeekdaySet(0000010)", "WeekdaySet(1111111)"].map(str::to_owned),
///   "seven-bit debug representation",
/// )
/// .map(drop)
/// # }
/// ```
impl Debug for WeekdaySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "WeekdaySet({:0>7b})", self.0)
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for WeekdaySet {
  fn format(&self, f: defmt::Formatter<'_>) {
    defmt::write!(
      f,
      "WeekdaySet({}{}{}{}{}{}{})",
      0x1 & (self.0 >> 6),
      0x1 & (self.0 >> 5),
      0x1 & (self.0 >> 4),
      0x1 & (self.0 >> 3),
      0x1 & (self.0 >> 2),
      0x1 & (self.0 >> 1),
      0x1 & self.0,
    );
  }
}

/// An iterator over a collection of weekdays, starting from a given day.
///
/// See [`WeekdaySet::iter()`].
#[derive(Debug, Clone)]
pub struct WeekdaySetIter {
  /// Days that have not yet been yielded from either end.
  days:  WeekdaySet,
  /// First weekday in the iteration order.
  start: Weekday,
}

impl WeekdaySetIter {
  /// Choose from the Monday-based partitions and remove the returned day.
  ///
  /// The second partition includes the starting day. Forward iteration visits that
  /// partition first, and reverse iteration visits the preceding partition first. Both
  /// directions remove from the same remainder so mixed iteration never repeats a day.
  fn take_day(&mut self, choose: impl FnOnce(WeekdaySet, WeekdaySet) -> Option<Weekday>) -> Option<Weekday> {
    let (before, after) = self.days.split_at(self.start);
    let day = choose(before, after)?;
    self.days.remove(day).then_some(day)
  }
}

impl Iterator for WeekdaySetIter {
  type Item = Weekday;

  fn next(&mut self) -> Option<Self::Item> {
    self.take_day(|before, after| after.first().or_else(|| before.first()))
  }
}

impl DoubleEndedIterator for WeekdaySetIter {
  fn next_back(&mut self) -> Option<Self::Item> {
    self.take_day(|before, after| before.last().or_else(|| after.last()))
  }
}

impl ExactSizeIterator for WeekdaySetIter {
  fn len(&self) -> usize {
    self.days.len().into()
  }
}

impl FusedIterator for WeekdaySetIter {}

/// Print the collection as a slice-like list of weekdays.
///
/// # Example
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::WeekdaySet;
/// use chrono::Weekday::*;
/// let sets = [
///   WeekdaySet::EMPTY,
///   WeekdaySet::single(Mon),
///   WeekdaySet::from_array([Mon, Fri, Sun]),
/// ];
/// strict_test_support::ensure_eq(
///   sets.map(|days| days.to_string()),
///   ["[]", "[Mon]", "[Mon, Fri, Sun]"].map(str::to_owned),
///   "display lists the selected days in order",
/// )
/// .map(drop)
/// # }
/// ```
impl fmt::Display for WeekdaySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "[")?;
    let mut iter = self.iter(Weekday::Mon);
    if let Some(first) = iter.next() {
      write!(f, "{first}")?;
    }
    for weekday in iter {
      write!(f, ", {weekday}")?;
    }
    write!(f, "]")
  }
}

impl FromIterator<Weekday> for WeekdaySet {
  fn from_iter<T: IntoIterator<Item = Weekday>>(iter: T) -> Self {
    iter.into_iter().map(Self::single).fold(Self::EMPTY, Self::union)
  }
}

#[cfg(test)]
mod tests {
  use strict_test_support::ComparisonFailure;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_that;

  use super::WeekdaySet;
  use crate::Weekday;

  /// Independent Monday-first ordering for all seven bits.
  const WEEK: [Weekday; 7] = Weekday::MONDAY_FIRST;

  /// All sets constructible through the public interface.
  fn all_sets() -> impl Iterator<Item = WeekdaySet> {
    (0..=WeekdaySet::ALL.0).map(WeekdaySet)
  }

  #[test]
  fn debug_prints_8th_bit_if_not_zero() -> Result<(), ComparisonFailure<String, &'static str>> {
    ensure_eq(
      format!("{:?}", WeekdaySet(0b1000_0000)),
      "WeekdaySet(10000000)",
      "debug preserves the full underlying mask",
    )
    .map(drop)
  }

  /// Two input sets and the masks produced by the set operations.
  type Operations = Vec<(WeekdaySet, WeekdaySet, [WeekdaySet; 4])>;

  #[test]
  fn bitwise_set_operations_preserve_8th_bit_invariant() -> Result<(), PredicateFailure<Operations>> {
    let outcomes = all_sets()
      .flat_map(|left| {
        all_sets().map(move |right| {
          (left, right, [
            left.union(right),
            left.intersection(right),
            left.symmetric_difference(right),
            left.difference(right),
          ])
        })
      })
      .collect();
    ensure_that(outcomes, "set operations keep the high bit clear", |rows: &Operations| {
      rows.iter().all(|row| row.2.iter().all(|set| set.0 & 0b1000_0000 == 0))
    })
    .map(drop)
  }

  /// A set, its split point, and the expected and actual partitions.
  type Partitions = Vec<(WeekdaySet, Weekday, (WeekdaySet, WeekdaySet), (WeekdaySet, WeekdaySet))>;

  #[test]
  fn split_at_is_equivalent_to_iterating() -> Result<(), PredicateFailure<Partitions>> {
    let outcomes = all_sets()
      .flat_map(|set| {
        WEEK.into_iter().map(move |start| {
          let before = WEEK
            .into_iter()
            .take_while(|day| *day != start)
            .filter(|day| set.contains(*day))
            .collect();
          let after = WEEK
            .into_iter()
            .skip_while(|day| *day != start)
            .filter(|day| set.contains(*day))
            .collect();
          (set, start, (before, after), set.split_at(start))
        })
      })
      .collect();
    ensure_that(
      outcomes,
      "split partitions the calendar week at the requested day",
      |rows: &Partitions| rows.iter().all(|&(_, _, expected, actual)| expected == actual),
    )
    .map(drop)
  }

  /// Remaining length before taking a day from either end of the week.
  type IterationSteps = [(usize, Option<Weekday>); 6];

  #[test]
  fn mixed_iteration_wraps_and_consumes_days_once() -> crate::ComparisonTest<IterationSteps> {
    use Weekday::*;

    let mut days = WeekdaySet::from_array([Mon, Wed, Fri, Sun]).iter(Wed);
    ensure_eq(
      [
        (days.len(), days.next_back()),
        (days.len(), days.next()),
        (days.len(), days.next_back()),
        (days.len(), days.next()),
        (days.len(), days.next_back()),
        (days.len(), days.next()),
      ],
      [
        (4, Some(Mon)),
        (3, Some(Wed)),
        (2, Some(Sun)),
        (1, Some(Fri)),
        (0, None),
        (0, None),
      ],
      "forward and reverse iteration share an exact-size remainder after wrapping",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Membership and subset readings before and after editing a recurring schedule.
  type ScheduleEdits = ([bool; 4], [bool; 2], WeekdaySet, String);

  #[test]
  fn editing_a_schedule_keeps_unique_days_in_calendar_order() -> crate::ComparisonTest<ScheduleEdits> {
    use Weekday::*;

    let mut schedule = WeekdaySet::from_array([Fri, Mon, Fri, Wed]);
    let workweek = WeekdaySet::from_array([Mon, Tue, Wed, Thu, Fri]);
    let edits = [
      schedule.insert(Thu),
      schedule.insert(Thu),
      schedule.remove(Mon),
      schedule.remove(Mon),
    ];
    let subsets = [schedule.is_subset(workweek), workweek.is_subset(schedule)];
    ensure_eq(
      (edits, subsets, schedule, schedule.to_string()),
      (
        [true, false, true, false],
        [true, false],
        WeekdaySet::from_array([Wed, Thu, Fri]),
        String::from("[Wed, Thu, Fri]"),
      ),
      "editing reports only membership changes and renders the remaining weekdays in order",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn count_and_endpoints_match_the_selected_weekdays() -> Result<(), PredicateFailure<Vec<WeekdaySet>>> {
    let endpoints_agree = |set: WeekdaySet| {
      let days: Vec<_> = WEEK.into_iter().filter(|day| set.contains(*day)).collect();
      let single = match days.as_slice() {
        &[day] => Some(day),
        _ => None,
      };
      (set.is_empty(), usize::from(set.len()), set.first(), set.last(), set.single_day())
        == (days.is_empty(), days.len(), days.first().copied(), days.last().copied(), single)
    };
    ensure_that(all_sets().collect(), "set cardinality and endpoints", |sets: &Vec<WeekdaySet>| {
      sets.iter().copied().all(endpoints_agree)
    })
    .map(drop)
  }
}
