use core::iter::once;

use super::super::weekday_in_transition_month;
use super::SECONDS_PER_DAY;
use super::ZoneError;
use super::parser::Cursor;
use super::timezone::LocalTimeType;
use crate::Datelike as _;
use crate::Days;
use crate::NaiveDate;

/// Transition rule
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(super) enum TransitionRule {
  /// Fixed local time type
  Fixed(LocalTimeType),
  /// Alternate local time types
  Alternate(AlternateTime),
}

impl TransitionRule {
  /// Parse a POSIX TZ string containing a time zone description, as described in [the POSIX documentation of the `TZ` environment variable](https://pubs.opengroup.org/onlinepubs/9699919799/basedefs/V1_chap08.html).
  ///
  /// TZ string extensions from [RFC 8536](https://datatracker.ietf.org/doc/html/rfc8536#section-3.3.1) may be used.
  pub(super) fn from_tz_string(tz_string: &[u8], use_string_extensions: bool) -> Result<Self, ZoneError> {
    let mut cursor = Cursor::new(tz_string);

    let std_time_zone = Some(parse_name(&mut cursor)?);
    let std_offset = TimeField::Offset.read(&mut cursor)?;

    if cursor.is_empty() {
      return Ok(LocalTimeType::new(std_offset.saturating_neg(), false, std_time_zone)?.into());
    }

    let dst_time_zone = Some(parse_name(&mut cursor)?);

    let dst_offset = match cursor.peek() {
      Some(&b',') => std_offset.saturating_sub(3600),
      Some(_) => TimeField::Offset.read(&mut cursor)?,
      None => {
        return Err(ZoneError::UnsupportedTzString("DST start and end rules must be provided"));
      }
    };

    if cursor.is_empty() {
      return Err(ZoneError::UnsupportedTzString("DST start and end rules must be provided"));
    }

    cursor.read_tag(b",")?;
    let (dst_start, dst_start_time) = RuleDay::parse(&mut cursor, use_string_extensions)?;

    cursor.read_tag(b",")?;
    let (dst_end, dst_end_time) = RuleDay::parse(&mut cursor, use_string_extensions)?;

    if !cursor.is_empty() {
      return Err(ZoneError::InvalidTzString("remaining data after parsing TZ string"));
    }

    Ok(
      AlternateTime::new(
        &LocalTimeType::new(std_offset.saturating_neg(), false, std_time_zone)?,
        &LocalTimeType::new(dst_offset.saturating_neg(), true, dst_time_zone)?,
        dst_start,
        dst_start_time,
        dst_end,
        dst_end_time,
      )?
      .into(),
    )
  }

  /// Find the local time type associated to the transition rule at the specified Unix time in
  /// seconds
  pub(super) fn find_local_time_type(&self, unix_time: i64) -> Result<&LocalTimeType, ZoneError> {
    match *self {
      Self::Fixed(ref local_time_type) => Ok(local_time_type),
      Self::Alternate(ref alternate_time) => alternate_time.find_local_time_type(unix_time),
    }
  }

  /// Offset types a fixed or recurring rule can select, including a footer-only daylight offset.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the rule's selectable offset types available to both POSIX initialization and footer-aware local lookup"
  )]
  pub(super) fn local_time_types(&self) -> impl Iterator<Item = LocalTimeType> {
    let (standard, daylight) = match *self {
      Self::Fixed(fixed) => (fixed, None),
      Self::Alternate(annual) => (annual.std, Some(annual.dst)),
    };
    once(standard).chain(daylight)
  }
}

impl From<LocalTimeType> for TransitionRule {
  fn from(inner: LocalTimeType) -> Self {
    Self::Fixed(inner)
  }
}

impl From<AlternateTime> for TransitionRule {
  fn from(inner: AlternateTime) -> Self {
    Self::Alternate(inner)
  }
}

/// Transition rule representing alternate local time types
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(super) struct AlternateTime {
  /// Local time type for standard time
  pub(super) std: LocalTimeType,
  /// Local time type for Daylight Saving Time
  pub(super) dst: LocalTimeType,
  /// Start day of Daylight Saving Time
  dst_start:      RuleDay,
  /// Local start day time of Daylight Saving Time, in seconds
  dst_start_time: i32,
  /// End day of Daylight Saving Time
  dst_end:        RuleDay,
  /// Local end day time of Daylight Saving Time, in seconds
  dst_end_time:   i32,
}

