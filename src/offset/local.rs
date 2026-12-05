// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! The local (system) time zone.

#[cfg(feature = "rkyv")]
use rkyv::Archive;
#[cfg(feature = "rkyv")]
use rkyv::Deserialize;
#[cfg(feature = "rkyv")]
use rkyv::Serialize;

use super::MappedLocalTime;
use super::TimeZone;
use super::fixed::FixedOffset;
use crate::DateTime;
use crate::Utc;
#[cfg(any(unix, windows, test))]
use crate::naive::NaiveDate;
use crate::naive::NaiveDateTime;

/// Unix local timezone selection and its per-thread cache.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as inner;

#[cfg(any(windows, test))]
mod windows;
#[cfg(windows)]
use windows as inner;

/// Resolve a recurring timezone transition. Both POSIX and Windows number Sunday zero and use
/// occurrence five for the last weekday.
#[cfg(any(unix, windows, test))]
#[allow(
  clippy::single_call_fn,
  reason = "shares the Sunday-zero and last-weekday rules between the independently compiled Windows and POSIX timezone backends"
)]
fn weekday_in_transition_month(year: i32, month: u32, occurrence: u8, sunday_index: u8) -> Option<NaiveDate> {
  let weekday = crate::Weekday::try_from(sunday_index).ok()?.pred();
  let selected = NaiveDate::from_weekday_of_month_opt(year, month, weekday, occurrence);
  if occurrence == 5 {
    selected.or_else(|| NaiveDate::from_weekday_of_month_opt(year, month, weekday, 4))
  } else {
    selected
  }
}

#[cfg(all(any(target_os = "android", target_env = "ohos", test), feature = "clock"))]
mod tz_data;

#[cfg(all(
  not(unix),
  not(windows),
  not(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi"))
  ))
))]
mod inner {
  use crate::FixedOffset;
  use crate::MappedLocalTime;
  use crate::NaiveDateTime;

  pub(super) fn offset_from_utc_datetime(_utc_time: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    MappedLocalTime::Single(FixedOffset::UTC)
  }

  pub(super) fn offset_from_local_datetime(_local_time: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    MappedLocalTime::Single(FixedOffset::UTC)
  }
}

#[cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]
mod inner {
  use js_sys::Date;
  use num_traits::ToPrimitive as _;

  use crate::Datelike as _;
  use crate::FixedOffset;
  use crate::MappedLocalTime;
  use crate::NaiveDateTime;
  use crate::Timelike as _;

  /// Convert the host's minutes west of UTC to a representable Chrono offset.
  fn host_offset(sample: &Date) -> MappedLocalTime<FixedOffset> {
    sample
      .get_timezone_offset()
      .to_i32()
      .and_then(|minutes| minutes.checked_mul(60))
      .and_then(FixedOffset::west_opt)
      .map_or(MappedLocalTime::None, MappedLocalTime::Single)
  }

  /// Resolve the host timezone at the supplied UTC instant.
  pub(super) fn offset_from_utc_datetime(utc: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    host_offset(&Date::from(utc.and_utc()))
  }

  /// Ask JavaScript to interpret local fields, keeping its choice during timezone transitions.
  ///
  /// The host resolves skipped or repeated times according to its own rules. This path
  /// reports the offset that JavaScript selected for the resulting date.
  pub(super) fn offset_from_local_datetime(local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    // The JS constructor maps years 0..99 into the 1900s, and the binding takes an unsigned year.
    // Use the same day of the Gregorian cycle in years 100..499 for either case.
    let year = local.year();
    let host_year = if year < 100 {
      100_u32.saturating_add(year.saturating_sub(100).rem_euclid(400).unsigned_abs())
    } else {
      year.unsigned_abs()
    };
    let fields = [local.month0(), local.day(), local.hour(), local.minute(), local.second()].map(i32::try_from);
    let [Ok(month), Ok(day), Ok(hour), Ok(minute), Ok(second)] = fields else {
      return MappedLocalTime::None;
    };
    // Chrono can represent leap fractions that JavaScript would normalize into the following
    // second. Ask for the offset at the stored whole second without adding the fraction.
    host_offset(&Date::new_with_year_month_day_hr_min_sec(
      host_year, month, day, hour, minute, second,
    ))
  }
}

