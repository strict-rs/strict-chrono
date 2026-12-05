// Copyright 2012-2014 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Windows timezone transition rules and their interpretation in Chrono's calendar.

use core::cmp::Ordering;

#[cfg(windows)]
use strict_windows::time_zone::SystemTimeFields;
#[cfg(windows)]
use strict_windows::time_zone::time_zone_for_year;

use super::Transition;
use super::lookup_with_dst_transitions;
use super::weekday_in_transition_month;
#[cfg(windows)]
use crate::Datelike as _;
use crate::FixedOffset;
use crate::MappedLocalTime;
use crate::NaiveDate;
use crate::NaiveDateTime;

/// Resolve the offset using the rules for the UTC year.
///
/// Near New Year, the UTC year can differ from the local year. Use the UTC year here to match
/// the year selection of `SystemTimeToTzSpecificLocalTime`. Applying the rules in Chrono also
/// lets this path handle dates beyond the conversion routine's calendar range.
#[cfg(windows)]
pub(super) fn offset_from_utc_datetime(utc: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
  TzInfo::for_year(utc.year()).map_or(MappedLocalTime::None, |zone| MappedLocalTime::Single(zone.utc_offset(utc)))
}

/// Resolve a wall time using the rules for its local year.
///
/// The Windows local-to-UTC conversion chooses one reading during a fold. Resolve the annual
/// transitions in Chrono so callers can distinguish a gap from a fold and obtain both offsets
/// in UTC order.
#[cfg(windows)]
pub(super) fn offset_from_local_datetime(local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
  TzInfo::for_year(local.year()).map_or(MappedLocalTime::None, |zone| zone.local_offset(local))
}

/// Standard and daylight offsets and their local transition times for one requested year.
///
/// A Windows annual rule has one base bias with seasonal adjustments. Its transition fields
/// describe at most one change into each season. A rule can have both changes, one change, or
/// neither. Use the values returned for the requested year without inferring missing revisions
/// from other years.
struct TzInfo {
  /// Offset in effect during standard time.
  std_offset:     FixedOffset,
  /// Offset in effect during daylight saving time.
  dst_offset:     FixedOffset,
  /// Transition into standard time, expressed in the preceding daylight time.
  std_transition: Option<NaiveDateTime>,
  /// Transition into daylight saving time, expressed in the preceding standard time.
  dst_transition: Option<NaiveDateTime>,
}

impl TzInfo {
  /// Read the current system timezone's annual rule and extrapolate it to the requested year.
  #[cfg(windows)]
  fn for_year(year: i32) -> Option<Self> {
    // Limit the Windows lookup to its supported year range. For an earlier or later request,
    // use the nearest endpoint's rule and resolve any recurring dates in the requested year.
    let reference_year = u16::try_from(year.clamp(1601, 30_827)).ok()?;
    let rule = time_zone_for_year(reference_year).ok()?;
    Some(Self {
      std_offset:     offset_from_bias(rule.bias, rule.standard_bias)?,
      dst_offset:     offset_from_bias(rule.bias, rule.daylight_bias)?,
      std_transition: transition_datetime(rule.standard_date, year).ok()?,
      dst_transition: transition_datetime(rule.daylight_date, year).ok()?,
    })
  }

  /// Resolve a UTC instant against the annual transitions.
  fn utc_offset(&self, utc: NaiveDateTime) -> FixedOffset {
    // A transition is expressed in the offset in effect immediately before the change. Its
    // corresponding UTC instant may lie in Chrono's calendar buffer even when the requested
    // instant is within range. Keep that boundary so the interval comparison remains correct.
    let standard = self
      .std_transition
      .map(|boundary| boundary.overflowing_sub_offset(self.dst_offset));
    let daylight = self
      .dst_transition
      .map(|boundary| boundary.overflowing_sub_offset(self.std_offset));
    let in_daylight = match (standard, daylight) {
      (Some(end), Some(start)) if start < end => (start..end).contains(&utc),
      // In the southern ordering, the daylight season spans the end of the year.
      (Some(end), Some(start)) => !(end..start).contains(&utc),
      (Some(end), None) => utc < end,
      (None, Some(start)) => utc >= start,
      (None, None) => false,
    };
    if in_daylight { self.dst_offset } else { self.std_offset }
  }