impl AlternateTime {
  /// Construct a transition rule representing alternate local time types
  #[allow(
    clippy::single_call_fn,
    reason = "validates both transition times before constructing an alternating rule with its standard and daylight types"
  )]
  const fn new(
    std: &LocalTimeType,
    dst: &LocalTimeType,
    dst_start: RuleDay,
    dst_start_time: i32,
    dst_end: RuleDay,
    dst_end_time: i32,
  ) -> Result<Self, ZoneError> {
    if dst_start_time.unsigned_abs() >= SECONDS_PER_WEEK || dst_end_time.unsigned_abs() >= SECONDS_PER_WEEK {
      return Err(ZoneError::TransitionRule("invalid DST start or end time"));
    }

    Ok(Self {
      std: *std,
      dst: *dst,
      dst_start,
      dst_start_time,
      dst_end,
      dst_end_time,
    })
  }

  /// Find the local time type associated to the alternate transition rule at the specified Unix
  /// time in seconds
  fn find_local_time_type(&self, unix_time: i64) -> Result<&LocalTimeType, ZoneError> {
    let current = utc_year(unix_time)?;
    if !(i32::MIN.saturating_add(2)..=i32::MAX.saturating_sub(2)).contains(&current) {
      return Err(ZoneError::OutOfRange("out of range date time"));
    }
    // Each transition clock is expressed using the offset in effect before the change.
    let start_clock = i64::from(self.dst_start_time).saturating_sub(i64::from(self.std.ut_offset));
    let end_clock = i64::from(self.dst_end_time).saturating_sub(i64::from(self.dst.ut_offset));
    let mut latest = None;
    // Extended POSIX clocks can shift a transition into an adjacent calendar year. The next
    // year's rule can already take effect in December. If both transitions from the previous
    // rule year are deferred into January, the second preceding year supplies the active type
    // before those changes. Selecting the latest UTC event handles both seasonal orderings
    // and daylight rules whose offset is smaller than the standard offset.
    for year in current.saturating_sub(2)..=current.saturating_add(1) {
      let transitions = [
        (self.dst_start.unix_time(year, start_clock)?, &self.dst),
        (self.dst_end.unix_time(year, end_clock)?, &self.std),
      ];
      // max_by_key selects the last equal instant. Later years take precedence, and the
      // end of a season takes precedence over a simultaneous start in the same year.
      latest = latest
        .into_iter()
        .chain(transitions)
        .filter(|&(instant, _)| instant <= unix_time)
        .max_by_key(|&(instant, _)| instant);
    }
    latest
      .map(|(_, selected)| selected)
      .ok_or(ZoneError::OutOfRange("no preceding annual transition"))
  }
}

/// Parse time zone name
fn parse_name<'a>(cursor: &mut Cursor<'a>) -> Result<&'a [u8], ZoneError> {
  if cursor.peek().copied() != Some(b'<') {
    return Ok(cursor.read_until(|byte| !byte.is_ascii_alphabetic())?);
  }

  cursor.read_tag(b"<")?;
  let unquoted = cursor.read_until(|&x| x == b'>')?;
  cursor.read_tag(b">")?;
  Ok(unquoted)
}

/// Clock-field grammar for POSIX UTC offsets and daylight-saving transitions.
#[derive(Clone, Copy)]
enum TimeField {
  /// A signed displacement strictly smaller than one day.
  Offset,
  /// A standard unsigned transition time through hour 24.
  Transition,
  /// A `TZif` extension permitting signed transition times through hour 167.
  ExtendedTransition,
}

impl TimeField {
  /// Read the optional sign and decimal clock fields, preserving the component-specific errors.
  fn read(self, cursor: &mut Cursor<'_>) -> Result<i32, ZoneError> {
    let negative = match (self, cursor.peek()) {
      (Self::Transition, _) => false,
      (_, Some(&marker @ (b'-' | b'+'))) => {
        cursor.skip(1)?;
        marker == b'-'
      }
      _ => false,
    };
    let (hour, minute, second) = parse_hhmmss(cursor)?;
    let (max_hour, hour_error, minute_error, second_error) = match self {
      Self::Offset => (23, "invalid offset hour", "invalid offset minute", "invalid offset second"),
      Self::Transition | Self::ExtendedTransition => {
        let limit = if matches!(self, Self::Transition) { 24 } else { 167 };
        (limit, "invalid day time hour", "invalid day time minute", "invalid day time second")
      }
    };
    if hour > max_hour {
      return Err(ZoneError::InvalidTzString(hour_error));
    }
    if minute > 59 {
      return Err(ZoneError::InvalidTzString(minute_error));
    }
    if second > 59 {
      return Err(ZoneError::InvalidTzString(second_error));
    }
    // read_int consumes ASCII digits. Even the extended hour limit fits in signed seconds.
    let magnitude = hour
      .saturating_mul(3600)
      .saturating_add(minute.saturating_mul(60))
      .saturating_add(second);
    Ok(if negative {
      magnitude.saturating_neg()
    } else {
      magnitude
    })
  }
}