/// `TZif` timezone tables and POSIX transition rules.
#[cfg(unix)]
mod tz_info;

/// The local timescale.
///
/// Using the [`TimeZone`](./trait.TimeZone.html) methods
/// on the Local struct is the preferred way to construct `DateTime<Local>`
/// instances.
///
/// # Example
///
/// ```
/// use chrono::DateTime;
/// use chrono::Local;
///
/// let reading: DateTime<Local> = Local::try_now()?;
/// println!("{reading}");
/// # Ok::<(), chrono::ClockError>(())
/// ```
#[derive(Copy, Clone, Debug)]
#[cfg_attr(
  feature = "rkyv",
  derive(Archive, Deserialize, Serialize),
  rkyv(compare(PartialEq), derive(Clone, Copy, Debug))
)]
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
pub struct Local;

#[cfg(feature = "defmt")]
impl defmt::Format for Local {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    defmt::write!(formatter, "Local");
  }
}

/// System timezone rules did not identify a unique offset for the supplied instant.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("could not resolve the local timezone offset for {instant}")]
pub struct LocalOffsetError {
  /// The input instant with its originally supplied offset.
  pub instant: DateTime<FixedOffset>,
  /// The full result reported by the system timezone lookup.
  pub offsets: MappedLocalTime<FixedOffset>,
}

impl Local {
  /// Sample the current UTC clock and resolve the local offset for that instant.
  ///
  /// # Errors
  ///
  /// Returns [`crate::ClockError`] with the acquisition or conversion failure, or with the UTC
  /// instant and its offset lookup when the system timezone cannot resolve the sample.
  pub fn try_now() -> Result<DateTime<Self>, crate::ClockError> {
    let utc = Utc::try_now()?;
    utc.with_timezone(&Self).map_err(|failure| crate::ClockError::LocalOffset {
      utc,
      offsets: failure.offsets,
    })
  }

  /// Resolve the host's offset, retaining the complete input if no unique offset is available.
  pub(crate) fn offset_at(instant: DateTime<FixedOffset>) -> Result<FixedOffset, LocalOffsetError> {
    inner::offset_from_utc_datetime(instant.naive_utc())
      .unique()
      .map_err(|offsets| LocalOffsetError {
        instant,
        offsets,
      })
  }
}

impl TimeZone for Local {
  type Offset = FixedOffset;
  type OffsetError = LocalOffsetError;

  fn from_offset(_offset: &FixedOffset) -> Self {
    Self
  }

  fn offset_from_local_datetime(&self, local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    inner::offset_from_local_datetime(local)
  }

  fn offset_from_utc_datetime(&self, utc: NaiveDateTime) -> Result<FixedOffset, Self::OffsetError> {
    Self::offset_at(DateTime::from_naive_utc_and_offset(utc, FixedOffset::UTC))
  }
}

/// A change of offset at a UTC instant.
#[cfg(any(windows, test))]
struct Transition {
  /// Instant at which the rule changes.
  at_utc:        NaiveDateTime,
  /// Offset applied before the change.
  offset_before: FixedOffset,
  /// Offset applied after the change.
  offset_after:  FixedOffset,
}

#[cfg(any(windows, test))]
impl Transition {
  /// Express a local transition in UTC using the offset in effect just before it.
  fn new(transition_local: NaiveDateTime, offset_before: FixedOffset, offset_after: FixedOffset) -> Self {
    // The UTC transition may land just beyond the public calendar limits. The internal buffer
    // retains it for comparing valid wall times that lie on either side of the change.
    Self {
      at_utc: transition_local.overflowing_sub_offset(offset_before),
      offset_before,
      offset_after,
    }
  }
}