  /// Order transitions by UTC before classifying the wall time as unique, skipped, or repeated.
  fn local_offset(&self, local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    let standard = self
      .std_transition
      .map(|boundary| Transition::new(boundary, self.dst_offset, self.std_offset));
    let daylight = self
      .dst_transition
      .map(|boundary| Transition::new(boundary, self.std_offset, self.dst_offset));
    match (standard, daylight) {
      (Some(end), Some(start)) => match end.at_utc.cmp(&start.at_utc) {
        Ordering::Less => lookup_with_dst_transitions(&[end, start], local),
        Ordering::Greater => lookup_with_dst_transitions(&[start, end], local),
        // The UTC lookup treats equal endpoints as an empty standard-time interval. Use the same
        // offset here so the two lookup directions agree when Windows supplies coincident changes.
        Ordering::Equal => MappedLocalTime::Single(self.dst_offset),
      },
      (Some(transition), None) | (None, Some(transition)) => lookup_with_dst_transitions(&[transition], local),
      (None, None) => MappedLocalTime::Single(self.std_offset),
    }
  }
}

/// Windows biases are minutes *west* of UTC; each seasonal bias is relative to the base bias.
#[allow(
  clippy::single_call_fn,
  reason = "shares Windows bias-direction and overflow checks between the standard and daylight offsets; these callers are Windows-only"
)]
fn offset_from_bias(base: i32, seasonal: i32) -> Option<FixedOffset> {
  let seconds = base.checked_add(seasonal)?.checked_mul(60)?;
  FixedOffset::west_opt(seconds)
}

/// Interpret a populated Windows transition date.
///
/// A nonzero rule year identifies a concrete date, so the weekday field is redundant. With a
/// zero year, the fields identify the month, Sunday-based weekday and occurrence in the requested
/// year. Occurrence five denotes the month's last occurrence, even in a four-occurrence month.
fn transition_date(year: i32, rule_year: u16, rule_month: u16, day: u16, day_of_week: u16) -> Option<NaiveDate> {
  let month = u32::from(rule_month);
  if rule_year != 0 {
    return NaiveDate::from_ymd_opt(i32::from(rule_year), month, u32::from(day));
  }
  weekday_in_transition_month(year, month, u8::try_from(day).ok()?, u8::try_from(day_of_week).ok()?)
}

/// Resolve a Windows transition to its local calendar reading.
///
/// A zero year and month mark an absent transition. Other records must contain a valid date and
/// clock time. Return the original fields on failure so an invalid rule remains distinguishable
/// from a rule with no transition.
#[cfg(windows)]
fn transition_datetime(fields: SystemTimeFields, year: i32) -> Result<Option<NaiveDateTime>, SystemTimeFields> {
  if (fields.year, fields.month) == (0, 0) {
    return Ok(None);
  }
  let calendar_day = transition_date(year, fields.year, fields.month, fields.day, fields.day_of_week).ok_or(fields)?;
  calendar_day
    .and_hms_milli_opt(
      u32::from(fields.hour),
      u32::from(fields.minute),
      u32::from(fields.second),
      u32::from(fields.milliseconds),
    )
    .map(Some)
    .ok_or(fields)
}

#[cfg(test)]
mod tests {
  //! Calendar rules and the independent Windows local-to-UTC oracle.

  use strict_test_support::ComparisonFailure;
  use strict_test_support::OptionFailure;
  use strict_test_support::ensure_eq;
  use strict_test_support::ensure_some;