/// Parse hours, minutes and seconds
#[allow(
  clippy::single_call_fn,
  reason = "separates optional colon-delimited clock syntax from the offset and transition range policies"
)]
fn parse_hhmmss(cursor: &mut Cursor<'_>) -> Result<(i32, i32, i32), ZoneError> {
  let hour = cursor.read_int()?;

  let mut minute = 0;
  let mut second = 0;

  if cursor.read_optional_tag(b":") {
    minute = cursor.read_int()?;

    if cursor.read_optional_tag(b":") {
      second = cursor.read_int()?;
    }
  }

  Ok((hour, minute, second))
}

/// Transition rule day
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum RuleDay {
  /// Julian day in `[1, 365]`, without taking occasional Feb 29 into account, which is not
  /// referenceable
  Julian1WithoutLeap(u16),
  /// Zero-based Julian day in `[0, 365]`, taking occasional Feb 29 into account
  Julian0WithLeap(u16),
  /// Day represented by a month, a month week and a week day
  MonthWeekday {
    /// Month in `[1, 12]`
    month:    u8,
    /// Week of the month in `[1, 5]`, with `5` representing the last week of the month
    week:     u8,
    /// Day of the week in `[0, 6]` from Sunday
    week_day: u8,
  },
}

impl RuleDay {
  /// Parse transition rule
  fn parse(cursor: &mut Cursor<'_>, use_string_extensions: bool) -> Result<(Self, i32), ZoneError> {
    let rule_day = match cursor.peek().copied() {
      Some(b'M') => {
        cursor.read_tag(b"M")?;
        let month = cursor.read_int()?;
        cursor.read_tag(b".")?;
        let week = cursor.read_int()?;
        cursor.read_tag(b".")?;
        let week_day = cursor.read_int()?;
        Self::month_weekday(month, week, week_day)?
      }
      Some(b'J') => {
        cursor.read_tag(b"J")?;
        Self::julian_1(cursor.read_int()?)?
      }
      Some(_) | None => Self::julian_0(cursor.read_int()?)?,
    };

    Ok((rule_day, match (cursor.read_optional_tag(b"/"), use_string_extensions) {
      (false, _) => 2 * 3600,
      (true, true) => TimeField::ExtendedTransition.read(cursor)?,
      (true, false) => TimeField::Transition.read(cursor)?,
    }))
  }