/// Find the offsets for a local time using transitions sorted by UTC instant.
///
/// Compare the wall time at each transition under both offsets. The half-open interval between
/// those wall times is skipped if clocks advance and repeated if they turn back. In a fold the
/// pre-transition offset gives the earlier UTC instant.
#[cfg(any(windows, test))]
fn lookup_with_dst_transitions(transitions: &[Transition], local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
  for transition in transitions {
    let before = transition.offset_before;
    let after = transition.offset_after;
    let is_fold = before.local_minus_utc() > after.local_minus_utc();
    let (early_offset, late_offset) = if is_fold { (after, before) } else { (before, after) };
    // Transitions at a calendar limit can use the buffer around the NaiveDateTime range.
    let earliest = transition.at_utc.overflowing_add_offset(early_offset);
    let latest = transition.at_utc.overflowing_add_offset(late_offset);
    if local < earliest {
      return MappedLocalTime::Single(before);
    }
    if local >= latest {
      continue;
    }
    if is_fold {
      return MappedLocalTime::Ambiguous(before, after);
    }
    return MappedLocalTime::None;
  }
  transitions
    .last()
    .map_or(MappedLocalTime::None, |last| MappedLocalTime::Single(last.offset_after))
}

#[cfg(test)]
mod tests {
  use core::slice::from_ref;

  #[cfg(feature = "rkyv-validation")]
  use rkyv::rancor::Failure;

  use super::Local;
  use crate::DateTime;
  use crate::Datelike as _;
  use crate::Days;
  use crate::FixedOffset;
  use crate::MappedLocalTime;
  use crate::NaiveDate;
  use crate::NaiveDateTime;
  use crate::offset::TimeZone as _;
  use crate::offset::local::Transition;
  use crate::offset::local::lookup_with_dst_transitions;

  /// Local instant and the results of resolving its wall time and UTC time separately.
  type OffsetRoundTrip = (
    DateTime<Local>,
    MappedLocalTime<DateTime<Local>>,
    Result<DateTime<Local>, super::LocalOffsetError>,
  );
  /// Three sampled calendar eras, with the original clock acquisition failure when reading fails.
  type CalendarEraReadings = Result<[Option<OffsetRoundTrip>; 3], crate::ClockError>;