  use super::TzInfo;
  use super::offset_from_bias;
  use super::transition_date;
  use crate::FixedOffset;
  use crate::MappedLocalTime;
  use crate::NaiveDate;
  use crate::NaiveDateTime;

  /// Resolved dates, including rejected Windows fields.
  type Dates = [Option<NaiveDate>; 10];

  #[test]
  fn resolves_absolute_and_recurring_transition_dates() -> Result<(), ComparisonFailure<Dates, Dates>> {
    let dates = [
      transition_date(2100, 2024, 2, 29, 99),
      transition_date(2024, 0, 3, 2, 0),
      transition_date(2021, 0, 2, 5, 0),
      transition_date(2024, 0, 2, 5, 4),
      transition_date(2024, 0, 6, 1, 6),
      transition_date(2024, 0, 2, 5, 7),
      transition_date(2024, 0, 2, 0, 0),
      transition_date(2024, 0, 2, 6, 0),
      transition_date(2024, 0, 13, 1, 0),
      transition_date(2024, 2023, 2, 29, 0),
    ];
    let expected = [
      NaiveDate::from_ymd_opt(2024, 2, 29),
      NaiveDate::from_ymd_opt(2024, 3, 10),
      NaiveDate::from_ymd_opt(2021, 2, 28),
      NaiveDate::from_ymd_opt(2024, 2, 29),
      NaiveDate::from_ymd_opt(2024, 6, 1),
      None,
      None,
      None,
      None,
      None,
    ];
    ensure_eq(dates, expected, "Windows absolute dates and Sunday-based nth weekdays").map(drop)
  }

  /// Offsets obtained from native minute biases.
  type Biases = [Option<FixedOffset>; 6];

  #[test]
  fn rejects_overflow_and_out_of_range_biases() -> Result<(), ComparisonFailure<Biases, Biases>> {
    let actual =
      [(0, 0), (60, -30), (-60, -30), (i32::MAX, 1), (i32::MAX, 0), (1440, 0)].map(|(base, seasonal)| offset_from_bias(base, seasonal));
    let expected = [
      FixedOffset::west_opt(0),
      FixedOffset::west_opt(1800),
      FixedOffset::east_opt(5400),
      None,
      None,
      None,
    ];
    ensure_eq(
      actual,
      expected,
      "convert westward biases to signed offsets only when representable",
    )
    .map(drop)
  }

  /// Results for UTC and local queries on the same year's rules.
  type Offsets = (FixedOffset, MappedLocalTime<FixedOffset>);

  /// One result for each synthetic annual-rule query.
  type RuleResults = [Offsets; 12];