  /// Construct a transition rule day represented by a Julian day in `[1, 365]`, without taking
  /// occasional Feb 29 into account, which is not referenceable
  #[allow(
    clippy::single_call_fn,
    reason = "names the validated one-based POSIX rule form that deliberately skips February 29"
  )]
  fn julian_1(julian_day_1: u16) -> Result<Self, ZoneError> {
    if !(1..=365).contains(&julian_day_1) {
      return Err(ZoneError::TransitionRule("invalid rule day julian day"));
    }

    Ok(Self::Julian1WithoutLeap(julian_day_1))
  }

  /// Construct a transition rule day represented by a zero-based Julian day in `[0, 365]`, taking
  /// occasional Feb 29 into account
  #[allow(
    clippy::single_call_fn,
    reason = "names the validated zero-based POSIX rule form that includes February 29 when present"
  )]
  const fn julian_0(julian_day_0: u16) -> Result<Self, ZoneError> {
    if julian_day_0 > 365 {
      return Err(ZoneError::TransitionRule("invalid rule day julian day"));
    }

    Ok(Self::Julian0WithLeap(julian_day_0))
  }

  /// Construct a transition rule day represented by a month, a month week and a week day
  #[allow(
    clippy::single_call_fn,
    reason = "validates month, occurrence and weekday together before creating a recurring POSIX transition day"
  )]
  fn month_weekday(month: u8, week: u8, week_day: u8) -> Result<Self, ZoneError> {
    if !(1..=12).contains(&month) {
      return Err(ZoneError::TransitionRule("invalid rule day month"));
    }

    if !(1..=5).contains(&week) {
      return Err(ZoneError::TransitionRule("invalid rule day week"));
    }

    if week_day > 6 {
      return Err(ZoneError::TransitionRule("invalid rule day week day"));
    }

    Ok(Self::MonthWeekday {
      month,
      week,
      week_day,
    })
  }

  /// Resolve the rule in Gregorian years 0 through 400. Year 400 can occur when zero-based day 365
  /// spills into January.
  fn date_in_cycle(self, year: i32) -> Result<NaiveDate, ZoneError> {
    let representative = year.rem_euclid(400);
    let january = NaiveDate::from_yo_opt(representative, 1).ok_or(ZoneError::TransitionRule("invalid Gregorian cycle year"))?;
    match self {
      Self::Julian1WithoutLeap(ordinal) => {
        let leap_day = january.leap_year() && ordinal >= 60;
        NaiveDate::from_yo_opt(representative, u32::from(ordinal).saturating_add(u32::from(leap_day)))
      }
      Self::Julian0WithLeap(ordinal) => january.checked_add_days(Days::new(u64::from(ordinal))),
      Self::MonthWeekday {
        month,
        week,
        week_day,
      } => weekday_in_transition_month(representative, u32::from(month), week, week_day),
    }
    .ok_or(ZoneError::TransitionRule("invalid calendar transition day"))
  }

  /// Convert a rule date to Unix seconds, including clocks before midnight or on the following day.
  fn unix_time(self, year: i32, day_time_in_utc: i64) -> Result<i64, ZoneError> {
    let representative = self.date_in_cycle(year)?;
    let cycles = i64::from(year.div_euclid(400));
    let epoch_day = cycles
      .saturating_mul(GREGORIAN_CYCLE_DAYS)
      .saturating_add(i64::from(representative.to_epoch_days()));
    epoch_day
      .checked_mul(SECONDS_PER_DAY)
      .and_then(|midnight| midnight.checked_add(day_time_in_utc))
      .ok_or(ZoneError::OutOfRange("out of range operation"))
  }
}

/// Maximum span of an extended POSIX transition clock.
const SECONDS_PER_WEEK: u32 = 604_800;
/// Seconds from the Unix epoch to the Gregorian cycle boundary on March 1, 2000.
const MARCH_2000: i64 = 951_868_800;
/// Gregorian leap years and weekdays repeat after 146,097 days.
const GREGORIAN_CYCLE_DAYS: i64 = 146_097;

/// Resolve the UTC year of a POSIX timestamp across the full signed 32-bit year domain.
/// Fold into one representable 400-year cycle so Chrono's calendar owns the leap-year arithmetic.
#[allow(
  clippy::single_call_fn,
  reason = "isolates the Gregorian-cycle folding needed to resolve UTC years outside the packed calendar range"
)]
fn utc_year(unix_time: i64) -> Result<i32, ZoneError> {
  // Whole days span only about 47 bits, even for the two extreme Unix seconds.
  let epoch_day = MARCH_2000.div_euclid(SECONDS_PER_DAY);
  let days = unix_time.div_euclid(SECONDS_PER_DAY).saturating_sub(epoch_day);
  let representative_day = epoch_day.saturating_add(days.rem_euclid(GREGORIAN_CYCLE_DAYS));
  let representative = i32::try_from(representative_day)
    .ok()
    .and_then(NaiveDate::from_epoch_days)
    .ok_or(ZoneError::OutOfRange("invalid Gregorian cycle day"))?;
  let cycles = days.div_euclid(GREGORIAN_CYCLE_DAYS);
  let year = cycles.saturating_mul(400).saturating_add(i64::from(representative.year()));
  i32::try_from(year).map_err(|source| ZoneError::YearRange {
    year,
    source,
  })
}

#[cfg(test)]
mod tests {
  use super::super::TimeZone;
  use super::super::ZoneError;
  use super::super::timezone::Transition;
  use super::AlternateTime;
  use super::LocalTimeType;
  use super::RuleDay;
  use super::TransitionRule;
  use crate::Datelike as _;

  /// Input, required diagnostic and the complete POSIX rule result.
  type RejectedRule = (&'static str, &'static str, Result<TransitionRule, ZoneError>);