  #[test]
  fn verifies_offsets_across_calendar_eras() -> crate::PredicateTest<CalendarEraReadings> {
    let readings = Local::try_now().map(|sample| {
      [
        Some(sample),
        sample.checked_sub_days(Days::new(182_500)),
        sample.checked_add_days(Days::new(12_775_000)),
      ]
      .map(|instant| {
        let original = instant?;
        let wall = Local.resolve_local_datetime(original.naive_local()?);
        Some((original, wall, Local.resolve_utc_datetime(original.naive_utc())))
      })
    });
    let round_trips = |sample: &OffsetRoundTrip| {
      let same = |instant: &DateTime<Local>| *instant == sample.0 && instant.offset() == sample.0.offset();
      sample.2.as_ref().is_ok_and(same)
        && match sample.1 {
          MappedLocalTime::Single(ref instant) => same(instant),
          MappedLocalTime::Ambiguous(ref first, ref last) => same(first) || same(last),
          MappedLocalTime::None => false,
        }
    };
    strict_test_support::ensure_that(
      readings,
      "the local and UTC mappings contain the original instant and offset",
      |result| {
        result
          .as_ref()
          .is_ok_and(|samples| samples.iter().all(|sample| sample.as_ref().is_some_and(round_trips)))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_local_date_sanity_check() -> crate::PredicateTest<MappedLocalTime<DateTime<Local>>> {
    strict_test_support::ensure_that(
      Local.with_ymd_and_hms(2999, 12, 28, 0, 0, 0),
      "local year 2999 retains its requested day",
      |mapping| matches!(mapping, MappedLocalTime::Single(value) if value.day() == 28),
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_leap_second() -> crate::PredicateTest<[Option<NaiveDateTime>; 2]> {
    let day = DateTime::UNIX_EPOCH.naive_utc().date();
    let samples = [day.and_hms_milli_opt(15, 2, 59, 1000), day.and_hms_milli_opt(15, 2, 3, 1234)];
    strict_test_support::ensure_that(
      samples,
      "only the last second of a minute accepts a leap millisecond",
      |&[valid, invalid]| valid.is_some_and(|instant| instant.time().to_string() == "15:02:60") && invalid.is_none(),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// A local clock sample, its expected mapping, and the actual offsets.
  type BoundaryReading = (
    Option<NaiveDateTime>,
    MappedLocalTime<FixedOffset>,
    Option<MappedLocalTime<FixedOffset>>,
  );

  /// A civil date, offset, or local-time assertion failed.
  #[derive(Debug, thiserror::Error)]
  enum TransitionTestError {
    /// A fixture date is outside the civil calendar.
    #[error(transparent)]
    Date(#[from] strict_test_support::OptionFailure<NaiveDate>),
    /// A clock boundary is outside the civil calendar.
    #[error(transparent)]
    Time(#[from] strict_test_support::OptionFailure<NaiveDateTime>),
    /// A fixture displacement exceeds one day.
    #[error(transparent)]
    Offset(#[from] strict_test_support::OptionFailure<FixedOffset>),
    /// A rule resolved the wrong offset or the wrong number of instants.
    #[error(transparent)]
    Mapping(#[from] strict_test_support::PredicateFailure<Vec<BoundaryReading>>),
  }

  /// Compare every constructed wall time with its expected offset mapping.
  fn check_boundaries(
    readings: Vec<BoundaryReading>,
  ) -> Result<Vec<BoundaryReading>, strict_test_support::PredicateFailure<Vec<BoundaryReading>>> {
    strict_test_support::ensure_that(readings, "every wall time has exactly the matching offsets in UTC order", |cases| {
      cases
        .iter()
        .all(|&(time, expected, actual)| time.is_some() && actual == Some(expected))
    })
  }

  /// A fixture transition and its independently specified clock change in minutes.
  struct ShiftDay {
    /// Civil date on which the clocks change.
    date:    NaiveDate,
    /// Offset on the earlier side.
    before:  FixedOffset,
    /// Offset on the later side.
    after:   FixedOffset,
    /// Width of the gap or fold.
    minutes: u32,
  }

  impl ShiftDay {
    /// First unique wall time after the gap or fold that begins at 02:00.
    fn end(&self) -> (u32, u32) {
      (2_u32.saturating_add(self.minutes.div_euclid(60)), self.minutes.rem_euclid(60))
    }

    /// Convert the last time on the pre-transition clock to the timezone rule's UTC instant.
    fn transition(&self) -> Result<Transition, strict_test_support::OptionFailure<NaiveDateTime>> {
      let (hour, minute) = if self.before.local_minus_utc() > self.after.local_minus_utc() {
        self.end()
      } else {
        (2, 0)
      };
      strict_test_support::ensure_some(self.date.and_hms_opt(hour, minute, 0), "local transition time")
        .map(|wall| Transition::new(wall, self.before, self.after))
    }

    /// Observe both endpoints, the interior, and a unique reading on each side.
    fn readings(&self, rules: &[Transition]) -> [BoundaryReading; 5] {
      use crate::LocalResult::Ambiguous;
      use crate::LocalResult::None as Gap;
      use crate::LocalResult::Single;
      let (end_hour, end_minute) = self.end();
      let middle = if self.before.local_minus_utc() > self.after.local_minus_utc() {
        Ambiguous(self.before, self.after)
      } else {
        Gap
      };
      [
        (1, 0, Single(self.before)),
        (2, 0, middle),
        (2, self.minutes.div_euclid(2), middle),
        (end_hour, end_minute, Single(self.after)),
        (end_hour.saturating_add(1), 0, Single(self.after)),
      ]
      .map(|(hour, minute, expected)| {
        let wall = self.date.and_hms_opt(hour, minute, 0);
        (wall, expected, wall.map(|time| lookup_with_dst_transitions(rules, time)))
      })
    }
  }

  #[test]
  fn test_lookup_with_dst_transitions() -> Result<(), TransitionTestError> {
    use strict_test_support::ensure_some;

    use crate::LocalResult::Single;

    let mut readings = Vec::new();
    // The March transition is listed first. The last two zones move by half an hour.
    let seasons = [
      (10_800, 14_400, 26, 29, 60_u32),
      (-14_400, -18_000, 24, 27, 60),
      (10_800, 9_000, 26, 29, 30),
      (-18_000, -16_200, 24, 27, 30),
    ];
    for (before_seconds, after_seconds, march_day, october_day, shift_minutes) in seasons {
      let first = ensure_some(FixedOffset::east_opt(before_seconds), "initial offset")?;
      let second = ensure_some(FixedOffset::east_opt(after_seconds), "seasonal offset")?;
      let march = ensure_some(NaiveDate::from_ymd_opt(2023, 3, march_day), "March transition date")?;
      let october = ensure_some(NaiveDate::from_ymd_opt(2023, 10, october_day), "October transition date")?;
      let spring = ShiftDay {
        date:    march,
        before:  first,
        after:   second,
        minutes: shift_minutes,
      };
      let autumn = ShiftDay {
        date:    october,
        before:  second,
        after:   first,
        minutes: shift_minutes,
      };
      let transitions = [spring.transition()?, autumn.transition()?];
      let march_readings = spring.readings(&transitions);
      if before_seconds == 10_800 && after_seconds == 14_400 {
        // The spring rule on its own resolves the same five boundaries.
        let [ref first_transition, _] = transitions;
        let isolated = spring.readings(from_ref(first_transition));
        readings.extend(march_readings.into_iter().zip(isolated).flat_map(<[BoundaryReading; 2]>::from));
      } else {
        readings.extend(march_readings);
      }
      readings.extend(autumn.readings(&transitions));
    }
    let same = ensure_some(FixedOffset::east_opt(10_800), "unchanged displacement")?;
    let march = ensure_some(
      NaiveDate::from_ymd_opt(2023, 3, 26).and_then(|day| day.and_hms_opt(2, 0, 0)),
      "first unchanged boundary",
    )?;
    let october = ensure_some(
      NaiveDate::from_ymd_opt(2023, 10, 29).and_then(|day| day.and_hms_opt(3, 0, 0)),
      "second unchanged boundary",
    )?;
    let transitions = [Transition::new(march, same, same), Transition::new(october, same, same)];
    readings.extend([march, october].map(|wall| (Some(wall), Single(same), Some(lookup_with_dst_transitions(&transitions, wall)))));
    check_boundaries(readings).map(drop).map_err(TransitionTestError::from)
  }

  #[test]
  fn test_lookup_with_dst_transitions_limits() -> Result<(), TransitionTestError> {
    use strict_test_support::ensure_some;

    use crate::LocalResult::Single;

    let mut readings = Vec::new();
    for (edge, standard_seconds, summer_seconds, month, edge_is_first) in [
      (NaiveDateTime::MAX, 10_800, 14_400, 7, false),
      (NaiveDateTime::MIN, -10_800, -14_400, 6, true),
    ] {
      let first = ensure_some(FixedOffset::east_opt(standard_seconds), "standard offset")?;
      let second = ensure_some(FixedOffset::east_opt(summer_seconds), "daylight offset")?;
      let interior = ensure_some(edge.with_month(month), "transition away from the calendar end")?;
      let (start, end) = if edge_is_first {
        (edge, interior)
      } else {
        (interior, edge)
      };
      let transitions = [Transition::new(start, first, second), Transition::new(end, second, first)];
      let (march, august, at_edge) = if edge_is_first {
        (second, first, second)
      } else {
        (first, second, first)
      };
      for (wall, expected) in [(edge.with_month(3), march), (edge.with_month(8), august), (Some(edge), at_edge)] {
        readings.push((
          wall,
          Single(expected),
          wall.map(|time| lookup_with_dst_transitions(&transitions, time)),
        ));
      }
    }
    check_boundaries(readings).map(drop).map_err(TransitionTestError::from)
  }

  /// Byte length and checked content of the archive, retaining either stage's native error.
  #[cfg(feature = "rkyv-validation")]
  type LocalArchive = Result<(usize, Result<Local, Failure>), Failure>;

  #[test]
  #[cfg(feature = "rkyv-validation")]
  fn test_rkyv_validation() -> crate::PredicateTest<LocalArchive> {
    use rkyv::api::low::from_bytes;

    use crate::rkyv::inspect_archive;
    let archive = inspect_archive(&Local, |bytes| (bytes.len(), from_bytes::<Local, Failure>(bytes)));
    strict_test_support::ensure_that(
      archive,
      "Local decodes directly from its zero-byte archive",
      |observed| matches!(observed, Ok((0, Ok(local))) if *local == super::ArchivedLocal),
    )
    .map(drop)
    .map_err(Box::new)
  }
}