  /// Invalid test inputs or mismatches in Chrono's interpretation of the annual rule.
  #[derive(Debug, thiserror::Error)]
  enum RuleError {
    /// A synthetic offset exceeded Chrono's range.
    #[error(transparent)]
    Offset(#[from] OptionFailure<FixedOffset>),
    /// A transition or sample could not be constructed.
    #[error(transparent)]
    DateTime(#[from] OptionFailure<NaiveDateTime>),
    /// The observed UTC or local mapping differed from the expected mapping.
    #[error(transparent)]
    Mappings(#[from] Box<ComparisonFailure<RuleResults, RuleResults>>),
  }

  #[test]
  fn resolves_northern_southern_single_and_absent_transitions() -> Result<(), RuleError> {
    let standard = ensure_some(FixedOffset::east_opt(0), "standard offset")?;
    let daylight = ensure_some(FixedOffset::east_opt(3600), "daylight offset")?;
    let instant = |month, hour, minute| NaiveDate::from_ymd_opt(2024, month, 1)?.and_hms_opt(hour, minute, 0);
    let spring = ensure_some(instant(3, 2, 0), "spring transition")?;
    let autumn = ensure_some(instant(10, 2, 0), "autumn transition")?;
    let summer = ensure_some(instant(6, 12, 0), "UTC sample between transitions")?;
    let gap = ensure_some(instant(3, 2, 30), "local time in the spring gap")?;
    let fold = ensure_some(instant(10, 1, 30), "local time in the autumn fold")?;
    let standard_start = ensure_some(instant(10, 1, 0), "UTC instant of the autumn transition")?;
    let coincident = ensure_some(instant(3, 3, 0), "standard transition at the same UTC instant as spring")?;
    let rules = |std_transition, dst_transition| TzInfo {
      std_offset: standard,
      dst_offset: daylight,
      std_transition,
      dst_transition,
    };
    let samples = [
      (rules(Some(autumn), Some(spring)), summer, gap),
      (rules(Some(autumn), Some(spring)), spring, fold),
      (rules(Some(autumn), Some(spring)), standard_start, summer),
      (rules(Some(autumn), Some(spring)), summer, spring),
      (rules(Some(autumn), Some(spring)), summer, coincident),
      (rules(Some(autumn), Some(spring)), summer, standard_start),
      (rules(Some(autumn), Some(spring)), summer, autumn),
      (rules(Some(spring), Some(autumn)), summer, summer),
      (rules(Some(autumn), None), summer, fold),
      (rules(None, Some(spring)), summer, gap),
      (rules(None, None), summer, gap),
      (rules(Some(coincident), Some(spring)), summer, gap),
    ];
    let actual = samples.map(|(zone, utc, local)| (zone.utc_offset(utc), zone.local_offset(local)));
    let expected = [
      (daylight, MappedLocalTime::None),
      (daylight, MappedLocalTime::Ambiguous(daylight, standard)),
      (standard, MappedLocalTime::Single(daylight)),
      (daylight, MappedLocalTime::None),
      (daylight, MappedLocalTime::Single(daylight)),
      (daylight, MappedLocalTime::Ambiguous(daylight, standard)),
      (daylight, MappedLocalTime::Single(standard)),
      (standard, MappedLocalTime::Single(standard)),
      (daylight, MappedLocalTime::Ambiguous(daylight, standard)),
      (daylight, MappedLocalTime::None),
      (standard, MappedLocalTime::Single(standard)),
      (daylight, MappedLocalTime::Single(daylight)),
    ];
    ensure_eq(actual, expected, "annual rules resolve UTC instants, local gaps and folds")
      .map(drop)
      .map_err(Box::new)
      .map_err(RuleError::from)
  }

  #[cfg(windows)]
  mod native {
    use core::num::TryFromIntError;
    use std::io;

    use strict_test_support::ComparisonFailure;
    use strict_test_support::OptionFailure;
    use strict_test_support::PredicateFailure;
    use strict_test_support::ensure_eq;
    use strict_test_support::ensure_some;
    use strict_test_support::ensure_that;
    use strict_windows::time_zone::SystemTimeFields;
    use strict_windows::time_zone::local_time_to_utc;

    use crate::Datelike as _;
    use crate::Local;
    use crate::NaiveDate;
    use crate::NaiveDateTime;
    use crate::TimeDelta;
    use crate::TimeZone as _;
    use crate::Timelike as _;
    use crate::offset::local::windows::transition_datetime;

    /// Optional transition instants and the original native fields for malformed records.
    type TransitionResults = [Result<Option<NaiveDateTime>, SystemTimeFields>; 4];

    #[test]
    fn distinguishes_missing_transitions_from_malformed_rules() -> Result<(), Box<ComparisonFailure<TransitionResults, TransitionResults>>>
    {
      let missing = SystemTimeFields::default();
      let recurring = SystemTimeFields {
        month: 3,
        day: 2,
        day_of_week: 0,
        hour: 2,
        minute: 15,
        milliseconds: 250,
        ..missing
      };
      let bad_time = SystemTimeFields {
        hour: 24,
        ..recurring
      };
      let bad_date = SystemTimeFields {
        year: 2023,
        month: 2,
        day: 29,
        ..recurring
      };
      let actual = [missing, recurring, bad_time, bad_date].map(|fields| transition_datetime(fields, 2024));
      let instant = NaiveDate::from_ymd_opt(2024, 3, 10).and_then(|day| day.and_hms_milli_opt(2, 15, 0, 250));
      ensure_eq(
        actual,
        [Ok(None), Ok(instant), Err(bad_time), Err(bad_date)],
        "native transition fields",
      )
      .map(drop)
      .map_err(Box::new)
    }

    /// Calendar construction, Win32 field conversion, or oracle comparison failed.
    #[derive(Debug, thiserror::Error)]
    enum OracleError {
      /// The start of the range or its next hourly sample was unrepresentable.
      #[error(transparent)]
      DateTime(#[from] OptionFailure<NaiveDateTime>),
      /// The hourly sample interval was unrepresentable.
      #[error(transparent)]
      Interval(#[from] OptionFailure<TimeDelta>),
      /// A calendar field did not fit the Win32 representation.
      #[error(transparent)]
      Field(#[from] TryFromIntError),
      /// Windows rejected the local fields submitted to the oracle.
      #[error("Windows could not convert {local:?} to UTC")]
      Windows {
        /// The exact local calendar reading supplied to Windows.
        local:  SystemTimeFields,
        /// The original Win32 failure.
        #[source]
        source: io::Error,
      },
      /// Windows and Chrono returned different UTC fields for the same local time.
      #[error("UTC conversion differed for {local:?}")]
      Comparison {
        /// The exact local calendar reading supplied to both implementations.
        local:  SystemTimeFields,
        /// Both observed sets of UTC fields.
        #[source]
        source: ComparisonFailure<SystemTimeFields, SystemTimeFields>,
      },
      /// The system timezone supplied no comparable local time in the interval.
      #[error(transparent)]
      SampleCount(#[from] PredicateFailure<u32>),
    }

    /// Express a Chrono calendar reading in Win32 units with Sunday as weekday zero.
    fn calendar_fields(date: NaiveDateTime) -> Result<SystemTimeFields, TryFromIntError> {
      Ok(SystemTimeFields {
        year:         u16::try_from(date.year())?,
        month:        u16::try_from(date.month())?,
        day_of_week:  u16::try_from(date.weekday().num_days_from_sunday())?,
        day:          u16::try_from(date.day())?,
        hour:         u16::try_from(date.hour())?,
        minute:       u16::try_from(date.minute())?,
        second:       u16::try_from(date.second())?,
        milliseconds: u16::try_from(date.and_utc().timestamp_subsec_millis())?,
      })
    }

    #[test]
    fn verify_against_tz_specific_local_time_to_system_time() -> Result<(), OracleError> {
      let mut date = ensure_some(
        NaiveDate::from_ymd_opt(1975, 1, 1).and_then(|day| day.and_hms_opt(0, 30, 0)),
        "first sample",
      )?;
      let hour = ensure_some(TimeDelta::try_hours(1), "hourly interval")?;
      let mut compared = 0_u32;
      while date.year() < 2078 {
        // Windows chooses an instant for gaps. Compare only wall times that Chrono can map.
        if let Some(instant) = Local.resolve_local_datetime(date).earliest() {
          let local = calendar_fields(date)?;
          let expected = local_time_to_utc(&local).map_err(|source| OracleError::Windows {
            local,
            source,
          })?;
          ensure_eq(
            calendar_fields(instant.naive_utc())?,
            expected,
            "hourly UTC conversion agrees with Windows",
          )
          .map(drop)
          .map_err(|source| OracleError::Comparison {
            local,
            source,
          })?;
          compared = compared.saturating_add(1);
        }
        date = ensure_some(date.checked_add_signed(hour), "next hourly sample")?;
      }
      ensure_that(compared, "at least one local time was compared with Windows", |count| *count > 0)
        .map(drop)
        .map_err(OracleError::from)
    }
  }
}