  #[test]
  fn rejects_invalid_components_of_posix_offsets_and_transition_rules() -> crate::PredicateTest<[RejectedRule; 9]> {
    let rules = [
      ("STD1:60:00", "invalid offset minute"),
      ("STD1:00:60", "invalid offset second"),
      ("STD0DST,M3.1.0/2:60:00,M10.5.0/2", "invalid day time minute"),
      ("STD0DST,M3.1.0/2:00:60,M10.5.0/2", "invalid day time second"),
      ("STD0DST,J0/2,J300/2", "invalid rule day julian day"),
      ("STD0DST,366/2,300/2", "invalid rule day julian day"),
      ("STD0DST,M13.1.0/2,M10.5.0/2", "invalid rule day month"),
      ("STD0DST,M3.0.0/2,M10.5.0/2", "invalid rule day week"),
      ("STD0DST,M3.1.7/2,M10.5.0/2", "invalid rule day week day"),
    ];
    strict_test_support::ensure_that(
      rules.map(|(source, expected)| (source, expected, TransitionRule::from_tz_string(source.as_bytes(), false))),
      "invalid clock and recurrence fields report their respective grammar errors",
      |results| {
        results.iter().all(|&(source, expected, ref result)| match *result {
          Err(ZoneError::InvalidTzString(reason)) if source.contains(':') => reason == expected,
          Err(ZoneError::TransitionRule(reason)) => reason == expected,
          _ => false,
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Full-range timestamps and their independently known UTC years or range failures.
  type YearRead = (i64, Option<i32>, Result<i32, ZoneError>);

  #[test]
  fn utc_year_repeats_gregorian_cycles_beyond_the_public_date_range() -> crate::PredicateTest<[YearRead; 9]> {
    let cases = [
      (-1, Some(1969)),
      (0, Some(1970)),
      (946_684_799, Some(1999)),
      (951_868_799, Some(2000)),
      (951_868_800, Some(2000)),
      (12_622_780_800_000_000, Some(400_001_970)),
      (-12_622_780_800_000_000, Some(-399_998_030)),
      (i64::MIN, None),
      (i64::MAX, None),
    ]
    .map(|(sample, expected)| (sample, expected, super::utc_year(sample)));
    strict_test_support::ensure_that(
      cases,
      "timezone rules retain the UTC year throughout the signed year domain",
      |rows| {
        rows
          .iter()
          .all(|&(second, expected, ref observed)| match (expected, observed.as_ref()) {
            (Some(year), Ok(actual)) => *actual == year,
            (
              None,
              Err(&ZoneError::YearRange {
                year, ..
              }),
            ) => (second == i64::MIN && year < i64::from(i32::MIN)) || (second == i64::MAX && year > i64::from(i32::MAX)),
            _ => false,
          })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Original input, whether it requires extended clocks, expected rule and both parser results.
  type RuleSample = (
    &'static [u8],
    bool,
    Result<TransitionRule, ZoneError>,
    [Result<TransitionRule, ZoneError>; 2],
  );

  #[test]
  fn posix_rule_parsers_preserve_designations_offsets_and_transition_clocks() -> crate::PredicateTest<[RuleSample; 5]> {
    use RuleDay::Julian0WithLeap;
    use RuleDay::Julian1WithoutLeap;
    use RuleDay::MonthWeekday;
    let weekday = |month, week, week_day| MonthWeekday {
      month,
      week,
      week_day,
    };
    let cases = [
      (
        b"<-03>+3<+03>-3,J1,J365".as_slice(),
        false,
        (b"-03".as_slice(), -10_800),
        (b"+03".as_slice(), 10_800),
        (Julian1WithoutLeap(1), 7200),
        (Julian1WithoutLeap(365), 7200),
      ),
      (
        b"NZST-12:00:00NZDT-13:00:00,M10.1.0/02:00:00,M3.3.0/02:00:00",
        false,
        (b"NZST", 43_200),
        (b"NZDT", 46_800),
        (weekday(10, 1, 0), 7200),
        (weekday(3, 3, 0), 7200),
      ),
      (
        b"IST-1GMT0,M10.5.0,M3.5.0/1",
        false,
        (b"IST", 3600),
        (b"GMT", 0),
        (weekday(10, 5, 0), 7200),
        (weekday(3, 5, 0), 3600),
      ),
      (
        b"<-03>3<-02>,M3.5.0/-2,M10.5.0/-1",
        true,
        (b"-03", -10_800),
        (b"-02", -7200),
        (weekday(3, 5, 0), -7200),
        (weekday(10, 5, 0), -3600),
      ),
      (
        b"EST5EDT,0/0,J365/25",
        true,
        (b"EST", -18_000),
        (b"EDT", -14_400),
        (Julian0WithLeap(0), 0),
        (Julian1WithoutLeap(365), 90_000),
      ),
    ];
    let samples = cases.map(
      |(text, extended_only, (standard, winter), (daylight, summer), (dst_start, dst_start_time), (dst_end, dst_end_time))| {
        let expected = LocalTimeType::new(winter, false, Some(standard)).and_then(|std| {
          Ok(TransitionRule::Alternate(AlternateTime {
            std,
            dst: LocalTimeType::new(summer, true, Some(daylight))?,
            dst_start,
            dst_start_time,
            dst_end,
            dst_end_time,
          }))
        });
        (
          text,
          extended_only,
          expected,
          [false, true].map(|extensions| TransitionRule::from_tz_string(text, extensions)),
        )
      },
    );
    let recognizes_rule = |&(_, extended_only, ref expected, [ref strict, ref extended]): &RuleSample| {
      let Ok(wanted) = expected.as_ref() else { return false };
      extended.as_ref().is_ok_and(|rule| rule == wanted)
        && if extended_only {
          strict.is_err()
        } else {
          strict.as_ref().is_ok_and(|rule| rule == wanted)
        }
    };
    strict_test_support::ensure_that(
      samples,
      "both modes preserve seasonal definitions and enforce their transition-hour grammar",
      |rows| rows.iter().all(recognizes_rule),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// POSIX text, the expected displacement when valid, and the complete parser result.
  type FixedRuleSample = (&'static [u8], Option<i32>, Result<TransitionRule, ZoneError>);

  #[test]
  fn test_invalid_offset_hour() -> crate::PredicateTest<[FixedRuleSample; 4]> {
    let cases = [
      (b"FOO24".as_slice(), None),
      (b"FOO+24", None),
      (b"FOO-24", None),
      (b"FOO23:59:59", Some(-86_399)),
    ];
    let results = cases.map(|(text, expected)| (text, expected, TransitionRule::from_tz_string(text, false)));
    strict_test_support::ensure_that(results, "a fixed offset is strictly less than twenty-four hours", |rows| {
      rows.iter().all(|&(_, expected, ref rule)| match (expected, rule.as_ref()) {
        (Some(seconds), Ok(&TransitionRule::Fixed(fixed))) => seconds == fixed.offset(),
        (None, Err(&ZoneError::InvalidTzString("invalid offset hour"))) => true,
        _ => false,
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Decoded v3 records, independently constructed rule, and a reading using a footer-only offset.
  type FooterReading = (
    Result<TimeZone, ZoneError>,
    Result<TimeZone, ZoneError>,
    Option<Result<crate::MappedLocalTime<LocalTimeType>, ZoneError>>,
  );

  #[test]
  fn test_v3_file() -> Result<(), Box<strict_test_support::PredicateFailure<FooterReading>>> {
    let bytes = b"TZif3\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0\x04\0\0\x1c\x20\0\0IST\0TZif3\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0\x01\0\0\0\0\0\0\0\x01\0\0\0\x01\0\0\0\x04\0\0\0\0\x7f\xe8\x17\x80\0\0\0\x1c\x20\0\0IST\0\x01\x01\x0aIST-2IDT,M3.4.4/26,M10.5.0\x0a";
    let decoded = TimeZone::from_tz_data(bytes);
    let expected = (|| {
      TimeZone::new(
        vec![Transition::new(2_145_916_800, 0)],
        vec![LocalTimeType::new(7200, false, Some(b"IST"))?],
        Vec::new(),
        Some(&TransitionRule::from(AlternateTime::new(
          &LocalTimeType::new(7200, false, Some(b"IST"))?,
          &LocalTimeType::new(10800, true, Some(b"IDT"))?,
          RuleDay::month_weekday(3, 4, 4)?,
          93_600,
          RuleDay::month_weekday(10, 5, 0)?,
          7200,
        )?)),
      )
    })();
    let july = crate::NaiveDate::from_ymd_opt(2040, 7, 1).and_then(|day| day.and_hms_opt(12, 0, 0));
    let offset = july
      .zip(decoded.as_ref().ok())
      .map(|(wall, rules)| rules.find_local_time_type_from_local(wall));
    strict_test_support::ensure_that((decoded,expected,offset),"the extended v3 footer supplies summer time beyond the final recorded transition", |readings| {
      matches!(readings,(Ok(actual),Ok(wanted),Some(Ok(crate::MappedLocalTime::Single(active)))) if actual == wanted && active.offset() == 10_800)
    }).map(drop).map_err(Box::new)
  }

  /// Parsed rule, Gregorian year, expected month/day and Unix noon, and both native rule
  /// computations.
  type TransitionDayRead = (
    Result<RuleDay, ZoneError>,
    i32,
    (u32, u32, i64),
    Option<Result<crate::NaiveDate, ZoneError>>,
    Option<Result<i64, ZoneError>>,
  );

  /// A wall-clock sample, expected offset or gap, and the native rule lookup.
  type SameMonthReading = (
    Option<crate::NaiveDateTime>,
    Option<i32>,
    Option<Result<crate::MappedLocalTime<LocalTimeType>, ZoneError>>,
  );

  /// Source timezone rule and the local observations inside and outside its seasonal interval.
  type SameMonthSeason = (Result<TimeZone, ZoneError>, [SameMonthReading; 4]);

  #[test]
  fn orders_transitions_within_one_month_by_the_full_date() -> crate::PredicateTest<SameMonthSeason> {
    let rule = TimeZone::local(Some("STD0DST,M3.1.0/2,M3.3.0/2"));
    let readings = [
      (1, 12, 0, Some(0)),
      (3, 2, 30, None),
      (10, 12, 0, Some(3600)),
      (20, 12, 0, Some(0)),
    ]
    .map(|(day, hour, minute, expected)| {
      let wall_time = crate::NaiveDate::from_ymd_opt(2024, 3, day).and_then(|calendar_day| calendar_day.and_hms_opt(hour, minute, 0));
      let offset = wall_time
        .zip(rule.as_ref().ok())
        .map(|(wall, parsed)| parsed.find_local_time_type_from_local(wall));
      (wall_time, expected, offset)
    });
    strict_test_support::ensure_that(
      (rule, readings),
      "the first and third Sundays delimit a March daylight-saving season",
      |samples| {
        samples.1.iter().all(|&(_, expected, ref observed)| match *observed {
          Some(Ok(crate::MappedLocalTime::Single(zone))) => Some(zone.offset()) == expected,
          Some(Ok(crate::MappedLocalTime::None)) => expected.is_none(),
          _ => false,
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_rule_day() -> crate::PredicateTest<[TransitionDayRead; 8]> {
    let cases = [
      (RuleDay::julian_1(60), 2000, (3, 1, 951_912_000)),
      (RuleDay::julian_1(60), 2001, (3, 1, 983_448_000)),
      (RuleDay::julian_0(59), 2000, (2, 29, 951_825_600)),
      (RuleDay::julian_0(59), 2001, (3, 1, 983_448_000)),
      (RuleDay::month_weekday(2, 5, 2), 2000, (2, 29, 951_825_600)),
      (RuleDay::month_weekday(2, 5, 2), 2001, (2, 27, 983_275_200)),
      (RuleDay::julian_0(365), 2000, (12, 31, 978_264_000)),
      (RuleDay::julian_0(365), 2001, (1, 1, 1_009_886_400)),
    ]
    .map(|(rule, year, expected)| {
      let calendar_day = rule.as_ref().ok().map(|defined| defined.date_in_cycle(year));
      let noon = rule.as_ref().ok().map(|defined| defined.unix_time(year, 43_200));
      (rule, year, expected, calendar_day, noon)
    });
    strict_test_support::ensure_that(
      cases,
      "Julian and recurring rules preserve their dates and Unix instants in leap and ordinary years",
      |rows| {
        rows.iter().all(|&(_, _, (month, day, stamp), ref calendar, ref noon)| {
          matches!(*calendar, Some(Ok(reading)) if (reading.month(), reading.day()) == (month, day))
            && matches!(*noon, Some(Ok(instant)) if instant == stamp)
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Expected and observed local time type at one UTC second.
  type RuleReading = (i64, LocalTimeType, Result<LocalTimeType, ZoneError>);

  /// Retain the full local-time type selected on each side of a known UTC transition.
  fn observe_rule(samples: &mut Vec<RuleReading>, rule: &TransitionRule, expected: &[(i64, LocalTimeType)]) {
    samples.extend(
      expected
        .iter()
        .map(|&(stamp, kind)| (stamp, kind, rule.find_local_time_type(stamp).copied())),
    );
  }

  /// Types on both sides of the season, transition clocks, and expected UTC lookups.
  type SeasonCase<'a> = ([LocalTimeType; 2], (RuleDay, i32), (RuleDay, i32), &'a [(i64, LocalTimeType)]);

  #[test]
  fn test_transition_rule() -> crate::PredicateTest<Result<Vec<RuleReading>, ZoneError>> {
    let readings = (|| {
      let mut samples = Vec::new();
      let fixed = LocalTimeType::new(-36_000, false, None)?;
      observe_rule(&mut samples, &TransitionRule::from(fixed), &[(0, fixed)]);

      let standard = LocalTimeType::new(43_200, false, Some(b"NZST"))?;
      let summer = LocalTimeType::new(46_800, true, Some(b"NZDT"))?;
      let irish = LocalTimeType::new(3600, false, Some(b"IST"))?;
      let winter = LocalTimeType::new(0, true, Some(b"GMT"))?;
      let plain = LocalTimeType::new(0, false, None)?;
      let daylight = LocalTimeType::new(0, true, None)?;
      let west_three = LocalTimeType::new(-10_800, false, Some(b"-03"))?;
      let west_two = LocalTimeType::new(-7200, true, Some(b"-02"))?;
      let eastern = LocalTimeType::new(-18_000, false, Some(b"EST"))?;
      let eastern_daylight = LocalTimeType::new(-14_400, true, Some(b"EDT"))?;
      let seasons: [SeasonCase<'_>; 5] = [
        (
          [standard, summer],
          (RuleDay::month_weekday(10, 1, 0)?, 7200),
          (RuleDay::month_weekday(3, 3, 0)?, 7200),
          &[
            (953_384_399, summer),
            (953_384_400, standard),
            (970_322_399, standard),
            (970_322_400, summer),
          ],
        ),
        (
          [irish, winter],
          (RuleDay::month_weekday(10, 5, 0)?, 7200),
          (RuleDay::month_weekday(3, 5, 0)?, 3600),
          &[
            (954_032_399, winter),
            (954_032_400, irish),
            (972_781_199, irish),
            (972_781_200, winter),
          ],
        ),
        (
          [plain, daylight],
          (RuleDay::julian_0(100)?, 0),
          (RuleDay::julian_0(101)?, -86_500),
          &[
            (8_639_899, daylight),
            (8_639_900, plain),
            (8_639_999, plain),
            (8_640_000, daylight),
          ],
        ),
        (
          [west_three, west_two],
          (RuleDay::month_weekday(3, 5, 0)?, -7200),
          (RuleDay::month_weekday(10, 5, 0)?, -3600),
          &[
            (954_032_399, west_three),
            (954_032_400, west_two),
            (972_781_199, west_two),
            (972_781_200, west_three),
          ],
        ),
        (
          [eastern, eastern_daylight],
          (RuleDay::julian_0(0)?, 0),
          (RuleDay::julian_1(365)?, 90_000),
          &[(946_702_799, eastern_daylight), (946_702_800, eastern_daylight)],
        ),
      ];
      for ([normal, alternate], (start, start_seconds), (end, end_seconds), expected) in seasons {
        let rule = AlternateTime::new(&normal, &alternate, start, start_seconds, end, end_seconds)?;
        observe_rule(&mut samples, &rule.into(), expected);
      }
      Ok(samples)
    })();
    strict_test_support::ensure_that(
      readings,
      "each UTC transition selects the expected designation, daylight flag and offset",
      |result| {
        result.as_ref().is_ok_and(|samples| {
          samples
            .iter()
            .all(|&(_, expected, ref observed)| observed.as_ref().is_ok_and(|actual| *actual == expected))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Source second, expected and decoded year, recurring rule, and native UTC lookup.
  type ExtremeYear = (
    i64,
    i32,
    Result<i32, ZoneError>,
    Result<TransitionRule, ZoneError>,
    Option<Result<LocalTimeType, ZoneError>>,
  );

  #[test]
  fn test_transition_rule_overflow() -> crate::PredicateTest<[ExtremeYear; 2]> {
    let samples = [
      (-1, -67_768_100_567_971_200_i64, i32::MIN),
      (1, 67_767_976_233_532_799_i64, i32::MAX),
    ]
    .map(|(seconds, stamp, expected)| {
      let rule = LocalTimeType::new(seconds, false, None).and_then(|standard| {
        AlternateTime::new(
          &standard,
          &LocalTimeType::new(seconds, true, None)?,
          RuleDay::Julian1WithoutLeap(365),
          0,
          RuleDay::Julian1WithoutLeap(1),
          0,
        )
        .map(TransitionRule::from)
      });
      let offset = rule.as_ref().ok().map(|rules| rules.find_local_time_type(stamp).copied());
      (stamp, expected, super::utc_year(stamp), rule, offset)
    });
    strict_test_support::ensure_that(
      samples,
      "the endpoint years decode, but a recurring rule also needs its neighboring years",
      |rows| {
        rows.iter().all(|&(_, expected, ref year, _, ref lookup)| {
          year.as_ref().is_ok_and(|actual| *actual == expected)
            && matches!(*lookup, Some(Err(ZoneError::OutOfRange("out of range date time"))))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
